//! Настройки: простой текстовый файл в %APPDATA%\DriftCar.
use std::path::PathBuf;
use driftcar::sim::Tune;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::Relaxed};
use windows::core::w;
use windows::Win32::System::Registry::*;

pub struct Slider { pub key: &'static str, pub name: &'static str, pub min: u32, pub max: u32 }
const fn sl(key: &'static str, name: &'static str, min: u32, max: u32) -> Slider { Slider { key, name, min, max } }

/// Ползунки в процентах; 100 = как задумано. Порядок = порядок в окне.
pub const SLIDERS: [Slider; 11] = [
    sl("size_pct", "Размер машинки", 50, 200),
    sl("aggr", "Реакция на музыку", 40, 200),
    sl("speed", "Скорость", 50, 170),
    sl("drift", "Угол заноса", 0, 150),
    sl("weight", "Тяжесть", 50, 200),
    sl("marks_pct", "Следы шин", 0, 250),
    sl("smoke", "Количество дыма", 0, 250),
    sl("smoke_dens", "Густота дыма", 30, 200),
    sl("smoke_life", "Как долго висит", 40, 200),
    sl("fire", "Размер вспышки", 0, 200),
    sl("fire_rate", "Частота выстрелов", 0, 200),
];
pub const SIZE: usize = 0;
pub const AGGR: usize = 1;
pub const MARKS: usize = 5;

pub const SILENT: u32 = u32::MAX;
pub struct Settings {
    pub on_top: AtomicBool, pub paused: AtomicBool, pub quit: AtomicBool, pub follow: AtomicBool,
    pub color: AtomicUsize, pub skin: AtomicUsize,
    pub vals: [AtomicU32; SLIDERS.len()],
    pub test_pop: AtomicBool,
    pub heard: AtomicU32, // интенсивность в процентах или SILENT
}
pub static SET: Settings = Settings {
    on_top: AtomicBool::new(true), paused: AtomicBool::new(false), quit: AtomicBool::new(false), follow: AtomicBool::new(false),
    color: AtomicUsize::new(0), skin: AtomicUsize::new(0),
    vals: [const { AtomicU32::new(100) }; SLIDERS.len()], test_pop: AtomicBool::new(false), heard: AtomicU32::new(SILENT),
};

pub fn val(i: usize) -> f32 { SET.vals[i].load(Relaxed) as f32 / 100.0 }
pub fn put(i: usize, v: u32) { SET.vals[i].store(v.clamp(SLIDERS[i].min, SLIDERS[i].max), Relaxed) }
pub fn tune() -> Tune {
    Tune { speed: val(2), drift: val(3), weight: val(4), smoke: val(6), smoke_dens: val(7), smoke_life: val(8), fire: val(9), fire_rate: val(10) }
}

fn path() -> Option<PathBuf> { Some(PathBuf::from(std::env::var_os("APPDATA")?).join("DriftCar").join("settings.txt")) }

pub fn load() {
    let Some(t) = path().and_then(|p| std::fs::read_to_string(p).ok()) else { return };
    for l in t.lines() {
        let Some((k, v)) = l.split_once('=') else { continue };
        let (k, Ok(n)) = (k.trim(), v.trim().parse::<usize>()) else { continue };
        match k {
            "on_top" => SET.on_top.store(n != 0, Relaxed),
            "color" => SET.color.store(n.min(driftcar::car3d::COLORS.len() - 1), Relaxed),
            "follow" => SET.follow.store(n != 0, Relaxed),
            "skin" => SET.skin.store(n.min(1), Relaxed),
            // настройки прошлых версий переводим в ползунки
            "size" => put(SIZE, [72, 100, 142][n.min(2)]),
            "mood" => put(AGGR, [60, 100, 150][n.min(2)]),
            "marks" => put(MARKS, if n == 0 { 0 } else { 100 }),
            _ => if let Some(i) = SLIDERS.iter().position(|s| s.key == k) { put(i, n.min(9999) as u32) },
        }
    }
}

pub fn save() {
    let Some(p) = path() else { return };
    if let Some(d) = p.parent() { let _ = std::fs::create_dir_all(d); }
    let mut t = format!("on_top={}\ncolor={}\nskin={}\nfollow={}\n", SET.on_top.load(Relaxed) as u8, SET.color.load(Relaxed), SET.skin.load(Relaxed), SET.follow.load(Relaxed) as u8);
    for (i, s) in SLIDERS.iter().enumerate() { t += &format!("{}={}\n", s.key, SET.vals[i].load(Relaxed)); }
    let _ = std::fs::write(p, t);
}

const RUN: windows::core::PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");

pub fn autostart() -> bool {
    unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN, w!("DriftCar"), RRF_RT_REG_SZ, None, None, None).is_ok() }
}

pub fn set_autostart(on: bool) {
    unsafe {
        if !on { let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, w!("DriftCar")); return; }
        let Ok(exe) = std::env::current_exe() else { return };
        let v: Vec<u16> = format!("\"{}\"", exe.display()).encode_utf16().chain([0]).collect();
        let _ = RegSetKeyValueW(HKEY_CURRENT_USER, RUN, w!("DriftCar"), REG_SZ.0, Some(v.as_ptr() as _), (v.len() * 2) as u32);
    }
}

/// Короткий журнал рядом с настройками: только смена последнего события.
pub fn log(msg: &str) {
    static LAST: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
    let mut l = LAST.lock().unwrap();
    if *l == msg { return; }
    *l = msg.to_string();
    let Some(p) = path().map(|p| p.with_file_name("log.txt")) else { return };
    if let Some(d) = p.parent() { let _ = std::fs::create_dir_all(d); }
    let big = std::fs::metadata(&p).map(|m| m.len() > 64 * 1024).unwrap_or(false);
    let f = std::fs::OpenOptions::new().create(true).write(true).append(!big).truncate(big).open(&p);
    if let Ok(mut f) = f { use std::io::Write; let _ = writeln!(f, "{msg}"); }
}
