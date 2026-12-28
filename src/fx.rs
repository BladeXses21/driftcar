//! Дым и огонь.
//! Дым копится как плотность на грубой сетке, затем превращается в непрозрачность по закону поглощения
//! и слегка подсвечивается с одной стороны. Поэтому клубы сливаются, а не выглядят кружками.
use crate::scene::{over, premul, Band, IRect};
use crate::sim::{Flame, Sim, Spark};

const TS: usize = 64;

pub struct Fx {
    tex: Vec<Vec<f32>>,      // клочки дыма
    noise: Vec<f32>, // 128x128, бесшовный
    dith: Vec<f32>,
    s1: Vec<f32>, s2: Vec<f32>, // сглаженная плотность
    top: Vec<f32>, t1: Vec<f32>, // высота клубов: верхний заслоняет остальные
    d: Vec<f32>, img: Vec<[f32; 2]>, // плотность; (непрозрачность, яркость)
    q: f32, x0: i32, y0: i32, w: usize, h: usize,
}

fn hash(x: i32, y: i32, s: i32) -> f32 {
    let mut h = (x.wrapping_mul(374761393) ^ y.wrapping_mul(668265263) ^ s.wrapping_mul(1274126177)) as u32;
    h = (h ^ h >> 13).wrapping_mul(1274126177); h ^= h >> 16;
    (h & 0xffff) as f32 / 65535.0
}
fn vnoise(x: f32, y: f32, per: i32, s: i32) -> f32 {
    let (fx, fy) = (x.floor(), y.floor());
    let (u, v) = (x - fx, y - fy);
    let (u, v) = (u * u * (3.0 - 2.0 * u), v * v * (3.0 - 2.0 * v));
    let g = |dx: i32, dy: i32| hash((fx as i32 + dx).rem_euclid(per), (fy as i32 + dy).rem_euclid(per), s);
    (g(0, 0) * (1.0 - u) + g(1, 0) * u) * (1.0 - v) + (g(0, 1) * (1.0 - u) + g(1, 1) * u) * v
}
fn fbm(x: f32, y: f32, per: i32, s: i32) -> f32 {
    let (mut a, mut f, mut r, mut n) = (0.5, 1.0, 0.0, 0.0);
    for o in 0..4 { r += a * vnoise(x * f, y * f, per * f as i32, s + o); n += a; a *= 0.55; f *= 2.0; }
    r / n
}
fn sstep(a: f32, b: f32, x: f32) -> f32 { let t = ((x - a) / (b - a)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }

impl Fx {
    pub fn new() -> Self {
        let mut tex = vec![];
        for s in 0..8 {
            let mut t = vec![0.0; TS * TS];
            for y in 0..TS { for x in 0..TS {
                let (u, v) = ((x as f32 + 0.5) / TS as f32 * 2.0 - 1.0, (y as f32 + 0.5) / TS as f32 * 2.0 - 1.0);
                // координаты искажены шумом: получаются завитки, а не пятна
                let (wx, wy) = (fbm(u * 1.6 + 9.0, v * 1.6 + 9.0, 64, 100 + s) - 0.5, fbm(u * 1.6 + 9.0, v * 1.6 + 9.0, 64, 200 + s) - 0.5);
                let n = fbm(u * 2.0 + wx * 2.6 + 20.0, v * 2.0 + wy * 2.6 + 20.0, 64, 300 + s);
                let r = (u * u + v * v).sqrt() + (n - 0.5) * 0.55;
                let fall = (1.0 - r).clamp(0.0, 1.0);
                t[y * TS + x] = sstep(0.0, 0.75, fall) * sstep(0.22, 0.72, n + 0.22 * fall) * sstep(1.0, 0.8, (u * u + v * v).sqrt());
            }}
            tex.push(t);
        }
        let mut noise = vec![0.0; 128 * 128];
        for y in 0..128 { for x in 0..128 { noise[y * 128 + x] = fbm(x as f32 / 8.0, y as f32 / 8.0, 16, 7); } }
        let dith = (0..4096).map(|i| hash(i & 63, i >> 6, 5) - 0.5).collect();
        Fx { tex, noise, dith, s1: vec![], s2: vec![], top: vec![], t1: vec![], d: vec![], img: vec![], q: 4.0, x0: 0, y0: 0, w: 0, h: 0 }
    }

    /// Собрать плотность. Возвращает область экрана, которую займёт дым.
    pub fn prepare(&mut self, cars: &[Sim], sw: usize, sh: usize, mut mark: impl FnMut(f32, f32, f32, f32)) -> IRect {
        let mut b = IRect::EMPTY;
        self.w = 0;
        let q = (cars[0].scale / 11.5).max(3.6); self.q = q;
        for sim in cars { for p in &sim.smoke {
            let (x, y, r) = (p.x, p.y * sim.ky - p.z * sim.kz, p.radius());
            let r = r + q * 2.6;
            b.add(x - r, y - r, x + r, y + r);
            mark(x - r, y - r, x + r, y + r);
        }}
        let b = b.clip(sw, sh);
        if b.is_empty() { return b; }
        // сетка привязана к экрану, иначе дым мерцает при движении границ
        self.x0 = (b.x0 as f32 / q).floor() as i32 - 2; self.y0 = (b.y0 as f32 / q).floor() as i32 - 2;
        self.w = ((b.x1 as f32 / q).ceil() as i32 + 3 - self.x0) as usize; self.h = ((b.y1 as f32 / q).ceil() as i32 + 3 - self.y0) as usize;
        let (w, h) = (self.w, self.h);
        self.d.clear(); self.d.resize(w * h, 0.0);
        self.top.clear(); self.top.resize(w * h, 0.0);
        for sim in cars { for p in &sim.smoke {
            let r = p.radius() / q;
            let (cx, cy) = (p.x / q - self.x0 as f32, (p.y * sim.ky - p.z * sim.kz) / q - self.y0 as f32);
            let (sn, cs) = p.rot.sin_cos();
            let k = TS as f32 * 0.5 / r;
            let dens = p.density();
            let erode = 0.24 * (p.age / p.life).powi(2); // старый дым рвётся на пряди
            let lift = (p.age / 0.25).min(1.0) * (1.0 - p.age / p.life).max(0.0).sqrt() * (0.7 + 0.3 * (p.rot * 3.0).sin().abs());
            let t = &self.tex[p.tex & 7];
            let (ya, yb) = ((cy - r).max(0.0) as usize, ((cy + r) as usize + 1).min(h));
            let (xa, xb) = ((cx - r).max(0.0) as usize, ((cx + r) as usize + 1).min(w));
            for y in ya..yb {
                let dy = y as f32 + 0.5 - cy;
                let m = (r * r - dy * dy).max(0.0).sqrt();
                let (xs, xe) = (xa.max((cx - m).max(0.0) as usize), xb.min((cx + m).max(0.0) as usize + 1));
                if xs >= xe { continue; }
                let mut dx = xs as f32 + 0.5 - cx;
                for (c, top) in self.d[y * w + xs..y * w + xe].iter_mut().zip(&mut self.top[y * w + xs..y * w + xe]) {
                    let (u, v) = ((dx * cs + dy * sn) * k + 32.0, (-dx * sn + dy * cs) * k + 32.0);
                    dx += 1.0;
                    if u >= 0.0 && v >= 0.0 && u < TS as f32 && v < TS as f32 {
                        let n = t[v as usize * TS + u as usize];
                        *c += (n - erode).max(0.0) * dens;
                        *top = top.max(n * lift);
                    }
                }
            }
        }}
        // мягкая копия плотности: по ней считаем свет, чтобы густая куча была объёмной, а не зернистой
        let soft = |a: &[f32], o: &mut Vec<f32>| {
            o.clear(); o.resize(w * h, 0.0);
            for y in 1..h - 1 { let r = y * w; for x in 1..w - 1 { let i = r + x;
                o[i] = a[i] * 0.25 + (a[i - 1] + a[i + 1] + a[i - w] + a[i + w]) * 0.125 + (a[i - w - 1] + a[i - w + 1] + a[i + w - 1] + a[i + w + 1]) * 0.0625; } }
        };
        soft(&self.d, &mut self.s1);
        soft(&self.s1, &mut self.s2);
        soft(&self.top, &mut self.t1);
        soft(&self.t1, &mut self.top);
        self.img.clear(); self.img.resize(w * h, [0.0; 2]);
        for y in 1..h - 1 { for x in 1..w - 1 {
            let i = y * w + x;
            let m = self.d[i] * 0.35 + self.s1[i] * 0.65;
            if m < 0.004 { continue; }
            let c = self.s2[i];
            let up = |k: usize| if x >= k && y >= k { self.s2[i - k * w - k] } else { 0.0 }; // столько дыма между нами и светом
            let (near, wide) = (up(2), up(5));
            // склон к свету светлее, от света темнее; в густом дыму важна форма, а не сама плотность
            let form = ((c - near) * 1.5 + (c - wide) * 0.7) / (0.8 + c);
            // сами клубы: у каждого светлая макушка и тень в складке между соседями
            let puffs = (self.top[i] - if x >= 2 && y >= 2 { self.top[i - 2 * w - 2] } else { 0.0 }) * 0.40 + (self.top[i] - 0.80) * 0.16;
            let lum = 0.93 + (form * 0.22).clamp(-0.17, 0.04) + puffs.clamp(-0.15, 0.06) - 0.07 * (1.0 - (-wide * 0.35).exp());
            self.img[i] = [0.94 * (1.0 - (-m * 1.0).exp()), lum];
        }}
        b
    }

    /// Нанести дым. `cover(x, y)` — непрозрачность машины: над ней дым реже, чтобы её было видно.
    pub fn draw_smoke(&self, out: &mut Band, area: IRect, cars: &[IRect], cover: impl Fn(usize, i32, i32) -> u32, glow: &[[f32; 3]]) {
        if self.w == 0 { return; }
        let q = self.q;
        let w = self.w;
        let area = out.clip(area);
        for y in area.y0..area.y1 {
            let gy = (y as f32 + 0.5) / q - 0.5 - self.y0 as f32;
            if gy < 0.0 || gy as usize + 1 >= self.h { continue; }
            let iy = gy as usize; let v = gy - iy as f32;
            let mut x = area.x0;
            while x < area.x1 {
                let gx = (x as f32 + 0.5) / q - 0.5 - self.x0 as f32;
                if gx < 0.0 { x += 1; continue; }
                let ix = gx as usize;
                if ix + 1 >= w { break; }
                // конец текущей ячейки сетки
                let end = (((ix as f32 + 1.5 + self.x0 as f32) * q - 0.5).ceil() as i32).max(x + 1).min(area.x1);
                let i = iy * w + ix;
                let (a, b, c, d) = (self.img[i], self.img[i + 1], self.img[i + w], self.img[i + w + 1]);
                if a[0] + b[0] + c[0] + d[0] < 0.004 { x = end; continue; }
                let l = [a[0] * (1.0 - v) + c[0] * v, a[0] * a[1] * (1.0 - v) + c[0] * c[1] * v];
                let r = [b[0] * (1.0 - v) + d[0] * v, b[0] * b[1] * (1.0 - v) + d[0] * d[1] * v];
                let u0 = (gx - ix as f32).clamp(0.0, 1.0);
                let k = 1.0 / q;
                // дальше всё линейно по x, считаем приращениями и сразу в шкале 0..255
                let (mut al, mut li) = ((l[0] + (r[0] - l[0]) * u0) * 255.0, (l[1] + (r[1] - l[1]) * u0) * 255.0);
                let (da, dl) = ((r[0] - l[0]) * k * 255.0, (r[1] - l[1]) * k * 255.0);
                let row = out.row(y, x, end);
                let dr = &self.dith[((y & 63) << 6) as usize..][..64];
                let near = cars.iter().any(|car| y >= car.y0 && y < car.y1 && end > car.x0 && x < car.x1);
                for (n, d) in row.iter_mut().enumerate() {
                    let px = x + n as i32;
                    let (mut a1, mut l1) = (al, li);
                    al += da; li += dl;
                    if a1 < 0.7 { continue; }
                    if near { let cv = (0..cars.len()).map(|n| cover(n, px, y)).max().unwrap_or(0); if cv > 0 { let k = 1.0 - 0.05 * cv as f32 / 255.0; a1 *= k; l1 *= k; } }
                    let dith = dr[(px & 63) as usize] + 0.5;
                    let a8 = (a1 + dith) as u32;
                    if !glow.is_empty() { // вспышки подсвечивают дым изнутри
                        let g = glow.iter().map(|[ex, ey, p]| p / (1.0 + ((px as f32 - ex).powi(2) + (y as f32 - ey).powi(2)) / (q * q * 112.0))).sum::<f32>().min(1.3);
                        let c8 = |v: f32| ((v + dith).max(0.0) as u32).min(a8);
                        over(d, a8 << 24 | c8(l1 * 0.985 + a1 * g * 0.30) << 16 | c8(l1 * 0.99 * (1.0 - 0.25 * g)) << 8 | c8(l1 * (1.0 - 0.62 * g)));
                    } else {
                        // густой дым тёплый на солнце, тонкий рассеивает голубое
                        let thin = 1.0 - a1 * (1.0 / 255.0);
                        let c8 = |v: f32| ((v + dith) as u32).min(a8);
                        over(d, a8 << 24 | c8(l1 * (1.01 - 0.11 * thin)) << 16 | c8(l1 * (0.995 - 0.045 * thin)) << 8 | c8(l1 * (0.965 + 0.045 * thin)));
                    }
                }
                x = end;
            }
        }
    }

    fn n(&self, x: f32, y: f32) -> f32 {
        let (fx, fy) = (x.floor(), y.floor());
        let (u, v) = (x - fx, y - fy);
        let g = |a: i32, b: i32| self.noise[((fy as i32 + b) & 127) as usize * 128 + ((fx as i32 + a) & 127) as usize];
        (g(0, 0) * (1.0 - u) + g(1, 0) * u) * (1.0 - v) + (g(0, 1) * (1.0 - u) + g(1, 1) * u) * v
    }

    /// Центр самой яркой вспышки на экране и её сила.
    pub fn flash(sim: &Sim) -> Option<[f32; 3]> {
        let f = sim.flames.iter().max_by(|a, b| light(a).total_cmp(&light(b)))?;
        let p = light(f);
        if p <= 0.0 { return None; }
        let d = sim.scale * f.power.sqrt() * 0.75;
        let (sn, cs) = f.th.sin_cos();
        Some([f.x - cs * d, (f.y - sn * d) * sim.ky - 0.2 * sim.kz * sim.scale, p.min(1.3)])
    }

    pub fn fire_bounds(sim: &Sim, mut add: impl FnMut(f32, f32, f32, f32)) {
        if let Some([x, y, p]) = Self::flash(sim) { let r = sim.scale * 3.5 * p.max(1.0); add(x - r, y - r, x + r, y + r); }
        for f in &sim.flames { let (r, sy) = (sim.scale * f.power.sqrt() * 2.2, f.y * sim.ky); add(f.x - r, sy - r, f.x + r, sy + r); }
        for p in &sim.sparks { add(p.x.min(p.px) - 4.0, p.y.min(p.py) * sim.ky - 4.0 - sim.scale * 0.2, p.x.max(p.px) + 4.0, p.y.max(p.py) * sim.ky + 4.0); }
    }

    /// Отсвет на «земле», рисуется под машиной.
    pub fn draw_glow(&self, out: &mut Band, sim: &Sim) {
        let Some([ex, ey, p]) = Self::flash(sim) else { return };
        let r = sim.scale * 2.7 * p.min(1.25);
        let mut q = IRect::EMPTY; q.add(ex - r, ey - r, ex + r, ey + r);
        let q = out.clip(q);
        for y in q.y0..q.y1.max(q.y0) { for x in q.x0..q.x1 {
            let d = ((x as f32 + 0.5 - ex).powi(2) + ((y as f32 + 0.5 - ey) / sim.ky).powi(2)).sqrt() / r;
            if d >= 1.0 { continue; }
            let a = (1.0 - d).powi(2) * 0.55 * p.min(1.0) * 255.0 + self.dith[((y & 63) << 6 | x & 63) as usize];
            if a > 0.0 { over(out.px(x, y), premul([255, 128, 34], a as u32)); }
        }}
    }

    pub fn draw_fire(&self, out: &mut Band, sim: &Sim) {
        for f in &sim.flames { self.flame(out, sim, f); }
        for p in &sim.sparks { spark(out, sim, p); }
    }

    /// Вспышка как у дульного среза: хлопок у трубы, дальше широкий клуб огня отрывается, раздувается и рвётся.
    fn flame(&self, out: &mut Band, sim: &Sim, f: &Flame) {
        let t = (f.age / f.life).clamp(0.0, 1.0);
        let k = sim.scale * f.power.sqrt() * 1.05;
        let (sn, cs) = f.th.sin_cos();
        let lift = 0.2 * sim.kz * sim.scale;
        let go = 1.0 - (1.0 - t).powi(2);
        // центр уходит назад быстрее, чем растёт клуб, поэтому между трубой и огнём сразу появляется просвет
        let (cu, hl, hw) = (0.20 + 0.85 * go, 0.24 + 0.32 * go, 0.17 + 0.29 * go);
        let reach = 1.75;
        let mut q = IRect::EMPTY;
        for (a, b) in [(-1.0, -1.0), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0)] {
            let (a, b) = ((cu + a * hl * reach) * k, b * hw * reach * k);
            let (x, y) = (f.x - cs * a - sn * b, (f.y - sn * a + cs * b) * sim.ky - lift);
            q.add(x - 1.0, y - 1.0, x + 1.0, y + 1.0);
        }
        let q = out.clip(q);
        for y in q.y0..q.y1.max(q.y0) { for x in q.x0..q.x1 {
            let (dx, dy) = (x as f32 + 0.5 - f.x, (y as f32 + 0.5 + lift) / sim.ky - f.y);
            let (u, v) = (-(dx * cs + dy * sn) / k, (-dx * sn + dy * cs) / k);
            if u < 0.0 { continue; }
            let (pu, pv) = ((u - cu) / hl, v / hw);
            // к трубе клуб сужается, наружу раскрывается
            let open = 0.62 + 0.38 * sstep(-1.1, 0.35, pu);
            let r = (pu * pu + (pv / open) * (pv / open)).sqrt();
            if r > reach { continue; }
            // шум разлетается от центра: языки торчат наружу
            let spread = 2.6 - 1.2 * go;
            let n1 = self.n(pu * spread * 2.2 + f.seed * 7.0, pv * spread * 2.2 + f.seed * 3.0) - 0.5;
            let n2 = self.n(pu * 9.0 - t * 9.0 + f.seed * 11.0, pv * 9.0 + f.seed * 5.0) - 0.5;
            let turb = n1 * 2.5 + n2 * 1.3;
            let heat = 1.22 - r * (0.86 + 0.10 * go) + turb * (0.25 + 0.85 * r.min(1.2)) - 0.45 * t * t - 0.95 * t.powi(5);
            // сам хлопок у среза: яркая точка в первые мгновения
            let core = (1.0 - (u / 0.30).powi(2) - (v / 0.15).powi(2)).max(0.0) * (1.0 - t * 4.5).max(0.0);
            let heat = heat.max(core * 1.4);
            let a = sstep(0.10, 0.40, heat) * sstep(reach, 1.25, r);
            if a <= 0.004 { continue; }
            let mix = |a: [f32; 3], b: [f32; 3], t: f32| -> [f32; 3] { std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t) };
            let c = if heat < 0.40 { mix([196.0, 38.0, 8.0], [255.0, 116.0, 14.0], sstep(0.1, 0.40, heat)) }
                else if heat < 0.70 { mix([255.0, 116.0, 14.0], [255.0, 212.0, 70.0], (heat - 0.40) / 0.30) }
                else { mix([255.0, 212.0, 70.0], [255.0, 252.0, 232.0], ((heat - 0.70) / 0.25).min(1.0)) };
            over(out.px(x, y), premul([c[0] as u32, c[1] as u32, c[2] as u32], (a * 250.0) as u32));
        }}
    }
}

/// Сколько света даёт вспышка: максимум сразу, потом быстро гаснет.
fn light(f: &Flame) -> f32 { f.power * (1.0 - f.age / f.life).max(0.0).powf(0.8) }

fn spark(out: &mut Band, sim: &Sim, p: &Spark) {
    let u = p.age / p.life;
    let r = (sim.scale * 0.020).max(0.9) * (1.0 - 0.5 * u);
    let lift = 0.2 * sim.kz * sim.scale;
    let (ax, ay, bx, by) = (p.px, p.py * sim.ky - lift, p.x, p.y * sim.ky - lift);
    let mut q = IRect::EMPTY;
    q.add(ax.min(bx) - r - 1.0, ay.min(by) - r - 1.0, ax.max(bx) + r + 1.0, ay.max(by) + r + 1.0);
    let q = out.clip(q);
    let (dx, dy) = (bx - ax, by - ay);
    let l2 = (dx * dx + dy * dy).max(1e-6);
    for y in q.y0..q.y1.max(q.y0) { for x in q.x0..q.x1 {
        let (px, py) = (x as f32 + 0.5 - ax, y as f32 + 0.5 - ay);
        let k = ((px * dx + py * dy) / l2).clamp(0.0, 1.0);
        let c = (r + 0.5 - (px - dx * k).hypot(py - dy * k)).clamp(0.0, 1.0) * (1.0 - u * u);
        if c > 0.0 { over(out.px(x, y), premul([255, (235.0 - 120.0 * u) as u32, (150.0 - 120.0 * u) as u32], (c * 255.0) as u32)); }
    }}
}
