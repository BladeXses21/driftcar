//! Буквы через DirectWrite: сами рисуем их на свой холст, с ровным сглаживанием в обе стороны.
use super::draw::{Canvas, Col, R};
use std::cell::RefCell;
use std::collections::HashMap;
use windows::core::HSTRING;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::DirectWrite::*;

/// Стили текста: начертание и кегль.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum F { Title, Head, Body, Strong, Small, Mini }
impl F {
    fn look(self) -> (usize, f32) { match self { F::Title => (2, 22.0), F::Head => (1, 13.0), F::Body => (0, 14.0), F::Strong => (1, 14.0), F::Small => (0, 12.0), F::Mini => (1, 11.0) } }
}

struct Face { face: IDWriteFontFace, em: f32, asc: f32, desc: f32 }
struct Glyph { x: i32, y: i32, w: i32, map: Vec<u8> }
struct St { dw: IDWriteFactory, faces: [Face; 3], ids: HashMap<(usize, char), (u16, f32)>, pics: HashMap<(usize, u32, u16, u8), Glyph> }
thread_local! { static ST: RefCell<Option<St>> = const { RefCell::new(None) }; }

unsafe fn start() -> windows::core::Result<St> {
    let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
    let mut all = None;
    dw.GetSystemFontCollection(&mut all, false)?;
    let all = all.ok_or(windows::core::Error::from(E_FAIL))?;
    let face = |names: &[&str], weight: i32| -> windows::core::Result<Face> {
        let mut fam = 0;
        for n in names {
            let (mut i, mut ok) = (0, FALSE);
            all.FindFamilyName(&HSTRING::from(*n), &mut i, &mut ok)?;
            if ok.as_bool() { fam = i; break; }
        }
        let face = all.GetFontFamily(fam)?.GetFirstMatchingFont(DWRITE_FONT_WEIGHT(weight), DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL)?.CreateFontFace()?;
        let mut m = DWRITE_FONT_METRICS::default();
        face.GetMetrics(&mut m);
        let em = m.designUnitsPerEm as f32;
        Ok(Face { face, em, asc: m.ascent as f32 / em, desc: m.descent as f32 / em })
    };
    let text = ["Segoe UI Variable Text", "Segoe UI Variable", "Segoe UI", "Noto Sans", "DejaVu Sans", "Tahoma"];
    let show = ["Segoe UI Variable Display", "Segoe UI Variable", "Segoe UI", "Noto Sans", "DejaVu Sans", "Tahoma"];
    Ok(St { faces: [face(&text, 400)?, face(&text, 600)?, face(&show, 600)?], dw, ids: HashMap::new(), pics: HashMap::new() })
}
fn with<T: Default>(f: impl FnOnce(&mut St) -> T) -> T {
    ST.with(|s| {
        let mut s = s.borrow_mut();
        if s.is_none() { match unsafe { start() } { Ok(v) => *s = Some(v), Err(e) => { super::settings::log(&format!("шрифты: {e}")); return T::default(); } } }
        f(s.as_mut().unwrap())
    })
}
/// Окно закрыли: отпустить шрифты и буквы.
pub fn drop_all() { ST.with(|s| *s.borrow_mut() = None); }
/// Сменился масштаб: прежние буквы больше не нужны.
pub fn forget() { ST.with(|s| if let Some(s) = s.borrow_mut().as_mut() { s.pics.clear(); }); }

impl St {
    /// Номер буквы в шрифте и ширина в долях кегля.
    fn id(&mut self, f: usize, c: char) -> (u16, f32) {
        let face = &self.faces[f];
        *self.ids.entry((f, c)).or_insert_with(|| unsafe {
            let mut g = 0u16;
            let _ = face.face.GetGlyphIndices(&(c as u32), 1, &mut g);
            let mut m = DWRITE_GLYPH_METRICS::default();
            let _ = face.face.GetDesignGlyphMetrics(&g, 1, &mut m, false);
            (g, m.advanceWidth as f32 / face.em)
        })
    }
    fn width(&mut self, f: usize, size: f32, s: &str) -> f32 { s.chars().map(|c| self.id(f, c).1 * size).sum() }
    /// Картинка буквы. sub: сдвиг вправо в четвертях точки.
    fn pic(&mut self, f: usize, size: f32, g: u16, sub: u8) -> &Glyph {
        let (dw, face) = (&self.dw, &self.faces[f].face);
        self.pics.entry((f, size.to_bits(), g, sub)).or_insert_with(|| unsafe {
            let none = Glyph { x: 0, y: 0, w: 0, map: vec![] };
            let adv = 0.0f32;
            let run = DWRITE_GLYPH_RUN { fontFace: std::mem::ManuallyDrop::new(Some(face.clone())), fontEmSize: size, glyphCount: 1, glyphIndices: &g, glyphAdvances: &adv, ..Default::default() };
            let a = dw.CreateGlyphRunAnalysis(&run, 1.0, None, DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC, DWRITE_MEASURING_MODE_NATURAL, sub as f32 * 0.25, 0.0);
            drop(std::mem::ManuallyDrop::into_inner(run.fontFace));
            let Ok(a) = a else { return none };
            let Ok(b) = a.GetAlphaTextureBounds(DWRITE_TEXTURE_CLEARTYPE_3x1) else { return none };
            let (w, h) = (b.right - b.left, b.bottom - b.top);
            if w <= 0 || h <= 0 { return none; }
            let mut t = vec![0u8; (w * h * 3) as usize];
            if a.CreateAlphaTexture(DWRITE_TEXTURE_CLEARTYPE_3x1, &b, &mut t).is_err() { return none; }
            Glyph { x: b.left, y: b.top, w, map: t.chunks_exact(3).map(|c| ((c[0] as u32 + c[1] as u32 + c[2] as u32) / 3) as u8).collect() }
        })
    }
}

pub fn width(f: F, s: &str) -> f32 { let (k, size) = f.look(); with(|t| t.width(k, size, s)) }
/// Обрезать с многоточием, если не влезает.
pub fn fit(f: F, s: &str, w: f32) -> String {
    if width(f, s) <= w { return s.to_string(); }
    let mut t: Vec<char> = s.chars().collect();
    while t.pop().is_some() { let q = t.iter().collect::<String>().trim_end().to_string() + "…"; if width(f, &q) <= w { return q; } }
    String::new()
}
/// Разбить на строки не шире `w`, не больше `max`.
pub fn wrap(f: F, s: &str, w: f32, max: usize) -> Vec<String> {
    let mut v: Vec<String> = vec![];
    let mut cur = String::new();
    let mut words = s.split(' ').peekable();
    while let Some(q) = words.next() {
        let t = if cur.is_empty() { q.to_string() } else { format!("{cur} {q}") };
        if cur.is_empty() || width(f, &t) <= w { cur = t; continue; }
        if v.len() + 1 == max { // последняя строка: остаток с многоточием
            let rest = words.fold(t, |a, b| a + " " + b);
            v.push(fit(f, &rest, w));
            return v;
        }
        v.push(std::mem::replace(&mut cur, q.to_string()));
    }
    v.push(fit(f, &cur, w));
    v
}
/// Строка по высоте в середине прямоугольника. at: 0 слева, 0.5 по центру, 1 справа.
pub fn put(cv: &mut Canvas, f: F, s: &str, q: &R, at: f32, col: Col) {
    if s.is_empty() || col.a < 0.004 { return; }
    let (k, size) = f.look();
    let px = size * cv.k;
    with(|t| {
        let w = t.width(k, px, s);
        let mut x = q.x * cv.k + (q.w * cv.k - w) * at;
        let y = (q.cy() * cv.k + px * (t.faces[k].asc - t.faces[k].desc) / 2.0).round() as i32;
        for c in s.chars() {
            let (g, adv) = t.id(k, c);
            let quarter = (x * 4.0).round() as i32;
            let p = t.pic(k, px, g, quarter.rem_euclid(4) as u8);
            let (gx, gy, gw) = (quarter.div_euclid(4) + p.x, y + p.y, p.w);
            cv.glyph(gx, gy, gw, &p.map, col);
            x += adv * px;
        }
    });
}
