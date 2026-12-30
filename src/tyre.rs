//! Новое ручное управление: шины с пределом сцепления плюс помощь на руле.
//! Перенос класса TyreCar из web/physics.js, числа совпадают до погрешности f64.
//! Длины в полудлинах машины (s), секунды, радианы. x вправо, y вниз: плюс у руля и углов — вправо.

fn lag(dt: f64, tau: f64) -> f64 { 1.0 - (-dt / tau).exp() }
pub fn wrap(a: f64) -> f64 { (a + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI }
fn sign(v: f64) -> f64 { if v > 0.0 { 1.0 } else if v < 0.0 { -1.0 } else { 0.0 } }

/// Ползунки со страницы, имена те же, что в «Скопировать числа» (maxSteer = max_steer, steerSpeed = steer_speed).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TyreTune {
    pub grip: f64,        // сцепление
    pub rear: f64,        // задние относительно передних
    pub power: f64,       // мощность
    pub top: f64,         // предел скорости, s/с
    pub max_steer: f64,   // выворот колёс, градусы
    pub steer_speed: f64, // скорость руля, рад/с
    pub assist: f64,      // помощь контррулём
    pub hold: f64,        // удержание угла
    pub angle: f64,       // угол на полном руле, градусы
    pub keep: f64,        // сохранение хода
    pub hand: f64,        // доля сцепления задних на ручнике
    pub pull: f64,        // мышкой: сила руки
    pub toy: f64,         // мышкой: цепкость задних колёс
}
impl TyreTune {
    /// Основной набор: числа владельца со страницы, 30.12.2026.
    pub const BASE: TyreTune = TyreTune { grip: 9.0, rear: 0.96, power: 9.5, top: 18.0, max_steer: 43.0, steer_speed: 6.5, assist: 0.5, hold: 0.8, angle: 45.0, keep: 1.1, hand: 0.3, pull: 1.8, toy: 0.35 };
    /// Заводские числа страницы, от них отсчитаны «Проще» и «Жёстче». pull и toy, как и на странице, общие для всех наборов.
    pub const PLANT: TyreTune = TyreTune { grip: 8.4, rear: 0.96, power: 8.0, top: 11.5, max_steer: 36.0, steer_speed: 4.5, assist: 0.7, hold: 0.6, angle: 45.0, keep: 0.9, hand: 0.35, pull: Self::BASE.pull, toy: Self::BASE.toy };
    pub const EASY: TyreTune = TyreTune { assist: 0.9, hold: 0.9, steer_speed: 5.5, grip: 9.0, keep: 1.1, ..Self::PLANT };
    pub const HARD: TyreTune = TyreTune { assist: 0.35, hold: 0.15, steer_speed: 4.0, keep: 0.6, power: 8.5, ..Self::PLANT };
}
impl Default for TyreTune { fn default() -> Self { Self::BASE } }

/// drag: точка (в тех же координатах, что x и y), к которой машину тянут за нос мышкой, как игрушечную.
/// steer: -1..1 БЕЗ предварительного сглаживания, руль плавно крутит сама модель.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Input { pub gas: f64, pub brake: f64, pub steer: f64, pub hand: bool, pub drag: Option<[f64; 2]> }

#[derive(Clone, Copy, Debug)]
pub struct TyreCar {
    pub tune: TyreTune,
    pub x: f64, pub y: f64, pub th: f64,  // место и куда смотрит нос
    pub vx: f64, pub vy: f64, pub w: f64, // скорость вперёд и вправо в осях машины, вращение кузова
    pub wheels: f64,                      // поворот передних колёс, для картинки
    pub gas: f64, pub brake: f64,
    pub slip: f64,                        // 0..1, насколько скользят задние: дым и следы
}
impl TyreCar {
    pub fn new(tune: TyreTune) -> Self { TyreCar { tune, x: 0.0, y: 0.0, th: 0.0, vx: 0.0, vy: 0.0, w: 0.0, wheels: 0.0, gas: 0.0, brake: 0.0, slip: 0.0 } }
    pub fn reset(&mut self, x: f64, y: f64, th: f64) { *self = TyreCar { x, y, th, ..TyreCar::new(self.tune) }; }
    pub fn speed(&self) -> f64 { self.vx.hypot(self.vy) }
    /// Куда машина на самом деле летит.
    pub fn course(&self) -> f64 { self.th + self.vy.atan2(self.vx) }
    /// Угол заноса, плюс — занос в правом повороте.
    pub fn angle(&self) -> f64 { if self.vx > -0.5 && self.speed() > 1.0 { -self.vy.atan2(self.vx.max(0.01)) } else { 0.0 } }

    /// Внутри считает не реже 240 раз в секунду: на крупном шаге шины дрожат.
    pub fn step(&mut self, dt: f64, inp: &Input) {
        let n = (dt * 240.0 - 1e-9).ceil().max(1.0) as usize;
        for _ in 0..n { self.sub(dt / n as f64, inp); }
    }

    fn sub(&mut self, dt: f64, inp: &Input) {
        const A: f64 = 0.58; const B: f64 = 0.58; const INERTIA: f64 = 0.32; const STIFF: f64 = 8.0; const SHAPE: f64 = 1.3;
        let p = self.tune;
        let (mut vx, mut vy, mut w) = (self.vx, self.vy, self.w);
        let (v, fwd) = (vx.hypot(vy), vx > 0.3);
        self.gas += (inp.gas - self.gas) * lag(dt, 0.07);
        self.brake += (inp.brake - self.brake) * lag(dt, 0.06);
        let beta = vy.atan2(vx.abs().max(1.0)); // куда едем относительно носа

        // руль: ввод игрока плюс подруливание туда, куда машина на самом деле летит
        let max = p.max_steer.to_radians();
        let moving = if fwd { ((v - 1.5) / 2.0).clamp(0.0, 1.0) } else { 0.0 };
        let goal = (inp.steer * max * (1.0 - 0.3 * (v / 12.0).clamp(0.0, 1.0)) + p.assist * beta * moving).clamp(-max, max);
        // рука: тянут за нос, колёса сами смотрят за рукой
        const NOSE: f64 = 0.75;
        let pull = inp.drag.map(|m| {
            let (n0, c0) = self.th.sin_cos();
            let (dx, dy) = (m[0] - self.x - c0 * NOSE, m[1] - self.y - n0 * NOSE);
            let (hx, hy) = (dx * c0 + dy * n0, dy * c0 - dx * n0);
            (hx, hy, hx.hypot(hy))
        });
        let rate = p.steer_speed * if inp.steer == 0.0 { 1.4 } else { 1.0 };
        if let Some((hx, hy, hd)) = pull {
            let to = if hd > 0.35 { hy.atan2(hx.max(0.2)).clamp(-0.8, 0.8) } else { 0.0 };
            self.wheels += (to - self.wheels).clamp(-10.0 * dt, 10.0 * dt);
        } else { self.wheels += (goal - self.wheels).clamp(-rate * dt, rate * dt); }
        let d = self.wheels;

        // продольные силы: задний привод, тормоза, ручник
        let (cap_f, cap_r) = (p.grip / 2.0, p.grip / 2.0 * p.rear * if pull.is_some() { p.toy } else { 1.0 });
        let drive = if vx < -0.2 { self.gas * 9.0 } else { self.gas * p.power * (1.0 - vx / p.top).max(0.0) };
        let (mut fr, mut ff) = (drive.min(cap_r * 1.6), 0.0);
        if vx > 0.2 { ff -= self.brake * cap_f; fr -= self.brake * cap_r * 0.6; } else { fr -= self.brake * 5.0 * (1.0 + vx / 4.0).max(0.0); }
        if inp.hand { fr = -sign(vx) * vx.abs().min(1.0) * cap_r * 0.3; }

        // боковые: сила растёт с углом увода, доходит до предела и немного падает
        let den = vx.abs().max(1.0);
        let side = |a: f64| (SHAPE * (STIFF * a).atan()).sin();
        let af = (vy + A * w).atan2(den) - d * if vx < 0.0 { -1.0 } else { 1.0 };
        let ar = (vy - B * w).atan2(den);
        let yf = -cap_f * side(af) * (1.0 - (ff / cap_f).powi(2)).max(0.2).sqrt();
        // газ и ручник отнимают у задних колёс боковое сцепление: этим и управляется угол
        let yr = -cap_r * side(ar) * if inp.hand { p.hand } else { (1.0 - (fr / cap_r).powi(2)).max(0.36).sqrt() };

        let (sd, cd) = d.sin_cos();
        vx += (fr + ff * cd - yf * sd + w * vy - vx * 0.06) * dt;
        vy += (yf * cd + ff * sd + yr - w * vx) * dt;
        w += ((A * (yf * cd + ff * sd) - B * yr) / INERTIA - w * 0.9) * dt;

        if let Some((hx, hy, hd)) = pull { // чем дальше рука, тем быстрее тянет; у самой руки машина останавливается
            let want = if hd > 0.15 { (hd * p.pull).min(12.5) / hd } else { 0.0 };
            let (mut fx, mut fy) = ((hx * want - vx) * 9.0, (hy * want - vy - NOSE * w) * 9.0);
            let f = fx.hypot(fy);
            let k = (7.0 * p.pull / if f == 0.0 { 1.0 } else { f }).min(1.0);
            fx *= k; fy *= k;
            vx += fx * dt; vy += fy * dt; w += (NOSE * fy / INERTIA - w * 2.5) * dt;
        } else if fwd && v > 1.5 {
            // удержание угла: в заносе кузов мягко тянется к углу, который игрок просит рулём
            let (angle, ask) = (-beta, inp.steer * p.angle.to_radians());
            let slide = ((angle.abs() - 0.14) / 0.2).clamp(0.0, 1.0) * ((v - 2.8) / 1.6).clamp(0.0, 1.0);
            let course_rate = (yf * cd + yr) * beta.cos() / v; // как быстро поворачивает сама траектория
            w += p.hold * slide * (26.0 * (ask - angle).clamp(-0.7, 0.7) - 9.0 * (w - course_rate)) * dt;
            // сохранение хода: часть скорости, съеденной скольжением, возвращается, пока жмём газ
            let back = p.keep * self.gas * (yr * beta.sin()).abs() * (1.0 - v / p.top).max(0.0);
            vx += back * vx / v * dt; vy += back * vy / v * dt;
        }
        // почти стоим: формула шин тут дрожит, поэтому катимся просто за колёсами
        let slow = 1.0 - ((v - 0.6) / 1.4).clamp(0.0, 1.0);
        if slow > 0.0 { let k = slow * lag(dt, 0.05); w += (vx * d.tan() / (A + B) - w) * k; vy += (B * w - vy) * k; }
        if pull.is_none() && inp.gas == 0.0 && inp.brake == 0.0 { vx -= vx * 0.35 * dt; if vx.hypot(vy) < 0.12 { vx = 0.0; vy = 0.0; w = 0.0; } }

        self.th = wrap(self.th + w * dt);
        let (n, c) = self.th.sin_cos();
        self.x += (vx * c - vy * n) * dt; self.y += (vx * n + vy * c) * dt;
        (self.vx, self.vy, self.w) = (vx, vy, w);
        let spinning = ((self.gas * p.power / cap_r - 1.2) * 1.2).clamp(0.0, 1.0) * (1.0 - vx / 5.0).clamp(0.0, 1.0) * 0.7;
        self.slip = (((ar.abs() - 0.2) / 0.35).clamp(0.0, 1.0) * (v / 3.0).clamp(0.0, 1.0)).max(spinning).max(if inp.hand && v > 2.0 { 0.7 } else { 0.0 });
    }

    /// Удар о край: hx — стена слева или справа, hy — сверху или снизу. Координаты поправляет вызывающий.
    pub fn hit(&mut self, hx: bool, hy: bool) {
        let (n, c) = self.th.sin_cos();
        let (mut x, mut y) = (self.vx * c - self.vy * n, self.vx * n + self.vy * c);
        if hx { x *= -0.15; } if hy { y *= -0.15; }
        self.vx = x * c + y * n; self.vy = y * c - x * n; self.w *= 0.9;
    }
}
