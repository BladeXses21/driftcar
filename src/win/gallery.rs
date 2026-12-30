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
/// Машинка, которая наматывает круги вокруг названия. Берёт первый выбранный скин.
#[derive(Default)]
pub struct Lap { rev: u32, art: Option<Art>, go: f32, last: f32 }
impl Lap {
    /// Точка дорожки (прямоугольник с круглыми углами) в `s` точках от начала: место, направление, крутизна поворота.
    fn at(q: &R, rad: f32, s: f32) -> ([f32; 2], f32, f32) {
        use std::f32::consts::FRAC_PI_2 as Q;
        let (a, b, c) = (q.w - rad * 2.0, q.h - rad * 2.0, Q * rad);
        let mut s = s.rem_euclid((a + b + c * 2.0) * 2.0);
        // по часовой стрелке: верх, правый борт, низ, левый борт
        for (k, (x, y, l)) in [(q.x + rad, q.y, a), (q.right(), q.y + rad, b), (q.right() - rad, q.bottom(), a), (q.x, q.bottom() - rad, b)].into_iter().enumerate() {
            let d = Q * k as f32;
            let (sn, cs) = d.sin_cos();
            if s < l { return ([x + cs * s, y + sn * s], d, 0.0); }
            s -= l;
            if s < c {
                let t = s / rad;
                let (ox, oy) = (x + cs * l - sn * rad, y + sn * l + cs * rad); // середина поворота
                let (sn, cs) = (d + t).sin_cos();
                return ([ox + sn * rad, oy - cs * rad], d + t, 1.0);
            }
            s -= c;
        }
        ([q.x + rad, q.y], 0.0, 0.0)
    }
    /// Занос: в поворот ставит боком заранее и отпускает плавно.
    fn slip(q: &R, rad: f32, s: f32) -> f32 { (0..9).map(|i| Self::at(q, rad, s - 13.0 + 3.5 * i as f32).2).sum::<f32>() / 9.0 }

    pub fn draw(&mut self, cv: &mut Canvas, th: &Theme, q: &R, rad: f32, t: f32, ride: bool) {
        let rev = settings::SET.skins_rev.load(std::sync::atomic::Ordering::Relaxed);
        if self.rev != rev { self.rev = rev; self.art = settings::skins().first().map(|s| Art::new(*s)); }
        const V: f32 = 62.0; // точек в секунду
        if ride { self.go += (t - self.last).clamp(0.0, 0.06) * V; }
        self.last = t;
        // дым остаётся там, где машину несло боком, и тает
        if ride {
            const STEP: f32 = 3.0;
            let first = (self.go / STEP).floor();
            for k in (2..26).rev() {
                let n = first - k as f32;
                let s = n * STEP;
                if s < 0.0 { continue; }
                let f = Self::slip(q, rad, s);
                if f < 0.12 { continue; }
                let age = (self.go - s) / (26.0 * STEP);
                let (p, d, _) = Self::at(q, rad, s - 6.0);
                let j = (n * 2.4).sin() * 1.3;
                let r = 1.8 + 4.2 * age.sqrt();
                let c = if th.dark { hex(0xDDE3EA) } else { hex(0x8E98A3) };
                cv.pool(p[0] + d.sin() * (2.0 - j) , p[1] - d.cos() * (2.0 - j), r * 1.5, r * 1.5, c.a(0.46 * f * (1.0 - age).max(0.0).powf(1.3)));
            }
        }
        let Some(art) = &mut self.art else { return };
        let (p, d, _) = Self::at(q, rad, self.go);
        let size = 12.0;
        art.draw(size * cv.k, d + 0.55 * Self::slip(q, rad, self.go));
        let s = &art.sprite;
        if th.dark { cv.pool(p[0], p[1], size * 1.25, size * 1.25, hex(0xFFFFFF).a(0.12)); } // тёмным машинам нужен свет
        cv.shade(p[0], p[1], s.size as i32, &s.shadow, 0.35);
        cv.image(p[0], p[1], s.size as i32, &s.argb, 1.0);
    }
}
