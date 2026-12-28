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
/// Небольшая картинка первой выбранной машины для боковой панели.
pub struct Badge { rev: u32, n: i32, argb: Vec<u32> }
impl Badge {
    pub const fn new() -> Badge { Badge { rev: 0, n: 0, argb: vec![] } }
    pub fn draw(&mut self, cv: &mut Canvas, x: f32, y: f32, size: f32) {
        let rev = settings::SET.skins_rev.load(std::sync::atomic::Ordering::Relaxed);
        let n = (size * cv.k) as i32 / 2 * 2;
        if self.rev != rev || self.n != n { self.rev = rev; self.n = n; self.argb = Art::icon(settings::skins().first().copied().unwrap_or(0), n as usize); }
        cv.image(x, y, n, &self.argb, 1.0);
    }
}
