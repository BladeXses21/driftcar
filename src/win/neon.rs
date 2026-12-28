//! Неон в окне настроек: чей меняем и как выглядят кружки цветов.
use super::{draw::*, icons, settings, theme::Theme};
use driftcar::glow::{neon_color, NEONS};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

/// Чей неон меняем: номер скина.
pub static WHO: AtomicUsize = AtomicUsize::new(usize::MAX);
pub fn who() -> usize {
    let (k, mine) = (WHO.load(Relaxed), settings::skins());
    if mine.contains(&k) { k } else { mine.first().copied().unwrap_or(0) }
}
pub const COUNT: usize = NEONS.len();
pub fn name(i: usize) -> &'static str { NEONS[i].1 }
/// Меняется ли цвет сам по себе.
pub fn alive(i: usize) -> bool { i >= 11 }

pub fn swatch(cv: &mut Canvas, th: &Theme, i: usize, x: f32, y: f32, rad: f32, t: f32) {
    match i {
        0 => { // без неона: перечёркнутый кружок
            cv.disc(x, y, rad, th.well);
            cv.arc(x, y, rad - 0.7, 0.0, std::f32::consts::TAU, 1.4, th.dim.a(0.8));
            let q = (rad - 0.7) * 0.7;
            cv.line(&[[x - q, y + q], [x + q, y - q]], 1.4, th.dim.a(0.8), false);
        }
        10 | 11 => cv.wheel(x, y, rad, |a| neon_color(i, a, t, 0)),
        _ => cv.disc(x, y, rad, Col { c: neon_color(i, 0.25, t, (t * 1.6) as u32), a: 1.0 }),
    }
    if i == 9 && !th.dark { cv.arc(x, y, rad - 0.5, 0.0, std::f32::consts::TAU, 1.0, th.dim.a(0.6)); }
    if i == 12 { icons::note(cv, x - 0.6, y, hex(0x101014)); } // цвет меняет музыка
}
