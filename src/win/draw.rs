//! Холст окна настроек: сглаженные фигуры и картинки. Координаты логические (96 точек на дюйм), масштаб внутри.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct R { pub x: f32, pub y: f32, pub w: f32, pub h: f32 }
pub const fn r(x: f32, y: f32, w: f32, h: f32) -> R { R { x, y, w, h } }
impl R {
    pub fn right(&self) -> f32 { self.x + self.w }
    pub fn bottom(&self) -> f32 { self.y + self.h }
    pub fn cx(&self) -> f32 { self.x + self.w / 2.0 }
    pub fn cy(&self) -> f32 { self.y + self.h / 2.0 }
    pub fn has(&self, x: f32, y: f32) -> bool { x >= self.x && y >= self.y && x < self.right() && y < self.bottom() }
    pub fn grow(&self, d: f32) -> R { r(self.x - d, self.y - d, self.w + d * 2.0, self.h + d * 2.0) }
    pub fn shift(&self, dx: f32, dy: f32) -> R { r(self.x + dx, self.y + dy, self.w, self.h) }
    pub fn hits(&self, o: &R) -> bool { self.x < o.right() && o.x < self.right() && self.y < o.bottom() && o.y < self.bottom() }
    pub fn union(&self, o: &R) -> R {
        let (x, y) = (self.x.min(o.x), self.y.min(o.y));
        r(x, y, self.right().max(o.right()) - x, self.bottom().max(o.bottom()) - y)
    }
}

/// Цвет 0..255 и непрозрачность 0..1.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Col { pub c: [f32; 3], pub a: f32 }
pub const fn hex(v: u32) -> Col { Col { c: [(v >> 16 & 255) as f32, (v >> 8 & 255) as f32, (v & 255) as f32], a: 1.0 } }
impl Col {
    pub const fn a(self, a: f32) -> Col { Col { c: self.c, a: self.a * a } }
    pub fn mix(self, o: Col, t: f32) -> Col { Col { c: std::array::from_fn(|i| self.c[i] + (o.c[i] - self.c[i]) * t), a: self.a + (o.a - self.a) * t } }
    /// Как COLORREF.
    pub fn bgr(self) -> u32 { self.c[0] as u32 | (self.c[1] as u32) << 8 | (self.c[2] as u32) << 16 }
}

pub struct Canvas { pub px: Vec<u32>, pub w: i32, pub h: i32, pub k: f32, clip: [i32; 4], mask: Vec<f32> }

#[inline] fn over(d: &mut u32, c: &[f32; 3], a: f32) {
    if a >= 0.998 { *d = (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32; return; }
    let m = |s: u32, v: f32| { let o = (*d >> s & 255) as f32; ((o + (v - o) * a + 0.5) as u32) << s };
    *d = m(16, c[0]) | m(8, c[1]) | m(0, c[2]);
}

impl Canvas {
    pub fn new(w: i32, h: i32, k: f32) -> Canvas { let (w, h) = (w.max(1), h.max(1)); Canvas { px: vec![0; (w * h) as usize], w, h, k, clip: [0, 0, w, h], mask: vec![] } }
    /// Прямоугольник в точках экрана: края ложатся ровно на точки.
    pub fn snap(&self, q: &R) -> [i32; 4] { let f = |v: f32| (v * self.k).round() as i32; [f(q.x), f(q.y), f(q.right()), f(q.bottom())] }
    /// Одна точка экрана в логических единицах.
    pub fn hair(&self) -> f32 { 1.0 / self.k }
    pub fn clip(&self) -> [i32; 4] { self.clip }
    /// Рисовать только внутри `q` (и внутри прежних границ). Возвращает прежние границы.
    pub fn enter(&mut self, q: &R) -> [i32; 4] {
        let old = self.clip;
        let c = self.snap(q);
        self.clip = [c[0].max(old[0]), c[1].max(old[1]), c[2].min(old[2]), c[3].min(old[3])];
        old
    }
    pub fn leave(&mut self, old: [i32; 4]) { self.clip = old; }
    pub fn whole(&mut self) { self.clip = [0, 0, self.w, self.h]; }
    pub fn sees(&self, q: &R) -> bool { let c = self.snap(&q.grow(2.0)); c[0] < self.clip[2] && c[1] < self.clip[3] && c[2] > self.clip[0] && c[3] > self.clip[1] }

    /// Сдвинуть готовое внутри `q` по вертикали на `d` точек экрана.
    pub fn slide(&mut self, q: &R, d: i32) {
        let c = self.snap(q);
        let (x0, x1, y0, y1) = (c[0].max(0) as usize, c[2].min(self.w) as usize, c[1].max(0), c[3].min(self.h));
        let w = self.w as usize;
        let mut row = |y: i32| { let from = (y - d) as usize * w; self.px.copy_within(from + x0..from + x1, y as usize * w + x0); };
        if d > 0 { for y in (y0 + d..y1).rev() { row(y); } } else { for y in y0..y1 + d { row(y); } }
    }

    fn paint(&mut self, b: [f32; 4], col: Col, cov: impl Fn(f32, f32) -> f32) {
        let (x0, x1) = ((b[0].floor() as i32).max(self.clip[0]), (b[2].ceil() as i32).min(self.clip[2]));
        for y in (b[1].floor() as i32).max(self.clip[1])..(b[3].ceil() as i32).min(self.clip[3]) {
            if x0 >= x1 { return; }
            let row = &mut self.px[(y * self.w + x0) as usize..(y * self.w + x1) as usize];
            for (i, d) in row.iter_mut().enumerate() {
                let c = cov((x0 + i as i32) as f32 + 0.5, y as f32 + 0.5) * col.a;
                if c > 0.002 { over(d, &col.c, c); }
            }
        }
    }
    fn round(&mut self, b: [f32; 4], rad: f32, col: Col) {
        let (cx, cy, hx, hy) = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0, (b[2] - b[0]) / 2.0, (b[3] - b[1]) / 2.0);
        let rad = rad.min(hx).min(hy).max(0.0);
        // середина без скруглений закрашивается сразу строками
        let edge = rad.ceil() + 1.0;
        let (mx0, mx1) = ((b[0] + edge).ceil() as i32, (b[2] - edge).floor() as i32);
        let (my0, my1) = (b[1].ceil() as i32, b[3].floor() as i32);
        if mx1 > mx0 && col.a > 0.002 {
            for y in my0.max(self.clip[1])..my1.min(self.clip[3]) {
                let (a, e) = (mx0.max(self.clip[0]), mx1.min(self.clip[2]));
                if a < e { for d in &mut self.px[(y * self.w + a) as usize..(y * self.w + e) as usize] { over(d, &col.c, col.a); } }
            }
        }
        let cov = |x: f32, y: f32| {
            let (qx, qy) = ((x - cx).abs() - hx + rad, (y - cy).abs() - hy + rad);
            let d = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - rad;
            (0.5 - d).clamp(0.0, 1.0)
        };
        if mx1 <= mx0 { return self.paint([b[0] - 1.0, b[1] - 1.0, b[2] + 1.0, b[3] + 1.0], col, cov); }
        self.paint([b[0] - 1.0, b[1] - 1.0, mx0 as f32, b[3] + 1.0], col, cov);
        self.paint([mx1 as f32, b[1] - 1.0, b[2] + 1.0, b[3] + 1.0], col, cov);
        // дробные верх и низ (у движущихся деталей)
        if my0 as f32 > b[1] { self.paint([mx0 as f32, b[1], mx1 as f32, my0 as f32], col, cov); }
        if (my1 as f32) < b[3] { self.paint([mx0 as f32, my1 as f32, mx1 as f32, b[3]], col, cov); }
    }
    /// Скруглённый прямоугольник, края по точкам экрана.
    pub fn rect(&mut self, q: &R, rad: f32, col: Col) { let c = self.snap(q); self.round(c.map(|v| v as f32), rad * self.k, col); }
    /// То же без привязки к точкам: для того, что движется.
    pub fn blob(&mut self, q: &R, rad: f32, col: Col) { let k = self.k; self.round([q.x * k, q.y * k, q.right() * k, q.bottom() * k], rad * k, col); }
    pub fn disc(&mut self, x: f32, y: f32, rad: f32, col: Col) { self.blob(&r(x - rad, y - rad, rad * 2.0, rad * 2.0), rad, col); }
    /// Рамка толщиной `t` внутрь прямоугольника.
    pub fn frame(&mut self, q: &R, rad: f32, t: f32, col: Col) {
        let b = self.snap(q).map(|v| v as f32);
        let t = (t * self.k).max(1.0);
        let (cx, cy, hx, hy) = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0, (b[2] - b[0]) / 2.0, (b[3] - b[1]) / 2.0);
        let rad = (rad * self.k).min(hx).min(hy);
        let cov = move |x: f32, y: f32| {
            let (qx, qy) = ((x - cx).abs() - hx + rad, (y - cy).abs() - hy + rad);
            let d = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - rad;
            (0.5 - d).clamp(0.0, 1.0) * (d + t + 0.5).clamp(0.0, 1.0)
        };
        let e = rad.max(t) + 1.0;
        let (y0, y1) = ((b[1] + e).ceil().min(cy.floor()), (b[3] - e).floor().max(cy.floor()));
        self.paint([b[0] - 1.0, b[1] - 1.0, b[2] + 1.0, y0], col, cov);
        self.paint([b[0] - 1.0, y1, b[2] + 1.0, b[3] + 1.0], col, cov);
        self.paint([b[0] - 1.0, y0, b[0] + t + 1.0, y1], col, cov);
        self.paint([b[2] - t - 1.0, y0, b[2] + 1.0, y1], col, cov);
    }
    /// Мягкая тень вокруг прямоугольника.
    pub fn shadow(&mut self, q: &R, rad: f32, blur: f32, col: Col) {
        let k = self.k;
        let (cx, cy, hx, hy, rad, bl) = (q.cx() * k, q.cy() * k, q.w / 2.0 * k, q.h / 2.0 * k, rad * k, blur * k);
        self.paint([cx - hx - bl, cy - hy - bl, cx + hx + bl, cy + hy + bl], col, |x, y| {
            let (qx, qy) = ((x - cx).abs() - hx + rad, (y - cy).abs() - hy + rad);
            let d = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - rad;
            let t = (1.0 - d.max(0.0) / bl).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        });
    }
    /// Мягкое пятно света.
    pub fn pool(&mut self, x: f32, y: f32, rx: f32, ry: f32, col: Col) {
        let k = self.k;
        let (x, y, rx, ry) = (x * k, y * k, rx * k, ry * k);
        self.paint([x - rx, y - ry, x + rx, y + ry], col, |a, b| { let t = (1.0 - ((a - x) / rx).hypot((b - y) / ry)).max(0.0); t * t * (3.0 - 2.0 * t) });
    }
    /// Ломаная с круглыми концами. Пересечения не темнеют.
    pub fn line(&mut self, p: &[[f32; 2]], t: f32, col: Col, closed: bool) {
        if p.is_empty() { return; }
        let k = self.k;
        let h = (t * k / 2.0).max(0.5);
        let p: Vec<[f32; 2]> = p.iter().map(|q| [q[0] * k, q[1] * k]).collect();
        let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for q in &p { b = [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])]; }
        let (x0, y0) = (((b[0] - h - 1.0).floor() as i32).max(self.clip[0]), ((b[1] - h - 1.0).floor() as i32).max(self.clip[1]));
        let (x1, y1) = (((b[2] + h + 1.0).ceil() as i32).min(self.clip[2]), ((b[3] + h + 1.0).ceil() as i32).min(self.clip[3]));
        if x0 >= x1 || y0 >= y1 { return; }
        let w = (x1 - x0) as usize;
        self.mask.clear(); self.mask.resize(w * (y1 - y0) as usize, 0.0);
        let n = if closed { p.len() } else { (p.len() - 1).max(1) };
        for i in 0..n {
            let (a, c) = (p[i], p[(i + 1) % p.len()]);
            let (dx, dy) = (c[0] - a[0], c[1] - a[1]);
            let l2 = (dx * dx + dy * dy).max(1e-6);
            let (sx0, sx1) = (((a[0].min(c[0]) - h - 1.0).floor() as i32).max(x0), ((a[0].max(c[0]) + h + 1.0).ceil() as i32).min(x1));
            for y in ((a[1].min(c[1]) - h - 1.0).floor() as i32).max(y0)..((a[1].max(c[1]) + h + 1.0).ceil() as i32).min(y1) {
                for x in sx0..sx1 {
                    let (qx, qy) = (x as f32 + 0.5 - a[0], y as f32 + 0.5 - a[1]);
                    let u = ((qx * dx + qy * dy) / l2).clamp(0.0, 1.0);
                    let c = (h + 0.5 - (qx - dx * u).hypot(qy - dy * u)).clamp(0.0, 1.0);
                    let m = &mut self.mask[(y - y0) as usize * w + (x - x0) as usize];
                    if c > *m { *m = c; }
                }
            }
        }
        for y in y0..y1 { for x in x0..x1 {
            let c = self.mask[(y - y0) as usize * w + (x - x0) as usize] * col.a;
            if c > 0.002 { over(&mut self.px[(y * self.w + x) as usize], &col.c, c); }
        }}
    }
    /// Дуга окружности, углы в радианах, по часовой стрелке от «вправо».
    pub fn arc(&mut self, x: f32, y: f32, rad: f32, from: f32, to: f32, t: f32, col: Col) {
        let n = 40;
        let p: Vec<[f32; 2]> = (0..=n).map(|i| { let a = from + (to - from) * i as f32 / n as f32; [x + rad * a.cos(), y + rad * a.sin()] }).collect();
        self.line(&p, t, col, false);
    }
    /// Кружок, у которого цвет зависит от направления (0..1 по кругу).
    pub fn wheel(&mut self, x: f32, y: f32, rad: f32, col: impl Fn(f32) -> [f32; 3]) {
        let k = self.k;
        let (x, y, rad) = (x * k, y * k, rad * k);
        for py in ((y - rad - 1.0) as i32).max(self.clip[1])..((y + rad + 2.0) as i32).min(self.clip[3]) {
            for px in ((x - rad - 1.0) as i32).max(self.clip[0])..((x + rad + 2.0) as i32).min(self.clip[2]) {
                let (dx, dy) = (px as f32 + 0.5 - x, py as f32 + 0.5 - y);
                let c = (rad + 0.5 - dx.hypot(dy)).clamp(0.0, 1.0);
                if c > 0.0 { over(&mut self.px[(py * self.w + px) as usize], &col(dy.atan2(dx) / std::f32::consts::TAU + 0.5), c); }
            }
        }
    }
    /// Премультиплицированная картинка по центру (точки один к одному).
    pub fn image(&mut self, x: f32, y: f32, n: i32, argb: &[u32], alpha: f32) {
        let (ox, oy) = ((x * self.k).round() as i32 - n / 2, (y * self.k).round() as i32 - n / 2);
        let al = (alpha * 256.0) as u32;
        for py in oy.max(self.clip[1])..(oy + n).min(self.clip[3]) { for px in ox.max(self.clip[0])..(ox + n).min(self.clip[2]) {
            let s = argb[((py - oy) * n + px - ox) as usize];
            if s == 0 { continue; }
            let d = &mut self.px[(py * self.w + px) as usize];
            let a = 256 - ((s >> 24) * al >> 8) * 256 / 255;
            let m = |b: u32| (((s >> b & 255) * al >> 8) + ((*d >> b & 255) * a >> 8)).min(255) << b;
            *d = m(16) | m(8) | m(0);
        }}
    }
    /// Тень под картинкой: карта силы 0..255.
    pub fn shade(&mut self, x: f32, y: f32, n: i32, map: &[u8], alpha: f32) {
        let (ox, oy) = ((x * self.k).round() as i32 - n / 2, (y * self.k).round() as i32 - n / 2);
        for py in oy.max(self.clip[1])..(oy + n).min(self.clip[3]) { for px in ox.max(self.clip[0])..(ox + n).min(self.clip[2]) {
            let s = map[((py - oy) * n + px - ox) as usize];
            if s > 0 { over(&mut self.px[(py * self.w + px) as usize], &[0.0; 3], s as f32 / 255.0 * alpha); }
        }}
    }
    /// Свет: `f` даёт цвет и силу по смещению от центра в точках экрана.
    pub fn light(&mut self, q: &R, x: f32, y: f32, f: impl Fn(f32, f32) -> ([f32; 3], f32)) {
        let c = self.snap(q);
        let (x, y) = (x * self.k, y * self.k);
        for py in c[1].max(self.clip[1])..c[3].min(self.clip[3]) { for px in c[0].max(self.clip[0])..c[2].min(self.clip[2]) {
            let (c, a) = f(px as f32 + 0.5 - x, py as f32 + 0.5 - y);
            if a > 0.004 { over(&mut self.px[(py * self.w + px) as usize], &c, a.min(1.0)); }
        }}
    }
    /// Одна буква: маска силы, левый верхний угол в точках экрана.
    pub fn glyph(&mut self, x: i32, y: i32, w: i32, map: &[u8], col: Col) {
        if w == 0 { return; }
        for (j, row) in map.chunks_exact(w as usize).enumerate() {
            let py = y + j as i32;
            if py < self.clip[1] || py >= self.clip[3] { continue; }
            for (i, m) in row.iter().enumerate() {
                let px = x + i as i32;
                if *m == 0 || px < self.clip[0] || px >= self.clip[2] { continue; }
                over(&mut self.px[(py * self.w + px) as usize], &col.c, *m as f32 / 255.0 * col.a);
            }
        }
    }
}
