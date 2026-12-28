//! Очки в дрифт-гонке: счёт, множитель и угол заноса. Цифры свои, из прямых штрихов, поэтому шрифты системы не нужны.
use crate::scene::{over, premul, Band, IRect};
use crate::sim::{Rect, Sim};

const SLIDE: f32 = 0.24;    // с какого угла занос приносит очки, радиан
const MOVING: f32 = 3.4;    // и с какой скорости, полудлин в секунду
const CALM: f32 = 0.7;      // столько можно ехать прямо, не потеряв серию
const LEVEL: f32 = 150.0;   // очков серии на следующую ступень множителя
const TOP: u32 = 5;         // больше множитель не растёт
const POP: f32 = 1.3;       // сколько секунд всплывает надпись у машины

const WHITE: [f32; 3] = [255.0, 255.0, 255.0];
const RED: [f32; 3] = [255.0, 62.0, 40.0];

/// Счёт ведущей машины.
#[derive(Default)]
pub struct Score {
    pub on: bool,
    bank: f64, run: f32, mult: u32, calm: f32,
    shown: f64, angle: f32,         // то, что на экране: догоняет настоящее плавно
    pops: Vec<(i32, f32)>,          // засчитано (или потеряно, если меньше нуля) и сколько секунд назад
    area: [f32; 3], car: [f32; 3],  // середина экрана, верх и высота; место машины на экране и её размер
}

impl Score {
    pub fn total(&self) -> f64 { self.bank + (self.run * self.mult as f32) as f64 }

    /// Кадр. off: машина за дорогой.
    pub fn step(&mut self, c: &Sim, off: bool, area: Rect, dt: f32) {
        if !self.on { if self.mult > 0 { *self = Score::default(); } return; }
        self.mult = self.mult.max(1);
        let (v, slip) = (c.v / c.scale, c.beta.abs());
        let gain = (self.run * self.mult as f32).round() as i32;
        if off {
            if gain > 40 { self.pops.push((-gain, 0.0)); }
            (self.run, self.mult, self.calm) = (0.0, 1, 0.0);
        } else if slip > SLIDE && v > MOVING {
            self.run += slip * v * 19.0 * dt;
            self.mult = (1 + (self.run / LEVEL) as u32).min(TOP);
            self.calm = 0.0;
        } else if self.run > 0.0 {
            self.calm += dt;
            if self.calm > CALM {
                if gain > 20 { self.bank += gain as f64; self.pops.push((gain, 0.0)); }
                (self.run, self.mult, self.calm) = (0.0, 1, 0.0);
            }
        }
        self.shown += (self.total() - self.shown) * (1.0 - (-dt / 0.12).exp()) as f64;
        self.angle += (slip.to_degrees() - self.angle) * (1.0 - (-dt / 0.10).exp());
        for p in &mut self.pops { p.1 += dt; }
        self.pops.retain(|p| p.1 < POP);
        self.area = [(area.x0 + area.x1) * 0.5, area.y0, area.y1 - area.y0];
        self.car = [c.x, c.y * c.ky, c.scale];
    }

    /// Все надписи кадра: счёт сверху, под ним множитель и угол, у машины всплывают очки за серию.
    fn lines(&self) -> Vec<Line> {
        if !self.on || self.mult == 0 { return vec![]; }
        let [cx, top, tall] = self.area;
        let h = (tall * 0.042).clamp(26.0, 90.0);
        let y = top + h * 0.75;
        let hot = (self.mult - 1) as f32 / (TOP - 1) as f32;
        let mut v = vec![Line::new(group(self.shown.round() as i64), cx, y, h, WHITE, 1.0)];
        // у множителя и угла места постоянные, чтобы строка не дёргалась
        let (k, y) = (h * 0.70, y + h * 1.45);
        v.push(Line::new(format!("×{}", self.mult), cx - k * 1.35, y, k, std::array::from_fn(|q| WHITE[q] + (RED[q] - WHITE[q]) * hot), 1.0));
        v.push(Line::new(format!("{}°", self.angle.round() as i32), cx + k * 1.35, y, k, WHITE, 1.0));
        for (n, t) in &self.pops {
            let k = (self.car[2] * 0.42).clamp(18.0, 44.0);
            let (text, color) = if *n < 0 { (format!("-{}", group(-*n as i64)), RED) } else { (format!("+{}", group(*n as i64)), WHITE) };
            // у верхнего края надпись не уходит за экран
            let y = (self.car[1] - self.car[2] * 1.5 - k - t * self.car[2] * 0.7).max(top + 4.0);
            v.push(Line::new(text, self.car[0], y, k, color, ((POP - t) / 0.5).min(1.0)));
        }
        v
    }

    /// Прямоугольники, которые надписи займут на экране.
    pub fn bounds(&self, mut mark: impl FnMut(f32, f32, f32, f32)) {
        for l in self.lines() { let r = l.rect(); mark(r.x0 as f32, r.y0 as f32, r.x1 as f32, r.y1 as f32); }
    }
    pub fn draw(&self, b: &mut Band) { for l in self.lines() { l.draw(b); } }
}

/// Число с пробелами между тысячами.
fn group(n: i64) -> String {
    let s = n.to_string();
    let mut o = String::new();
    for (i, c) in s.chars().enumerate() { if i > 0 && (s.len() - i) % 3 == 0 { o.push(' '); } o.push(c); }
    o
}

const W: f32 = 0.54;        // ширина цифры при высоте 1
const GAP: f32 = 0.24;
const PEN: f32 = 0.072;     // половина толщины штриха
const RIM: f32 = 0.062;     // тёмная обводка, чтобы читалось и на белом окне
const SHADE: f32 = 0.36;    // мягкая тень вокруг, чтобы цифры не терялись на полосах дороги
const SLANT: f32 = 0.16;

/// Ломаные знака: рубленые углы, как на гоночных номерах.
fn strokes(c: char) -> (f32, &'static [&'static [[f32; 2]]]) {
    match c {
        '0' => (W, &[&[[0.14, 0.0], [0.40, 0.0], [0.54, 0.14], [0.54, 0.86], [0.40, 1.0], [0.14, 1.0], [0.0, 0.86], [0.0, 0.14], [0.14, 0.0]]]),
        '1' => (W, &[&[[0.10, 0.18], [0.32, 0.0], [0.32, 1.0]]]),
        '2' => (W, &[&[[0.0, 0.14], [0.14, 0.0], [0.40, 0.0], [0.54, 0.14], [0.54, 0.38], [0.0, 0.86], [0.0, 1.0], [0.54, 1.0]]]),
        '3' => (W, &[&[[0.0, 0.14], [0.14, 0.0], [0.40, 0.0], [0.54, 0.14], [0.54, 0.36], [0.42, 0.48], [0.18, 0.48]], &[[0.42, 0.48], [0.54, 0.60], [0.54, 0.86], [0.40, 1.0], [0.14, 1.0], [0.0, 0.86]]]),
        '4' => (W, &[&[[0.34, 0.0], [0.0, 0.68], [0.54, 0.68]], &[[0.40, 0.40], [0.40, 1.0]]]),
        '5' => (W, &[&[[0.52, 0.0], [0.04, 0.0], [0.0, 0.43], [0.40, 0.43], [0.54, 0.57], [0.54, 0.86], [0.40, 1.0], [0.14, 1.0], [0.0, 0.86]]]),
        '6' => (W, &[&[[0.54, 0.14], [0.40, 0.0], [0.14, 0.0], [0.0, 0.14], [0.0, 0.86], [0.14, 1.0], [0.40, 1.0], [0.54, 0.86], [0.54, 0.60], [0.40, 0.46], [0.0, 0.46]]]),
        '7' => (W, &[&[[0.0, 0.0], [0.54, 0.0], [0.54, 0.12], [0.18, 1.0]]]),
        '8' => (W, &[&[[0.12, 0.48], [0.0, 0.36], [0.0, 0.14], [0.14, 0.0], [0.40, 0.0], [0.54, 0.14], [0.54, 0.36], [0.42, 0.48], [0.12, 0.48], [0.0, 0.60], [0.0, 0.86], [0.14, 1.0], [0.40, 1.0], [0.54, 0.86], [0.54, 0.60], [0.42, 0.48]]]),
        '9' => (W, &[&[[0.0, 0.86], [0.14, 1.0], [0.40, 1.0], [0.54, 0.86], [0.54, 0.14], [0.40, 0.0], [0.14, 0.0], [0.0, 0.14], [0.0, 0.40], [0.14, 0.54], [0.54, 0.54]]]),
        '×' => (0.44, &[&[[0.0, 0.42], [0.44, 0.86]], &[[0.44, 0.42], [0.0, 0.86]]]),
        '°' => (0.22, &[&[[0.07, 0.0], [0.15, 0.0], [0.22, 0.07], [0.22, 0.15], [0.15, 0.22], [0.07, 0.22], [0.0, 0.15], [0.0, 0.07], [0.07, 0.0]]]),
        '+' => (0.44, &[&[[0.0, 0.56], [0.44, 0.56]], &[[0.22, 0.34], [0.22, 0.78]]]),
        '-' => (0.36, &[&[[0.0, 0.56], [0.36, 0.56]]]),
        _ => (0.04, &[]),
    }
}

/// Строка: x посередине, y сверху, h высота цифр.
struct Line { text: String, x: f32, y: f32, h: f32, color: [f32; 3], alpha: f32 }
impl Line {
    fn new(text: String, mid: f32, y: f32, h: f32, color: [f32; 3], alpha: f32) -> Line {
        let wide: f32 = text.chars().map(|c| strokes(c).0 + GAP).sum::<f32>() - GAP;
        Line { text, x: mid - wide * h * 0.5, y, h, color, alpha }
    }
    fn rect(&self) -> IRect {
        let wide: f32 = self.text.chars().map(|c| strokes(c).0 + GAP).sum();
        let m = (PEN + SHADE) * self.h + 2.0;
        let mut r = IRect::EMPTY;
        r.add(self.x - m - SLANT * self.h, self.y - m, self.x + wide * self.h + m + SLANT * self.h, self.y + self.h + m);
        r
    }
    fn draw(&self, b: &mut Band) {
        let (h, all) = (self.h, b.clip(self.rect()));
        if all.is_empty() { return; }
        // сначала тени всех знаков, потом сами знаки: тень соседа не ложится на цифру
        for shade in [true, false] {
            let m = (PEN + if shade { SHADE } else { RIM }) * h + 1.0;
            let mut left = self.x;
            for c in self.text.chars() {
                let (wide, lines) = strokes(c);
                // отрезки сразу в пикселях, с наклоном вокруг середины строки
                let at = |p: [f32; 2]| [left + (p[0] + SLANT * (0.5 - p[1])) * h, self.y + p[1] * h];
                let segs: Vec<[f32; 4]> = lines.iter().flat_map(|l| l.windows(2)).map(|q| { let (a, z) = (at(q[0]), at(q[1])); [a[0], a[1], z[0] - a[0], z[1] - a[1]] }).collect();
                let mut r = IRect::EMPTY;
                for s in &segs { r.add(s[0].min(s[0] + s[2]) - m, s[1].min(s[1] + s[3]) - m, s[0].max(s[0] + s[2]) + m, s[1].max(s[1] + s[3]) + m); }
                left += (wide + GAP) * h;
                if segs.is_empty() { continue; }
                let q = b.clip(r);
                for y in q.y0..q.y1 {
                    for (i, d) in b.row(y, q.x0, q.x1).iter_mut().enumerate() {
                        let (px, py) = ((q.x0 + i as i32) as f32 + 0.5, y as f32 + 0.5);
                        let near = segs.iter().map(|s| {
                            let (x, y) = (px - s[0], py - s[1]);
                            let u = ((x * s[2] + y * s[3]) / (s[2] * s[2] + s[3] * s[3])).clamp(0.0, 1.0);
                            (x - s[2] * u).powi(2) + (y - s[3] * u).powi(2)
                        }).fold(f32::MAX, f32::min).sqrt();
                        if shade {
                            let u = (1.0 - (near / h - PEN) / SHADE).clamp(0.0, 1.0);
                            let a = (0.50 * u * u * self.alpha * 255.0) as u32;
                            if a > 0 { over(d, premul([11, 13, 17], a)); }
                            continue;
                        }
                        let rim = ((PEN + RIM) * h + 0.5 - near).clamp(0.0, 1.0) * 0.72 * self.alpha;
                        if rim <= 0.0 { continue; }
                        over(d, premul([11, 13, 17], (rim * 255.0) as u32));
                        let ink = (PEN * h + 0.5 - near).clamp(0.0, 1.0) * self.alpha;
                        if ink > 0.0 { over(d, premul(self.color.map(|v| v as u32), (ink * 255.0) as u32)); }
                    }
                }
            }
        }
    }
}
