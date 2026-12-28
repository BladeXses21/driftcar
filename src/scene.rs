//! Сборка кадра в прозрачный слой. Перерисовываются только изменившиеся участки.
use crate::audio::Features;
use crate::car3d::{CarRenderer, Sprite};
use crate::cartop::TopCar;
use crate::fx::Fx;
use crate::sim::{Sim, Skid};

const TILE: usize = 128; // тайл слоя следов

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IRect { pub x0: i32, pub y0: i32, pub x1: i32, pub y1: i32 }
impl IRect {
    pub const EMPTY: IRect = IRect { x0: i32::MAX, y0: i32::MAX, x1: i32::MIN, y1: i32::MIN };
    pub fn is_empty(&self) -> bool { self.x0 >= self.x1 || self.y0 >= self.y1 }
    pub fn add(&mut self, x0: f32, y0: f32, x1: f32, y1: f32) {
        self.x0 = self.x0.min(x0.floor() as i32); self.y0 = self.y0.min(y0.floor() as i32);
        self.x1 = self.x1.max(x1.ceil() as i32); self.y1 = self.y1.max(y1.ceil() as i32);
    }
    fn union(&self, o: &IRect) -> IRect {
        if self.is_empty() { return *o; } if o.is_empty() { return *self; }
        IRect { x0: self.x0.min(o.x0), y0: self.y0.min(o.y0), x1: self.x1.max(o.x1), y1: self.y1.max(o.y1) }
    }
    pub fn clip(&self, w: usize, h: usize) -> IRect { IRect { x0: self.x0.max(0), y0: self.y0.max(0), x1: self.x1.min(w as i32), y1: self.y1.min(h as i32) } }
}

pub struct Scene {
    pub w: usize, pub h: usize,
    skid: Vec<u8>, tw: usize,
    live: Vec<bool>, faded: Vec<f32>, cursor: usize, time: f32,
    prev: IRect,
    car: CarRenderer, top: TopCar, fx: Fx, sprite: Sprite,
    pub top_view: bool,
    pub color: [f32; 3], pub skid_life: f32, // секунд, 0 = следов нет
}

#[inline] pub fn over(dst: &mut u32, src: u32) {
    let ia = 255 - (src >> 24);
    if ia == 0 { *dst = src; return; }
    let d = *dst;
    let rb = ((d & 0xff00ff) * ia + 0x800080) >> 8 & 0xff00ff;
    let ag = ((d >> 8 & 0xff00ff) * ia + 0x800080) & 0xff00ff00;
    *dst = src.wrapping_add(rb | ag);
}
#[inline] pub fn premul(rgb: [u32; 3], a: u32) -> u32 { a << 24 | (rgb[0] * a / 255) << 16 | (rgb[1] * a / 255) << 8 | rgb[2] * a / 255 }
#[inline] fn skid_px(v: u8) -> u32 { let a = v as u32 * 135 / 255; premul([18, 18, 24], a) }

impl Scene {
    pub fn new(w: usize, h: usize) -> Self {
        let (tw, th) = (w.div_ceil(TILE), h.div_ceil(TILE));
        Scene {
            w, h, skid: vec![0; w * h], tw, live: vec![false; tw * th], faded: vec![0.0; tw * th], cursor: 0, time: 0.0,
            prev: IRect::EMPTY, car: CarRenderer::new(), top: TopCar::new(), fx: Fx::new(), top_view: true, sprite: Sprite { size: 0, argb: vec![], shadow: vec![] },
            color: crate::car3d::COLORS[0].1, skid_life: 13.0,
        }
    }

    pub fn has_marks(&self) -> bool { self.live.iter().any(|&l| l) }

    fn stamp(&mut self, s: &Skid) {
        let r = s.w;
        let (ax, ay, bx, by) = (s.a[0], s.a[1], s.b[0], s.b[1]);
        let q = IRect { x0: (ax.min(bx) - r - 1.0) as i32, y0: (ay.min(by) - r - 1.0) as i32, x1: (ax.max(bx) + r + 2.0) as i32, y1: (ay.max(by) + r + 2.0) as i32 }.clip(self.w, self.h);
        if q.is_empty() { return; }
        let (dx, dy) = (bx - ax, by - ay);
        let l2 = (dx * dx + dy * dy).max(1e-6);
        for y in q.y0..q.y1 { for x in q.x0..q.x1 {
            let (px, py) = (x as f32 + 0.5 - ax, y as f32 + 0.5 - ay);
            let u = ((px * dx + py * dy) / l2).clamp(0.0, 1.0);
            let d = (px - dx * u).hypot(py - dy * u);
            let c = (r + 0.5 - d).clamp(0.0, 1.0) * s.strength.min(1.0) * 255.0;
            let p = &mut self.skid[y as usize * self.w + x as usize];
            *p = (*p).max(c as u8);
        }}
        for ty in q.y0 as usize / TILE..=(q.y1 - 1) as usize / TILE { for tx in q.x0 as usize / TILE..=(q.x1 - 1) as usize / TILE {
            let t = ty * self.tw + tx;
            if !self.live[t] { self.live[t] = true; self.faded[t] = self.time; }
        }}
    }

    /// Стереть всё нарисованное; вернуть, что обновить.
    pub fn clear(&mut self, buf: &mut [u32], dirty: &mut Vec<IRect>) {
        buf.fill(0); self.skid.fill(0); self.live.fill(false); self.prev = IRect::EMPTY;
        dirty.clear(); dirty.push(IRect { x0: 0, y0: 0, x1: self.w as i32, y1: self.h as i32 });
    }

    pub fn frame(&mut self, sim: &mut Sim, f: &Features, dt: f32, buf: &mut [u32], dirty: &mut Vec<IRect>) {
        dirty.clear();
        self.time += dt;
        let skids = std::mem::take(&mut sim.skids);
        if self.skid_life > 0.5 { for s in &skids { self.stamp(s); } }

        // выцветание следов: по нескольку тайлов за кадр
        let n = self.live.len();
        let mut budget = (self.live.iter().filter(|&&l| l).count() / 20 + 1).min(4);
        for _ in 0..n {
            if budget == 0 { break; }
            self.cursor = (self.cursor + 1) % n;
            let t = self.cursor;
            if !self.live[t] { continue; }
            let k = ((self.time - self.faded[t]) / self.skid_life * 255.0) as u8;
            if k < 4 { continue; }
            budget -= 1;
            self.faded[t] = self.time;
            let (x0, y0) = (t % self.tw * TILE, t / self.tw * TILE);
            let (x1, y1) = ((x0 + TILE).min(self.w), (y0 + TILE).min(self.h));
            let mut any = 0u8;
            for y in y0..y1 {
                let r = y * self.w;
                for (s, b) in self.skid[r + x0..r + x1].iter_mut().zip(&mut buf[r + x0..r + x1]) {
                    *s = s.saturating_sub(k); any |= *s; *b = skid_px(*s);
                }
            }
            self.live[t] = any != 0;
            dirty.push(IRect { x0: x0 as i32, y0: y0 as i32, x1: x1 as i32, y1: y1 as i32 });
        }

        // область машины, дыма и свежих следов
        let pose = sim.pose(f, self.color);
        if self.top_view { self.top.render(&pose, sim.scale, &mut self.sprite) } else { self.car.render(&pose, sim.scale, &mut self.sprite) }
        let c = sim.sprite_center();
        let (ox, oy) = (c[0].round() as i32 - self.sprite.size as i32 / 2, c[1].round() as i32 - self.sprite.size as i32 / 2);
        let sz = self.sprite.size as i32;
        let mut cur = IRect { x0: ox, y0: oy, x1: ox + sz, y1: oy + sz };
        for s in &skids { cur.add(s.a[0].min(s.b[0]) - s.w - 2.0, s.a[1].min(s.b[1]) - s.w - 2.0, s.a[0].max(s.b[0]) + s.w + 2.0, s.a[1].max(s.b[1]) + s.w + 2.0); }
        let smoke = self.fx.prepare(sim, self.w, self.h);
        cur = cur.union(&smoke);
        Fx::fire_bounds(sim, &mut cur);
        let cur = cur.clip(self.w, self.h);
        let q = cur.union(&self.prev).clip(self.w, self.h);
        self.prev = cur;
        if q.is_empty() { return; }
        for y in q.y0..q.y1 {
            let r = y as usize * self.w;
            let (a, b) = (r + q.x0 as usize, r + q.x1 as usize);
            for (s, d) in self.skid[a..b].iter().zip(&mut buf[a..b]) { *d = if *s == 0 { 0 } else { skid_px(*s) }; }
        }
        self.fx.draw_glow(buf, self.w, self.h, sim);
        self.blit(buf, ox, oy, true);
        self.blit(buf, ox, oy, false);
        let sp = &self.sprite;
        let cover = |x: i32, y: i32| { let (a, b) = (x - ox, y - oy); if a < 0 || b < 0 || a >= sz || b >= sz { 0 } else { sp.argb[(b * sz + a) as usize] >> 24 } };
        self.fx.draw_smoke(buf, self.w, smoke, IRect { x0: ox, y0: oy, x1: ox + sz, y1: oy + sz }, cover, Fx::flash(sim));
        self.fx.draw_fire(buf, self.w, self.h, sim);
        dirty.push(q);
    }

    fn blit(&self, buf: &mut [u32], ox: i32, oy: i32, shadow: bool) {
        let n = self.sprite.size as i32;
        for y in oy.max(0)..(oy + n).min(self.h as i32) { for x in ox.max(0)..(ox + n).min(self.w as i32) {
            let i = ((y - oy) * n + x - ox) as usize;
            let px = if shadow { (self.sprite.shadow[i] as u32 * 105 / 255) << 24 } else { self.sprite.argb[i] };
            if px != 0 { over(&mut buf[y as usize * self.w + x as usize], px); }
        }}
    }

    /// Квадратная иконка (премультиплицированный ARGB).
    pub fn icon(top_view: bool, color: [f32; 3], px: usize) -> (usize, Vec<u32>) {
        let mut s = Sprite { size: 0, argb: vec![], shadow: vec![] };
        let pose = crate::car3d::Pose { heading: 0.75, color, ..Default::default() };
        if top_view { TopCar::new().render(&crate::car3d::Pose { heading: -0.785, squash: 1.0, ..pose }, px as f32 / 1.86, &mut s); }
        else { CarRenderer::new().render(&pose, px as f32 / 2.25, &mut s); }
        let o = (s.size - px) / 2;
        let mut out = vec![0; px * px];
        for y in 0..px { for x in 0..px { out[y * px + x] = s.argb[(y + o) * s.size + x + o]; } }
        (px, out)
    }
}
