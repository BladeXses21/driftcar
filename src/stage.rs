//! Маршрут «Дрифтер»: в середине круг с надписью, на нём стоит красная Trueno, рядом гуляет человек, остальные едут вокруг.
//! Всё это лежит под машинами. Картинки готовит tools/make_stage.py.
use crate::audio::Features;
use crate::car3d::{Pose, Sprite};
use crate::cartop::TopCar;
use crate::game::Label;
use crate::sim::Rng;
use crate::skins::Look;
use std::sync::Arc;

const UNIT: f32 = 4.9;       // радиус площадки в полудлинах, на который рассчитана расстановка
const CAR: [f32; 3] = [-0.35, -0.95, -0.42]; // где стоит машина и куда смотрит
const WALK: [f32; 2] = [-1.95, 1.95];        // отсюда досюда гуляет человек
const LINE: f32 = 0.62;      // по этой линии идут ноги
const TALL: f32 = 1.30;      // рост человека на экране
const SPEED: f32 = 0.62;     // полудлин в секунду
const FRAMES: usize = 10;    // стоит, кивает, восемь кадров шага

/// Картинка: ширина, высота, точки с цветом, умноженным на непрозрачность.
struct Pic { w: usize, h: usize, px: Vec<[f32; 4]> }
fn load(d: &[u8]) -> Pic {
    let mut r = png::Decoder::new(std::io::Cursor::new(d)).read_info().expect("png");
    let mut b = vec![0; r.output_buffer_size().expect("png")];
    r.next_frame(&mut b).expect("png");
    let i = r.info();
    Pic { w: i.width as usize, h: i.height as usize, px: b.chunks_exact(4).map(|p| { let a = p[3] as f32 / 255.0; [p[0] as f32 * a, p[1] as f32 * a, p[2] as f32 * a, p[3] as f32] }).collect() }
}
impl Pic {
    /// Кусок x0..x1 в новом размере: при уменьшении среднее по площади, при увеличении плавно.
    fn cut(&self, x0: usize, x1: usize, w: usize, h: usize, flip: bool) -> Vec<u32> {
        let (kx, ky) = ((x1 - x0) as f32 / w as f32, self.h as f32 / h as f32);
        let span = |i: usize, k: f32, n: usize| -> Vec<(usize, f32)> {
            let (c, r) = ((i as f32 + 0.5) * k - 0.5, k.max(1.0));
            let v: Vec<(usize, f32)> = ((c - r).ceil().max(0.0) as usize..=((c + r).floor().max(0.0) as usize).min(n - 1)).map(|j| (j, (1.0 - (j as f32 - c).abs() / r).max(0.0))).collect();
            let s: f32 = v.iter().map(|q| q.1).sum();
            v.into_iter().map(|q| (q.0, q.1 / s.max(1e-6))).collect()
        };
        let (cols, rows): (Vec<_>, Vec<_>) = ((0..w).map(|i| span(i, kx, x1 - x0)).collect(), (0..h).map(|i| span(i, ky, self.h)).collect());
        // сначала по строкам, потом по столбцам
        let mut mid = vec![[0f32; 4]; w * self.h];
        for y in 0..self.h { for x in 0..w { for (j, k) in &cols[x] { let p = &self.px[y * self.w + x0 + j]; for c in 0..4 { mid[y * w + x][c] += p[c] * k; } } } }
        let mut out = vec![0u32; w * h];
        for y in 0..h { for x in 0..w {
            let mut q = [0f32; 4];
            for (j, k) in &rows[y] { for c in 0..4 { q[c] += mid[j * w + x][c] * k; } }
            let a = (q[3] + 0.5) as u32;
            let u = |v: f32| ((v + 0.5) as u32).min(a);
            out[y * w + if flip { w - 1 - x } else { x }] = a << 24 | u(q[0]) << 16 | u(q[1]) << 8 | u(q[2]);
        } }
        out
    }
}

#[derive(Clone)]
struct Shot { w: i32, h: i32, px: Arc<Vec<u32>> }
impl Shot { fn at(&self, x: f32, y: f32, a: f32) -> Label { Label { x: x.round() as i32, y: y.round() as i32, w: self.w, px: self.px.clone(), a } } }

pub struct Stage {
    key: [i32; 5], mid: [f32; 2], u: f32, // место на экране и полудлина этой расстановки
    circle: Shot, car: Shot, shade: Shot, man: Vec<[Shot; 2]>, // человек: кадры, вправо и влево
    x: f32, to: f32, wait: f32, step: f32, left: bool, nod: f32, beats: u32, shown: f32, rng: Rng,
}
impl Stage {
    /// place: середина в точках экрана, радиус площадки, полудлина машин.
    pub fn new(place: [f32; 4]) -> Stage {
        let [cx, cy, r, s] = place;
        let u = r / UNIT;
        let n = (r * 2.0).round().max(8.0) as usize;
        let c = load(include_bytes!("../assets/stage/circle.png"));
        let circle = Shot { w: n as i32, h: n as i32, px: Arc::new(c.cut(0, c.w, n, n, false)) };
        // машина вместе с тенью одной картинкой: она никуда не едет
        let mut sp = Sprite { size: 0, argb: vec![], shadow: vec![] };
        TopCar::new(&Look::Png(include_bytes!("../addons/trueno_red.png"))).render(&Pose { heading: CAR[2], ..Default::default() }, u.min(s) * 0.97, &mut sp);
        let px = sp.argb.iter().zip(&sp.shadow).map(|(a, s)| { let mut d = (*s as u32 * 105 / 255) << 24; crate::scene::over(&mut d, *a); d }).collect();
        let car = Shot { w: sp.size as i32, h: sp.size as i32, px: Arc::new(px) };
        let m = load(include_bytes!("../assets/stage/man.png"));
        let (fw, h) = (m.w / FRAMES, (u.min(s * 1.1) * TALL).round().max(8.0) as usize);
        let w = (h * fw / m.h).max(4);
        let man = (0..FRAMES).map(|i| [false, true].map(|f| Shot { w: w as i32, h: h as i32, px: Arc::new(m.cut(i * fw, (i + 1) * fw, w, h, f)) })).collect();
        let (sw, sh) = ((w as f32 * 0.95) as usize | 1, (h as f32 * 0.24) as usize | 1);
        let shade = (0..sw * sh).map(|i| { let (x, y) = (((i % sw) as f32 + 0.5) / sw as f32 * 2.0 - 1.0, ((i / sw) as f32 + 0.5) / sh as f32 * 2.0 - 1.0); (((1.0 - x * x - y * y).max(0.0).sqrt() * 105.0) as u32) << 24 }).collect();
        Stage { key: Self::key(place), mid: [cx, cy], u, circle, car, shade: Shot { w: sw as i32, h: sh as i32, px: Arc::new(shade) }, man,
            x: 1.2, to: 1.2, wait: 1.5, step: 0.0, left: false, nod: 0.0, beats: 0, shown: 0.0, rng: Rng(0x9e3779b97f4a7c15) }
    }
    fn key(p: [f32; 4]) -> [i32; 5] { [p[0] as i32, p[1] as i32, p[2] as i32, (p[3] * 10.0) as i32, 0] }
    pub fn fits(&self, place: [f32; 4]) -> bool { self.key == Self::key(place) }
    /// Полностью растаяла.
    pub fn gone(&self) -> bool { self.shown <= 0.0 }

    /// on: маршрут ещё выбран. Без музыки человек стоит, под музыку гуляет, а стоя кивает в такт.
    pub fn step(&mut self, dt: f32, f: &Features, on: bool) {
        self.shown = (self.shown + if on { dt / 0.7 } else { -dt / 0.4 }).clamp(0.0, 1.0);
        self.nod = (self.nod - dt).max(0.0);
        if f.beats != self.beats { self.beats = f.beats; self.nod = 0.16; }
        let d = self.to - self.x;
        if d.abs() > 0.02 && !f.silent {
            self.left = d < 0.0;
            self.x += d.signum() * (SPEED * dt).min(d.abs());
            self.step += dt * 1.45; // шагов в секунду на пару ног
            return;
        }
        self.step = 0.0;
        if f.silent { self.to = self.x; self.nod = 0.0; return; }
        self.wait -= dt;
        if self.wait <= 0.0 {
            self.wait = self.rng.r(1.4, 4.5);
            // не топтаться на месте: следующая точка заметно в стороне
            for _ in 0..8 { self.to = self.rng.r(WALK[0], WALK[1]); if (self.to - self.x).abs() > 0.9 { break; } }
        }
    }
    /// Стоит и не меняется: кадр можно не рисовать.
    pub fn still(&self) -> bool { (self.to - self.x).abs() <= 0.02 && self.nod <= 0.0 && (self.shown <= 0.0 || self.shown >= 1.0) }

    pub fn labels(&self) -> Vec<Label> {
        let (u, [cx, cy]) = (self.u, self.mid);
        let a = self.shown * self.shown * (3.0 - 2.0 * self.shown);
        let c = |s: &Shot, x: f32, y: f32| s.at(x - s.w as f32 / 2.0, y - s.h as f32 / 2.0, a);
        let k = if self.step > 0.0 { 2 + (self.step * 8.0) as usize % 8 } else if self.nod > 0.0 { 1 } else { 0 };
        let m = &self.man[k][self.left as usize];
        let (x, y) = (cx + self.x * u, cy + LINE * u);
        vec![c(&self.circle, cx, cy), c(&self.car, cx + CAR[0] * u, cy + CAR[1] * u), c(&self.shade, x, y - m.h as f32 * 0.05), m.at(x - m.w as f32 / 2.0, y - m.h as f32 * 0.94, a)]
    }
}
