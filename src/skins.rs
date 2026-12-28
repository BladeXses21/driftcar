//! Каталог скинов. Новый добавляется просто: PNG с прозрачным фоном, вид сверху, носом вправо,
//! в assets/skins, и строка в SKINS.
use crate::car3d::{CarRenderer, Pose, Sprite, COLORS, KY, KZ};
use crate::cartop::TopCar;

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

pub const SKINS: [Skin; 28] = [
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

pub fn is_toon(i: usize) -> bool { matches!(SKINS[i].look, Look::Toon(_)) }
/// Наклон камеры: если в гараже одни мультяшные, смотрим чуть сбоку, иначе все строго сверху.
pub fn top_view(list: &[usize]) -> bool { !list.iter().all(|i| is_toon(*i)) }
pub fn camera(top: bool) -> (f32, f32) { if top { (1.0, 0.0) } else { (KY, KZ) } }

/// Картинка одного скина для окна выбора и значка.
pub struct Art { skin: usize, top: Option<TopCar>, car: Option<CarRenderer>, pub sprite: Sprite }
impl Art {
    pub fn new(skin: usize) -> Self {
        let t = is_toon(skin);
        Art { skin, top: (!t).then(|| TopCar::new(&SKINS[skin].look)), car: t.then(CarRenderer::new), sprite: Sprite { size: 0, argb: vec![], shadow: vec![] } }
    }
    pub fn draw(&mut self, scale: f32, heading: f32) {
        let mut pose = Pose { heading, flip: if heading.cos() < 0.0 { -1.0 } else { 1.0 }, ..Default::default() };
        if let Look::Toon(c) = SKINS[self.skin].look { pose.color = COLORS[c].1; }
        let s = scale * SKINS[self.skin].size;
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
