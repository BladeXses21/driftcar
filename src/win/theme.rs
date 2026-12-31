//! Цвета окна настроек: светлые и тёмные, по выбору или как в Windows.
use super::draw::{hex, Col};
use windows::core::w;
use windows::Win32::System::Registry::*;

#[derive(Clone, Copy)]
pub struct Theme {
    pub dark: bool,
    pub side: Col, pub page: Col, pub card: Col, pub edge: Col, pub line: Col, // боковая панель, страница, карточка, её край, разделитель
    pub text: Col, pub dim: Col,
    pub accent: Col, pub ink: Col, pub tint: Col, // заливка выбранного, она же для значков и букв, лёгкий фон выбранного
    pub well: Col, pub track: Col, pub off: Col, pub pill: Col, pub knob: Col, // углубление, дорожка, выключенный переключатель, выбранная часть, ручка
    pub over: Col, // поверх под мышью
    pub btn: Col, pub menu: Col, pub stage: Col, // кнопка, раскрытый список, свет под машиной
    pub shadow: f32,
}
pub const LIGHT: Theme = Theme {
    dark: false,
    side: hex(0xE9E9ED), page: hex(0xF5F5F8), card: hex(0xFFFFFF), edge: hex(0x000000).a(0.07), line: hex(0x000000).a(0.09),
    text: hex(0x1B1B1F), dim: hex(0x5E5E68),
    accent: hex(0x0A62D8), ink: hex(0x0A5CCC), tint: hex(0xE7F0FD),
    well: hex(0xE7E7EC), track: hex(0xD5D5DC), off: hex(0xB4B4BE), pill: hex(0xFFFFFF), knob: hex(0xFFFFFF),
    over: hex(0x000000).a(0.045),
    btn: hex(0xE7E7EC), menu: hex(0xFFFFFF), stage: hex(0xE3E5EC),
    shadow: 0.16,
};
pub const DARK: Theme = Theme {
    dark: true,
    side: hex(0x1A1A1D), page: hex(0x222225), card: hex(0x2D2D31), edge: hex(0xFFFFFF).a(0.06), line: hex(0xFFFFFF).a(0.09),
    text: hex(0xF3F3F6), dim: hex(0xAEAEB8),
    accent: hex(0x2A6FE0), ink: hex(0x74B0FF), tint: hex(0x29374E),
    well: hex(0x3C3C42), track: hex(0x4B4B53), off: hex(0x64646E), pill: hex(0x6A6A74), knob: hex(0xF6F6F8),
    over: hex(0xFFFFFF).a(0.06),
    btn: hex(0x43434A), menu: hex(0x37373C), stage: hex(0x8E92A6),
    shadow: 0.45,
};

/// Светлые ли программы в настройках Windows.
fn light() -> bool {
    let (mut v, mut n) = (1u32, 4u32);
    unsafe { let _ = RegGetValueW(HKEY_CURRENT_USER, w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"), w!("AppsUseLightTheme"), RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as _), Some(&mut n)); }
    v != 0
}
/// Выбор темы по порядку: как в Windows, светлая, тёмная.
pub const LOOKS: [&str; 3] = ["Авто", "Светлая", "Тёмная"];
pub fn now() -> &'static Theme {
    let light = match super::settings::SET.look.load(std::sync::atomic::Ordering::Relaxed) { 1 => true, 2 => false, _ => light() };
    if light { &LIGHT } else { &DARK }
}
