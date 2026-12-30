//! Сколько машины накатали: с запуска программы и за всё время. Время идёт, только пока они едут и видны.
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

static NOW: AtomicU64 = AtomicU64::new(0); // мкс с запуска
static PAST: AtomicU64 = AtomicU64::new(0); // мкс до этого запуска
static KEPT: AtomicU64 = AtomicU64::new(0); // сколько из NOW уже записано

fn path() -> Option<PathBuf> { super::settings::addons_dir().map(|p| p.with_file_name("time.txt")) }

/// Прошлое время. Если файл испорчен, берём запасной.
pub fn load() {
    let Some(p) = path() else { return };
    let read = |p: PathBuf| std::fs::read_to_string(p).ok()?.trim().strip_prefix("us=")?.parse::<u64>().ok();
    PAST.store(read(p.clone()).or_else(|| read(p.with_extension("bak"))).unwrap_or(0), Relaxed);
}
/// Записать. Сначала в соседний файл: выключение компьютера посреди записи ничего не портит.
pub fn save() {
    let now = NOW.load(Relaxed);
    if now == KEPT.load(Relaxed) { return; }
    let Some(p) = path() else { return };
    if let Some(d) = p.parent() { let _ = std::fs::create_dir_all(d); }
    let new = p.with_extension("new");
    if std::fs::write(&new, format!("us={}\n", PAST.load(Relaxed) + now)).is_err() { return; }
    let _ = std::fs::copy(&p, p.with_extension("bak"));
    if std::fs::rename(&new, &p).is_ok() { KEPT.store(now, Relaxed); }
}
/// Машины ехали ещё `us` микросекунд. Раз в полминуты записываем: программу могут закрыть вместе с Windows.
pub fn add(us: u64) {
    let now = NOW.fetch_add(us, Relaxed) + us;
    if now >= KEPT.load(Relaxed) + 30_000_000 { save(); }
}

pub fn session() -> String { words(NOW.load(Relaxed) / 1_000_000) }
pub fn total() -> String { words((PAST.load(Relaxed) + NOW.load(Relaxed)) / 1_000_000) }

fn words(s: u64) -> String {
    let (h, m, s) = (s / 3600, s / 60 % 60, s % 60);
    if h > 0 { format!("{h} ч {m} мин") } else if m > 0 { format!("{m} мин {s} с") } else { format!("{s} с") }
}
