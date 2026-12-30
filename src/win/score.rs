//! Табло дрифт-трассы, очки над машиной и рекорды.
use super::draw::{hex, r, Canvas, Col};
use super::pad;
use super::text::{self, F};
use driftcar::course::{Class, Event, Records, LEVELS, ZONE};
use driftcar::game::{pack, unpack, Game, Label};
use driftcar::scene::{over, premul};
use driftcar::sim::{Rect, Sim};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

static BEST: Mutex<Records> = Mutex::new(Records([[0; 2]; LEVELS.len()]));
fn path() -> Option<PathBuf> { super::settings::addons_dir().map(|p| p.with_file_name("track.txt")) }
/// Рекорды с диска. Если файл испорчен, берём запасной.
pub fn load() {
    let Some(p) = path() else { return };
    let read = |p: PathBuf| unpack(std::fs::read_to_string(p).ok()?.trim().strip_prefix("best=")?);
    if let Some(b) = read(p.clone()).or_else(|| read(p.with_extension("bak"))) { *BEST.lock().unwrap() = b; }
}
fn save(b: &Records) {
    let Some(p) = path() else { return };
    if let Some(d) = p.parent() { let _ = std::fs::create_dir_all(d); }
    let new = p.with_extension("new");
    if std::fs::write(&new, format!("best={}\n", pack(b))).is_err() { return; }
    let _ = std::fs::copy(&p, p.with_extension("bak"));
    let _ = std::fs::rename(&new, &p);
}
pub fn best(level: usize, class: Class) -> i64 { BEST.lock().unwrap().best(level.min(LEVELS.len() - 1), class) }

/// 12 345, с узким просветом.
pub fn number(v: i64) -> String {
    let s = v.to_string();
    let mut o = String::new();
    for (i, c) in s.chars().enumerate() { if i > 0 && (s.len() - i) % 3 == 0 { o.push('\u{a0}'); } o.push(c); }
    o
}

const WHITE: Col = hex(0xffffff);
const GOLD: Col = hex(0xffd84a);
const RED: Col = hex(0xff8f7a);
const DARK: [f32; 3] = [16.0, 20.0, 23.0];
struct Part { f: F, m: f32, s: String, c: Col } // m: во сколько раз крупнее обычного
fn part(f: F, m: f32, s: impl Into<String>, c: Col) -> Part { Part { f, m, s: s.into(), c } }

/// Буквы как карта непрозрачности: ширина, высота, точки.
fn mask(p: &Part, k: f32) -> (usize, usize, Vec<u8>) {
    let (z, w) = (k * p.m, text::width(p.f, &p.s) + 2.0);
    let mut cv = Canvas::new((w * z).ceil() as i32, (30.0 * z).ceil() as i32, z);
    text::put(&mut cv, p.f, &p.s, &r(1.0, 0.0, w, 30.0), 0.0, WHITE);
    (cv.w as usize, cv.h as usize, cv.px.iter().map(|v| *v as u8).collect())
}
#[inline] fn dot(d: &mut u32, c: [f32; 3], a: f32) { let a = (a * 255.0 + 0.5) as u32; if a > 0 { over(d, premul(c.map(|v| v as u32), a.min(255))); } }

struct Pic { w: usize, h: usize, px: Arc<Vec<u32>> }
impl Pic { fn at(&self, x: i32, y: i32, a: f32) -> Label { Label { x, y, w: self.w as i32, px: self.px.clone(), a } } }

/// Табличка: строки частей по центру на тёмной подложке.
fn plate(rows: &[Vec<Part>], k: f32) -> Pic {
    let (gap, side) = ((14.0 * k) as usize, (18.0 * k) as usize);
    let done: Vec<(usize, usize, Vec<(usize, usize, Vec<u8>)>)> = rows.iter().map(|row| {
        let m: Vec<_> = row.iter().map(|p| mask(p, k)).collect();
        (m.iter().map(|q| q.0).sum::<usize>() + gap * (m.len() - 1), (m.iter().map(|q| q.1).max().unwrap_or(0) as f32 * 0.92) as usize, m)
    }).collect();
    // ширина с шагом, чтобы табличка не дрожала от каждой цифры
    let step = (16.0 * k) as usize;
    let w = (done.iter().map(|d| d.0).max().unwrap_or(0) + side * 2).div_ceil(step) * step;
    let pad = (5.0 * k) as usize;
    let h = done.iter().map(|d| d.1).sum::<usize>() + pad * 2;
    let mut px = vec![0u32; w * h];
    let rad = (15.0 * k).min(h as f32 / 2.0);
    for y in 0..h { for x in 0..w {
        let (qx, qy) = ((x as f32 + 0.5 - w as f32 / 2.0).abs() - w as f32 / 2.0 + rad, (y as f32 + 0.5 - h as f32 / 2.0).abs() - h as f32 / 2.0 + rad);
        let d = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - rad;
        dot(&mut px[y * w + x], DARK, 0.66 * (0.5 - d).clamp(0.0, 1.0));
    } }
    let mut top = pad;
    for ((rw, rh, parts), row) in done.iter().zip(rows) {
        let mut x0 = (w - rw) / 2;
        for ((mw, mh, m), p) in parts.iter().zip(row) {
            let y0 = top as i32 + (*rh as i32 - *mh as i32) / 2;
            for y in 0..*mh { let py = y0 + y as i32; if py < 0 || py >= h as i32 { continue; } for x in 0..*mw { let a = m[y * mw + x]; if a > 0 { dot(&mut px[py as usize * w + x0 + x], p.c.c, p.c.a * a as f32 / 255.0); } } }
            x0 += mw + gap;
        }
        top += rh;
    }
    Pic { w, h, px: Arc::new(px) }
}
/// Надпись без подложки, с тёмной обводкой: читается на любых обоях.
fn floating(p: &Part, k: f32) -> Pic {
    let (mw, mh, m) = mask(p, k);
    let e = (2.0 * k).ceil() as i32;
    let (w, h) = (mw + e as usize * 2, mh + e as usize * 2);
    let near: Vec<(i32, i32)> = (-e..=e).flat_map(|y| (-e..=e).map(move |x| (x, y))).filter(|(x, y)| ((x * x + y * y) as f32) <= (2.0 * k).powi(2) + 0.5).collect();
    let (mut halo, mut px) = (vec![0u8; w * h], vec![0u32; w * h]);
    for y in 0..mh { for x in 0..mw { let a = m[y * mw + x]; if a > 0 { for (dx, dy) in &near { let d = &mut halo[((y as i32 + e + dy) as usize) * w + (x as i32 + e + dx) as usize]; *d = (*d).max(a); } } } }
    for (d, a) in px.iter_mut().zip(&halo) { dot(d, DARK, *a as f32 / 255.0 * 0.85); }
    for y in 0..mh { for x in 0..mw { dot(&mut px[(y + e as usize) * w + x + e as usize], p.c.c, m[y * mw + x] as f32 / 255.0); } }
    Pic { w, h, px: Arc::new(px) }
}

pub struct Board { k: f32, hud: Option<(String, Pic)>, live: Option<(String, Pic)>, note: Option<(Pic, f32)>, hint: f32, had: [i64; 2] } // had: рекорды до этого заезда
impl Board {
    pub fn new(k: f32, level: usize) -> Board { Board { k, hud: None, live: None, note: None, hint: 0.0, had: [best(level, Class::Wheel), best(level, Class::Mouse)] } }
    pub fn k(&self) -> f32 { self.k }
    pub fn event(&mut self, e: Event, g: &Game) {
        let (s, c) = match e {
            Event::Grass => ("Мимо дороги, очки сгорели".to_string(), RED),
            Event::NoDrift => ("Без заноса".into(), RED),
            Event::Returned => ("Назад на дорогу".into(), RED),
            Event::Little(p) => (format!("Мало заноса, +{}", number(p)), WHITE),
            Event::Clean(p) => (format!("Чисто! +{}", number(p)), WHITE),
            Event::Perfect(p) => (format!("Идеально! +{}", number(p)), GOLD),
        };
        self.note = Some((floating(&part(F::Title, 1.0, s, c), self.k), 0.0));
        let mut b = BEST.lock().unwrap();
        if b.submit(g.level, &g.run) { save(&b); }
    }
    /// Всё, что поверх дороги в этом кадре.
    pub fn labels(&mut self, dt: f32, g: &Game, car: &Sim, place: Rect) -> Vec<Label> {
        let k = self.k;
        let class = g.run.class();
        let best = best(g.level, class);
        if g.started { self.hint += dt; }
        let had = self.had[class as usize];
        let record = had > 0 && g.run.score > had;
        let hint = self.hint < 3.0;
        let key = format!("{} {} {best} {class:?} {hint} {record} {}", g.run.score, g.run.chain, pad::kind());
        if self.hud.as_ref().is_none_or(|h| h.0 != key) {
            let mut row = vec![part(F::Title, 1.2, number(g.run.score), WHITE)];
            if g.run.chain > 1 { row.push(part(F::Title, 1.0, format!("×{}", g.run.chain), GOLD)); }
            let mouse = if class == Class::Mouse { " мышкой" } else { "" };
            if record { row.push(part(F::Strong, 1.0, format!("Новый рекорд{mouse}!"), GOLD)); }
            else if !hint { row.push(part(F::Body, 1.0, if best > 0 { format!("Рекорд{mouse} {}", number(best)) } else { format!("Рекорда{mouse} ещё нет") }, WHITE.a(0.72))); }
            let mut rows = vec![row];
            // до старта видно всё, что записано на этой сложности: чем поедут, ещё неизвестно
            if hint {
                let say = |c| { let v = self::best(g.level, c); if v > 0 { number(v) } else { "нет".into() } };
                rows.push(vec![part(F::Strong, 1.0, LEVELS[g.level].name, WHITE), part(F::Body, 1.0, format!("Рекорды: клавиатура и геймпад {}, мышка {}", say(Class::Wheel), say(Class::Mouse)), WHITE.a(0.85))]);
            }
            if hint { rows.push(vec![part(F::Small, 1.0, match pad::kind() {
                pad::XBOX => "Menu: заново    B: другая трасса    View: свободно    Esc: выйти",
                pad::SONY => "Options: заново    Круг: другая трасса    Share: свободно    Esc: выйти",
                _ => "R: заново    N: другая трасса    T: свободно    Esc: выйти" }, WHITE.a(0.72))]); }
            self.hud = Some((key, plate(&rows, k)));
        }
        let mut out = vec![];
        if let Some((_, p)) = &self.hud { out.push(p.at(((place.x0 + place.x1) as i32 - p.w as i32) / 2, place.y0 as i32 + (12.0 * k) as i32, 1.0)); }
        // очки растут прямо над машиной
        let (cx, cy) = (car.x, car.y * car.ky - car.scale * 1.3);
        let mut over_car = 0.0;
        match g.run.now.filter(|n| n.pts >= 1.0 && !n.out) {
            Some(n) => {
                let key = format!("+{}{}", number((n.pts + 0.5) as i64), if g.run.gold { format!("  ×{ZONE:.0}") } else if g.run.flat { "  больше угол!".into() } else { String::new() });
                if self.live.as_ref().is_none_or(|l| l.0 != key) { let p = part(F::Title, if g.run.gold { 1.15 } else { 0.9 }, key.clone(), if g.run.gold { GOLD } else { WHITE }); self.live = Some((key, floating(&p, k))); }
                if let Some((_, p)) = &self.live { over_car = p.h as f32 * 0.8; out.push(p.at((cx - p.w as f32 / 2.0) as i32, (cy - p.h as f32) as i32, 1.0)); }
            }
            None => self.live = None,
        }
        if let Some((p, t)) = &mut self.note {
            *t += dt;
            let a = ((1.7 - *t) / 0.35).min(*t / 0.10).clamp(0.0, 1.0);
            out.push(p.at((cx - p.w as f32 / 2.0) as i32, (cy - over_car - p.h as f32 - *t * 12.0 * k) as i32, a));
        }
        if self.note.as_ref().is_some_and(|n| n.1 > 1.7) { self.note = None; }
        // табло и надписи не вылезают за экран
        for l in &mut out { let (h, w) = (l.h(), l.w); l.x = l.x.min(place.x1 as i32 - w).max(place.x0 as i32); l.y = l.y.min(place.y1 as i32 - h).max(place.y0 as i32); }
        out
    }
}
