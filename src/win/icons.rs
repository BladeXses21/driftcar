//! Значки разделов, нарисованные линиями. Поле 18 на 18, центр в (x, y).
use super::draw::{r, Canvas, Col};
use std::f32::consts::{PI, TAU};

pub fn section(cv: &mut Canvas, i: usize, x: f32, y: f32, col: Col) {
    let t = 1.5;
    let at = |p: &[[f32; 2]]| p.iter().map(|q| [x + q[0], y + q[1]]).collect::<Vec<_>>();
    match i {
        0 => { // путь из точки в точку
            let mut p = vec![[x - 5.4, y - 5.2]];
            for k in 0..=12 { let a = -PI / 2.0 + PI * k as f32 / 12.0; p.push([x + 3.4 + 2.6 * a.cos(), y - 2.6 + 2.6 * a.sin()]); }
            for k in 0..=12 { let a = -PI / 2.0 - PI * k as f32 / 12.0; p.push([x - 3.4 + 2.6 * a.cos(), y + 2.6 + 2.6 * a.sin()]); }
            p.push([x + 5.4, y + 5.2]);
            cv.line(&p, t, col, false);
            cv.disc(x - 5.6, y - 5.2, 2.3, col);
            cv.disc(x + 5.6, y + 5.2, 2.3, col);
        }
        1 => { // машина сверху
            cv.frame(&r(x - 4.5, y - 8.0, 9.0, 16.0), 3.5, t, col);
            cv.line(&at(&[[-2.2, -2.2], [0.0, -2.9], [2.2, -2.2]]), t, col, false);
            cv.line(&at(&[[-2.0, 4.0], [2.0, 4.0]]), t, col, false);
            for (a, b) in [(-6.3, -4.0), (6.3, -4.0), (-6.3, 4.0), (6.3, 4.0)] { cv.line(&at(&[[a, b - 1.0], [a, b + 1.0]]), t, col, false); }
        }
        2 => for (a, b) in [(-5.6, 2.0), (0.0, -3.0), (5.6, 2.0)] { // три машины клином
            cv.rect(&r(x + a - 2.1, y + b - 4.0, 4.2, 8.0), 1.7, col);
        },
        3 => { // прибор со стрелкой
            cv.arc(x, y + 2.0, 7.4, PI * 0.88, PI * 2.12, t, col);
            cv.line(&at(&[[0.0, 2.0], [3.4, -1.8]]), t, col, false);
            cv.disc(x, y + 2.0, 1.8, col);
        }
        4 => { // вспышка: большая искра и маленькая
            for (a, b, s) in [(-1.6, 1.2, 6.4f32), (5.4, -5.4, 3.0)] {
                let p: Vec<[f32; 2]> = (0..32).map(|k| { let q = k as f32 / 32.0 * TAU; let d = s * (0.30 + 0.70 * (2.0 * q).cos().abs().powf(3.0)); [x + a + d * q.cos(), y + b + d * q.sin()] }).collect();
                cv.line(&p, 1.3, col, true);
            }
        }
        5 => { // руль
            cv.arc(x, y, 7.2, 0.0, TAU, t, col);
            cv.disc(x, y, 2.3, col);
            cv.line(&at(&[[-7.0, -0.6], [0.0, -0.2], [7.0, -0.6]]), t, col, false);
            cv.line(&at(&[[0.0, 0.0], [0.0, 7.0]]), t, col, false);
        }
        6 => { // дорога змейкой
            for d in [-3.0f32, 3.0] {
                let p: Vec<_> = (0..=20).map(|k| { let q = k as f32 / 20.0; [x + d + 3.2 * (q * TAU).sin(), y - 7.6 + 15.2 * q] }).collect();
                cv.line(&p, t, col, false);
            }
        }
        _ => { // стрелка по кругу
            cv.arc(x, y, 6.6, -PI * 0.28, PI * 1.45, t, col);
            cv.line(&at(&[[4.9, -8.0], [4.9, -4.4], [1.3, -4.4]]), t, col, false);
        }
    }
}
pub fn check(cv: &mut Canvas, x: f32, y: f32, col: Col) { cv.line(&[[x - 4.5, y + 0.3], [x - 1.4, y + 3.4], [x + 4.6, y - 3.6]], 1.8, col, false); }
/// Две галочки вверх и вниз: здесь раскрывается список.
pub fn updown(cv: &mut Canvas, x: f32, y: f32, col: Col) {
    cv.line(&[[x - 3.0, y - 2.2], [x, y - 5.0], [x + 3.0, y - 2.2]], 1.5, col, false);
    cv.line(&[[x - 3.0, y + 2.2], [x, y + 5.0], [x + 3.0, y + 2.2]], 1.5, col, false);
}
pub fn note(cv: &mut Canvas, x: f32, y: f32, col: Col) {
    cv.disc(x - 2.6, y + 3.6, 2.1, col);
    cv.disc(x + 3.0, y + 2.4, 2.1, col);
    cv.line(&[[x - 1.1, y + 3.4], [x - 1.1, y - 3.6], [x + 4.5, y - 4.8], [x + 4.5, y + 2.2]], 1.4, col, false);
}
