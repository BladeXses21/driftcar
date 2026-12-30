//! Бесконечная трасса с поворотами под настройки машины, золотые полосы и очки.
//! Перенос web/track.js и функций follow и settle из web/app.js. Одинаковый seed даёт ту же трассу, что на странице.
use crate::tyre::{wrap, Input, TyreCar, TyreTune};

pub const DS: f64 = 0.5; // точка дороги через каждые полполудлины

#[derive(Clone, Copy, Debug)]
pub struct Level {
    pub name: &'static str,
    pub steer: [f64; 2], // какая доля руля нужна в повороте
    pub angle: [f64; 2], // градусы поворота
    pub gap: [f64; 2],   // пауза между поворотами, секунды
    pub width: f64, pub flip: f64, pub combo: f64, pub band: f64, // дорога, шанс сменить сторону, шанс связки, ширина золота
}
pub const LEVELS: [Level; 3] = [
    Level { name: "Лёгкая", steer: [0.5, 0.75], angle: [55.0, 110.0], gap: [1.7, 2.6], width: 9.5, flip: 0.65, combo: 0.0, band: 3.0 },
    Level { name: "Средняя", steer: [0.55, 0.88], angle: [60.0, 145.0], gap: [1.0, 1.8], width: 7.5, flip: 0.7, combo: 0.25, band: 2.5 },
    Level { name: "Сложная", steer: [0.62, 0.95], angle: [70.0, 180.0], gap: [0.55, 1.2], width: 6.0, flip: 0.75, combo: 0.45, band: 2.1 },
];

struct Rng(u32);
impl Rng { // mulberry32, как на странице
    fn f(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6D2B79F5);
        let a = self.0;
        let mut t = (a ^ a >> 15).wrapping_mul(1 | a);
        t = t.wrapping_add((t ^ t >> 7).wrapping_mul(61 | t)) ^ t;
        (t ^ t >> 14) as f64 / 4294967296.0
    }
    fn pick(&mut self, r: [f64; 2]) -> f64 { r[0] + (r[1] - r[0]) * self.f() }
}
fn round(v: f64) -> i64 { (v + 0.5).floor() as i64 }

/// Что машина умеет на доле руля q: радиус дуги и скорость.
#[derive(Clone, Copy, Debug)]
pub struct Arc { pub q: f64, pub r: f64, pub v: f64 }

/// Обкатка: газ в пол, руль на разную долю, смотрим установившийся занос.
pub fn probe(tune: TyreTune) -> [Arc; 5] {
    let mut out = [0.4, 0.55, 0.7, 0.85, 1.0].map(|q| {
        let mut s = TyreCar::new(tune);
        let (mut sum, mut way, mut last) = (0.0f64, 0.0, 0.0);
        for i in 0..660 {
            s.step(1.0 / 60.0, &Input { gas: 1.0, steer: if i < 100 { 0.0 } else { q }, ..Default::default() });
            if i >= 360 { sum += wrap(s.course() - last); way += s.speed() / 60.0; }
            last = s.course();
        }
        let v = way / (300.0 / 60.0);
        Arc { q, r: (way / sum.abs().max(1e-3)).clamp(2.6, 45.0), v: if v == 0.0 { 6.0 } else { v }.clamp(3.0, 16.0) }
    });
    for i in (0..4).rev() { out[i].r = out[i].r.max(out[i + 1].r); } // меньше руля — не круче дуга
    out
}
fn mix(t: &[Arc; 5], q: f64, k: fn(&Arc) -> f64) -> f64 {
    let mut i = 0;
    while i < 3 && t[i + 1].q < q { i += 1; }
    let u = ((q - t[i].q) / (t[i + 1].q - t[i].q)).clamp(0.0, 1.0);
    k(&t[i]) + (k(&t[i + 1]) - k(&t[i])) * u
}

/// Точка середины дороги: место, направление, кривизна и номер поворота (-1 на прямой).
#[derive(Clone, Copy, Debug)]
pub struct Point { pub x: f64, pub y: f64, pub h: f64, pub k: f64, pub turn: i64 }
/// Золотая полоса: номера точек, отступ её середины от середины дороги (плюс — вправо) и полуширина.
#[derive(Clone, Copy, Debug)]
pub struct Zone { pub from: i64, pub to: i64, pub off: f64, pub half: f64 }
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mark { New, Out, Dry, Good, Ace }
#[derive(Clone, Copy, Debug)]
pub struct Turn { pub id: i64, pub from: i64, pub to: i64, pub dir: f64, pub r: f64, pub deg: f64, pub zone: Zone, pub mark: Mark }

pub struct Road {
    pub level: Level, pub pts: Vec<Point>, pub turns: Vec<Turn>,
    pub base: i64,  // номер первой хранимой точки: пройденное забывается
    car: [Arc; 5], rand: Rng, dir: f64, pen: Point,
}
impl Road {
    pub fn new(level: Level, seed: u32, tune: TyreTune) -> Road {
        let mut rand = Rng(seed);
        let dir = if rand.f() < 0.5 { 1.0 } else { -1.0 };
        let mut r = Road { level, pts: vec![], turns: vec![], base: 0, car: probe(tune), rand, dir, pen: Point { x: 0.0, y: 0.0, h: 0.0, k: 0.0, turn: -1 } };
        let start = Self::ramp(0.0, 26.0, 0.0, r.pen);
        r.lay(&start, -1); r.need(260);
        r
    }
    pub fn at(&self, i: i64) -> Point { self.pts[(i - self.base).clamp(0, self.pts.len() as i64 - 1) as usize] }
    pub fn end(&self) -> i64 { self.base + self.pts.len() as i64 }

    /// Кусок дороги: кривизна k плавно нарастает и спадает на длине e.
    fn ramp(k: f64, len: f64, e: f64, from: Point) -> Vec<Point> {
        let (mut x, mut y, mut h) = (from.x, from.y, from.h);
        (0..round(len / DS).max(1)).map(|i| {
            let l = (i as f64 + 0.5) * DS;
            let u = if e != 0.0 { (l.min(len - l) / e).clamp(0.0, 1.0) } else { 1.0 };
            let c = k * u * u * (3.0 - 2.0 * u);
            h += c * DS; x += h.cos() * DS; y += h.sin() * DS;
            Point { x, y, h, k: c, turn: -1 }
        }).collect()
    }
    fn lay(&mut self, list: &[Point], turn: i64) { self.pts.extend(list.iter().map(|p| Point { turn, ..*p })); self.pen = *list.last().unwrap(); }
    /// Новая дорога не должна подходить к уже проложенной.
    fn clear(&self, list: &[Point], room: usize) -> bool {
        let w = self.level.width;
        let (lim, skip, n) = ((w + 5.0).powi(2), ((w + 8.0) * 2.0 / DS).ceil() as i64, self.pts.len() as i64);
        (0..list.len()).step_by(4).all(|i| {
            let (p, stop) = (list[i], (n + room as i64 + i as i64 - skip).min(n).max(0) as usize);
            self.pts[..stop].iter().step_by(4).all(|q| (p.x - q.x).powi(2) + (p.y - q.y).powi(2) >= lim)
        })
    }
    fn grow(&mut self) {
        let l = self.level;
        let mut best = None;
        for _ in 0..40 {
            let mut dir = if self.rand.f() < l.flip { -self.dir } else { self.dir };
            let q = self.rand.pick(l.steer);
            let r = mix(&self.car, q, |a| a.r).max(l.width * 0.5 + 1.2);
            let v = mix(&self.car, q, |a| a.v);
            let mut a = self.rand.pick(l.angle).to_radians();
            if (self.pen.h + dir * a).abs() > 2.05 { dir = -dir; } // в целом едем вправо, без петель
            if (self.pen.h + dir * a).abs() > 2.05 { a = a.min(1.2); }
            let gap = v * if self.rand.f() < l.combo { 0.3 } else { self.rand.pick(l.gap) }; // связка: следующий поворот почти сразу
            let e = (v * 0.45).min(r * a * 0.45);
            let line = Self::ramp(0.0, gap, 0.0, self.pen);
            let bow = Self::ramp(dir / r, r * a + e, e, *line.last().unwrap());
            let out = *bow.last().unwrap();
            let run = Self::ramp(0.0, 16.0, 0.0, out);
            let ok = out.h.abs() < 2.3 && self.clear(&line, 0) && self.clear(&bow, line.len()) && self.clear(&run, line.len() + bow.len());
            best = Some((line, bow, dir, r));
            if ok { break; }
        }
        let (line, bow, dir, r) = best.unwrap();
        let id = self.turns.last().map_or(0, |t| t.id + 1);
        self.lay(&line, -1);
        let from = self.end();
        self.lay(&bow, id);
        self.dir = dir;
        let to = self.end();
        // золото: круче середины дороги, но не круче, чем машина держит в заносе на полном руле
        let room = l.width / 2.0 - l.band / 2.0 - 0.5;
        let tight = mix(&self.car, 1.0, |a| a.r) * 1.12;
        let n = (to - from) as f64;
        let zone = Zone { from: round(from as f64 + n * 0.12), to: round(to as f64 - n * 0.1), off: dir * (r - tight).clamp(room * 0.3, room), half: l.band / 2.0 };
        self.turns.push(Turn { id, from, to, dir, r, deg: (bow.last().unwrap().h - line.last().unwrap().h).abs().to_degrees(), zone, mark: Mark::New });
    }
    /// Держать дорогу впереди точки i и забывать далеко позади. Звать каждый кадр.
    pub fn need(&mut self, i: i64) {
        while self.end() < i + 340 { self.grow(); }
        let cut = i - 260 - self.base;
        if cut > 80 { self.pts.drain(..cut as usize); self.base += cut; let b = self.base; self.turns.retain(|t| t.to > b); }
    }
    /// Настройки машины поменяли: перекладываем только то, что ещё далеко впереди.
    pub fn retune(&mut self, tune: TyreTune, i: i64) {
        self.car = probe(tune);
        let Some(keep) = self.turns.iter().find(|t| t.to > i + 50).copied() else { return };
        self.turns.retain(|t| t.id <= keep.id);
        self.pts.truncate((keep.to - self.base) as usize);
        self.pen = *self.pts.last().unwrap(); self.dir = keep.dir;
        self.need(i);
    }
    /// Ближайшая точка дороги рядом с прежней: номер, отступ от середины (плюс — вправо), расстояние.
    pub fn find(&self, x: f64, y: f64, near: i64) -> (i64, f64, f64) {
        let (mut bi, mut bd) = (near, 1e9);
        for i in self.base.max(near - 24)..self.end().min(near + 50) { let p = self.at(i); let d = (p.x - x).powi(2) + (p.y - y).powi(2); if d < bd { bd = d; bi = i; } }
        let p = self.at(bi);
        (bi, -(x - p.x) * p.h.sin() + (y - p.y) * p.h.cos(), bd.sqrt())
    }
    /// Текущий или следующий поворот.
    pub fn next(&self, i: i64) -> Option<&Turn> { self.turns.iter().find(|t| t.to > i) }
    pub fn turn(&self, id: i64) -> Option<&Turn> { self.turns.iter().find(|t| t.id == id) }
    pub fn in_zone(&self, i: i64, off: f64) -> bool { self.next(i).is_some_and(|t| i >= t.zone.from && i < t.zone.to && (off - t.zone.off).abs() <= t.zone.half) }
}

pub const ZONE: f64 = 3.0; // во сколько раз дороже золотая полоса
pub const DEEP: f64 = 0.4; // какой угол для неё нужен, рад (23°)
const SLIDE: f64 = 0.21;   // с какого угла это уже занос (12°)

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event { Grass, NoDrift, Little(i64), Clean(i64), Perfect(i64), Returned }

#[derive(Clone, Copy, Debug)]
pub struct Now { pub id: i64, i: i64, len: f64, zlen: f64, deg: f64, drift: f64, gold: f64, pub pts: f64, pub out: bool }

/// Зачёт. Управление слишком разное, поэтому рекорды не смешиваются:
/// клавиатура и геймпад соревнуются между собой, мышка — отдельно.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Class { Wheel = 0, Mouse = 1 }
const TUG: f64 = 0.3; // столько секунд мышкой за заезд ещё не в счёт: случайный щелчок

/// Лучшие результаты: по сложности (номер в LEVELS) и зачёту.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Records(pub [[i64; 2]; LEVELS.len()]);
impl Records {
    pub fn best(&self, level: usize, class: Class) -> i64 { self.0[level][class as usize] }
    /// Звать после каждого события с очками. true — новый рекорд, пора сохранять.
    pub fn submit(&mut self, level: usize, run: &Run) -> bool {
        let b = &mut self.0[level][run.class() as usize];
        if run.score > *b { *b = run.score; true } else { false }
    }
}

/// Заезд: очки, серия и возврат на дорогу.
#[derive(Clone, Debug)]
pub struct Run {
    pub i: i64, pub score: i64, pub chain: i64, pub clean: u32, pub perfect: u32,
    pub now: Option<Now>,       // текущий поворот; now.pts растёт над машиной
    pub gold: bool, pub flat: bool, // на золоте с нужным углом; на золоте, но угла мало
    pub grass: bool, away: f64,
    tugged: f64, // сколько секунд за заезд тянули мышкой
}
impl Default for Run { fn default() -> Self { Run { i: 0, score: 0, chain: 1, clean: 0, perfect: 0, now: None, gold: false, flat: false, grass: false, away: 0.0, tugged: 0.0 } } }
impl Run {
    /// Чей это зачёт. Стоило потянуть мышкой, и весь заезд до рестарта остаётся в зачёте мышки.
    pub fn class(&self) -> Class { if self.tugged > TUG { Class::Mouse } else { Class::Wheel } }
    /// Звать сразу после car.step с тем же вводом. Старт машины: reset(0, 0, 0).
    pub fn step(&mut self, dt: f64, inp: &Input, car: &mut TyreCar, road: &mut Road) -> Option<Event> {
        let mut ev = None;
        if inp.drag.is_some() { self.tugged += dt; }
        let (i, off, dist) = road.find(car.x, car.y, self.i);
        self.i = i; road.need(i);
        let (half, p) = (road.level.width / 2.0, road.at(i));
        let out = off.abs() > half + 0.1;
        self.grass = out;
        if out { let k = (-0.85 * dt).exp(); car.vx *= k; car.vy *= k; }
        if p.turn != self.now.map_or(-1, |n| n.id) {
            if let Some(n) = self.now { ev = Some(self.settle(n, road)); }
            self.now = if p.turn >= 0 { road.turn(p.turn).map(|t| Now { id: t.id, i, len: (t.to - t.from) as f64, zlen: (t.zone.to - t.zone.from) as f64, deg: t.deg, drift: 0.0, gold: 0.0, pts: 0.0, out: false }) } else { None };
        }
        (self.gold, self.flat) = (false, false);
        if let Some(n) = &mut self.now { // очки за пройденный путь, а не за время
            let slide = car.angle().abs() > SLIDE && car.speed() > 2.5 && !out;
            let di = (i - n.i).max(0) as f64;
            let on = slide && road.in_zone(i, off);
            self.gold = on && car.angle().abs() > DEEP; self.flat = on && !self.gold;
            n.i = n.i.max(i); n.out |= out;
            if slide { n.drift += di; if self.gold { n.gold += di; } n.pts += di / n.len * n.deg * if self.gold { ZONE } else { 1.0 } * self.chain as f64; }
        }
        // улетели далеко, застряли на траве или поехали назад: возвращаем на дорогу
        let back = wrap(car.course() - p.h).abs() > 2.2 && car.speed() > 2.0;
        self.away = if out || back { self.away + dt } else { 0.0 };
        if dist > half + 5.0 || self.away > 3.0 {
            car.reset(p.x, p.y, p.h); self.away = 0.0; self.chain = 1; self.now = None; ev = Some(Event::Returned);
        }
        ev
    }
    fn settle(&mut self, n: Now, road: &mut Road) -> Event {
        let (share, gold) = (n.drift / n.len, n.gold / n.zlen.max(1.0));
        let good = share >= 0.45;
        let ace = good && gold >= 0.6;
        if let Some(t) = road.turns.iter_mut().find(|t| t.id == n.id) { t.mark = if n.out { Mark::Out } else if ace { Mark::Ace } else if good { Mark::Good } else { Mark::Dry }; }
        if n.out { self.chain = 1; return Event::Grass; }
        if share < 0.15 { self.chain = 1; return Event::NoDrift; }
        let pts = (n.pts + 0.5).floor() as i64;
        self.score += pts;
        if good { self.clean += 1; self.chain = (self.chain + 1).min(5); }
        if ace { self.perfect += 1; Event::Perfect(pts) } else if good { Event::Clean(pts) } else { Event::Little(pts) }
    }
}
