//! Плитки скинов. Под мышью машина крутится. В памяти держим только готовые картинки.
use super::{draw::*, settings, theme::Theme};
use driftcar::glow::swatch;
use driftcar::skins::{count, is_toon, skin, Art};
use std::sync::{Arc, Mutex};

const REST: f32 = -0.42; // под каким углом стоит машина в покое
struct Pic { n: i32, argb: Vec<u32>, shadow: Vec<u8> }
impl Pic {
    /// Вырезать из спрайта середину: по краям пусто.
    fn of(a: &Art) -> Pic {
        let (s, z) = (&a.sprite, a.sprite.size);
        let n = (z * 9 / 10) / 2 * 2;
        let o = (z - n) / 2;
        let cut = |y: usize| (y + o) * z + o..(y + o) * z + o + n;
        Pic { n: n as i32, argb: (0..n).flat_map(|y| s.argb[cut(y)].iter().copied()).collect(), shadow: (0..n).flat_map(|y| s.shadow[cut(y)].iter().copied()).collect() }
    }
}
/// Готовые картинки от помощника. None в конце: он закончил.
type Post = Arc<Mutex<Vec<Option<(usize, f32, Pic)>>>>;
#[derive(Default)]
pub struct Gallery { pics: Vec<Option<Pic>>, live: Option<(usize, Art)>, scale: f32, post: Post, busy: bool }
impl Gallery {
    /// Половина длины машины на плитке в точках экрана. Сменилась: рисуем всё заново.
    pub fn size(&mut self, scale: f32) { if scale != self.scale { self.scale = scale; self.pics.clear(); } }
    pub fn ready(&self, i: usize) -> bool { self.pics.get(i).is_some_and(|p| p.is_some()) }
    /// Ждём ли картинок.
    pub fn busy(&self) -> bool { self.busy }
    /// Нарисовать эти машины в стороне, чтобы окно не замирало. Картинки заберёт `take`.
    pub fn order(&mut self, list: Vec<usize>) {
        if self.busy || list.is_empty() { return; }
        self.busy = true;
        let (post, scale) = (self.post.clone(), self.scale);
        std::thread::spawn(move || {
            for i in list {
                let mut a = Art::new(i);
                a.draw(scale, REST);
                post.lock().unwrap().push(Some((i, scale, Pic::of(&a))));
            }
            post.lock().unwrap().push(None);
        });
    }
    /// Забрать готовое: номера скинов, у которых появилась картинка.
    pub fn take(&mut self) -> Vec<usize> {
        let got = std::mem::take(&mut *self.post.lock().unwrap());
        if self.pics.len() < count() { self.pics.resize_with(count(), || None); }
        let mut new = vec![];
        for p in got {
            match p { Some((i, k, p)) => if k == self.scale { self.pics[i] = Some(p); new.push(i); }, None => self.busy = false }
        }
        new
    }
    /// Окно закрывают: готовые картинки пригодятся в следующий раз.
    pub fn rest(&mut self) { self.live = None; }
    /// Машина на плитке `q` (место под машину), `turn` больше нуля, когда она крутится.
    pub fn draw(&mut self, cv: &mut Canvas, th: &Theme, i: usize, q: &R, turn: f32, t: f32, show: f32) {
        let (cx, cy) = (q.cx(), q.cy());
        cv.pool(cx, cy, q.w * 0.62, q.h * 0.72, th.stage.a(0.92));
        let glow = settings::neon(i);
        let head = REST + turn;
        if glow > 0 {
            let unit = self.scale * skin(i).size;
            let toon = is_toon(i);
            cv.light(q, cx, cy, |x, y| { let (x, y) = (x / unit, y / unit); let (c, a) = swatch(glow, x, if toon { (y - 0.18) / driftcar::car3d::KY } else { y }, head, t); (c, a * show) });
        }
        if turn > 0.0 {
            if self.live.as_ref().is_none_or(|l| l.0 != i) { self.live = Some((i, Art::new(i))); }
            let a = &mut self.live.as_mut().unwrap().1;
            a.draw(self.scale, head);
            cv.shade(cx, cy, a.sprite.size as i32, &a.sprite.shadow, 0.32);
            cv.image(cx, cy, a.sprite.size as i32, &a.sprite.argb, 1.0);
        } else if let Some(Some(p)) = self.pics.get(i) {
            cv.shade(cx, cy, p.n, &p.shadow, 0.32 * show);
            cv.image(cx, cy, p.n, &p.argb, show);
        }
    }
}
struct Lapper { back: f32, show: f32 } // насколько отстаёт от первой (доля круга) и насколько уже проявилась
/// Машинки, которые боком наматывают круги вокруг названия и не выходят из заноса. Их столько же, сколько на экране,
/// и скины те же, в том же порядке.
#[derive(Default)]
pub struct Lap { rev: u32, arts: Vec<Art>, cars: Vec<Lapper>, go: f32, last: f32, road: Vec<[f32; 2]>, len: f32, haze: Vec<f32> }
impl Lap {
    /// Овал вокруг начала координат, точки через равные расстояния. Прямых нет: машина всё время в повороте.
    fn lay(&mut self, a: f32, b: f32) {
        const N: usize = 240;
        let at = |i: usize| { let (sn, cs) = (i as f32 / 2048.0 * std::f32::consts::TAU).sin_cos(); let p = |v: f32| v.signum() * v.abs().powf(0.84); [a * p(cs), b * p(sn)] };
        let mut sum = vec![0.0f32];
        for i in 1..=2048 { let (p, q) = (at(i - 1), at(i)); sum.push(sum[i - 1] + (q[0] - p[0]).hypot(q[1] - p[1])); }
        self.len = sum[2048];
        let mut i = 0;
        self.road = (0..N).map(|k| { let s = self.len * k as f32 / N as f32; while sum[i + 1] < s { i += 1; } at(i) }).collect();
    }
    /// Место и направление езды в `s` точках от начала.
    fn at(&self, s: f32) -> ([f32; 2], f32) {
        let n = self.road.len();
        let u = (s / self.len).rem_euclid(1.0) * n as f32;
        let (i, f) = (u as usize % n, u.fract());
        let g = |k: usize| self.road[(i + n + k - 4) % n];
        let (a, b, back, fore) = (g(4), g(5), g(0), g(9));
        ([a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f], (fore[1] - back[1]).atan2(fore[0] - back[0]))
    }
    pub fn draw(&mut self, cv: &mut Canvas, th: &Theme, q: &R, n: usize, t: f32, ride: bool) {
        const V: f32 = 62.0; // точек в секунду
        const SLIP: f32 = 0.96; // 55 градусов: круче машину уже развернуло бы
        const SIZE: f32 = 11.5;
        const STEP: f32 = 2.3;
        let rev = settings::SET.skins_rev.load(std::sync::atomic::Ordering::Relaxed);
        if self.rev != rev { self.rev = rev; self.arts = settings::skins().into_iter().take(6).map(Art::new).collect(); }
        if self.road.is_empty() { self.lay(q.w / 2.0, q.h / 2.0); }
        if self.arts.is_empty() { return; }
        let dt = (t - self.last).clamp(0.0, 0.06);
        self.last = t;
        if ride { self.go += dt * V; }
        // число машин поменяли: новые отделяются от последней, лишние тают, остальные плавно расступаются
        let fresh = self.cars.is_empty();
        while self.cars.len() < n { let b = self.cars.last().map_or(0.0, |c| c.back); self.cars.push(Lapper { back: b, show: 0.0 }); }
        let ease = if fresh || !ride { 1.0 } else { 1.0 - (-dt * 3.2).exp() };
        for (i, c) in self.cars.iter_mut().enumerate() {
            if i < n { c.back += (i as f32 / n as f32 - c.back) * ease; }
            c.show += ((i < n) as u8 as f32 - c.show) * ease;
        }
        self.cars.retain(|c| c.show > 0.02);

        let (cx, cy) = (q.cx(), q.cy());
        // дым остаётся там, где буксовали задние колёса, распушается и тает. Хвост не достаёт до машины сзади
        let c = if th.dark { hex(0xDDE3EA) } else { hex(0x8E98A3) };
        // весь дым копится в одном слое и ложится одним проходом: так в разы дешевле, чем клуб за клубом
        let zone = q.grow(24.0);
        let z = cv.snap(&zone);
        let (w, h) = ((z[2] - z[0]) as usize, (z[3] - z[1]) as usize);
        self.haze.clear(); self.haze.resize(w * h, 0.0);
        let mut haze = std::mem::take(&mut self.haze);
        let k = cv.k;
        let mut puff = |x: f32, y: f32, r: f32, a: f32| {
            let (x, y, r) = (x * k - z[0] as f32, y * k - z[1] as f32, r * k);
            let (x0, x1) = ((x - r).max(0.0) as usize, ((x + r + 1.0).max(0.0) as usize).min(w));
            let (y0, y1) = ((y - r).max(0.0) as usize, ((y + r + 1.0).max(0.0) as usize).min(h));
            if x0 >= x1 { return; }
            let f = 1.0 / (r * r);
            for py in y0..y1 {
                let dy = py as f32 + 0.5 - y;
                for (i, v) in haze[py * w + x0..py * w + x1].iter_mut().enumerate() {
                    let dx = (x0 + i) as f32 + 0.5 - x;
                    let t = (1.0 - (dx * dx + dy * dy) * f).max(0.0);
                    *v += a * t * t;
                }
            }
        };
        let tail = 110.0f32.min(self.len / n as f32 - 8.0);
        for car in &self.cars {
            let go = self.go + (1.0 - car.back) * self.len;
            let first = (go / STEP).floor();
            for k in (0..(tail / STEP) as i32).rev() {
                let s = (first - k as f32) * STEP;
                if s < (1.0 - car.back) * self.len { continue; } // только что тронулась
                let age = (go - s) / tail;
                let (p, d) = self.at(s);
                let (sn, cs) = (d + SLIP).sin_cos();
                let j = (s * 1.04).sin() * 1.4;
                let r = 3.0 + 4.0 * age.sqrt() * (tail / 110.0).sqrt();
                puff(cx + p[0] - cs * SIZE * 0.66 - sn * j, cy + p[1] - sn * SIZE * 0.66 + cs * j, r * 1.4, 0.36 * car.show * (1.0 - age).max(0.0).powf(1.4));
            }
        }
        let col = c.c;
        cv.light(&zone, z[0] as f32 / k, z[1] as f32 / k, |x, y| { let v = haze.get(y as usize * w + x as usize).copied().unwrap_or(0.0); (col, v / (1.0 + v)) });
        self.haze = haze;
        for i in 0..self.cars.len() {
            let (show, (p, d)) = (self.cars[i].show, self.at(self.go + (1.0 - self.cars[i].back) * self.len));
            let (x, y) = (cx + p[0], cy + p[1]);
            let k = i % self.arts.len();
            let art = &mut self.arts[k];
            art.draw(SIZE * cv.k, d + SLIP);
            let s = &art.sprite;
            if th.dark { cv.pool(x, y, SIZE * 1.25, SIZE * 1.25, hex(0xFFFFFF).a(0.12 * show)); } // тёмным машинам нужен свет
            cv.shade(x, y, s.size as i32, &s.shadow, 0.35 * show);
            cv.image(x, y, s.size as i32, &s.argb, show);
        }
    }
}
