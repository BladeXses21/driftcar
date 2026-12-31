//! Анализ музыки: из потока сэмплов получаем «интенсивность» 0..1, удары баса и дропы.

#[derive(Clone, Copy, Debug, Default)]
pub struct Features {
    pub intensity: f32, // 0 спокойно .. 1 жёстко
    pub bass: f32,      // огибающая баса 0..1
    pub beats: u32,     // счётчик ударов
    pub drops: u32,     // счётчик резких нарастаний
    pub rush: f32,      // напор 0..1: растёт с темпом и жёсткостью, от него зависит скорость
    pub silent: bool,
}

struct LowPass { a: f32, s1: f32, s2: f32 }
impl LowPass {
    fn new(fc: f32, sr: f32) -> Self { Self { a: 1.0 - (-std::f32::consts::TAU * fc / sr).exp(), s1: 0.0, s2: 0.0 } }
    #[inline] fn run(&mut self, x: f32) -> f32 {
        self.s1 += self.a * (x - self.s1);
        self.s2 += self.a * (self.s1 - self.s2);
        self.s2
    }
}

const BANDS: usize = 4;
/// Напор, при котором машины едут ровно так, как стоит на ползунке скорости.
pub const CALM: f32 = 0.2;

pub struct Analyzer {
    sr: f32,
    hop: usize,
    n: usize,
    lp: [LowPass; 3],
    acc: [f32; BANDS],
    acc_all: f32,
    prev_db: [f32; BANDS],
    fast: f32,
    reference: f32,
    flux_avg: f32,
    bass_flux_avg: f32,
    bright: f32,
    since_beat: f32,
    slow_int: f32,
    since_drop: f32,
    quiet_t: f32,
    mic: bool, noise: f32,
    hard: f32, hits: f32, since_hit: f32, // жёсткость, нот в секунду
    pub out: Features,
}

impl Analyzer {
    pub fn new(sr: f32) -> Self {
        Self {
            sr, hop: (sr * 0.012) as usize, n: 0,
            lp: [LowPass::new(140.0, sr), LowPass::new(700.0, sr), LowPass::new(3000.0, sr)],
            acc: [0.0; BANDS], acc_all: 0.0, prev_db: [-80.0; BANDS],
            fast: 0.0, reference: 0.02, flux_avg: 0.0, bass_flux_avg: 0.0, bright: 0.0,
            since_beat: 1.0, slow_int: 0.0, since_drop: 10.0, quiet_t: 10.0, mic: false, noise: 0.004,
            hard: 0.0, hits: 0.0, since_hit: 1.0,
            out: Features { silent: true, ..Default::default() },
        }
    }

    /// Для микрофона: сигнал тише, а вместо тишины шум комнаты.
    pub fn microphone(sr: f32) -> Self { Self { mic: true, ..Self::new(sr) } }

    /// Средняя громкость сейчас: по ней выбирается, какое устройство слушать.
    pub fn level(&self) -> f32 { self.fast }

    pub fn debug(&self) -> String { format!("[нот {:.1} жёстк {:.2} напор {:.2}]", self.hits, self.hard, self.out.rush) }

    pub fn push(&mut self, x: f32) {
        let x = if x.is_finite() { x } else { 0.0 } * if self.mic { 2.5 } else { 1.0 };
        let l0 = self.lp[0].run(x);
        let l1 = self.lp[1].run(x);
        let l2 = self.lp[2].run(x);
        let b = [l0, l1 - l0, l2 - l1, x - l2];
        for i in 0..BANDS { self.acc[i] += b[i] * b[i]; }
        self.acc_all += x * x;
        self.n += 1;
        if self.n >= self.hop { self.block(); }
    }

    /// Звука нет вообще (устройство молчит и не присылает данных).
    pub fn push_silence(&mut self, seconds: f32) {
        for _ in 0..(seconds * self.sr) as usize { self.push(0.0); }
    }

    fn block(&mut self) {
        let n = self.n as f32;
        let dt = n / self.sr;
        let k = |tau: f32| 1.0 - (-dt / tau).exp();
        let rms = (self.acc_all / n).sqrt();
        self.fast += (rms - self.fast) * k(0.25);

        // Автоподстройка под громкость трека: помним громкие места ~40 секунд.
        if self.fast > self.reference { self.reference += (self.fast - self.reference) * k(0.6); }
        else { self.reference += (self.fast - self.reference) * k(40.0); }
        self.reference = self.reference.max(0.012);

        let floor = self.reference * 0.05;
        let mut flux = 0.0;
        let mut bass_flux = 0.0;
        for i in 0..BANDS {
            let r = (self.acc[i] / n).sqrt();
            let db = 20.0 * (r + floor).log10();
            let d = (db - self.prev_db[i]).max(0.0);
            // быстро вверх, плавно вниз: так считаются именно атаки, а не дрожание
            self.prev_db[i] = db.max(self.prev_db[i] - 90.0 * dt);
            if i == 0 { bass_flux = d; }
            flux += d;
        }
        let bass_rms = (self.acc[0] / n).sqrt();
        let hi = (self.acc[3] / n).sqrt();
        self.flux_avg += (flux - self.flux_avg) * k(1.6);
        if rms > floor * 2.0 { self.bright += ((hi / rms).min(1.0) - self.bright) * k(1.2); }

        // тишина
        let gate = if self.mic {
            // шум комнаты: быстро находим самые тихие места, вверх сдвигаемся медленно
            let t = if self.fast < self.noise { 0.4 } else { 12.0 };
            self.noise += (self.fast - self.noise) * k(t);
            self.noise = self.noise.clamp(0.0008, 0.05);
            (self.noise * 2.6).max(0.005)
        } else { 0.0012 };
        if rms < gate { self.quiet_t += dt } else { self.quiet_t = 0.0 }
        self.out.silent = self.quiet_t > if self.mic { 1.4 } else { 0.7 };

        // сколько нот и ударов в секунду: быстрее музыка, больше число. Обычный поиск темпа путает его с двойным и половинным
        self.since_hit += dt;
        let hit = flux > 7.0 + 1.6 * self.flux_avg && self.since_hit > 0.075;
        if hit { self.since_hit = 0.0; }
        self.hits += (hit as u8 as f32 / dt - self.hits) * k(3.5);

        // удар баса
        self.since_beat += dt;
        self.out.bass += ((bass_rms / (self.reference * 0.9)).min(1.0) - self.out.bass)
            * if bass_rms / self.reference > self.out.bass { k(0.015) } else { k(0.14) };
        if bass_flux > 1.8 + self.bass_flux_avg * 2.0 && self.since_beat > 0.2 && bass_rms > self.reference * 0.18 {
            self.out.beats = self.out.beats.wrapping_add(1);
            self.since_beat = 0.0;
        }
        self.bass_flux_avg += (bass_flux - self.bass_flux_avg) * k(1.0);

        // интенсивность
        let level = (self.fast / self.reference).clamp(0.0, 1.0);
        // громкость в плеере не важна: тише становится, только когда звук еле слышен
        let loud = 0.35 + 0.65 * ((20.0 * (self.fast + 1e-6).log10() + 58.0) / 12.0).clamp(0.0, 1.0);
        let act = (self.flux_avg / dt / 210.0).clamp(0.0, 1.0);
        let bright = (self.bright / 0.45).clamp(0.0, 1.0);
        let raw = if self.out.silent { 0.0 } else {
            let r = (0.46 * act + 0.34 * bright + 0.20 * loud) * (0.35 + 0.65 * level) * 1.25;
            ((r - 0.36) / 0.56).clamp(0.0, 1.0)
        };
        self.hard += (((raw - 0.45) / 0.50).clamp(0.0, 1.0) - self.hard) * k(1.5);
        // играет хоть что-то: машины уже катаются, на средней музыке вовсю дрифтуют
        let raw = if self.out.silent { 0.0 } else { 0.30 + 0.70 * raw.powf(0.85) };
        let fast = ((self.hits - 1.2) / 3.2).clamp(0.0, 1.0);
        let rush = if self.out.silent { 0.0 } else { (0.62 * fast + 0.38 * self.hard) * (0.4 + 0.6 * level) };
        self.out.rush += (rush - self.out.rush) * k(0.8);
        let tau = if raw > self.out.intensity { 0.35 } else { 1.1 };
        self.out.intensity += (raw - self.out.intensity) * k(tau);

        // дроп: стало резко жёстче, чем было последние секунды
        self.since_drop += dt;
        self.slow_int += (self.out.intensity - self.slow_int) * k(4.0);
        if self.out.intensity > self.slow_int + 0.17 && self.out.intensity > 0.66 && self.since_drop > 6.0 {
            self.out.drops = self.out.drops.wrapping_add(1);
            self.since_drop = 0.0;
        }

        self.acc = [0.0; BANDS];
        self.acc_all = 0.0;
        self.n = 0;
    }
}

/// Катание без звука: ровный задор и редкие «удары», чтобы выхлоп иногда стрелял.
pub struct Cruise { t: f32, next: f32, seed: u32, out: Features }
impl Cruise {
    pub fn new() -> Self { Cruise { t: 0.0, next: 1.5, seed: 77, out: Features::default() } }
    pub fn step(&mut self, dt: f32) -> Features {
        self.t += dt;
        self.out.bass *= (-dt / 0.16).exp();
        if self.t > self.next {
            self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
            self.next = self.t + 1.3 + (self.seed >> 16) as f32 / 65536.0 * 2.4;
            self.out.beats = self.out.beats.wrapping_add(1);
            self.out.bass = 0.8;
        }
        self.out.intensity = 0.72 + 0.14 * (self.t * 0.21).sin();
        self.out.silent = false;
        self.out.rush = CALM;
        self.out
    }
}
