//! Мини-игра «Дрифт-трасса» поверх рабочего стола. Дорога бесконечная, но видна только лента рядом с машиной:
//! впереди она проступает, позади тает. Экран едет за машиной, поэтому сама машина далеко не уезжает.
//! Правила, очки и генератор живут в course.rs, здесь место на экране, камера и рисунок.
use crate::course::{Event, Mark, Records, Road, Run, DS, LEVELS};
use crate::scene::{over, Band, IRect};
use crate::sim::{Hands, Rect, Sim};
use crate::tyre::{Input, TyreCar, TyreTune};

const AHEAD: f64 = 38.0; // сколько дороги видно впереди и позади, полудлин
const BACK: f64 = 15.0;
const START: f64 = 5.0;  // машина стоит чуть дальше начала дороги
const FLAG: f64 = 9.0;   // стартовая клетка

struct Skid { a: [f64; 2], b: [f64; 2], w: f64, dark: f64, i: i64 }

pub struct Game {
    pub level: usize, pub seed: u32, pub road: Road, pub run: Run, pub started: bool,
    pub s: f32, ky: f32, place: [f32; 4], mid: [f64; 2], // полудлина в точках, наклон камеры, середина места на экране (в координатах земли)
    cam: [f64; 2], pos: f64, shown: f64, skids: Vec<Skid>, glow: f64,
}

/// Размер машины на трассе: дороге нужно место, поэтому машина меньше обычной.
pub fn scale(r: Rect, size: f32) -> f32 { ((r.x1 - r.x0) * (r.y1 - r.y0)).max(1.0).sqrt() / 44.0 * size.clamp(0.7, 1.4) }
fn smooth(u: f64) -> f64 { let u = u.clamp(0.0, 1.0); u * u * (3.0 - 2.0 * u) }
fn lag(dt: f64, t: f64) -> f64 { 1.0 - (-dt / t).exp() }

impl Game {
    /// place: где на экране играем. car: машина, она сразу встаёт на старт.
    pub fn new(level: usize, seed: u32, place: Rect, car: &mut Sim) -> Game {
        let level = level.min(LEVELS.len() - 1);
        let mut g = Game {
            level, seed, road: Road::new(LEVELS[level], seed, TyreTune::BASE), run: Run::default(), started: false,
            s: car.scale, ky: car.ky, place: [place.x0, place.y0, place.x1, place.y1], mid: [((place.x0 + place.x1) / 2.0) as f64, ((place.y0 + place.y1) / 2.0 / car.ky) as f64],
            cam: [0.0; 2], pos: START / DS, shown: 0.0, skids: vec![], glow: 0.0,
        };
        // краёв экрана на трассе нет: за дорогой следят правила
        car.set_screen(vec![Rect { x0: -1e6, y0: -1e6, x1: 1e6, y1: 1e6 }], [0.0; 2]);
        let mut c = TyreCar::new(TyreTune::BASE);
        c.reset(START, 0.0, 0.0);
        g.run.i = (START / DS) as i64;
        g.cam = g.aim(&c);
        g.put(car, &c, true);
        g
    }
    fn origin(&self) -> [f64; 2] { [self.mid[0] - self.cam[0] * self.s as f64, self.mid[1] - self.cam[1] * self.s as f64] }
    fn put(&self, car: &mut Sim, c: &TyreCar, jump: bool) {
        let o = self.origin();
        car.set_tyres(c, [(o[0] + c.x * self.s as f64) as f32, (o[1] + c.y * self.s as f64) as f32], jump);
    }
    /// Камера смотрит между машиной и дорогой впереди.
    fn aim(&self, c: &TyreCar) -> [f64; 2] { let p = self.road.at(self.run.i + 24); [(c.x + p.x) / 2.0, (c.y + p.y) / 2.0] }

    /// Звать сразу после шага машины, с тем же вводом.
    pub fn step(&mut self, dt: f32, h: &Hands, car: &mut Sim) -> Option<Event> {
        let (dt, s, o) = (dt as f64, self.s as f64, self.origin());
        let mut c = car.tyres();
        (c.x, c.y) = ((car.x as f64 - o[0]) / s, (car.y as f64 - o[1]) / s);
        let inp = Input { gas: h.gas as f64, brake: h.brake as f64, steer: h.steer as f64, hand: h.hand, drag: h.drag.map(|m| m.map(|v| v as f64)) };
        for k in std::mem::take(&mut car.skids) {
            let at = |p: [f32; 2]| [(p[0] as f64 - o[0]) / s, ((p[1] / self.ky) as f64 - o[1]) / s];
            self.skids.push(Skid { a: at(k.a), b: at(k.b), w: k.w as f64 / s, dark: k.strength.min(1.0) as f64, i: self.run.i });
        }
        let was = (c.vx, c.vy);
        let ev = self.run.step(dt, &inp, &mut c, &mut self.road);
        let jump = ev == Some(Event::Returned);
        if jump || was != (c.vx, c.vy) { self.put(car, &c, jump); }
        self.started |= c.speed() > 0.6;
        // лента тянется за машиной плавно, а после возврата не прыгает
        self.pos += (self.run.i as f64 - self.pos) * lag(dt, 0.12);
        self.shown = (self.shown + dt / 0.9).min(1.0);
        self.glow += (self.run.gold as u8 as f64 - self.glow) * lag(dt, 0.07);
        let old = self.run.i - ((BACK + 6.0) / DS) as i64;
        self.skids.retain(|k| k.i > old);
        // экран едет, всё нарисованное сдвигается вместе с дорогой
        let to = self.aim(&c);
        for k in 0..2 { self.cam[k] += (to[k] - self.cam[k]) * lag(dt, 0.4); }
        let n = self.origin();
        car.slide([(n[0] - o[0]) as f32, (n[1] - o[1]) as f32]);
        ev
    }
    /// Насколько видна точка дороги с номером l.
    fn fade(&self, l: f64) -> f64 {
        let d = (l - self.pos) * DS;
        smooth((AHEAD * smooth(self.shown) - d) / 14.0) * smooth((d + BACK) / 8.0) * smooth(l * DS / 3.0)
    }
    /// Всё стоит: можно рисовать реже.
    pub fn still(&self, car: &Sim) -> bool { car.v == 0.0 && car.smoke.is_empty() && self.shown >= 1.0 && self.glow < 0.01 && (self.run.i as f64 - self.pos).abs() < 0.05 }

    /// Снимок дороги для кадра. dense: насколько она плотная, 1 как задумано.
    pub fn ribbon(&self, dense: f32) -> Ribbon {
        let (a, b) = (((self.pos - (BACK / DS)).floor() as i64).max(self.road.base), ((self.pos + AHEAD / DS).ceil() as i64).min(self.road.end() - 1));
        let (s, w) = (self.s, self.road.level.width as f32);
        let local = |x: f64, y: f64| [(x - self.cam[0]) as f32, (y - self.cam[1]) as f32];
        let mut segs: Vec<Seg> = vec![];
        for i in a + 1..=b {
            let fade = self.fade(i as f64 - 0.5) as f32;
            if fade < 0.01 { continue; }
            let (p, q) = (self.road.at(i - 1), self.road.at(i));
            let end = |p: &crate::course::Point| (local(p.x, p.y), [p.h.cos() as f32, p.h.sin() as f32]);
            let mut g = Seg { a: end(&p), b: end(&q), at: i as f32 * DS as f32, fade: [self.fade(i as f64 - 1.0) as f32, self.fade(i as f64) as f32], kerb: 0.0, bend: ((q.k.abs() * 14.0).min(1.0) * 12.0).round() as f32 / 12.0, tint: [0.94, 0.39, 0.10, 0.12], gold: None, arrow: None, flag: None };
            if let Some(t) = self.road.turns.iter().find(|t| i >= t.from - 30 && i < t.to) {
                if i >= t.from + 4 && i < t.to - 4 { g.kerb = t.dir as f32; }
                g.tint = match t.mark { Mark::New => g.tint, Mark::Good | Mark::Ace => [0.35, 0.92, 0.72, 0.16], _ => [0.05, 0.06, 0.07, 0.16] };
                if i >= t.zone.from && i < t.zone.to {
                    let live = if self.run.now.is_some_and(|n| n.id == t.id) { self.glow as f32 } else { 0.0 };
                    let (fill, edge) = match t.mark { Mark::Ace => (0.50, 0.95), Mark::New => (0.32 + 0.38 * live, 0.90), _ => (0.10, 0.30) };
                    g.gold = Some([t.zone.off as f32, t.zone.half as f32, fill, edge]);
                }
            }
            // стрелка посередине прямой, но не дальше десятка полудлин от поворота
            for (n, t) in self.road.turns.iter().enumerate() {
                let gap = if n > 0 { t.from - self.road.turns[n - 1].to } else { 99 };
                let mid = t.from - (gap / 2).min(19);
                if t.mark == Mark::New && (i - mid).abs() <= 6 { g.arrow = Some([((i - mid) as f64 * DS) as f32, t.dir as f32]); }
            }
            let f = i as f64 * DS - FLAG;
            if self.road.base == 0 && (0.0..=1.5).contains(&f) { g.flag = Some(f as f32); }
            segs.push(g);
        }
        let skids = self.skids.iter().map(|k| (local(k.a[0], k.a[1]), local(k.b[0], k.b[1]), k.w as f32, (k.dark * self.fade(k.i as f64)) as f32)).filter(|k| k.3 > 0.02).collect();
        Ribbon { segs, skids, s, ky: self.ky, mid: [self.mid[0] as f32, self.mid[1] as f32], half: w / 2.0, dense: dense.clamp(0.2, 2.0), place: self.place, soft: s * 2.6 }
    }
}

struct Seg {
    a: ([f32; 2], [f32; 2]), b: ([f32; 2], [f32; 2]), at: f32, fade: [f32; 2],
    kerb: f32, bend: f32, tint: [f32; 4],
    gold: Option<[f32; 4]>, arrow: Option<[f32; 2]>, flag: Option<f32>,
}
/// Кусок дороги, готовый к рисованию. Координаты в полудлинах от середины экрана.
pub struct Ribbon { segs: Vec<Seg>, skids: Vec<([f32; 2], [f32; 2], f32, f32)>, s: f32, ky: f32, mid: [f32; 2], half: f32, dense: f32, place: [f32; 4], soft: f32 }

/// Краска поверх краски: цвет уже умножен на непрозрачность.
#[inline] fn lay(d: &mut [f32; 4], c: [f32; 3], a: f32) { for k in 0..3 { d[k] = c[k] * a + d[k] * (1.0 - a); } d[3] = a + d[3] * (1.0 - a); }
#[inline] fn pack8(c: [f32; 4]) -> u32 { let a = (c[3] + 0.5) as u32; let p = |v: f32| ((v + 0.5) as u32).min(a); a << 24 | p(c[0]) << 16 | p(c[1]) << 8 | p(c[2]) }
/// Ослабить готовый цвет, k из 256.
#[inline] fn dim(p: u32, k: u32) -> u32 { ((p >> 8 & 0xff00ff) * k & 0xff00ff00) | ((p & 0xff00ff) * k >> 8 & 0xff00ff) }
/// То же, когда всё уже в 0..255.
#[inline] fn top(d: &mut [f32; 4], c: [f32; 3], a: f32) { let a255 = a * 255.0; for k in 0..3 { d[k] = c[k] * a255 + d[k] * (1.0 - a); } d[3] = a255 + d[3] * (1.0 - a); }
const FINE: f32 = 3.0;
/// Изогнутая стрелка, как на дорожном знаке: прямо, плавно вбок и наконечник. up: вперёд по дороге, to: в сторону поворота.
/// Возвращает, сколько полудлин до края: плюс внутри.
fn arrow(up: f32, to: f32) -> f32 {
    const HALF: f32 = 0.30; // полуширина линии
    let (up, to) = (up + 0.1, to + 0.3);
    let line = |x: f32, a: f32, b: f32, y: f32| HALF - (x - x.clamp(a, b)).hypot(y); // отрезок вдоль x от a до b
    let stem = line(up, -9.0, 0.2, to + 0.9).min(up + 2.4); // нижний конец ровный
    let bow = if up > 0.2 && to < 0.1 { HALF - ((up - 0.2).hypot(to - 0.1) - 1.0).abs() } else { -9.0 };
    let side = line(to, 0.1, 0.7, up - 1.2);
    let head = (to - 0.6).min(((2.15 - to) * 0.72 - (up - 1.2).abs()) * 0.81);
    stem.max(bow).max(side).max(head)
}
/// У края экрана лента не обрывается, а тает.
#[inline] fn edge(v: f32, a: f32, b: f32, soft: f32) -> f32 { let u = ((v - a).min(b - v) / soft).clamp(0.0, 1.0); u * u * (3.0 - 2.0 * u) }
const WHITE: [f32; 3] = [0.95, 0.96, 0.96];
const RED: [f32; 3] = [0.83, 0.19, 0.15];
const GOLD: [f32; 3] = [1.0, 0.82, 0.25];

impl Ribbon {
    /// Прямоугольник вокруг части куска между отступами l и r от середины дороги.
    fn frame(&self, g: &Seg, l: f32, r: f32) -> [f32; 4] {
        let mut q = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for (p, t) in [&g.a, &g.b] { for o in [l, r] {
            let (x, y) = (self.mid[0] + (p[0] - t[1] * o) * self.s, (self.mid[1] + (p[1] + t[0] * o) * self.s) * self.ky);
            q = [q[0].min(x), q[1].min(y), q[2].max(x), q[3].max(y)];
        } }
        [q[0] - 1.0, q[1] - 1.0, q[2] + 1.0, q[3] + 1.0]
    }
    pub fn bounds(&self, mut mark: impl FnMut(f32, f32, f32, f32)) {
        // поперёк дороги шестью частями: кусок наискосок занимает мало клеток
        let e = self.half + 0.1;
        for g in &self.segs { for k in 0..6 { let q = self.frame(g, -e + e * k as f32 / 3.0, -e + e * (k + 1) as f32 / 3.0); mark(q[0], q[1], q[2], q[3]); } }
        for (a, b, w, _) in &self.skids {
            let p = |v: &[f32; 2]| [self.mid[0] + v[0] * self.s, (self.mid[1] + v[1] * self.s) * self.ky];
            let (a, b, m) = (p(a), p(b), w * self.s + 2.0);
            mark(a[0].min(b[0]) - m, a[1].min(b[1]) - m, a[0].max(b[0]) + m, a[1].max(b[1]) + m);
        }
    }
    /// Краска поперёк куска: асфальт, оттенок поворота, золото, края. Одна строка на весь кусок, FINE отсчётов на точку экрана.
    fn paint(&self, g: &Seg, t: &mut Vec<([f32; 4], u32)>) {
        let (s, h, one) = (self.s, self.half, 1.0 / self.s);
        let line = self.dense.sqrt().min(1.0);
        let on = |d: f32| (d * s + 0.5).clamp(0.0, 1.0); // d: сколько полудлин внутрь края
        t.clear();
        for n in 0..=((h + one) * 2.0 * s * FINE) as usize {
            let off = n as f32 / (s * FINE) - h - one;
            let d = h - off.abs();
            let mut c = [0.0; 4];
            lay(&mut c, [0.44, 0.48, 0.53], (0.44 * self.dense).min(0.92)); // светлее чёрной машины: её должно быть видно и на тёмных обоях
            if g.bend > 0.0 { lay(&mut c, [g.tint[0], g.tint[1], g.tint[2]], g.tint[3] * g.bend); }
            if let Some([o, w, fill, edge]) = g.gold {
                let e = w - (off - o).abs();
                if e > -one { let a = on(e); lay(&mut c, GOLD, fill * a); lay(&mut c, GOLD, edge * line * a * (1.0 - on(e - 0.14))); }
            }
            if g.kerb == 0.0 || off * g.kerb < 0.0 { lay(&mut c, WHITE, 0.80 * line * on(0.17 - d)); }
            let k = 255.0 * on(d);
            let c = c.map(|v| v * k);
            t.push((c, pack8(c)));
        }
    }
    pub(crate) fn draw(&self, out: &mut Band) {
        let (s, h, one) = (self.s, self.half, 1.0 / self.s);
        let line = self.dense.sqrt().min(1.0);
        let on = |d: f32| (d * s + 0.5).clamp(0.0, 1.0);
        let (mut paint, mut made) = (vec![], None);
        let sides: Vec<f32> = (0..out.width()).map(|x| 256.0 * edge(x as f32, self.place[0], self.place[2], self.soft)).collect();
        for g in &self.segs {
            let q = self.frame(g, -h - 0.1, h + 0.1);
            let q = out.clip(IRect { x0: q[0] as i32, y0: q[1] as i32, x1: q[2] as i32 + 1, y1: q[3] as i32 + 1 });
            if q.is_empty() { continue; }
            let kind = (g.kerb, g.bend, g.tint, g.gold);
            if made != Some(kind) { self.paint(g, &mut paint); made = Some(kind); }
            let ((pa, ta), (pb, tb)) = (g.a, g.b);
            let (dash, plain) = (g.gold.is_none(), g.arrow.is_none() && g.flag.is_none());
            for y in q.y0..q.y1 {
                let gy = ((y as f32 + 0.5) / self.ky - self.mid[1]) * one;
                // какая часть строки попадает в кусок: остальное не перебираем
                let (mut l, mut r) = ((q.x0 as f32 + 0.5 - self.mid[0]) * one, (q.x1 as f32 + 0.5 - self.mid[0]) * one);
                let mut cut = |k: f32, m: f32| if k > 1e-4 { l = l.max(-m / k); } else if k < -1e-4 { r = r.min(-m / k); } else if m < -0.1 { r = l - 9.0; }; // k * x + m >= 0
                cut(ta[0], (gy - pa[1]) * ta[1] - pa[0] * ta[0]);
                cut(-tb[0], pb[0] * tb[0] - (gy - pb[1]) * tb[1]);
                let e = h + 0.3; // боковые границы с запасом: у концов куска они чуть разные
                cut(-ta[1], (gy - pa[1]) * ta[0] + pa[0] * ta[1] + e);
                cut(ta[1], e - (gy - pa[1]) * ta[0] - pa[0] * ta[1]);
                if r < l { continue; }
                let (x0, x1) = (((l * s + self.mid[0]) as i32 - 1).max(q.x0), ((r * s + self.mid[0]) as i32 + 2).min(q.x1));
                if x0 >= x1 { continue; }
                let ey = edge(y as f32, self.place[1], self.place[3], self.soft);
                let (ay, by) = (gy - pa[1], gy - pb[1]);
                for (n, dst) in out.row(y, x0, x1).iter_mut().enumerate() {
                    let x = x0 as usize + n;
                    let gx = (x as f32 + 0.5 - self.mid[0]) * one;
                    // между поперечниками соседних точек: куски стыкуются без щелей и нахлёста
                    let (ax, bx) = (gx - pa[0], gx - pb[0]);
                    let (u, v) = (ax * ta[0] + ay * ta[1], bx * tb[0] + by * tb[1]);
                    if u < 0.0 || v >= 0.0 { continue; }
                    let u = u / (u - v);
                    let off = (ay * ta[0] - ax * ta[1]) * (1.0 - u) + (by * tb[0] - bx * tb[1]) * u;
                    let far = h - off.abs();
                    if far <= -0.5 * one { continue; }
                    let ready: &([f32; 4], u32) = &paint[(((off + h + one) * s * FINE + 0.5) as u32 as usize).min(paint.len() - 1)];
                    let fade = (sides[x] * ey * (g.fade[0] + (g.fade[1] - g.fade[0]) * u) + 0.5) as u32;
                    if fade == 0 { continue; }
                    let mut src = ready.1;
                    if plain && (far > 0.7 && off.abs() > 0.12 || g.gold.is_some() && off * g.kerb < h - 0.62) {
                        if fade < 256 { src = dim(src, fade); }
                        if *dst == 0 { *dst = src; } else { over(dst, src); }
                        continue;
                    }
                    let mut c = ready.0;
                    let back = DS as f32 * (1.0 - u);
                    // то, что меняется вдоль дороги
                    if dash && off.abs() < 0.12 { let m = (g.at - back).rem_euclid(4.0); top(&mut c, WHITE, 0.30 * line * on(0.07 - off.abs()) * on(0.8 - (m - 2.0).abs())); }
                    if g.kerb != 0.0 && off * g.kerb > h - 0.62 {
                        let a = 0.88 * line * on(off * g.kerb - h + 0.55) * on(far);
                        top(&mut c, if (g.at - back).rem_euclid(2.2) < 1.1 { WHITE } else { RED }, a);
                    }
                    if let Some([from, dir]) = g.arrow {
                        let a = on(arrow(from - back, off * dir));
                        if a > 0.0 { top(&mut c, WHITE, 0.88 * line * a); }
                    }
                    if let Some(f) = g.flag { // стартовая клетка в два ряда
                        let f = f - back;
                        if (0.0..1.4).contains(&f) { let k = (f / 0.7) as i32 + ((off + 50.0) / 0.7) as i32; top(&mut c, if k % 2 == 0 { WHITE } else { [0.06, 0.07, 0.08] }, 0.75 * line * on(far)); }
                    }
                    src = pack8(c);
                    if fade < 256 { src = dim(src, fade); }
                    if *dst == 0 { *dst = src; } else { over(dst, src); }
                }
            }
        }
        for (a, b, w, dark) in &self.skids {
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let l = dx.hypot(dy).max(1e-4);
            let (cx, sx) = (dx / l, dy / l);
            let e = w + one;
            let px = |v: f32, m: f32| m + v * s;
            let q = out.clip(IRect { x0: px(a[0].min(b[0]) - e, self.mid[0]) as i32, y0: (px(a[1].min(b[1]) - e, self.mid[1]) * self.ky) as i32, x1: px(a[0].max(b[0]) + e, self.mid[0]) as i32 + 1, y1: (px(a[1].max(b[1]) + e, self.mid[1]) * self.ky) as i32 + 1 });
            for y in q.y0..q.y1 { for x in q.x0..q.x1 {
                let (gx, gy) = ((x as f32 + 0.5 - self.mid[0]) * one - a[0], ((y as f32 + 0.5) / self.ky - self.mid[1]) * one - a[1]);
                let u = gx * cx + gy * sx;
                if u < 0.0 || u >= l { continue; }
                let k = ((w - (gy * cx - gx * sx).abs()) * s + 0.5).clamp(0.0, 1.0) * dark * 0.60;
                if k > 0.004 { let a = (k * 255.0) as u32; over(out.px(x, y), a << 24 | (a * 14 / 255) << 16 | (a * 14 / 255) << 8 | a * 18 / 255); }
            } }
        }
    }
}

/// Готовая картинка поверх всего: табло и очки над машиной.
#[derive(Clone)]
pub struct Label { pub x: i32, pub y: i32, pub w: i32, pub px: std::sync::Arc<Vec<u32>>, pub a: f32 }
impl Label {
    pub fn h(&self) -> i32 { self.px.len() as i32 / self.w.max(1) }
    pub fn same(&self, o: &Label) -> bool { (self.x, self.y, self.w, self.a) == (o.x, o.y, o.w, o.a) && std::sync::Arc::ptr_eq(&self.px, &o.px) }
    pub(crate) fn draw(&self, out: &mut Band) { self.draw_in(out, IRect { x0: 0, y0: 0, x1: i32::MAX, y1: i32::MAX }); }
    /// Только часть, попавшую в прямоугольник.
    pub(crate) fn draw_in(&self, out: &mut Band, only: IRect) {
        let k = (self.a.clamp(0.0, 1.0) * 256.0) as u32;
        let q = out.clip(IRect { x0: self.x.max(only.x0), y0: self.y.max(only.y0), x1: (self.x + self.w).min(only.x1), y1: (self.y + self.h()).min(only.y1) });
        if q.x0 >= q.x1 || q.y0 >= q.y1 { return; }
        for y in q.y0..q.y1 {
            let o = ((y - self.y) * self.w + q.x0 - self.x) as usize;
            for (d, p) in out.row(y, q.x0, q.x1).iter_mut().zip(&self.px[o..]) {
                if *p == 0 { continue; }
                over(d, if k >= 256 { *p } else { dim(*p, k) });
            }
        }
    }
}

/// Рекорды строкой для файла и обратно.
pub fn pack(r: &Records) -> String { r.0.iter().map(|l| format!("{},{}", l[0], l[1])).collect::<Vec<_>>().join(";") }
pub fn unpack(s: &str) -> Option<Records> {
    let mut r = Records::default();
    let v: Vec<&str> = s.trim().split(';').collect();
    if v.len() != r.0.len() { return None; }
    for (l, t) in r.0.iter_mut().zip(v) { let (a, b) = t.split_once(',')?; *l = [a.parse().ok()?, b.parse().ok()?]; }
    Some(r)
}

/// Водитель для проверок: едет по дороге и ставит машину боком. Перенос drive из web/track.js.
pub fn pilot(road: &Road, c: &TyreCar, i: i64) -> Hands {
    let v = c.speed();
    let j = i + ((2.2 + v * 0.45) / DS).round() as i64;
    let (q, t) = (road.at(j), road.next(i));
    let far = |a: f64| a.clamp(0.0, 1.0);
    let o = road.next(j).map_or(0.0, |n| n.zone.off * far((j - n.from + 4) as f64 / (n.zone.from - n.from + 10) as f64));
    let p = [q.x - q.h.sin() * o, q.y + q.h.cos() * o];
    let here = road.at(i + (v * 0.35 / DS).round() as i64);
    let mut steer = (crate::tyre::wrap((p[1] - c.y).atan2(p[0] - c.x) - c.course()) * 1.6 + here.k * 3.0).clamp(-1.0, 1.0);
    let mut hand = false;
    if let Some(t) = t.filter(|t| i >= t.from - 2 && i < t.to - 14) {
        if c.angle() * t.dir < 0.42 { steer = t.dir; hand = c.angle() * t.dir < 0.3 && v > 4.5; } else { steer = t.dir * (steer * t.dir).clamp(0.45, 1.0); }
    }
    let fast = t.is_some_and(|t| (t.from - i) as f64 * DS < v * 0.8 && v > (6.0 + t.r * 0.33) * 1.12);
    Hands { gas: if fast { 0.0 } else { 1.0 }, brake: 0.0, steer: steer as f32, hand, drag: None }
}
impl Game {
    /// Где машина на трассе.
    pub fn place_of(&self, car: &Sim) -> [f64; 2] { let (s, o) = (self.s as f64, self.origin()); [(car.x as f64 - o[0]) / s, (car.y as f64 - o[1]) / s] }
    /// Ввод водителя для проверок.
    pub fn pilot(&self, car: &Sim) -> Hands {
        let mut c = car.tyres();
        [c.x, c.y] = self.place_of(car);
        pilot(&self.road, &c, self.run.i)
    }
}
