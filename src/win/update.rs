//! Автообновление через выпуски на GitHub.
//! В каждом выпуске лежат DriftCar.exe и version.txt: «5.1.1 SHA-256 0.5.1».
//! Первое число неизменное, для программ со старой нумерацией (по 5.1.0): они сравнивают его и всегда
//! забирают свежий выпуск. Настоящий номер версии третий.
//! Скачиваем по HTTPS, сверяем сумму, подменяем себя и перезапускаемся.
use super::settings::{self, SET};
use driftcar::skins;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Networking::WinHttp::*;
use windows::Win32::Security::Cryptography::{BCryptHash, BCRYPT_SHA256_ALG_HANDLE};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
static STATUS: Mutex<String> = Mutex::new(String::new());
static ASK: AtomicBool = AtomicBool::new(false);
static BUSY: AtomicBool = AtomicBool::new(false);
static ADDONS: AtomicBool = AtomicBool::new(false);
static FRESH: Mutex<String> = Mutex::new(String::new());
static FAILS: AtomicU32 = AtomicU32::new(0);

pub fn status() -> String { STATUS.lock().unwrap().clone() }
fn say(s: &str) { *STATUS.lock().unwrap() = s.to_string(); }
/// Кнопка «Проверить сейчас».
pub fn check_now() { if !BUSY.load(Relaxed) { say("Проверяю…"); ASK.store(true, Relaxed); } }

/// Открыли вкладку «Скины»: посмотреть, нет ли новых машин.
pub fn look_for_skins() { if SET.auto_update.load(Relaxed) { ADDONS.store(true, Relaxed); } }
/// Какие машины появились за этот запуск.
pub fn fresh_skins() -> String { FRESH.lock().unwrap().clone() }

/// «владелец/имя» из того, что ввели: годится и ссылка целиком.
pub fn clean_repo(s: &str) -> Option<String> {
    let s = s.trim().trim_start_matches("https://").trim_start_matches("http://").trim_start_matches("www.").trim_start_matches("github.com/");
    let mut it = s.trim_matches('/').split('/');
    let (a, b) = (it.next()?, it.next()?.trim_end_matches(".git"));
    let ok = |p: &str| !p.is_empty() && p.len() <= 100 && p.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    (ok(a) && ok(b)).then(|| format!("{a}/{b}"))
}

fn base() -> Option<String> {
    // проверка на своём компьютере: только локальный адрес
    if let Ok(t) = std::env::var("DRIFTCAR_UPDATE_TEST") { if t.starts_with("http://127.0.0.1:") { return Some(t); } }
    let r = settings::repo();
    (!r.is_empty()).then(|| format!("https://github.com/{r}/releases/latest/download"))
}

fn addons_base() -> Option<String> {
    if let Ok(t) = std::env::var("DRIFTCAR_UPDATE_TEST") { if t.starts_with("http://127.0.0.1:") { return Some(format!("{t}/addons")); } }
    let r = settings::repo();
    (!r.is_empty()).then(|| format!("https://raw.githubusercontent.com/{r}/main/addons"))
}

/// Уже скачанные дополнения. Вызывать до чтения настроек, чтобы выбранные машины нашлись.
pub fn load_addons() {
    let Some(dir) = settings::addons_dir() else { return };
    let Ok(t) = std::fs::read_to_string(dir.join("index.txt")) else { return };
    for a in skins::parse_addons(&t) {
        let Ok(d) = std::fs::read(dir.join(format!("{}.png", a.key))) else { continue };
        if sha256(&d).ok().as_deref() == Some(&a.sum) { skins::add(&a, d); }
    }
}

/// Докачать новые машины. Программа при этом не меняется и не перезапускается.
fn addons() -> Result<usize, String> {
    let (Some(base), Some(dir)) = (addons_base(), settings::addons_dir()) else { return Ok(0) };
    let t = String::from_utf8_lossy(&get(&format!("{base}/index.txt"), 128 << 10)?).into_owned();
    let list = skins::parse_addons(&t);
    if list.is_empty() { return Ok(0); }
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let (mut names, mut lost) = (vec![], None);
    for a in &list {
        let f = dir.join(format!("{}.png", a.key));
        let have = std::fs::read(&f).ok().filter(|d| sha256(d).ok().as_deref() == Some(&a.sum));
        let d = match have {
            Some(d) => d,
            None => {
                let d = match get(&format!("{base}/{}.png", a.key), 4 << 20) { Ok(d) => d, Err(e) => { lost = Some(e); continue; } };
                if sha256(&d)? != a.sum || !skins::good_png(&d) { lost = Some(format!("картинка {} повреждена", a.key)); continue; }
                std::fs::write(&f, &d).map_err(|e| e.to_string())?;
                d
            }
        };
        if skins::add(a, d) { names.push(a.name.replace('\n', " ")); }
    }
    std::fs::write(dir.join("index.txt"), &t).map_err(|e| e.to_string())?;
    if !names.is_empty() {
        let mut f = FRESH.lock().unwrap();
        if !f.is_empty() { f.push_str(", "); }
        f.push_str(&names.join(", "));
    }
    match lost { Some(e) => Err(e), None => Ok(names.len()) }
}

pub fn spawn() {
    std::thread::spawn(|| {
        let mut next = Instant::now() + Duration::from_secs(if std::env::var_os("DRIFTCAR_UPDATE_TEST").is_some() { 3 } else { 15 });
        let mut looked: Option<Instant> = None;
        loop {
            std::thread::sleep(Duration::from_millis(300));
            if ADDONS.swap(false, Relaxed) && looked.is_none_or(|t| t.elapsed() > Duration::from_secs(120)) {
                looked = Some(Instant::now());
                if let Err(e) = addons() { settings::log(&format!("новые скины: {e}")); }
            }
            let asked = ASK.swap(false, Relaxed);
            let due = Instant::now() >= next && SET.auto_update.load(Relaxed);
            if !asked && !due { continue; }
            next = Instant::now() + Duration::from_secs(6 * 3600);
            BUSY.store(true, Relaxed);
            looked = Some(Instant::now());
            let more = match addons() {
                Ok(0) => String::new(),
                Ok(n) => format!(" Новых скинов: {n}."),
                Err(e) => { settings::log(&format!("новые скины: {e}")); String::new() }
            };
            match run(asked) {
                Ok(s) => { FAILS.store(0, Relaxed); say(&format!("{s}{more}")); }
                Err(e) => { FAILS.fetch_add(1, Relaxed); settings::log(&format!("обновление: {e}")); say(&format!("Не получилось: {e}")); }
            }
            BUSY.store(false, Relaxed);
        }
    });
}

fn parse(v: &str) -> Option<[u32; 3]> {
    let mut it = v.trim().trim_start_matches('v').split('.').map(|p| p.parse::<u32>());
    Some([it.next()?.ok()?, it.next()?.ok()?, it.next()?.ok()?])
}

fn run(asked: bool) -> Result<String, String> {
    let Some(base) = base() else { return Ok(if asked { "Сначала укажи репозиторий на GitHub.".into() } else { String::new() }) };
    let info = get(&format!("{base}/version.txt"), 4096)?;
    let info = String::from_utf8_lossy(&info).into_owned();
    let mut l = info.split_whitespace();
    let (_, sum, ver) = (l.next(), l.next().unwrap_or("").to_lowercase(), l.next().unwrap_or(""));
    let new = parse(ver).ok_or("в выпуске непонятный номер версии")?;
    if new <= parse(VERSION).unwrap() { return Ok(format!("Стоит последняя версия, {VERSION}.")); }
    if sum.len() != 64 { return Err("в выпуске нет контрольной суммы".into()); }
    say(&format!("Скачиваю версию {ver}…"));
    let exe = get(&format!("{base}/DriftCar.exe"), 64 << 20)?;
    if !exe.starts_with(b"MZ") || sha256(&exe)? != sum { return Err("файл скачался повреждённым, ничего не меняю".into()); }
    install(&exe)?;
    SET.quit.store(true, Relaxed);
    Ok(format!("Версия {ver} установлена, перезапускаюсь."))
}

fn install(data: &[u8]) -> Result<(), String> {
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let (new, old) = (me.with_extension("new"), me.with_extension("old"));
    let no = |e: std::io::Error| format!("нет доступа к папке с программой ({e}). Перенеси DriftCar.exe, например, в Документы");
    let _ = std::fs::remove_file(&old);
    std::fs::write(&new, data).map_err(no)?;
    // запущенный файл нельзя перезаписать, но можно переименовать
    std::fs::rename(&me, &old).map_err(|e| { let _ = std::fs::remove_file(&new); no(e) })?;
    if let Err(e) = std::fs::rename(&new, &me) { let _ = std::fs::rename(&old, &me); return Err(no(e)); }
    if let Err(e) = std::process::Command::new(&me).arg("--updated").spawn() {
        let _ = std::fs::remove_file(&me);
        let _ = std::fs::rename(&old, &me);
        return Err(format!("новая версия не запустилась ({e}), вернул прежнюю"));
    }
    Ok(())
}

/// После обновления убрать прежний файл.
pub fn cleanup() {
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(8));
        if let Ok(me) = std::env::current_exe() { let _ = std::fs::remove_file(me.with_extension("old")); }
    });
}

fn sha256(d: &[u8]) -> Result<String, String> {
    let mut o = [0u8; 32];
    let r = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, d, &mut o) };
    if r.is_err() { return Err("не посчитать контрольную сумму".into()); }
    Ok(o.iter().map(|b| format!("{b:02x}")).collect())
}

struct H(*mut c_void);
impl Drop for H { fn drop(&mut self) { if !self.0.is_null() { unsafe { let _ = WinHttpCloseHandle(self.0); } } } }

fn get(url: &str, max: usize) -> Result<Vec<u8>, String> {
    let (tls, rest) = if let Some(r) = url.strip_prefix("https://") { (true, r) } else { (false, url.strip_prefix("http://").ok_or("плохой адрес")?) };
    let (host, path) = rest.split_once('/').ok_or("плохой адрес")?;
    let (host, port) = match host.split_once(':') { Some((h, p)) => (h, p.parse().map_err(|_| "плохой адрес")?), None => (host, if tls { 443 } else { 80 }) };
    let net = |_| "нет связи с GitHub".to_string();
    unsafe {
        let s = H(WinHttpOpen(w!("DriftCar"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0));
        if s.0.is_null() { return Err("сеть недоступна".into()); }
        let _ = WinHttpSetTimeouts(s.0, 10_000, 10_000, 15_000, 30_000);
        let c = H(WinHttpConnect(s.0, &HSTRING::from(host), port, 0));
        if c.0.is_null() { return Err("нет связи с GitHub".into()); }
        let r = H(WinHttpOpenRequest(c.0, w!("GET"), &HSTRING::from(format!("/{path}")), PCWSTR::null(), PCWSTR::null(), std::ptr::null(), if tls { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) }));
        if r.0.is_null() { return Err("нет связи с GitHub".into()); }
        WinHttpSendRequest(r.0, None, None, 0, 0, 0).map_err(net)?;
        WinHttpReceiveResponse(r.0, std::ptr::null_mut()).map_err(net)?;
        let (mut code, mut n) = (0u32, 4u32);
        WinHttpQueryHeaders(r.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(), Some(&mut code as *mut _ as _), &mut n, std::ptr::null_mut()).map_err(net)?;
        if code == 404 { return Err("на GitHub нет нужного файла: выпусков ещё не было, или репозиторий закрытый".into()); }
        if code != 200 { return Err(format!("GitHub ответил кодом {code}")); }
        let mut out = vec![];
        let mut b = vec![0u8; 64 << 10];
        loop {
            let mut got = 0u32;
            WinHttpReadData(r.0, b.as_mut_ptr() as _, b.len() as u32, &mut got).map_err(net)?;
            if got == 0 { return Ok(out); }
            out.extend_from_slice(&b[..got as usize]);
            if out.len() > max { return Err("файл слишком большой".into()); }
        }
    }
}
