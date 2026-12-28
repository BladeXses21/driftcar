//! Маленький программный 3D-рендер мультяшной машинки (z-буфер, cel-shading, контур).

pub const KY: f32 = 0.76; // сжатие земли по вертикали (наклон камеры)
pub const KZ: f32 = 0.65; // вклад высоты

type V3 = [f32; 3];
fn norm(a: V3) -> V3 { let l = (a[0]*a[0]+a[1]*a[1]+a[2]*a[2]).sqrt().max(1e-9); [a[0]/l,a[1]/l,a[2]/l] }
fn sub(a: V3, b: V3) -> V3 { [a[0]-b[0],a[1]-b[1],a[2]-b[2]] }
fn cross(a: V3, b: V3) -> V3 { [a[1]*b[2]-a[2]*b[1], a[2]*b[0]-a[0]*b[2], a[0]*b[1]-a[1]*b[0]] }
fn dot(a: V3, b: V3) -> f32 { a[0]*b[0]+a[1]*b[1]+a[2]*b[2] }

#[derive(Clone, Copy, PartialEq)]
enum Part { Body, Cabin, Wing, Wheel }

struct Mesh { part: Part, p: Vec<V3>, n: Vec<V3>, t: Vec<[usize; 3]> }

impl Mesh {
    fn smooth(mut self) -> Self {
        self.n = vec![[0.0; 3]; self.p.len()];
        for t in &self.t {
            let f = cross(sub(self.p[t[1]], self.p[t[0]]), sub(self.p[t[2]], self.p[t[0]]));
            for &i in t { for k in 0..3 { self.n[i][k] += f[k]; } }
        }
        for n in &mut self.n { *n = norm(*n); }
        self
    }
}

fn ease(st: &[[f32; 4]], x: f32) -> [f32; 4] {
    let mut i = 0;
    while i + 2 < st.len() && x > st[i + 1][0] { i += 1; }
    let (a, b) = (st[i], st[i + 1]);
    let u = ((x - a[0]) / (b[0] - a[0])).clamp(0.0, 1.0);
    // Catmull-Rom
    let p0 = st[i.saturating_sub(1)];
    let p3 = st[(i + 2).min(st.len() - 1)];
    let mut r = [x, 0.0, 0.0, 0.0];
    for k in 1..4 {
        let m1 = (b[k] - p0[k]) / (b[0] - p0[0]).max(1e-3) * (b[0] - a[0]);
        let m2 = (p3[k] - a[k]) / (p3[0] - a[0]).max(1e-3) * (b[0] - a[0]);
        let (u2, u3) = (u * u, u * u * u);
        r[k] = (2.0*u3-3.0*u2+1.0)*a[k] + (u3-2.0*u2+u)*m1 + (-2.0*u3+3.0*u2)*b[k] + (u3-u2)*m2;
    }
    r
}

fn loft(part: Part, st: &[[f32; 4]], ns: usize, pow: f32, taper: f32) -> Mesh {
    const M: usize = 28;
    let (x0, x1) = (st[0][0], st[st.len() - 1][0]);
    let mut p = vec![];
    for i in 0..=ns {
        let u = i as f32 / ns as f32;
        let u = 0.5 - 0.5 * (u * std::f32::consts::PI).cos(); // чаще к краям
        let s = ease(st, x0 + (x1 - x0) * u);
        let (zc, h) = ((s[2] + s[3]) / 2.0, (s[3] - s[2]) / 2.0);
        for j in 0..M {
            let a = j as f32 / M as f32 * std::f32::consts::TAU;
            let f = |v: f32| v.signum() * v.abs().powf(pow);
            let z = zc + h * f(a.sin());
            let y = s[1] * f(a.cos()) * (1.0 - taper * ((z - s[2]) / 0.36).clamp(0.0, 1.0));
            p.push([s[0], y, z]);
        }
    }
    let mut t = vec![];
    for i in 0..ns { for j in 0..M {
        let (a, b) = (i * M + j, i * M + (j + 1) % M);
        let (c, d) = (a + M, b + M);
        t.push([a, c, b]); t.push([b, c, d]);
    }}
    for (row, flip) in [(0usize, false), (ns, true)] {
        let mut c = [0.0; 3];
        for j in 0..M { for k in 0..3 { c[k] += p[row * M + j][k] / M as f32; } }
        p.push(c);
        let ci = p.len() - 1;
        for j in 0..M {
            let (a, b) = (row * M + j, row * M + (j + 1) % M);
            t.push(if flip { [ci, a, b] } else { [ci, b, a] });
        }
    }
    let mut m = Mesh { part, p, n: vec![], t }.smooth();
    // нормали должны смотреть наружу
    let mut s = 0.0;
    for (p, n) in m.p.iter().zip(&m.n) { s += p[1] * n[1]; }
    if s < 0.0 { for n in &mut m.n { *n = [-n[0], -n[1], -n[2]]; } }
    m
}

fn boxy(part: Part, c: V3, h: V3) -> Mesh {
    let mut m = Mesh { part, p: vec![], n: vec![], t: vec![] };
    for ax in 0..3 { for s in [-1.0f32, 1.0] {
        let (u, v) = ((ax + 1) % 3, (ax + 2) % 3);
        let b = m.p.len();
        for (a, q) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            let mut p = c; p[ax] += s * h[ax]; p[u] += a * h[u]; p[v] += q * h[v];
            let mut n = [0.0; 3]; n[ax] = s;
            m.p.push(p); m.n.push(n);
        }
        m.t.push([b, b + 1, b + 2]); m.t.push([b, b + 2, b + 3]);
    }}
    m
}

const WR: f32 = 0.235;
const WX: [f32; 2] = [0.60, -0.58];
const WY: f32 = 0.50;

fn wheel() -> Mesh {
    const N: usize = 22;
    let mut m = Mesh { part: Part::Wheel, p: vec![], n: vec![], t: vec![] };
    for i in 0..N {
        let a = i as f32 / N as f32 * std::f32::consts::TAU;
        for y in [-0.11f32, 0.11] { m.p.push([WR * a.cos(), y, WR * a.sin()]); m.n.push([a.cos(), 0.0, a.sin()]); }
    }
    for i in 0..N { let (a, b) = (i * 2, (i + 1) % N * 2); m.t.push([a, b, a + 1]); m.t.push([b, b + 1, a + 1]); }
    for s in [-1.0f32, 1.0] {
        let b = m.p.len();
        m.p.push([0.0, 0.11 * s, 0.0]); m.n.push([0.0, s, 0.0]);
        for i in 0..N {
            let a = i as f32 / N as f32 * std::f32::consts::TAU;
            m.p.push([WR * a.cos(), 0.11 * s, WR * a.sin()]); m.n.push([0.0, s, 0.0]);
        }
        for i in 0..N { m.t.push([b, b + 1 + i, b + 1 + (i + 1) % N]); }
    }
    m
}

#[derive(Clone, Copy)]
pub struct Pose {
    pub heading: f32, pub roll: f32, pub pitch: f32,
    pub steer: f32, pub spin: f32,
    pub squash: f32, pub lift: f32,
    pub lights: f32, pub brake: f32,
    pub color: [f32; 3],
    pub flip: f32, // 1 = как нарисовано, -1 = отражена: нарисованный борт всегда обращён вниз экрана
}
impl Default for Pose {
    fn default() -> Self { Pose { heading: 0.4, roll: 0.0, pitch: 0.0, steer: 0.0, spin: 0.0, squash: 1.0, lift: 0.0, lights: 1.0, brake: 0.0, color: COLORS[0].1, flip: 1.0 } }
}

pub const COLORS: [(&str, [f32; 3]); 6] = [
    ("Бирюзовая", [0.05, 0.74, 0.72]),
    ("Красная", [0.93, 0.17, 0.17]),
    ("Жёлтая", [1.0, 0.77, 0.08]),
    ("Фиолетовая", [0.55, 0.30, 0.95]),
    ("Белая", [0.93, 0.94, 0.97]),
    ("Чёрная", [0.20, 0.21, 0.26]),
];

/// Готовая картинка: премультиплицированный ARGB и маска тени.
pub struct Sprite { pub size: usize, pub argb: Vec<u32>, pub shadow: Vec<u8> }

pub struct CarRenderer {
    pub cam: (f32, f32), // наклон камеры
    meshes: Vec<Mesh>, wheel: Mesh,
    z: Vec<f32>, id: Vec<u8>, col: Vec<[f32; 3]>, gb: Vec<(u32, f32, f32)>, tris: Vec<(Part, [(V3, V3); 3])>, sh: Vec<u8>, dil: Vec<u8>,
}

const SS: usize = 2;

fn material(part: Part, p: V3, n: V3, pose: &Pose) -> ([f32; 3], u8, f32) {
    // (цвет, id для внутренних линий, блеск)
    let paint = pose.color;
    let dark = [0.10, 0.11, 0.15];
    let stripe = if paint[0] + paint[1] + paint[2] > 2.6 { [0.98, 0.42, 0.16] } else { [0.99, 0.97, 0.91] };
    let striped = |y: f32| (0.05..0.17).contains(&y.abs());
    match part {
        Part::Body => {
            for wx in WX {
                let d = ((p[0] - wx).powi(2) + (p[2] - WR).powi(2)).sqrt();
                if d < WR + 0.045 && p[1].abs() > 0.36 && n[2] < 0.75 { return (dark, 2, 0.0); }
            }
            if p[0] > 0.80 {
                let d = ((p[1].abs() - 0.33).powi(2) + ((p[2] - 0.335) * 1.15).powi(2)).sqrt();
                if d < 0.085 { let l = pose.lights; return ([0.55 + 0.45 * l, 0.55 + 0.42 * l, 0.50 + 0.25 * l], 3, 2.0); }
                if d < 0.115 { return (dark, 3, 0.0); }
                if p[1].abs() < 0.19 && p[2] < 0.265 && p[2] > 0.17 { return (dark, 4, 0.0); }
            }
            if p[0] < -0.90 {
                if p[2] > 0.375 && p[2] < 0.475 && p[1].abs() < 0.43 {
                    let b = pose.brake; return ([0.78 + 0.22 * b, 0.08 + 0.22 * b, 0.12 + 0.12 * b], 5, 2.0);
                }
                if p[2] < 0.27 { return (dark, 4, 0.0); }
            }
            if p[2] < 0.165 { return (dark, 4, 0.0); }
            if striped(p[1]) && n[2] > 0.15 { return (stripe, 1, 1.0); }
            (paint, 1, 1.0)
        }
        Part::Cabin => {
            let glass = [0.13, 0.20, 0.33];
            let front = n[0] > 0.42 && p[1].abs() < 0.345;
            let rear = n[0] < -0.36 && p[1].abs() < 0.32 && p[2] > 0.56;
            let side = n[1].abs() > 0.55 && p[2] > 0.50 && p[2] < 0.735 && p[0] < 0.27 && p[0] > -0.50 && (p[0] + 0.20).abs() > 0.03;
            if front || rear || side {
                // косой блик на стекле
                let g = p[1] * 0.9 + p[0] * 0.5 + p[2];
                let s = (g * 5.0).rem_euclid(2.4);
                let c = if s < 0.32 || (0.46..0.56).contains(&s) { [0.50, 0.68, 0.84] } else { glass };
                return (c, 7, 0.0);
            }
            (if striped(p[1]) && n[2] > 0.3 { stripe } else { paint }, 6, 1.0)
        }
        Part::Wing => (if p[2] > 0.70 { paint } else { dark }, 8, 0.6),
        Part::Wheel => {
            let r = (p[0] * p[0] + p[2] * p[2]).sqrt();
            if n[1].abs() > 0.5 && r < 0.155 {
                let a = (p[2].atan2(p[0]) * 5.0 / std::f32::consts::TAU).rem_euclid(1.0);
                if r < 0.045 { return (stripe, 10, 0.0); }
                if r > 0.128 || (a - 0.5).abs() < 0.17 { return ([0.86, 0.88, 0.92], 10, 0.0); }
                return ([0.22, 0.23, 0.28], 10, 0.0);
            }
            ([0.13, 0.13, 0.16], 9, 0.0)
        }
    }
}

impl CarRenderer {
    pub fn new() -> Self {
        let body = loft(Part::Body, &[
            [-1.00, 0.42, 0.24, 0.46], [-0.94, 0.52, 0.16, 0.545], [-0.58, 0.575, 0.13, 0.565],
            [-0.05, 0.535, 0.12, 0.485], [0.55, 0.565, 0.12, 0.485], [0.86, 0.51, 0.14, 0.42], [1.00, 0.38, 0.19, 0.33],
        ], 40, 0.52, 0.0);
        let cabin = loft(Part::Cabin, &[
            [-0.80, 0.34, 0.40, 0.52], [-0.52, 0.45, 0.40, 0.72], [-0.22, 0.47, 0.40, 0.83],
            [0.04, 0.47, 0.40, 0.82], [0.24, 0.45, 0.40, 0.68], [0.50, 0.40, 0.38, 0.45],
        ], 30, 0.50, 0.24);
        let mut meshes = vec![body, cabin, boxy(Part::Wing, [-0.93, 0.0, 0.755], [0.10, 0.50, 0.022])];
        for s in [-1.0, 1.0] { meshes.push(boxy(Part::Wing, [-0.88, 0.32 * s, 0.63], [0.05, 0.022, 0.10])); }
        CarRenderer { cam: (KY, KZ), meshes, wheel: wheel(), z: vec![], id: vec![], col: vec![], gb: vec![], tris: vec![], sh: vec![], dil: vec![] }
    }

    /// Сторона квадрата картинки в пикселях для масштаба `scale` (пикселей на половину длины машины).
    pub fn sprite_size(scale: f32) -> usize { ((scale * 2.9) as usize + 8) / 2 * 2 }

    pub fn render(&mut self, pose: &Pose, scale: f32, out: &mut Sprite) {
        let (ky, kz) = self.cam;
        let size = Self::sprite_size(scale);
        let w = size * SS;
        for v in [&mut self.id, &mut self.dil] { v.clear(); v.resize(w * w, 0); }
        self.sh.clear(); self.sh.resize(size * size, 0);
        self.gb.resize(w * w, (0, 0.0, 0.0)); self.tris.clear();
        self.z.clear(); self.z.resize(w * w, -1e9);
        self.col.resize(w * w, [0.0; 3]);
        let s = scale * SS as f32;
        let (sh, ch) = pose.heading.sin_cos();
        // roll и pitch приходят в условных единицах -1..1
        let (sr, cr) = (pose.roll * 0.13).sin_cos();
        let (sp, cp) = (pose.pitch * 0.075).sin_cos();
        let c0 = w as f32 / 2.0;
        let light = norm([-0.45, -0.25, 0.95]);

        let tilt = |p: V3| -> V3 { // крен и клевок корпуса вокруг центра масс
            let z = p[2] - 0.22;
            let (y, z) = (p[1] * cr - z * sr, p[1] * sr + z * cr);
            let (x, z) = (p[0] * cp + z * sp, -p[0] * sp + z * cp);
            [x, y, z + 0.22]
        };
        let yaw = |p: V3| -> V3 { [p[0] * ch - p[1] * sh, p[0] * sh + p[1] * ch, p[2]] };

        let mut verts: Vec<(V3, V3, [f32; 2], f32)> = Vec::with_capacity(1300);
        for k in 0..self.meshes.len() + 4 {
            let is_wheel = k >= self.meshes.len();
            let m = if is_wheel { &self.wheel } else { &self.meshes[k] };
            verts.clear();
            for (p, n) in m.p.iter().zip(&m.n) {
                let (wp, wn) = if is_wheel {
                    let q = k - self.meshes.len();
                    let front = q < 2;
                    let (sa, ca) = pose.spin.sin_cos();
                    let r = |v: V3| [v[0] * ca + v[2] * sa, v[1], -v[0] * sa + v[2] * ca];
                    let (st, ct) = if front { pose.steer.sin_cos() } else { (0.0, 1.0) };
                    let r2 = |v: V3| [v[0] * ct - v[1] * st, v[0] * st + v[1] * ct, v[2]];
                    let c = r2(r(*p));
                    ([c[0] + WX[q / 2], c[1] + if q % 2 == 0 { WY } else { -WY }, c[2] + WR], r2(r(*n)))
                } else {
                    let q = tilt([p[0], p[1], p[2] * pose.squash]);
                    let o = tilt([0.0, 0.0, 0.0]);
                    (q, sub(tilt(*n), o))
                };
                let mut g = yaw(wp);
                let n = yaw(wn);
                g[2] += pose.lift;
                verts.push((*p, n, [c0 + g[0] * s, c0 + (g[1] * ky - (g[2] - 0.35) * kz) * s], g[1] * kz + g[2] * ky));
                // тень хранится отдельно, ниже
                let _ = g;
            }
            for t in &m.t {
                let (a, b, c) = (&verts[t[0]], &verts[t[1]], &verts[t[2]]);
                let facing = |v: &(V3, V3, [f32; 2], f32)| v.1[1] * kz + v.1[2] * ky < 0.0;
                if !(facing(a) && facing(b) && facing(c)) {
                    let id = self.tris.len() as u32;
                    self.tris.push((m.part, [(a.0, a.1), (b.0, b.1), (c.0, c.1)]));
                    let (zb, gb, idb) = (&mut self.z, &mut self.gb, &mut self.id);
                    raster(a.2, b.2, c.2, w, |i, u, v, q| {
                        let z = a.3 * u + b.3 * v + c.3 * q;
                        if z > zb[i] { zb[i] = z; gb[i] = (id, u, v); idb[i] = 1; }
                    });
                }
                if a.1[2] < 0.0 && b.1[2] < 0.0 && c.1[2] < 0.0 { continue; }
                // тень: проекция на землю
                let g = |v: &(V3, V3, [f32; 2], f32)| -> [f32; 2] {
                    // высота восстановлена из экранных координат и глубины
                    let sy = (v.2[1] - c0) / s;
                    let gy = (sy - 0.35 * kz + v.3 * kz / ky) / (ky + kz * kz / ky);
                    let gz = (v.3 - gy * kz) / ky;
                    [v.2[0] + (gz * 0.30 + 0.02) * s, c0 + ((gy + gz * 0.12) * ky + 0.35 * kz) * s]
                };
                let shb = &mut self.sh;
                let h = |v: [f32; 2]| [v[0] / SS as f32, v[1] / SS as f32];
                raster(h(g(a)), h(g(b)), h(g(c)), size, |i, _, _, _| shb[i] = 1);
            }
        }

        // закраска: каждый видимый пиксель ровно один раз
        let half = norm([light[0], light[1] + kz, light[2] + ky]);
        for i in 0..w * w {
            if self.id[i] == 0 { continue; }
            let (t, u, v) = self.gb[i];
            let q = 1.0 - u - v;
            let (part, [a, b, c]) = &self.tris[t as usize];
            let mix = |x: V3, y: V3, z: V3| [x[0]*u+y[0]*v+z[0]*q, x[1]*u+y[1]*v+z[1]*q, x[2]*u+y[2]*v+z[2]*q];
            let n = norm(mix(a.1, b.1, c.1));
            let p = mix(a.0, b.0, c.0);
            let ln = [n[0] * ch + n[1] * sh, -n[0] * sh + n[1] * ch, n[2]];
            let (col, id, gloss) = material(*part, p, ln, pose);
            let d = dot(n, light);
            let mut k = if d > 0.60 { 1.0 } else if d > 0.12 { 0.80 } else { 0.60 };
            if gloss >= 2.0 { k = 1.0; }
            let mut o = [col[0] * k, col[1] * k, col[2] * k * (1.0 + (1.0 - k) * 0.35)];
            if gloss > 0.5 && gloss < 2.0 && dot(n, half) > 0.992 { for c in &mut o { *c += (1.0 - *c) * 0.55; } }
            self.id[i] = id; self.col[i] = o;
        }

        // контур: расширяем силуэт (квадрат ∩ ромб ≈ круг)
        let r = ((scale * 0.030 * SS as f32).round() as i32).max(2);
        let ww = w as i32;
        let span: Vec<i32> = (0..=r).map(|dy| ((r * r - dy * dy) as f32).sqrt() as i32).collect();
        for y in 0..ww {
            let row = (y * ww) as usize;
            let line = &self.id[row..row + w];
            let mut x = 0;
            while x < w { // сплошные отрезки силуэта растягиваем на соседние строки
                if line[x] == 0 { x += 1; continue; }
                let st = x;
                while x < w && line[x] != 0 { x += 1; }
                for dy in -r..=r {
                    let yy = y + dy;
                    if yy < 0 || yy >= ww { continue; }
                    let m = span[dy.unsigned_abs() as usize];
                    let (a, b) = ((st as i32 - m).max(0) as usize, (x as i32 + m).min(ww) as usize);
                    self.dil[yy as usize * w + a..yy as usize * w + b].fill(1);
                }
            }
        }

        out.size = size;
        out.argb.clear(); out.argb.resize(size * size, 0);
        out.shadow.clear(); out.shadow.resize(size * size, 0);
        let ink = [0.06, 0.06, 0.10];
        for y in 0..size { for x in 0..size {
            let (mut c, mut a) = ([0.0f32; 3], 0.0f32);
            for dy in 0..SS { for dx in 0..SS {
                let (px, py) = (x * SS + dx, y * SS + dy);
                let i = py * w + px;
                if self.dil[i] == 0 { continue; }
                a += 1.0;
                let id = self.id[i];
                let mut o = if id == 0 { ink } else { self.col[i] };
                if id != 0 && px + 1 < w && py + 1 < w {
                    let (r, d) = (self.id[i + 1], self.id[i + w]);
                    let edge = |b: u8, j: usize| b != 0 && (b != id || (self.z[j] - self.z[i]).abs() > 0.10);
                    if edge(r, i + 1) || edge(d, i + w) { o = [o[0] * 0.30, o[1] * 0.30, o[2] * 0.34]; }
                }
                for k in 0..3 { c[k] += o[k]; }
            }}
            let n = (SS * SS) as f32;
            let i = y * size + x;
            out.shadow[i] = self.sh[i] * 255;
            if a > 0.0 {
                let q = |v: f32| (v / n * 255.0).clamp(0.0, 255.0) as u32;
                let al = (a / n * 255.0) as u32;
                out.argb[i] = al << 24 | q(c[0]).min(al) << 16 | q(c[1]).min(al) << 8 | q(c[2]).min(al);
            }
        }}
    }
}

#[inline]
fn raster(a: [f32; 2], b: [f32; 2], c: [f32; 2], w: usize, mut f: impl FnMut(usize, f32, f32, f32)) {
    let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    if area.abs() < 1e-6 { return; }
    let inv = 1.0 / area;
    let lim = w as f32 - 1.0;
    let x0 = a[0].min(b[0]).min(c[0]).floor().max(0.0) as usize;
    let x1 = a[0].max(b[0]).max(c[0]).ceil().min(lim);
    let y0 = a[1].min(b[1]).min(c[1]).floor().max(0.0) as usize;
    let y1 = a[1].max(b[1]).max(c[1]).ceil().min(lim);
    if x1 < 0.0 || y1 < 0.0 { return; }
    let e = -1e-4;
    let (dvx, dqx) = ((c[1] - a[1]) * inv, -(b[1] - a[1]) * inv);
    for y in y0..=y1 as usize {
        let (px, py) = (x0 as f32 + 0.5 - a[0], y as f32 + 0.5 - a[1]);
        let mut v = (px * (c[1] - a[1]) - py * (c[0] - a[0])) * inv;
        let mut q = ((b[0] - a[0]) * py - (b[1] - a[1]) * px) * inv;
        for x in x0..=x1 as usize {
            let u = 1.0 - v - q;
            if u >= e && v >= e && q >= e { f(y * w + x, u, v, q); }
            v += dvx; q += dqx;
        }
    }
}
