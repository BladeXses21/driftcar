//! Дрифт-гонка: бесконечная дорога поверх рабочего стола.
//! Камера держит ведущую машину почти на одном месте экрана, а навстречу из-за края выезжает дорога.
//! Одной машиной может рулить человек (Sim::manual), остальных ведёт водитель отсюда: один длинный занос на поворот (Sim::slide).
//! Начало координат ездит вместе с камерой, поэтому дорога, машины, дым и следы сдвигаются каждый кадр.
use crate::scene::{over, premul, Band, IRect};
use crate::score::Score;
use crate::sim::{Glide, Hands, Rect, Rng, Sim, Skid};
use std::collections::VecDeque;

const STEP: f32 = 0.25;     // шаг осевой линии, в полудлинах машины
const HALF: f32 = 1.55;     // половина ширины асфальта
const SOFT: f32 = 0.43;     // докуда светят края дороги
const LIMIT: f32 = 2.95;    // сильнее дорога от направления «вправо» не отворачивает: петель вокруг себя нет
const APART: f32 = 4.05;    // ближе к самой себе дорога не подходит
const SLEW: f32 = 0.055;    // как быстро нарастает кривизна, за шаг
const BEHIND: f32 = 8.0;    // столько дороги видно позади ведущей, потом она растворяется
const HEAT: usize = 12;     // ступеней накала линии в повороте («Чёрная лента»)
const ARROW: f32 = 3.4;     // шаг стрелок («Только линии»)
const BAR: f32 = 0.34;      // шаг планок («Эквалайзер»)
const FAR: f32 = 1.0e7;     // стен в гонке нет

fn wrap(a: f32) -> f32 { (a + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI }

/// Как выглядит дорога. Порядок = порядок в окне настроек.
pub const ROADS: [&str; 4] = ["Неон", "Чёрная лента", "Только линии", "Эквалайзер"];
const RIBBON: usize = 1;
const LINES: usize = 2;
const BARS: usize = 3;

/// Премультиплицированный цвет из долей 0..1 (цвет в 0..255).
fn pack(c: [f32; 3], a: f32, o: f32) -> u32 { ((a * o * 255.0) as u32) << 24 | ((c[0] * o) as u32) << 16 | ((c[1] * o) as u32) << 8 | (c[2] * o) as u32 }
/// Слои снизу вверх: (цвет, непрозрачность).
fn stack(layers: &[([f32; 3], f32)], o: f32) -> u32 {
    let (mut c, mut a) = ([0.0f32; 3], 0.0f32);
    for (col, k) in layers { for q in 0..3 { c[q] = col[q] * k + c[q] * (1.0 - k); } a = k + a * (1.0 - k); }
    pack(c, a, o)
}
const WHITE: [f32; 3] = [255.0; 3];
const INK: [f32; 3] = [11.0, 13.0, 17.0];

/// Точка осевой линии: место в координатах земли, направление и кривизна (1 / полудлина).
#[derive(Clone, Copy)]
struct Point { x: f32, y: f32, a: f32, k: f32 }

/// Кусок трассы: дуга с кривизной k до поворота на угол, либо прямая (k = 0) заданной длины.
#[derive(Clone, Copy)]
struct Piece { k: f32, size: f32 }

/// Где машина на дороге: номер ближайшей точки и отступ от осевой в полудлинах (плюс = справа).
#[derive(Clone, Copy, Default)]
struct Place { i: usize, off: f32 }

pub struct Race {
    road: VecDeque<Point>, base: i64, // номер первой точки от старта
    bend: f32, kind: usize, side: f32, // кривизна на конце, какой была последняя фигура и куда она поворачивала
    pub crossed: usize, // сколько раз не нашлось места и дорога подошла к себе слишком близко
    places: Vec<Place>, lead: usize, slip: [f32; 2], look: [f32; 2], pulse: f32, ahead: f32,
    marks: VecDeque<(Skid, f32, i64)>, // след, возраст, у какой точки дороги оставлен
    pub score: Score,
    pub style: usize, pub opacity: f32, pub mark_life: f32,
    scale: f32, ky: f32, time: f32, rng: Rng,
}

impl Race {
    pub fn new(cars: &mut [Sim], area: Rect, seed: u64) -> Race {
        let (s, ky) = (cars[0].scale, cars[0].ky);
        let mut r = Race {
            road: VecDeque::new(), base: 0, bend: 0.0, kind: 4, side: 1.0, crossed: 0, places: vec![], lead: 0, slip: [0.0; 2], look: [1.0, 0.0], pulse: 0.0, ahead: 44.0,
            marks: VecDeque::new(), score: Score::default(), style: 0, opacity: 0.92, mark_life: 4.0, scale: s, ky, time: 0.0, rng: Rng(seed.wrapping_mul(2654435761) | 1),
        };
        let at = r.anchor(area);
        // позади старта прямая до самого края экрана
        let back = ((at[0] / s).max(16.0) / STEP) as usize + 12;
        for k in 0..=back { r.road.push_back(Point { x: at[0] - (back - k) as f32 * STEP * s, y: at[1], a: 0.0, k: 0.0 }); }
        r.lay(&[Piece { k: 0.0, size: 9.0 }]);
        while r.road.len() < back + 60 { r.grow(); }
        for k in 0..cars.len() { r.places.push(Place { i: back, off: 0.0 }); r.put(&mut cars[k], k, back); }
        r
    }
    /// Подходит ли дорога к нынешнему размеру машин и наклону камеры.
    pub fn fits(&self, c: &Sim) -> bool { self.scale == c.scale && self.ky == c.ky }

    /// Где на экране держится ведущая машина (в координатах земли): чуть позади середины, чтобы впереди было больше дороги.
    fn anchor(&self, a: Rect) -> [f32; 2] {
        [a.x0 + (a.x1 - a.x0) * (0.5 - 0.15 * self.look[0]), ((a.y0 + a.y1) * 0.5 - (a.y1 - a.y0) * 0.19 * self.look[1]) / self.ky]
    }

    /// Место машины k в гонке: на сколько полудлин впереди ведущей и в какой полосе.
    fn slot(&self, k: usize, spacing: f32) -> (f32, f32) {
        let n = if k > self.lead { k } else { k + 1 }; // соседи по порядку: 1, 2, 3…
        if k == self.lead { return (0.0, 0.0); }
        let far = n.div_ceil(2) as f32 * 2.7 * spacing;
        let t = self.time * 0.23 + k as f32 * 2.1;
        (if n % 2 == 1 { -far } else { far } + 0.7 * t.sin(), if n % 4 < 2 { 0.62 } else { -0.62 } + 0.2 * (t * 1.7).cos())
    }

    /// Поставить машину на дорогу рядом с точкой i.
    fn put(&mut self, c: &mut Sim, k: usize, i: usize) {
        let (ahead, lane) = self.slot(k, 1.0);
        let i = (i as f32 + ahead / STEP).clamp(1.0, (self.road.len() - 1) as f32) as usize;
        let p = self.road[i];
        c.place([p.x - p.a.sin() * lane * self.scale, p.y + p.a.cos() * lane * self.scale], p.a, 4.0 * self.scale);
        self.places[k] = Place { i, off: lane };
    }

    /// Точки фигуры, если пристроить её к концу дороги.
    fn draft(&self, fig: &[Piece]) -> Vec<Point> {
        let (mut p, mut v) = (*self.road.back().unwrap(), vec![]);
        for q in fig {
            let (mut done, mut n) = (0.0f32, 0);
            loop {
                // из дуги выходим заранее: кривизна спадает не сразу
                let tail = if q.k == 0.0 { 0.0 } else { p.k * p.k / SLEW * STEP * 0.5 };
                if n > 400 || (if q.k == 0.0 { done >= q.size } else { done + tail >= q.size }) { break; }
                let k = p.k + (q.k - p.k).clamp(-SLEW, SLEW);
                let a = p.a + k * STEP;
                let m = (p.a + a) * 0.5;
                p = Point { x: p.x + m.cos() * STEP * self.scale, y: p.y + m.sin() * STEP * self.scale, a, k };
                v.push(p); n += 1;
                done += if q.k == 0.0 { STEP } else { (k * STEP * q.k.signum()).max(0.0) };
            }
        }
        v
    }
    fn lay(&mut self, fig: &[Piece]) { let v = self.draft(fig); self.bend = v.last().map_or(self.bend, |p| p.k); self.road.extend(v); }

    /// Как близко новый кусок подходит к старой дороге и к самому себе, в полудлинах. Соседей вдоль дороги не считаем.
    fn room(&self, v: &[Point]) -> f32 {
        let (n, skip) = (self.road.len(), (6.5 / STEP) as usize);
        let from = n.saturating_sub((90.0 / STEP) as usize);
        let mut best = f32::MAX;
        for (i, p) in v.iter().enumerate().step_by(2) {
            let last = (n + i).saturating_sub(skip);
            for j in (from..last).step_by(2) {
                let q = if j < n { self.road[j] } else { v[j - n] };
                best = best.min((p.x - q.x).powi(2) + (p.y - q.y).powi(2));
            }
        }
        best.sqrt() / self.scale
    }

    /// Следующая фигура трассы: шпилька, серпантин, прямой угол, шикана, улитка, быстрая дуга или прямая.
    fn grow(&mut self) {
        let a = self.road.back().unwrap().a;
        let (mut best, mut pick) = (f32::MIN, None);
        for t in 0..40 {
            let g = self.rng.f();
            let kind = if g < 0.24 { 0 } else if g < 0.40 { 1 } else if g < 0.60 { 2 } else if g < 0.72 { 3 } else if g < 0.80 { 4 } else if g < 0.91 { 5 } else { 6 };
            if kind == self.kind && t < 25 { continue; } // две одинаковые подряд скучно
            // чаще поворачиваем обратно, особенно если дорога ушла далеко от направления вправо
            let back = if a.abs() > 0.5 { 0.85 } else { 0.5 };
            let home = if a > 0.0 { -1.0 } else { 1.0 };
            let side = if a.abs() < 0.2 { if self.rng.f() < 0.7 { -self.side } else { self.side } } else if self.rng.f() < back { home } else { -home };
            let r = &mut self.rng;
            let run = |r: &mut Rng, a: f32, b: f32| Piece { k: 0.0, size: r.r(a, b) };
            let arc = |r: &mut Rng, side: f32, r0: f32, r1: f32, a0: f32, a1: f32| Piece { k: side / r.r(r0, r1), size: r.r(a0, a1) };
            let fig: Vec<Piece> = match kind {
                0 => vec![run(r, 1.0, 5.0), arc(r, side, 2.65, 3.3, 2.5, 3.5)],
                1 => vec![run(r, 1.0, 3.0), arc(r, side, 2.65, 3.0, 2.6, 3.2), run(r, 3.0, 7.0), arc(r, -side, 2.65, 3.0, 2.6, 3.2)],
                2 => vec![run(r, 1.0, 6.0), arc(r, side, 2.8, 3.8, 1.2, 1.9)],
                3 => { let q = r.r(0.7, 1.0); let k = r.r(2.7, 3.4); vec![Piece { k: side / k, size: q }, Piece { k: -side / k, size: q * 1.9 }, Piece { k: side / k, size: q }] }
                4 => vec![run(r, 7.0, 13.0)],
                5 => vec![arc(r, side, 8.0, 10.0, 0.5, 0.8), arc(r, side, 4.6, 5.4, 0.6, 0.9), arc(r, side, 2.7, 3.0, 1.0, 1.7)],
                _ => vec![arc(r, side, 5.5, 8.0, 1.2, 2.2)],
            };
            let v = self.draft(&fig);
            // за фигурой должно остаться место, чтобы ехать дальше
            let mut far = v.clone();
            let e = *v.last().unwrap();
            for q in 1..=(9.0 / STEP) as usize { let d = q as f32 * STEP * self.scale; far.push(Point { x: e.x + e.a.cos() * d, y: e.y + e.a.sin() * d, ..e }); }
            let over = far.iter().map(|p| p.a.abs() - LIMIT).fold(0.0, f32::max);
            let room = self.room(&far);
            let score = (room - APART).min(0.0) - over * 6.0;
            if score > best { best = score; pick = Some((v, kind, side)); }
            if score >= 0.0 { break; }
        }
        if let Some((v, kind, side)) = pick {
            if self.room(&v) < APART - 0.1 { self.crossed += 1; }
            self.kind = kind; self.side = side; self.bend = v.last().unwrap().k;
            self.road.extend(v);
        }
    }

    fn locate(&self, c: &Sim, from: usize) -> (Place, f32) {
        let (mut best, mut at) = (f32::MAX, from);
        for i in from.saturating_sub(16)..(from + 28).min(self.road.len()) {
            let d = (self.road[i].x - c.x).hypot(self.road[i].y - c.y);
            if d < best { best = d; at = i; }
        }
        let p = self.road[at];
        let off = (-(c.x - p.x) * p.a.sin() + (c.y - p.y) * p.a.cos()) / self.scale;
        (Place { i: at, off }, best / self.scale)
    }

    /// Водитель. Траектория догоняет точку впереди, а угол заноса берётся из самой дороги:
    /// он зависит от средней кривизны ближайшей дуги, поэтому машина ложится в занос перед поворотом и держит его до выхода.
    fn pilot(&self, c: &Sim, at: Place, lane: f32, want: f32) -> Glide {
        let s = self.scale;
        let v = (c.v / s).max(0.0);
        let point = |d: f32| self.road[(at.i + (d / STEP) as usize).min(self.road.len() - 1)];
        let p = point(1.6 + 0.34 * v);
        let aim = [p.x - p.a.sin() * lane * s - c.x, p.y + p.a.cos() * lane * s - c.y];
        let e = wrap(aim[1].atan2(aim[0]) - c.phi).clamp(-1.5, 1.5);
        let omega = 2.0 * v * e.sin() / (aim[0].hypot(aim[1]) / s).max(1.0);
        // кривизна на полсекунды вперёд, с плавными весами
        let (mut k, mut sum, mut top) = (0.0, 0.0, 0.02f32);
        let far = 1.5 + 0.62 * v;
        for q in 0..14 {
            let u = (q as f32 + 0.5) / 14.0;
            let (g, r) = (u * (1.0 - u), point(u * far).k);
            k += g * r; sum += g;
        }
        for q in 0..12 { top = top.max(point(q as f32 * 0.9).k.abs()); }
        let k = k / sum;
        // даже пологая дуга едется боком, крутая почти поперёк
        let beta = 1.08 * (k / 0.135).tanh() * c.tune.drift.min(1.35) * (v / 3.0).min(1.0);
        Glide { v: want.min((8.6 / top / c.tune.weight.max(1.0).powf(0.4)).sqrt()), omega, beta }
    }

    /// Кадр. area: экран, на котором едет ведущая; w: ширина всего холста.
    pub fn step(&mut self, cars: &mut [Sim], driver: Option<(usize, Hands)>, spacing: f32, dt: f32, f: &crate::audio::Features, area: Rect, w: f32) {
        let s = self.scale;
        self.time += dt;
        self.pulse += (f.bass.clamp(0.0, 1.0) - self.pulse) * (1.0 - (-dt / 0.06).exp());
        self.places.truncate(cars.len());
        let lead = driver.map_or(0, |d| d.0).min(cars.len() - 1);
        if lead != self.lead { // пересели: камера плавно переезжает к другой машине
            self.slip[0] += cars[lead].x - cars[self.lead.min(cars.len() - 1)].x;
            self.slip[1] += cars[lead].y - cars[self.lead.min(cars.len() - 1)].y;
            self.lead = lead;
        }
        while self.places.len() < cars.len() { let k = self.places.len(); let i = self.places[0].i; self.places.push(Place::default()); self.put(&mut cars[k], k, i); }

        for (c, p) in cars.iter().zip(self.places.clone()).map(|(c, p)| self.locate(c, p.i)).collect::<Vec<_>>().into_iter().zip(self.places.iter_mut()) { *p = c.0; }
        let me = self.places[lead];
        let cruise = 6.3 * cars[lead].tune.speed;
        let pace = if driver.is_some() { (cars[lead].v / s).max(0.0) } else { cruise };
        for k in 0..cars.len() {
            let at = self.places[k];
            let (ahead, lane) = self.slot(k, spacing);
            let (h, g) = match driver {
                Some((_, h)) if k == lead => (Some(h), None),
                _ => {
                    let gap = ahead + (me.i as f32 - at.i as f32) * STEP;
                    let want = if k == lead { cruise } else { (pace + gap * 0.8).clamp(0.0, (cruise * 1.45).max(pace * 1.2)) };
                    (None, Some(self.pilot(&cars[k], at, lane, want)))
                }
            };
            let c = &mut cars[k];
            if c.rects.len() != 1 || c.rects[0].x0 != -FAR { c.rects = vec![Rect { x0: -FAR, y0: -FAR, x1: FAR, y1: FAR }]; }
            c.dodge = (0.0, 1.0); c.zones.clear();
            c.hands = h; c.glide = g; c.human = h.is_some();
            c.step(dt, f);
            // за дорогой рыхло: машина вязнет
            if at.off.abs() > HALF + 0.25 { c.v -= c.v * (1.9 * dt).min(1.0) * ((at.off.abs() - HALF) * 0.8).min(1.0); }
        }
        // улетели далеко или безнадёжно отстали: возвращаем на дорогу
        for k in 0..cars.len() {
            let (p, d) = self.locate(&cars[k], self.places[k].i);
            self.places[k] = p;
            let behind = (me.i as f32 - p.i as f32) * STEP;
            if k == lead && (d > HALF * 3.4 || p.i < 4) {
                let was = [cars[k].x, cars[k].y];
                self.put(&mut cars[k], k, p.i.max(24));
                self.slip = [self.slip[0] + cars[k].x - was[0], self.slip[1] + cars[k].y - was[1]];
            } else if k != lead && (d > HALF * 3.0 || behind.abs() > 26.0) { let i = self.places[lead].i; self.put(&mut cars[k], k, i); }
        }

        for (c, p) in cars.iter_mut().zip(&self.places) {
            let (v, at) = (std::mem::take(&mut c.skids), self.base + p.i as i64);
            if self.mark_life > 0.3 { self.marks.extend(v.into_iter().map(|m| (m, 0.0, at))); }
        }
        for m in &mut self.marks { m.1 += dt; }
        while self.marks.front().is_some_and(|m| m.1 > self.mark_life) { self.marks.pop_front(); }

        // --- камера ---
        // смотрим туда, куда дорога уйдёт в ближайшее время; камера подъезжает медленно, чтобы машина почти стояла
        let mut to = [0.0f32; 2];
        for d in [7.0f32, 12.0, 17.0, 22.0] {
            let q = self.road[(self.places[lead].i + (d / STEP) as usize).min(self.road.len() - 1)];
            to[0] += (q.x - cars[lead].x) / s / 58.0; to[1] += (q.y - cars[lead].y) / s / 58.0;
        }
        let l = to[0].hypot(to[1]).max(1.0);
        let soft = 1.0 - (-dt / 1.3).exp();
        for q in 0..2 { self.look[q] += (to[q] / l - self.look[q]) * soft; }
        let ease = (-dt / 0.30).exp();
        self.slip = [self.slip[0] * ease, self.slip[1] * ease];
        let at = self.anchor(area);
        let d = [at[0] + self.slip[0] - cars[lead].x, at[1] + self.slip[1] - cars[lead].y];
        for c in cars.iter_mut() { c.shift(d); }
        for p in &mut self.road { p.x += d[0]; p.y += d[1]; }
        let sy = d[1] * self.ky;
        for (m, ..) in &mut self.marks { m.a[0] += d[0]; m.b[0] += d[0]; m.a[1] += sy; m.b[1] += sy; }

        // --- дорога впереди и позади ---
        let me = self.places[lead];
        self.score.step(&cars[lead], me.off.abs() > HALF, area, dt);
        self.ahead = (w / s * 1.5).max(44.0);
        while self.road.len() < me.i + ((self.ahead + 4.0) / STEP) as usize { self.grow(); }
        let cut = me.i.saturating_sub((45.0 / STEP) as usize);
        if cut > 0 { self.road.drain(..cut); self.base += cut as i64; for p in &mut self.places { p.i = p.i.saturating_sub(cut); } }
    }

    /// Сколько полудлин проехала ведущая машина.
    pub fn distance(&self) -> f32 { (self.base + self.places[self.lead].i as i64) as f32 * STEP }
    /// Отступ машины от осевой в долях половины дороги.
    pub fn offset(&self, k: usize) -> f32 { self.places[k].off / HALF }

    /// Видимость дороги у точки с номером i (дробным): позади ведущей растворяется, далеко впереди проявляется.
    fn seen(&self, i: f32) -> f32 {
        let d = (i - self.places[self.lead].i as f32) * STEP;
        let u = ((d + BEHIND) / 6.3).min((self.ahead - d) / 6.0).clamp(0.0, 1.0);
        u * u * (3.0 - 2.0 * u)
    }
    /// Номера точек, которые вообще видно.
    fn span(&self) -> std::ops::Range<usize> {
        let me = self.places[self.lead].i;
        me.saturating_sub((BEHIND / STEP) as usize)..(me + (self.ahead / STEP) as usize).min(self.road.len() - 1)
    }

    /// Прямоугольники, которые дорога и следы займут на экране.
    pub fn bounds(&self, w: f32, h: f32, mut mark: impl FnMut(f32, f32, f32, f32)) {
        let r = (HALF + SOFT) * self.scale + 2.0;
        for i in self.span() {
            let c = [self.road[i]];
            if c[0].x < -r * 2.0 || c[0].x > w + r * 2.0 { continue; }
            // четырёхугольник поперёк дороги: отмечаем кусками, чтобы не задевать лишнего
            let n = [-c[0].a.sin() * r, c[0].a.cos() * r];
            let m = (STEP * self.scale) + 2.0;
            for u in [-1.0f32, -0.6, -0.2, 0.2, 0.6] {
                let (a, b) = ([c[0].x + n[0] * u, c[0].y + n[1] * u], [c[0].x + n[0] * (u + 0.4), c[0].y + n[1] * (u + 0.4)]);
                let (y0, y1) = ((a[1].min(b[1]) - m) * self.ky, (a[1].max(b[1]) + m) * self.ky);
                let (x0, x1) = (a[0].min(b[0]) - m, a[0].max(b[0]) + m);
                if x1 > x0 && y1 > 0.0 && y0 < h { mark(x0, y0, x1, y1); }
            }
        }
        for (m, _, at) in &self.marks { if self.seen((at - self.base) as f32) > 0.0 { mark(m.a[0].min(m.b[0]) - m.w - 1.0, m.a[1].min(m.b[1]) - m.w - 1.0, m.a[0].max(m.b[0]) + m.w + 1.0, m.a[1].max(m.b[1]) + m.w + 1.0); } }
    }

    /// Дорога и следы на ней. Место под ними уже очищено.
    /// Цвет зависит от расстояния до осевой, поэтому считается заранее: четверть точки на шаг.
    /// Таблиц две, для левой и правой стороны, а у «Чёрной ленты» ещё по одной на каждую степень накала.
    fn tables(&self) -> Vec<Vec<u32>> {
        let (s, half, o) = (self.scale, HALF * self.scale, self.opacity);
        let n = ((HALF + SOFT) * s * 4.0) as usize + 10;
        let make = |f: &dyn Fn(f32) -> u32| -> Vec<u32> { (0..n).map(|i| f(i as f32 / 4.0)).collect() };
        match self.style {
            // матовый асфальт, две тонкие линии, внешняя в повороте раскаляется
            RIBBON => (0..=HEAT).map(|q| { let q = q as f32 / HEAT as f32; make(&|d| {
                let t = (d - (HALF - 0.19) * s).abs();
                let shade = 0.20 * (1.0 - (d - half) / (0.16 * s)).clamp(0.0, 1.0);
                let glow = 0.45 * q * (1.0 - t / (0.36 * s)).max(0.0).powi(2);
                let line = (((0.020 + 0.055 * q) * s).max(0.8) + 0.5 - t).clamp(0.0, 1.0) * 0.92;
                let body = (half + 0.5 - d).clamp(0.0, 1.0);
                stack(&[([0.0; 3], shade), ([12.0, 13.0, 16.0], body), ([255.0, 52.0, 30.0], glow * body), ([255.0, 240.0 - 180.0 * q.sqrt(), 236.0 - 200.0 * q.sqrt()], line)], o)
            }) }).collect(),
            // два белых контура, рабочий стол виден насквозь
            LINES => { let t = make(&|d| { let t = (d - half).abs(); stack(&[(INK, 0.55 * (0.11 * s + 0.5 - t).clamp(0.0, 1.0)), (WHITE, ((0.056 * s).max(1.2) + 0.5 - t).clamp(0.0, 1.0))], o) }); vec![t.clone(), t] }
            BARS => vec![],
            // тёмное стекло между светящимися трубками, оранжевой слева и голубой справа. Бас раздувает свечение
            _ => [[255.0, 92.0, 40.0], [110.0, 235.0, 255.0]].iter().map(|tube| make(&|d| {
                let t = (d - half).abs();
                let u = (1.0 - t / (s * (0.27 + 0.15 * self.pulse))).max(0.0);
                let core = ((0.024 * s).max(1.0) + 0.5 - t).clamp(0.0, 1.0);
                stack(&[([7.0, 9.0, 14.0], (half + 0.5 - d).clamp(0.0, 1.0) * 0.80), (*tube, (0.62 + 0.25 * self.pulse) * u * u), (WHITE, core)], o)
            })).collect(),
        }
    }

    pub fn draw(&self, b: &mut Band, w: usize) {
        let s = self.scale;
        let (half, soft) = (HALF * s, SOFT * s);
        let n = ((half + soft) * 4.0) as usize + 10;
        let tables = self.tables();
        let rim = stack(&[(INK, 0.69)], self.opacity);
        let mut bar = (f32::MIN, 0.0f32, [0.0f32; 3], 0u32); // последняя планка: номер, длина, цвет
        let r = half + soft + 1.0;
        let clip = b.clip(IRect { x0: 0, y0: i32::MIN / 2, x1: w as i32, y1: i32::MAX / 2 });
        for i in self.span() {
            let (p, q) = (self.road[i], self.road[i + 1]);
            if p.x.max(q.x) < -r - 1.0 || p.x.min(q.x) > w as f32 + r { continue; }
            let end = |p: Point, r: f32| [p.x - p.a.sin() * r, (p.y + p.a.cos() * r) * self.ky];
            let v = [end(p, -r), end(q, -r), end(q, r), end(p, r)];
            let (lo, hi) = v.iter().fold((f32::MAX, f32::MIN), |m, c| (m.0.min(c[1]), m.1.max(c[1])));
            let (y0, y1) = (((lo - 0.5).ceil() as i32).max(clip.y0), ((hi - 0.5).ceil() as i32).min(clip.y1));
            if y0 >= y1 { continue; }
            let m = wrap(q.a - p.a) * 0.5 + p.a;
            let (nx, ny) = (-m.sin(), m.cos());
            let (tx, ty) = (m.cos(), m.sin());
            let (f0, f1) = (self.seen(i as f32) * 256.0, self.seen(i as f32 + 1.0) * 256.0);
            let whole = f0 >= 256.0 && f1 >= 256.0;
            // путь от старта; остаток от деления, чтобы точности хватало и через сутки езды
            let along = ((self.base + i as i64) as f64 * STEP as f64).rem_euclid(BAR as f64 * 5400.0) as f32;
            let heat = (((p.k.abs() - 0.10) / 0.12).clamp(0.0, 1.0) * HEAT as f32) as usize;
            let (left, right): (&[u32], &[u32]) = match self.style {
                BARS => (&[], &[]),
                RIBBON => if p.k > 0.0 { (&tables[heat], &tables[0]) } else { (&tables[0], &tables[heat]) }, // раскаляется внешний край
                _ => (&tables[0], &tables[1]),
            };
            // стрелка попадает на этот кусок?
            let arrow = self.style == LINES && { let u = (along + STEP * 0.5).rem_euclid(ARROW) - ARROW * 0.5; u.abs() < 0.36 + STEP };
            for y in y0..y1 {
                let fy = y as f32 + 0.5;
                let (mut a, mut z) = (f32::MAX, f32::MIN);
                for k in 0..4 {
                    // концы ребра всегда в одном порядке, поэтому у соседних кусков граница совпадает точно
                    let (mut e, mut g) = (v[k], v[(k + 1) % 4]);
                    if (e[1], e[0]) > (g[1], g[0]) { std::mem::swap(&mut e, &mut g); }
                    if fy < e[1] || fy >= g[1] { continue; }
                    let x = e[0] + (g[0] - e[0]) * ((fy - e[1]) / (g[1] - e[1]));
                    a = a.min(x); z = z.max(x);
                }
                let (xa, xb) = (((a - 0.5).ceil().max(0.0)) as i32, ((z - 0.5).ceil().min(w as f32)) as i32);
                if xa >= xb { continue; }
                let mut d = (xa as f32 + 0.5 - p.x) * nx + (fy / self.ky - p.y) * ny;
                let mut e = (xa as f32 + 0.5 - p.x) * tx + (fy / self.ky - p.y) * ty;
                for t in b.row(y, xa, xb).iter_mut() {
                    // вдоль дороги: на внешней стороне дуги то же расстояние длиннее
                    let bow = (1.0 - p.k * d / s).max(0.2);
                    let c = if self.style == BARS {
                        let u = along + e / s / bow;
                        let j = (u / BAR).floor();
                        let (q, v) = (((u - (j + 0.5) * BAR) * bow * s).abs(), d.abs());
                        if q >= 0.118 * s + 0.5 { 0 } else {
                            if j != bar.0 { // цвет и длина у планки свои, по её середине
                                let at = (i as f32 + ((j + 0.5) * BAR - along) / STEP).round().clamp(0.0, (self.road.len() - 1) as f32) as usize;
                                let hot = ((self.road[at].k.abs() - 0.08) / 0.13).clamp(0.0, 1.0);
                                let col = [245.0 - 6.0 * hot, 245.0 - 195.0 * hot, 240.0 - 200.0 * hot];
                                bar = (j, half * (0.86 + 0.14 * (j * 0.35).sin() * (0.35 + 0.65 * self.pulse) + 0.12 * self.pulse), col, stack(&[(INK, 0.69), (col, 1.0)], self.opacity));
                            }
                            let far = bar.1;
                            if q <= 0.068 * s - 0.5 && v <= far - 0.5 { bar.3 }
                            else if q >= 0.068 * s + 0.5 && q <= 0.118 * s - 0.5 && v <= far + 0.05 * s - 0.5 { rim }
                            else {
                                let part = |a: f32, l: f32| (a * s + 0.5 - q).clamp(0.0, 1.0) * (l + 0.5 - v).clamp(0.0, 1.0);
                                stack(&[(INK, 0.69 * part(0.118, far + 0.05 * s)), (bar.2, part(0.068, far))], self.opacity)
                            }
                        }
                    } else if arrow && d.abs() < 0.36 * s {
                        let u = (along + e / s / bow).rem_euclid(ARROW) - ARROW * 0.5;
                        let (x, v) = (u * s, d.abs());
                        let t = (x - 0.10 * s + v).abs() * std::f32::consts::FRAC_1_SQRT_2;
                        let end = (0.25 * s + 0.5 - v).clamp(0.0, 1.0);
                        stack(&[(INK, 0.53 * (0.09 * s + 0.5 - t).clamp(0.0, 1.0) * end), (WHITE, ((0.042 * s).max(1.0) + 0.5 - t).clamp(0.0, 1.0) * end)], self.opacity)
                    } else { (if d < 0.0 { left } else { right })[((d.abs() * 4.0) as usize).min(n - 1)] };
                    *t = if whole { c } else { let f = (f0 + (f1 - f0) * (e / s / bow / STEP).clamp(0.0, 1.0)) as u32; ((c & 0xff00ff) * f >> 8 & 0xff00ff) | ((c >> 8 & 0xff00ff) * f & 0xff00ff00) };
                    d += nx; e += tx;
                }
            }
        }
        // на чёрной дороге резина светлее неё, на прозрачной темнее
        let rubber = if self.style == LINES || self.style == BARS { [14, 14, 18] } else { [72, 74, 82] };
        for (m, age, at) in &self.marks {
            let seen = self.seen((at - self.base) as f32);
            if seen == 0.0 { continue; }
            let (dx, dy) = (m.b[0] - m.a[0], m.b[1] - m.a[1]);
            let l2 = dx * dx + dy * dy;
            if l2 < 1e-4 { continue; }
            let q = b.clip(IRect { x0: (m.a[0].min(m.b[0]) - m.w - 1.0) as i32, y0: (m.a[1].min(m.b[1]) - m.w - 1.0) as i32, x1: (m.a[0].max(m.b[0]) + m.w + 2.0) as i32, y1: (m.a[1].max(m.b[1]) + m.w + 2.0) as i32 });
            let k = m.strength.min(1.0) * (1.0 - age / self.mark_life).clamp(0.0, 1.0) * 120.0;
            let l = l2.sqrt();
            for y in q.y0..q.y1 { for x in q.x0..q.x1 {
                let (px, py) = (x as f32 + 0.5 - m.a[0], y as f32 + 0.5 - m.a[1]);
                let u = (px * dx + py * dy) / l2;
                if !(0.0..1.0).contains(&u) { continue; } // без закруглений, чтобы стыки не темнели
                let c = (m.w + 0.5 - ((px * dy - py * dx) / l).abs()).clamp(0.0, 1.0) * k * seen;
                if c >= 1.0 { over(b.px(x, y), premul(rubber, c as u32)); }
            }}
        }
    }
}
