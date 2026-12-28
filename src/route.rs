//! Готовые маршруты: замкнутые линии, по которым машины ездят раз за разом.
//! Линию вписываем в экран, скругляем до проходимых поворотов и заранее считаем, как её едет водитель:
//! где разгоняется, где тормозит, где и в какую сторону ставит машину боком.
use std::f32::consts::{PI, TAU};

pub const ROUTES: [&str; 10] = ["Свободно", "Круг", "Овал", "Восьмёрка", "Змейка", "Квадрат", "Цветок", "Звезда", "Трасса", "Меняются"];
pub const FREE: usize = 0;
pub const MIX: usize = 9;

/// Форма маршрута без размеров, и во сколько раз её можно растянуть под экран.
fn shape(k: usize) -> (Vec<[f32; 2]>, f32) {
    let n = 720;
    let f = |g: &dyn Fn(f32) -> [f32; 2]| (0..n).map(|i| g(i as f32 / n as f32 * TAU)).collect::<Vec<_>>();
    match k {
        1 => (f(&|t| [t.cos(), t.sin()]), 1.0),
        2 => (f(&|t| [1.9 * t.cos(), t.sin()]), 1.3),
        3 => (f(&|t| [1.75 * t.cos(), (2.0 * t).sin() * 0.85]), 1.25),
        4 => { // туда и обратно волной
            let m = 240;
            let mut v = vec![];
            let wave = |x: f32| 0.24 * (x * 2.5 * PI).sin();
            for i in 0..m { let x = -1.6 + 3.2 * i as f32 / m as f32; v.push([x, -0.62 + wave(x)]); }
            for i in 0..60 { let a = -PI / 2.0 + PI * i as f32 / 60.0; v.push([1.6 + 0.62 * a.cos(), 0.62 * a.sin() + wave(1.6)]); }
            for i in 0..m { let x = 1.6 - 3.2 * i as f32 / m as f32; v.push([x, 0.62 + wave(x)]); }
            for i in 0..60 { let a = PI / 2.0 + PI * i as f32 / 60.0; v.push([-1.6 + 0.62 * a.cos(), 0.62 * a.sin() + wave(-1.6)]); }
            (v, 1.2)
        }
        5 => (f(&|t| { let p = |v: f32| v.signum() * v.abs().powf(0.45); [1.25 * p(t.cos()), p(t.sin())] }), 1.35),
        6 => (f(&|t| { let r = 1.0 + 0.30 * (5.0 * t).cos(); [r * t.cos(), r * t.sin()] }), 1.35),
        7 => (f(&|t| { let t = t * 2.0; [t.cos() + 0.27 * (1.5 * t).cos(), t.sin() - 0.27 * (1.5 * t).sin()] }), 1.35),
        _ => { // гоночная трасса: шпильки, связка, длинная дуга
            let p = [[-1.7f32, 0.75], [-0.6, 0.85], [0.6, 0.8], [1.55, 0.85], [1.85, 0.35], [1.35, -0.02], [0.75, 0.12], [0.35, -0.25], [0.8, -0.62], [0.55, -0.92], [-0.1, -0.85], [-0.45, -0.35], [-0.95, -0.3], [-1.2, -0.75], [-1.7, -0.7], [-1.9, 0.05]];
            let m = p.len();
            let mut v = vec![];
            for i in 0..m { for j in 0..40 {
                let u = j as f32 / 40.0;
                let (a, b, c, d) = (p[(i + m - 1) % m], p[i], p[(i + 1) % m], p[(i + 2) % m]);
                v.push(std::array::from_fn(|k| 0.5 * (2.0 * b[k] + (c[k] - a[k]) * u + (2.0 * a[k] - 5.0 * b[k] + 4.0 * c[k] - d[k]) * u * u + (3.0 * b[k] - a[k] - 3.0 * c[k] + d[k]) * u * u * u)));
            }}
            (v, 1.25)
        }
    }
}

/// Вписать форму в прямоугольник w на h с центром в нуле.
fn fit(k: usize, w: f32, h: f32) -> Vec<[f32; 2]> {
    let (mut p, stretch) = shape(k);
    let (mut a, mut b) = ([f32::MAX; 2], [f32::MIN; 2]);
    for q in &p { for k in 0..2 { a[k] = a[k].min(q[k]); b[k] = b[k].max(q[k]); } }
    let (sx, sy) = (w / (b[0] - a[0]), h / (b[1] - a[1]));
    let m = sx.min(sy);
    let (sx, sy) = (sx.min(m * stretch), sy.min(m * stretch));
    for q in &mut p { *q = [(q[0] - (a[0] + b[0]) / 2.0) * sx, (q[1] - (a[1] + b[1]) / 2.0) * sy]; }
    p
}

/// Линия для рисования в окне настроек.
pub fn preview(k: usize, w: f32, h: f32) -> Vec<[f32; 2]> { fit(k, w, h) }

fn resample(p: &[[f32; 2]], step: f32) -> Vec<[f32; 2]> {
    let n = p.len();
    let mut acc = vec![0.0f32];
    for i in 0..n { let (a, b) = (p[i], p[(i + 1) % n]); acc.push(acc[i] + (b[0] - a[0]).hypot(b[1] - a[1])); }
    let len = acc[n];
    let m = ((len / step) as usize).max(24);
    let mut j = 0;
    (0..m).map(|i| {
        let d = len * i as f32 / m as f32;
        while j + 1 < n && acc[j + 1] < d { j += 1; }
        let u = (d - acc[j]) / (acc[j + 1] - acc[j]).max(1e-6);
        let (a, b) = (p[j], p[(j + 1) % n]);
        [a[0] + (b[0] - a[0]) * u, a[1] + (b[1] - a[1]) * u]
    }).collect()
}

fn wrap(a: f32) -> f32 { (a + PI).rem_euclid(TAU) - PI }

#[derive(Clone, Copy, Debug)]
pub struct Point { pub x: f32, pub y: f32, pub phi: f32, pub v: f32, pub omega: f32, pub beta: f32 }

/// Маршрут, расписанный по времени: где машина в каждую 1/60 секунды круга.
pub struct Route { pts: Vec<Point>, pub period: f32 }
const DT: f32 = 1.0 / 60.0;

impl Route {
    /// s — половина длины машины; w, h — свободное место.
    pub fn new(k: usize, center: [f32; 2], w: f32, h: f32, s: f32) -> Route {
        let ds = 0.15 * s;
        let mut p = resample(&fit(k, w, h), ds);
        let kappa = |p: &[[f32; 2]]| -> Vec<f32> {
            let n = p.len();
            (0..n).map(|i| {
                let (a, b, c) = (p[(i + n - 3) % n], p[i], p[(i + 3) % n]);
                let (h1, h2) = ((b[1] - a[1]).atan2(b[0] - a[0]), (c[1] - b[1]).atan2(c[0] - b[0]));
                wrap(h2 - h1) / (((b[0] - a[0]).hypot(b[1] - a[1]) + (c[0] - b[0]).hypot(c[1] - b[1])) / 2.0).max(1e-3)
            }).collect()
        };
        // углы, в которые машина не впишется, скругляем
        for _ in 0..600 {
            let c = kappa(&p);
            let n = p.len();
            let bad: Vec<bool> = (0..n).map(|i| c[i].abs() * s > 1.0 / 1.75).collect();
            if !bad.iter().any(|b| *b) { break; }
            for _ in 0..4 { p = (0..n).map(|i| {
                if !(0..13).any(|j| bad[(i + n + j - 6) % n]) { return p[i]; }
                let (a, b) = (p[(i + n - 1) % n], p[(i + 1) % n]);
                [p[i][0] * 0.5 + (a[0] + b[0]) * 0.25, p[i][1] * 0.5 + (a[1] + b[1]) * 0.25]
            }).collect(); }
            p = resample(&p, ds);
        }
        // места совсем мало, и линия схлопнулась: остаётся круг
        if p.len() < 80 && k != 1 { return Route::new(1, center, w, h, s); }
        let n = p.len();
        let c = kappa(&p);
        let step = { let mut l = 0.0; for i in 0..n { let (a, b) = (p[i], p[(i + 1) % n]); l += (b[0] - a[0]).hypot(b[1] - a[1]); } l / n as f32 };
        // скорость: в поворотах по сцеплению, между ними разгон и торможение
        let mut v: Vec<f32> = c.iter().map(|k| (8.5 * s / k.abs().max(1e-5)).sqrt().min(6.6 * s)).collect();
        let a2 = 2.0 * 5.0 * s * step;
        for _ in 0..2 {
            for i in 0..n { let j = (i + 1) % n; v[j] = v[j].min((v[i] * v[i] + a2).sqrt()); }
            for i in (0..n).rev() { let j = (i + 1) % n; v[i] = v[i].min((v[j] * v[j] + a2).sqrt()); }
        }
        let phi: Vec<f32> = (0..n).map(|i| { let (a, b) = (p[(i + n - 1) % n], p[(i + 1) % n]); (b[1] - a[1]).atan2(b[0] - a[0]) }).collect();
        let mut t = vec![0.0f32];
        for i in 0..n { t.push(t[i] + 2.0 * step / (v[i] + v[(i + 1) % n])); }
        let period = t[n];
        // пересчитать на равные доли секунды
        let m = ((period / DT) as usize).max(30);
        let mut j = 0;
        let mut pts: Vec<Point> = (0..m).map(|i| {
            let q = period * i as f32 / m as f32;
            while j + 1 < n && t[j + 1] < q { j += 1; }
            let u = (q - t[j]) / (t[j + 1] - t[j]).max(1e-6);
            let k = (j + 1) % n;
            let l = |a: f32, b: f32| a + (b - a) * u;
            let (vv, kk) = (l(v[j], v[k]), l(c[j], c[k]));
            Point { x: center[0] + l(p[j][0], p[k][0]), y: center[1] + l(p[j][1], p[k][1]), phi: phi[j] + wrap(phi[k] - phi[j]) * u, v: vv, omega: kk * vv, beta: 1.05 * (kk * s * 6.5).tanh() }
        }).collect();
        // угол набирается не мгновенно: сглаживаем по времени
        for _ in 0..3 {
            let b: Vec<f32> = pts.iter().map(|p| p.beta).collect();
            let r = 9i32;
            for i in 0..m { pts[i].beta = (-r..=r).map(|d| b[(i as i32 + d).rem_euclid(m as i32) as usize]).sum::<f32>() / (2 * r + 1) as f32; }
        }
        Route { pts, period }
    }

    pub fn at(&self, t: f32) -> Point {
        let n = self.pts.len();
        let q = (t / self.period).rem_euclid(1.0) * n as f32;
        let (i, u) = (q as usize % n, q.fract());
        let (a, b) = (self.pts[i], self.pts[(i + 1) % n]);
        let l = |x: f32, y: f32| x + (y - x) * u;
        Point { x: l(a.x, b.x), y: l(a.y, b.y), phi: a.phi + wrap(b.phi - a.phi) * u, v: l(a.v, b.v), omega: l(a.omega, b.omega), beta: l(a.beta, b.beta) }
    }

    /// Как близко сойдутся n машин, едущих с отставанием gap секунд друг от друга, за весь круг.
    fn clearance(&self, n: usize, gap: f32) -> f32 {
        let m = (self.period / 0.08) as usize;
        let mut best = f32::MAX;
        for i in 0..m {
            let t = i as f32 * 0.08;
            let a = self.at(t);
            // достаточно сравнить первую со всеми: остальные пары повторяют это позже
            for k in 1..n { let b = self.at(t - gap * k as f32); best = best.min((a.x - b.x).hypot(a.y - b.y)); }
        }
        best
    }

    /// Отставание для паровозика: поближе, но без столкновений на перекрёстках.
    pub fn close_gap(&self, n: usize, s: f32, spacing: f32) -> f32 {
        let mean = self.pts.iter().map(|p| p.v).sum::<f32>() / self.pts.len() as f32;
        self.search(n, s * 2.2 * spacing.max(0.9), (0..40).map(|i| 2.4 * s * spacing / mean * (1.0 + 0.05 * i as f32)))
    }
    /// Отставание, при котором машины растянуты по всему маршруту.
    pub fn even_gap(&self, n: usize, s: f32) -> f32 { self.search(n, s * 3.0, (0..45).map(|i| self.period / n as f32 * (1.0 - 0.015 * i as f32))) }
    fn search(&self, n: usize, need: f32, tries: impl Iterator<Item = f32>) -> f32 {
        if n < 2 { return 0.0; }
        let mut best = (0.0, self.period / n as f32);
        for g in tries {
            if g * n as f32 > self.period * 1.001 { continue; }
            let c = self.clearance(n, g);
            if c >= need { return g; }
            if c > best.0 { best = (c, g); }
        }
        best.1
    }
}
