//! Захват звука, который играет в системе (WASAPI loopback), или звука с микрофона, если его выбрали.
//! Микрофон открывается только в этом режиме. Звук нигде не сохраняется: из него сразу считаются громкость и удары.
//! Слушаем сразу все включённые устройства вывода: музыка может идти не на то, что выбрано по умолчанию.
//! Машинка реагирует на одно, самое громкое; если оно затихло, переключаемся на другое.
use super::settings::{log, MIC, NOTHING, SET};
use std::sync::atomic::Ordering::Relaxed;
use driftcar::audio::{Analyzer, Features};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::{Result, GUID, HSTRING};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;

const SUB_PCM: GUID = GUID::from_u128(0x00000001_0000_0010_8000_00aa00389b71);

#[derive(Clone, Copy)]
struct Slot { f: Features, level: f32 }
type Slots = Arc<Mutex<HashMap<String, Slot>>>;

/// Только для проверки под Wine, где loopback не реализован: слушать устройства записи.
fn test_input() -> bool { std::env::var_os("DRIFTCAR_TEST_INPUT").is_some() }

pub fn spawn(out: Arc<Mutex<Features>>) {
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let slots: Slots = Default::default();
        let running: Arc<Mutex<HashMap<String, Instant>>> = Default::default(); // id -> не раньше какого времени запускать снова
        let mut scan = Instant::now() - Duration::from_secs(9);
        let mut cur = String::new();
        let mut seen: HashMap<String, (u32, u32)> = HashMap::new();
        let mut louder = 0.0f32;
        let mut src = SET.source.load(Relaxed);
        loop {
            if SET.source.load(Relaxed) != src { // переключили источник: прежние захваты сами закроются
                src = SET.source.load(Relaxed);
                slots.lock().unwrap().clear();
                cur.clear();
                SET.trouble.store(0, Relaxed);
                scan = Instant::now() - Duration::from_secs(9);
            }
            if src != NOTHING && scan.elapsed() > Duration::from_secs(2) {
                scan = Instant::now();
                match devices(src) {
                    Ok(ids) => for id in ids {
                        let mut r = running.lock().unwrap();
                        if r.get(&id).is_some_and(|t| *t > Instant::now()) { continue; }
                        r.insert(id.clone(), Instant::now() + Duration::from_secs(1 << 30));
                        let (slots, running) = (slots.clone(), running.clone());
                        std::thread::spawn(move || {
                            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                            if let Err(e) = session(&id, &slots, src) {
                                if src == MIC { SET.trouble.store(if e.code().0 as u32 == 0x80070005 { 1 } else { 2 }, Relaxed); }
                                log(&format!("{id}: {e}"));
                            }
                            slots.lock().unwrap().remove(&id);
                            running.lock().unwrap().insert(id, Instant::now() + Duration::from_secs(3));
                            CoUninitialize();
                        });
                    },
                    Err(e) => { if src == MIC { SET.trouble.store(2, Relaxed); } log(&format!("список устройств: {e}")) }
                }
            }
            std::thread::sleep(Duration::from_millis(8));
            let all = slots.lock().unwrap().clone();
            let best = all.iter().filter(|(_, s)| !s.f.silent).max_by(|a, b| a.1.level.total_cmp(&b.1.level));
            let now = all.get(&cur).filter(|s| !s.f.silent);
            match (now, best) {
                (None, Some((id, _))) => { cur = id.clone(); louder = 0.0; log(&format!("музыка на устройстве {cur}")); }
                (Some(n), Some((id, b))) if *id != cur && b.level > n.level * 3.0 => {
                    louder += 0.008;
                    if louder > 1.5 { cur = id.clone(); louder = 0.0; log(&format!("музыка на устройстве {cur}")); }
                }
                _ => louder = 0.0,
            }
            // счётчики у каждого устройства свои, поэтому складываем приращения только с текущего
            let mut o = out.lock().unwrap();
            for (id, s) in &all {
                let was = seen.insert(id.clone(), (s.f.beats, s.f.drops)).unwrap_or((s.f.beats, s.f.drops));
                if *id == cur {
                    if s.f.beats > was.0 { o.beats = o.beats.wrapping_add(1); }
                    if s.f.drops > was.1 { o.drops = o.drops.wrapping_add(1); }
                }
            }
            match all.get(&cur) {
                Some(s) => { o.intensity = s.f.intensity; o.bass = s.f.bass; o.rush = s.f.rush; o.silent = s.f.silent; }
                None => { o.intensity = 0.0; o.bass = 0.0; o.rush = 0.0; o.silent = true; }
            }
        }
    });
}

unsafe fn devices(src: usize) -> Result<Vec<String>> {
    let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    if src == MIC { // только тот микрофон, что выбран в Windows: лишние гарнитуры не будим
        let p = en.GetDefaultAudioEndpoint(eCapture, eConsole)?.GetId()?;
        let id = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as _));
        return Ok(vec![id]);
    }
    let list = en.EnumAudioEndpoints(if test_input() { eCapture } else { eRender }, DEVICE_STATE_ACTIVE)?;
    let mut v = vec![];
    for i in 0..list.GetCount()? {
        let p = list.Item(i)?.GetId()?;
        v.push(p.to_string().unwrap_or_default());
        CoTaskMemFree(Some(p.0 as _));
    }
    Ok(v)
}

/// Слушает одно устройство, пока оно живо. Ok = пора переоткрыть.
unsafe fn session(id: &str, slots: &Slots, src: usize) -> Result<()> {
    let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    let dev = en.GetDevice(&HSTRING::from(id))?;
    let client: IAudioClient = dev.Activate(CLSCTX_ALL, None)?;
    let wf = client.GetMixFormat()?;
    let (tag, ch, sr, bits) = ((*wf).wFormatTag, (*wf).nChannels as usize, (*wf).nSamplesPerSec, (*wf).wBitsPerSample);
    let pcm = tag == 1 || (tag == 0xFFFE && {
        let sub = std::ptr::addr_of!((*(wf as *const WAVEFORMATEXTENSIBLE)).SubFormat).read_unaligned();
        sub == SUB_PCM
    });
    let init = client.Initialize(AUDCLNT_SHAREMODE_SHARED, if src == MIC || test_input() { 0 } else { AUDCLNT_STREAMFLAGS_LOOPBACK }, 2_000_000, 0, wf, None);
    CoTaskMemFree(Some(wf as _));
    init?;
    let cap: IAudioCaptureClient = client.GetService()?;
    client.Start()?;
    log(&format!("слушаю {id}: {ch} кан., {sr} Гц, {bits} бит"));
    if src == MIC { SET.trouble.store(0, Relaxed); }
    let mut an = if src == MIC { Analyzer::microphone(sr as f32) } else { Analyzer::new(sr as f32) };
    let bytes = (bits / 8) as usize;
    let (mut fed, mut got, mut check) = (Instant::now(), Instant::now(), Instant::now());
    loop {
        std::thread::sleep(Duration::from_millis(8));
        while cap.GetNextPacketSize()? > 0 {
            let (mut data, mut n, mut flags) = (std::ptr::null_mut::<u8>(), 0u32, 0u32);
            cap.GetBuffer(&mut data, &mut n, &mut flags, None, None)?;
            let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null();
            for i in 0..n as usize {
                let mut s = 0.0f32;
                if !silent {
                    for c in 0..ch.min(2) {
                        let p = data.add((i * ch + c) * bytes);
                        s += match (pcm, bits) {
                            (false, 32) => (p as *const f32).read_unaligned(),
                            (true, 16) => (p as *const i16).read_unaligned() as f32 / 32768.0,
                            (true, 24) => (i32::from_le_bytes([0, *p, *p.add(1), *p.add(2)]) >> 8) as f32 / 8388608.0,
                            (true, 32) => (p as *const i32).read_unaligned() as f32 / 2147483648.0,
                            _ => 0.0,
                        };
                    }
                    s /= ch.min(2) as f32;
                }
                an.push(s);
            }
            cap.ReleaseBuffer(n)?;
            if n > 0 { fed = Instant::now(); got = fed; }
        }
        // Когда ничего не играет, loopback просто молчит — дорисовываем тишину сами.
        let gap = fed.elapsed();
        if gap > Duration::from_millis(120) {
            an.push_silence(gap.as_secs_f32().min(0.2));
            fed = Instant::now() - Duration::from_millis(100);
        }
        if SET.source.load(Relaxed) != src { break; }
        slots.lock().unwrap().insert(id.to_string(), Slot { f: an.out, level: an.level() });
        if check.elapsed() > Duration::from_secs(2) {
            check = Instant::now();
            if dev.GetState()? != DEVICE_STATE_ACTIVE { break; }
            if src == MIC && devices(src)?.first().map(|s| s.as_str()) != Some(id) { break; } // в Windows выбрали другой микрофон
            // Данных давно нет: может, тишина, а может, захват заглох после сна или смены формата. Переоткрываем.
            if got.elapsed() > Duration::from_secs(25) { break; }
        }
    }
    let _ = client.Stop();
    Ok(())
}
