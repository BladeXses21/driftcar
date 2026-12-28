//! Свет на «земле» вокруг машин: неон под днищем и фары.
use crate::scene::{over, premul, Band, IRect};
use crate::sim::Sim;
use std::f32::consts::TAU;

/// Цвета неона: ключ для настроек и название. Нулевой = выключен. Последние три живые.
pub const NEONS: [(&str, &str); 13] = [
    ("off", "Без неона"), ("red", "Красный"), ("orange", "Оранжевый"), ("yellow", "Жёлтый"), ("green", "Зелёный"), ("ice", "Лёд"),
    ("blue", "Синий"), ("violet", "Фиолетовый"), ("pink", "Розовый"), ("white", "Белый"),
    ("cyber", "Киберпанк"), ("rainbow", "Радуга"), ("beat", "В такт музыке"),
];
const FLAT: [[f32; 3]; 10] = [
    [0.0; 3], [255.0, 22.0, 34.0], [255.0, 112.0, 8.0], [255.0, 214.0, 20.0], [40.0, 255.0, 70.0], [40.0, 230.0, 255.0],
    [30.0, 84.0, 255.0], [150.0, 50.0, 255.0], [255.0, 40.0, 190.0], [235.0, 242.0, 255.0],
];
const CYBER: usize = 10;
const RAINBOW: usize = 11;

fn hue(h: f32) -> [f32; 3] {
    let f = |o: f32| { let k = (o + h * 6.0).rem_euclid(6.0); 255.0 * (1.0 - (k.min(4.0 - k)).clamp(0.0, 1.0) * 0.92) };
    [f(5.0), f(3.0), f(1.0)]
}
/// Цвет неона `kind` в точке обвода t = 0..1 (0,5 = нос).
pub fn neon_color(kind: usize, t: f32, phase: f32, beats: u32) -> [f32; 3] {
    match kind {
        0..=9 => FLAT[kind],
        CYBER => { let k = (0.5 - (t * TAU).sin() * 2.2).clamp(0.0, 1.0); std::array::from_fn(|i| [20.0, 226.0, 255.0][i] * k + [255.0, 28.0, 170.0][i] * (1.0 - k)) }
        RAINBOW => hue(t + phase * 0.35),
        _ => hue(beats as f32 * 0.381966),
    }
}
/// Сила и точка обвода в координатах машины (полудлины, нос вправо).
pub fn neon_at(x: f32, y: f32) -> (f32, f32) {
    if x.abs() < 0.6 && y.abs() < 0.2 { return (0.0, 0.5); } // под кузовом не видно
    let (dx, dy) = ((x.abs() - 0.78).max(0.0), (y.abs() - 0.27).max(0.0));
    let d = dx.hypot(dy) - 0.14; // от края кузова
    let a = if d <= 0.0 { 1.0 } else { let u = (1.0 - d / 0.70).max(0.0); u * u * (0.35 + 0.65 * u) };
    (a * 0.92, (y / 0.42).atan2(x / 0.95) / TAU + 0.5)
}

/// Свет двух фар перед машиной.
fn beam_at(x: f32, y: f32) -> f32 {
    let mut s = 0.0;
    for l in [-0.28f32, 0.28] {
        let (dx, dy) = (x - 0.86, y - l);
        if dx <= 0.0 { continue; }
        let d = dx.hypot(dy);
        let a = (dy.atan2(dx) - l * 0.14).abs();
        let u = (1.0 - a / 0.42).max(0.0);
        let w = (1.0 - d / 4.9).max(0.0);
        s += u * u * (3.0 - 2.0 * u) * w.powf(1.5) * (0.55 + 0.45 * (-d * 0.9).exp()) * (d / 0.16).min(1.0);
    }
    0.70 * (1.0 - (-1.5 * s).exp())
}

/// Заранее посчитанная картинка света: точек на полудлину, угол, размер.
struct Decal { k: f32, x0: f32, y0: f32, w: usize, h: usize, a: Vec<[f32; 2]> }
impl Decal {
    fn new(k: f32, x0: f32, y0: f32, x1: f32, y1: f32, f: impl Fn(f32, f32) -> (f32, f32)) -> Self {
        let (w, h) = (((x1 - x0) * k) as usize, ((y1 - y0) * k) as usize);
        let a = (0..w * h).map(|i| { let (a, t) = f(x0 + ((i % w) as f32 + 0.5) / k, y0 + ((i / w) as f32 + 0.5) / k); [a * 255.0, t * 255.0] }).collect();
        Decal { k, x0, y0, w, h, a }
    }
    /// Прямоугольник на экране.
    fn bounds(&self, sim: &Sim, s: f32) -> [f32; 4] {
        let (sn, cs) = sim.heading().sin_cos();
        let mut r = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for (u, v) in [(0, 0), (self.w, 0), (0, self.h), (self.w, self.h)] {
            let (lx, ly) = ((self.x0 + u as f32 / self.k) * s, (self.y0 + v as f32 / self.k) * s);
            let (x, y) = (sim.x + lx * cs - ly * sn, (sim.y + lx * sn + ly * cs) * sim.ky);
            r = [r[0].min(x - 1.0), r[1].min(y - 1.0), r[2].max(x + 1.0), r[3].max(y + 1.0)];
        }
        r
    }
    /// `put(сила 0..255, точка обвода 0..255)` -> цвет с прозрачностью.
    fn draw(&self, out: &mut Band, sim: &Sim, s: f32, dith: &[f32], put: impl Fn(usize, usize) -> u32) {
        let b = self.bounds(sim, s);
        let mut q = IRect::EMPTY; q.add(b[0], b[1], b[2], b[3]);
        let q = out.clip(q);
        let (sn, cs) = sim.heading().sin_cos();
        let k = self.k / s;
        let (du, dv) = (cs * k, -sn * k);
        let (mu, mv) = ((self.w - 2) as f32, (self.h - 2) as f32);
        for y in q.y0..q.y1 {
            let dy = (y as f32 + 0.5) / sim.ky - sim.y;
            let dx = q.x0 as f32 + 0.5 - sim.x;
            let (u, v) = ((dx * cs + dy * sn) * k - self.x0 * self.k - 0.5, (-dx * sn + dy * cs) * k - self.y0 * self.k - 0.5);
            // какая часть строки попадает в картинку
            let (mut a, mut e) = (0.0f32, (q.x1 - q.x0) as f32);
            for (p, d, m) in [(u, du, mu), (v, dv, mv)] {
                if d.abs() < 1e-6 { if p < 0.0 || p > m { e = 0.0; } continue; }
                let (t0, t1) = (-p / d, (m - p) / d);
                a = a.max(t0.min(t1)); e = e.min(t0.max(t1));
            }
            let (a, e) = (a.ceil() as i32, e.floor() as i32 + 1);
            let e = e.min(q.x1 - q.x0);
            if a >= e { continue; }
            let dr = &dith[((y & 63) << 6) as usize..][..64];
            let at = |i: i32| { // сила света в точке строки
                let (u, v) = ((u + du * i as f32).clamp(0.0, mu), (v + dv * i as f32).clamp(0.0, mv));
                let (iu, iv) = (u as usize, v as usize);
                let (fu, fv) = (u - iu as f32, v - iv as f32);
                let o = iv * self.w + iu;
                let (p, r) = (&self.a[o..o + 2], &self.a[o + self.w..o + self.w + 2]);
                ((p[0][0] * (1.0 - fu) + p[1][0] * fu) * (1.0 - fv) + (r[0][0] * (1.0 - fu) + r[1][0] * fu) * fv, p[0][1] as usize)
            };
            // свет меняется плавно: считаем каждую четвёртую точку, между ними прямая
            const STEP: i32 = 4;
            let row = out.row(y, q.x0 + a, q.x0 + e);
            let mut c0 = at(a);
            for (n, part) in row.chunks_mut(STEP as usize).enumerate() {
                let i = a + n as i32 * STEP;
                let c1 = at((i + STEP).min(e - 1));
                let (mut c, dc) = (c0.0, (c1.0 - c0.0) / part.len() as f32);
                let t = c0.1;
                c0 = c1;
                if c < 0.8 && c1.0 < 0.8 { continue; }
                for (m, d) in part.iter_mut().enumerate() {
                    let a8 = (c + dr[((q.x0 + i + m as i32) & 63) as usize]).max(0.0) as usize;
                    c += dc;
                    let c = put(a8.min(255), t);
                    if c != 0 { if *d == 0 { *d = c } else { over(d, c) } }
                }
            }
        }
    }
}

pub struct Glow { neon: Decal, beam: Decal, dith: Vec<f32> }

#[inline] fn tint(c: [f32; 3], a: f32) -> u32 {
    let a8 = a.clamp(0.0, 255.0) as u32;
    let q = |v: f32| (v * a / 255.0).max(0.0).min(a8 as f32) as u32;
    a8 << 24 | q(c[0]) << 16 | q(c[1]) << 8 | q(c[2])
}

/// Что светится у одной машины в этом кадре.
#[derive(Clone)]
pub struct Lit { pub size: f32, pub neon: usize, pub lamp: f32, pub power: f32, pub colors: Vec<[f32; 3]>, pub mark: f32 }

impl Glow {
    pub fn new() -> Self {
        let mut r = crate::sim::Rng(977);
        Glow {
            neon: Decal::new(20.0, -1.8, -1.3, 1.8, 1.3, neon_at),
            beam: Decal::new(20.0, 0.80, -2.3, 5.8, 2.3, |x, y| (beam_at(x, y), 0.0)),
            dith: (0..4096).map(|_| r.f() - 0.5).collect(),
        }
    }
    pub fn colors(kind: usize, phase: f32, beats: u32) -> Vec<[f32; 3]> { (0..256).map(|i| neon_color(kind, i as f32 / 255.0, phase, beats)).collect() }

    pub fn bounds(&self, sim: &Sim, l: &Lit, mut add: impl FnMut(f32, f32, f32, f32)) {
        let s = sim.scale * l.size;
        if l.neon > 0 { let b = self.neon.bounds(sim, s); add(b[0], b[1], b[2], b[3]); }
        if l.lamp > 0.0 {
            let b = self.beam.bounds(sim, s); add(b[0], b[1], b[2], b[3]);
            for (x, y, r, _, _) in lenses(sim, s) { add(x - r, y - r, x + r, y + r); }
        }
        if l.mark > 0.0 { let [x, y, r] = arrow(sim, l.mark); add(x - r * 1.6, y - r * 2.0, x + r * 1.6, y + r * 2.0); }
    }
    /// Под машинами.
    pub fn ground(&self, out: &mut Band, sim: &Sim, l: &Lit) {
        let s = sim.scale * l.size;
        let table = |c: [f32; 3], k: f32| -> [u32; 256] { std::array::from_fn(|a| tint(c, a as f32 * k)) };
        if l.lamp > 0.0 { let t = table([255.0, 243.0, 208.0], l.lamp); self.beam.draw(out, sim, s, &self.dith, |a, _| t[a]); }
        if l.neon == 0 { return; }
        if l.colors.windows(2).all(|c| c[0] == c[1]) { let t = table(l.colors[0], l.power); self.neon.draw(out, sim, s, &self.dith, |a, _| t[a]); }
        else {
            let c: Vec<[u32; 3]> = l.colors.iter().map(|c| c.map(|v| v as u32)).collect();
            let p = (l.power * 256.0) as u32;
            self.neon.draw(out, sim, s, &self.dith, |a, t| premul(c[t.min(255)], (a as u32 * p >> 8).min(255)));
        }
    }
    /// Поверх кузова: сами фары, задние габариты и метка «за рулём».
    pub fn top(&self, out: &mut Band, sim: &Sim, l: &Lit) {
        if l.lamp > 0.0 { for (x, y, r, c, a) in lenses(sim, sim.scale * l.size) { spot(out, [x, y], r, c, a * l.lamp); } }
        if l.mark > 0.0 {
            let [cx, cy, r] = arrow(sim, l.mark);
            let mut q = IRect::EMPTY; q.add(cx - r * 1.5, cy - r * 1.6, cx + r * 1.5, cy + r * 1.6);
            let q = out.clip(q);
            for y in q.y0..q.y1 { for x in q.x0..q.x1 { // треугольник остриём вниз с тёмной каймой
                let (dx, dy) = ((x as f32 + 0.5 - cx).abs(), y as f32 + 0.5 - cy);
                let d = (dx * 0.86 + dy * 0.5 - r * 0.5).max(-dy - r * 0.5);
                let (rim, body) = ((r * 0.22 + 0.5 - d).clamp(0.0, 1.0), (0.5 - d).clamp(0.0, 1.0));
                if rim > 0.0 { over(out.px(x, y), tint([20.0, 22.0, 28.0], rim * 190.0)); }
                if body > 0.0 { over(out.px(x, y), tint([255.0, 150.0, 30.0], body * 255.0)); }
            }}
        }
    }
}

fn arrow(sim: &Sim, t: f32) -> [f32; 3] {
    let c = sim.sprite_center();
    let r = (sim.scale * 0.20).max(8.0);
    let y = c[1] - sim.scale * 1.32 + (t * 4.0).sin() * r * 0.25;
    // у верхнего края экрана метка уходит под машину
    [c[0], if y < r * 2.0 { c[1] + sim.scale * 1.32 } else { y }, r]
}

/// Блики фар и габаритов: (x, y, радиус, цвет, сила).
fn lenses(sim: &Sim, s: f32) -> [(f32, f32, f32, [f32; 3], f32); 4] {
    let (sn, cs) = sim.heading().sin_cos();
    let lift = 0.30 * sim.kz * s;
    let at = |lx: f32, ly: f32, r: f32, c, a| (sim.x + (lx * cs - ly * sn) * s, (sim.y + (lx * sn + ly * cs) * s) * sim.ky - lift, r * s, c, a);
    let (w, r) = ([255.0, 250.0, 232.0], [255.0, 26.0, 18.0]);
    [at(0.86, -0.29, 0.26, w, 235.0), at(0.86, 0.29, 0.26, w, 235.0), at(-0.97, -0.28, 0.27, r, 190.0), at(-0.97, 0.28, 0.27, r, 190.0)]
}
fn spot(out: &mut Band, c: [f32; 2], r: f32, col: [f32; 3], a: f32) {
    let mut q = IRect::EMPTY; q.add(c[0] - r, c[1] - r, c[0] + r, c[1] + r);
    let q = out.clip(q);
    for y in q.y0..q.y1 { for x in q.x0..q.x1 {
        let d = (x as f32 + 0.5 - c[0]).hypot(y as f32 + 0.5 - c[1]) / r;
        if d < 1.0 { over(out.px(x, y), tint(col, (1.0 - d).powi(2) * a)); }
    }}
}

/// Для окна выбора: цвет и сила неона в точке, повёрнутой вместе с машиной.
pub fn swatch(kind: usize, x: f32, y: f32, heading: f32, phase: f32) -> ([f32; 3], f32) {
    let (sn, cs) = heading.sin_cos();
    let (a, t) = neon_at(x * cs + y * sn, -x * sn + y * cs);
    (neon_color(kind, t, phase, (phase * 1.6) as u32), a)
}
pub fn key(kind: usize) -> &'static str { NEONS[kind.min(NEONS.len() - 1)].0 }
pub fn find(k: &str) -> Option<usize> { NEONS.iter().position(|n| n.0 == k) }
