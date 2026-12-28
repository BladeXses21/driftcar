//! Каталог скинов: встроенные (SKINS) и дополнения, которые программа докачивает сама.
//! Новые скины добавляются дополнениями: папка addons в репозитории, новая версия не нужна.
use crate::car3d::{CarRenderer, Pose, Sprite, COLORS, KY, KZ};
use crate::cartop::TopCar;
use std::sync::RwLock;

pub enum Look {
    Png(&'static [u8]),
    Corvette([f32; 3]), // перекрашенный по карте покраски
    Toon(usize),        // объёмная мультяшная, номер цвета
}
pub struct Skin { pub key: &'static str, pub name: &'static str, pub look: Look, pub size: f32 }

pub const CORVETTE: &[u8] = include_bytes!("../assets/skins/corvette.png");
pub const CORVETTE_PAINT: &[u8] = include_bytes!("../assets/skins/corvette_paint.png");
macro_rules! png { ($k:literal, $n:literal, $s:literal) => { Skin { key: $k, name: $n, look: Look::Png(include_bytes!(concat!("../assets/skins/", $k, ".png"))), size: $s } } }
const fn vette(key: &'static str, name: &'static str, c: [f32; 3]) -> Skin { Skin { key, name, look: Look::Corvette(c), size: 1.0 } }
const fn toon(key: &'static str, name: &'static str, c: usize) -> Skin { Skin { key, name, look: Look::Toon(c), size: 0.9 } }

const SKINS: [Skin; 28] = [
    Skin { key: "corvette", name: "Corvette\nчёрный", look: Look::Png(CORVETTE), size: 1.0 },
    vette("corvette_red", "Corvette\nкрасный", [0.90, 0.13, 0.15]),
    vette("corvette_blue", "Corvette\nсиний", [0.12, 0.40, 0.95]),
    vette("corvette_yellow", "Corvette\nжёлтый", [1.0, 0.76, 0.10]),
    vette("corvette_white", "Corvette\nбелый", [0.94, 0.95, 0.97]),
    vette("corvette_orange", "Corvette\nоранжевый", [1.0, 0.44, 0.08]),
    png!("niva_white", "Нива\nбелая", 0.92),
    png!("niva_blue", "Нива\nсиняя", 0.92),
    png!("niva_pink", "Нива\nрозовая", 0.92),
    png!("bus_white", "Буханка\nбелая", 1.04),
    png!("bus_beige", "Буханка\nбежевая", 1.04),
    png!("bus_black", "Буханка\nчёрная", 1.04),
    png!("bus_blue", "Буханка\nсиняя", 1.04),
    png!("bus_pink", "Буханка\nрозовая", 1.04),
    png!("bus_bread", "Буханка\nбатон", 1.04),
    png!("lashes_pink", "Розовая\nс ресницами", 0.94),
    png!("skyline_blue", "Nissan\nсиний", 1.0),
    png!("skyline_stripes", "Nissan\nс полосами", 1.0),
    png!("skyline_gray", "Nissan\nсерый", 1.0),
    png!("skyline_white", "Nissan\nбелый", 1.0),
    png!("skyline_black", "Nissan\nчёрный", 1.0),
    png!("supra_orange", "Supra\nоранжевая", 1.02),
    toon("toon_teal", "Мультяшная\nбирюзовая", 0),
    toon("toon_red", "Мультяшная\nкрасная", 1),
    toon("toon_yellow", "Мультяшная\nжёлтая", 2),
    toon("toon_purple", "Мультяшная\nфиолетовая", 3),
    toon("toon_white", "Мультяшная\nбелая", 4),
    toon("toon_black", "Мультяшная\nчёрная", 5),
];

static BUILT: [Skin; SKINS.len()] = SKINS;
static MORE: RwLock<Vec<&'static Skin>> = RwLock::new(Vec::new()); // дополнения, только растёт: номера не меняются

pub fn count() -> usize { BUILT.len() + MORE.read().unwrap().len() }
pub fn skin(i: usize) -> &'static Skin { BUILT.get(i).unwrap_or_else(|| MORE.read().unwrap()[i - BUILT.len()]) }
pub fn find(key: &str) -> Option<usize> { (0..count()).find(|i| skin(*i).key == key) }

/// Строка списка дополнений: ключ|название/вторая строка|размер|sha256
pub struct Addon { pub key: String, pub name: String, pub size: f32, pub sum: String }
pub fn parse_addons(t: &str) -> Vec<Addon> {
    let line = |l: &str| {
        let mut p = l.trim().split('|').map(str::trim);
        let a = Addon { key: p.next()?.into(), name: p.next()?.chars().filter(|c| !c.is_control()).take(40).collect::<String>().replacen('/', "\n", 1), size: p.next()?.parse().ok()?, sum: p.next()?.to_lowercase() };
        // ключ становится именем файла, поэтому только простые буквы
        let ok = !a.key.is_empty() && a.key.len() <= 40 && a.key.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
            && !a.name.is_empty() && (0.5..=1.5).contains(&a.size) && a.sum.len() == 64 && a.sum.bytes().all(|c| c.is_ascii_hexdigit());
        ok.then_some(a)
    };
    t.lines().filter(|l| !l.starts_with('#')).filter_map(line).take(300).collect()
}
/// Годится ли картинка: RGBA, 8 бит, разумного размера и без повреждений.
pub fn good_png(d: &[u8]) -> bool {
    let go = || {
        let mut r = png::Decoder::new(std::io::Cursor::new(d)).read_info().ok()?;
        let i = r.info();
        if i.color_type != png::ColorType::Rgba || i.bit_depth != png::BitDepth::Eight || !(64..=1200).contains(&i.width) || !(24..=1200).contains(&i.height) || i.height > i.width { return None; }
        let mut b = vec![0; r.output_buffer_size()?];
        r.next_frame(&mut b).ok()
    };
    go().is_some()
}
/// Добавить дополнение в каталог. Уже знакомый ключ не трогаем: новая картинка появится со следующего запуска.
pub fn add(a: &Addon, png: Vec<u8>) -> bool {
    if find(&a.key).is_some() || !good_png(&png) { return false; }
    let leak = |s: &str| -> &'static str { Box::leak(s.to_string().into_boxed_str()) };
    let s = Skin { key: leak(&a.key), name: leak(&a.name), look: Look::Png(Box::leak(png.into_boxed_slice())), size: a.size };
    MORE.write().unwrap().push(Box::leak(Box::new(s)));
    true
}

pub fn is_toon(i: usize) -> bool { matches!(skin(i).look, Look::Toon(_)) }
/// Наклон камеры: если в гараже одни мультяшные, смотрим чуть сбоку, иначе все строго сверху.
pub fn top_view(list: &[usize]) -> bool { !list.iter().all(|i| is_toon(*i)) }
pub fn camera(top: bool) -> (f32, f32) { if top { (1.0, 0.0) } else { (KY, KZ) } }

/// Картинка одного скина для окна выбора и значка.
pub struct Art { skin: usize, top: Option<TopCar>, car: Option<CarRenderer>, pub sprite: Sprite }
impl Art {
    pub fn new(skin: usize) -> Self {
        let t = is_toon(skin);
        Art { skin, top: (!t).then(|| TopCar::new(&self::skin(skin).look)), car: t.then(CarRenderer::new), sprite: Sprite { size: 0, argb: vec![], shadow: vec![] } }
    }
    pub fn draw(&mut self, scale: f32, heading: f32) {
        let mut pose = Pose { heading, flip: if heading.cos() < 0.0 { -1.0 } else { 1.0 }, ..Default::default() };
        if let Look::Toon(c) = skin(self.skin).look { pose.color = COLORS[c].1; }
        let s = scale * skin(self.skin).size;
        if let Some(t) = &self.top { t.render(&pose, s, &mut self.sprite); }
        if let Some(c) = &mut self.car { c.cam = (KY, KZ); c.render(&pose, s, &mut self.sprite); }
    }
    /// Квадратная иконка (премультиплицированный ARGB).
    pub fn icon(skin: usize, px: usize) -> Vec<u32> {
        let mut a = Art::new(skin);
        a.draw(px as f32 / if is_toon(skin) { 2.05 } else { 1.95 }, if is_toon(skin) { 0.75 } else { -0.785 });
        let s = &a.sprite;
        let o = (s.size as i32 - px as i32) / 2;
        let mut out = vec![0; px * px];
        for y in 0..px as i32 { for x in 0..px as i32 {
            let (u, v) = (x + o, y + o);
            if u >= 0 && v >= 0 && u < s.size as i32 && v < s.size as i32 { out[(y * px as i32 + x) as usize] = s.argb[(v * s.size as i32 + u) as usize]; }
        }}
        out
    }
}
