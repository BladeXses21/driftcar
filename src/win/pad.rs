//! Геймпад. Xbox и всё, что им притворяется, через XInput; DualShock 4 и DualSense напрямую, Windows видит их простым джойстиком.
//! Опрос в своём потоке: на вопрос о неподключённом геймпаде Windows отвечает долго, кадры ждать не должны.
use super::{panel, settings::SET};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::Win32::Media::Multimedia::*;
use windows::Win32::UI::Input::XboxController::*;

/// Что нажато. go и stop 0..1, steer -1..1, плюс вправо.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Pad { pub gas: f32, pub brake: f32, pub steer: f32, pub hand: bool, pub bang: bool, pub lamps: bool, pub next: bool,
    pub again: bool, pub fresh: bool, pub swap: bool } // трасса: заново, другая, туда и обратно
static NOW: Mutex<Pad> = Mutex::new(Pad { gas: 0.0, brake: 0.0, steer: 0.0, hand: false, bang: false, lamps: false, next: false, again: false, fresh: false, swap: false });
static KIND: AtomicU32 = AtomicU32::new(NONE);
pub const NONE: u32 = 0;
pub const XBOX: u32 = 1;
pub const SONY: u32 = 2;

pub fn now() -> Pad { *NOW.lock().unwrap() }
pub fn kind() -> u32 { KIND.load(Relaxed) }

/// Стик у середины всегда немного гуляет: первые 12% не считаем, как на странице.
fn stick(x: f32) -> f32 { let x = x.clamp(-1.0, 1.0); if x.abs() < 0.12 { 0.0 } else { (x.abs() - 0.12) / 0.88 * x.signum() } }
fn trigger(x: f32) -> f32 { if x < 0.05 { 0.0 } else { x.min(1.0) } }

fn xbox(g: &XINPUT_GAMEPAD) -> Pad {
    let on = |b: XINPUT_GAMEPAD_BUTTON_FLAGS| g.wButtons.0 & b.0 != 0;
    Pad {
        gas: trigger(g.bRightTrigger as f32 / 255.0), brake: trigger(g.bLeftTrigger as f32 / 255.0), steer: stick(g.sThumbLX as f32 / 32767.0),
        hand: on(XINPUT_GAMEPAD_A), bang: on(XINPUT_GAMEPAD_X), lamps: on(XINPUT_GAMEPAD_Y), next: on(XINPUT_GAMEPAD_RIGHT_SHOULDER),
        again: on(XINPUT_GAMEPAD_START), fresh: on(XINPUT_GAMEPAD_B), swap: on(XINPUT_GAMEPAD_BACK),
    }
}
/// DualShock 4 и DualSense: R2 на оси U, L2 на V (Windows меняет их местами: Ry это U, Rx это V), кнопки по порядку квадрат, крестик, круг, треугольник, L1, R1, L2, R2, Share, Options.
fn sony(i: &JOYINFOEX, c: &JOYCAPSW) -> Pad {
    let part = |v: u32, a: u32, b: u32| (v.saturating_sub(a)) as f32 / b.saturating_sub(a).max(1) as f32;
    let on = |n: u32| i.dwButtons & 1 << n != 0;
    Pad {
        gas: trigger(part(i.dwUpos, c.wUmin, c.wUmax)), brake: trigger(part(i.dwVpos, c.wVmin, c.wVmax)), steer: stick(part(i.dwXpos, c.wXmin, c.wXmax) * 2.0 - 1.0),
        hand: on(1), bang: on(0), lamps: on(3), next: on(5),
        again: on(9), fresh: on(2), swap: on(8),
    }
}

enum Found { Xbox(u32), Sony(u32, Box<JOYCAPSW>) }
unsafe fn find() -> Option<Found> {
    let mut s = XINPUT_STATE::default();
    if let Some(i) = (0..4).find(|i| XInputGetState(*i, &mut s) == 0) { return Some(Found::Xbox(i)); }
    for i in 0..joyGetNumDevs().min(16) {
        let mut c = JOYCAPSW::default();
        if joyGetDevCapsW(i as usize, &mut c, std::mem::size_of::<JOYCAPSW>() as u32) != 0 { continue; }
        let (maker, kind) = (c.wMid, c.wPid);
        if maker == 0x054C && [0x05C4, 0x09CC, 0x0BA0, 0x0CE6, 0x0DF2].contains(&kind) && read(&Found::Sony(i, Box::new(c))).is_some() { return Some(Found::Sony(i, Box::new(c))); }
    }
    None
}
unsafe fn read(f: &Found) -> Option<Pad> {
    match f {
        Found::Xbox(i) => { let mut s = XINPUT_STATE::default(); (XInputGetState(*i, &mut s) == 0).then(|| xbox(&s.Gamepad)) }
        Found::Sony(i, c) => {
            let mut j = JOYINFOEX { dwSize: std::mem::size_of::<JOYINFOEX>() as u32, dwFlags: 0xFF, /* JOY_RETURNALL: оси и кнопки */ ..Default::default() };
            (joyGetPosEx(*i, &mut j) == 0).then(|| sony(&j, c))
        }
    }
}

pub fn start() {
    // проверка без геймпада: DRIFTCAR_TEST_PAD=файл, в нём «газ тормоз руль ручник выстрел фары дальше», ещё можно «заново другая туда-обратно»
    if let Some(p) = std::env::var_os("DRIFTCAR_TEST_PAD") {
        std::thread::spawn(move || loop {
            let t = std::fs::read_to_string(&p).unwrap_or_default();
            let v: Vec<f32> = t.split_whitespace().filter_map(|x| x.parse().ok()).collect();
            KIND.store(if v.len() >= 7 { XBOX } else { NONE }, Relaxed);
            let more = |k: usize| v.get(k).is_some_and(|x| *x > 0.0);
            *NOW.lock().unwrap() = if let &[g, b, s, h, x, y, n, ..] = &v[..] { Pad { gas: trigger(g), brake: trigger(b), steer: stick(s), hand: h > 0.0, bang: x > 0.0, lamps: y > 0.0, next: n > 0.0, again: more(7), fresh: more(8), swap: more(9) } } else { Pad::default() };
            std::thread::sleep(Duration::from_millis(15));
        });
        return;
    }
    std::thread::spawn(|| unsafe {
        let mut have: Option<Found> = None;
        let mut look = Instant::now();
        loop {
            // нужен, только пока рулят или открыто окно настроек, где видно, подключён ли он
            if !SET.drive.load(Relaxed) && !panel::is_open() { *NOW.lock().unwrap() = Pad::default(); std::thread::sleep(Duration::from_millis(100)); continue; }
            if have.is_none() && Instant::now() >= look { have = find(); look = Instant::now() + Duration::from_secs(2); }
            let p = have.as_ref().and_then(|f| read(f));
            if p.is_none() { have = None; }
            KIND.store(match have { None => NONE, Some(Found::Xbox(_)) => XBOX, Some(Found::Sony(..)) => SONY }, Relaxed);
            *NOW.lock().unwrap() = p.unwrap_or_default();
            std::thread::sleep(Duration::from_millis(if have.is_none() || !SET.drive.load(Relaxed) { 100 } else { 6 }));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn xbox_layout() {
        let g = XINPUT_GAMEPAD { bRightTrigger: 255, bLeftTrigger: 128, sThumbLX: -32768, wButtons: XINPUT_GAMEPAD_A | XINPUT_GAMEPAD_RIGHT_SHOULDER, ..Default::default() };
        assert_eq!(xbox(&g), Pad { gas: 1.0, brake: 128.0 / 255.0, steer: -1.0, hand: true, next: true, ..Default::default() });
        assert_eq!(xbox(&XINPUT_GAMEPAD { sThumbLX: 3000, bRightTrigger: 8, ..Default::default() }), Pad::default()); // стик гуляет, курок едва тронут
    }
    #[test]
    fn sony_layout() {
        let c = JOYCAPSW { wXmax: 65535, wUmax: 65535, wVmax: 65535, ..Default::default() };
        let j = JOYINFOEX { dwXpos: 65535, dwUpos: 65535, dwVpos: 0, dwButtons: 0b10_0000_1010, ..Default::default() };
        assert_eq!(sony(&j, &c), Pad { gas: 1.0, steer: 1.0, hand: true, lamps: true, again: true, ..Default::default() });
        assert_eq!(sony(&JOYINFOEX { dwXpos: 32767, ..Default::default() }, &c), Pad::default());
    }
}
