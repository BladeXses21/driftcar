//! Сетка скинов с предпросмотром. Под мышью машина крутится, клик добавляет её в гараж или убирает.
use super::{neon, settings, tray};
use driftcar::glow::swatch;
use driftcar::skins::{count, skin, Art};
use std::cell::{Cell, RefCell};
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Controls::SetScrollInfo;
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::WindowsAndMessaging::*;

const COLS: i32 = 8;
struct Tile { art: Art, drawn: bool }
struct St { rev: u32, tiles: Vec<Option<Tile>>, hover: Option<usize>, turn: f32, font: HFONT, bold: HFONT }
const ROWS: i32 = 4; // видно сразу, остальное прокруткой
thread_local! { static ST: RefCell<Option<St>> = const { RefCell::new(None) }; static TOP: Cell<i32> = const { Cell::new(0) }; }
const REST: f32 = -0.42; // под каким углом стоит машина в покое

pub unsafe fn register(hi: HINSTANCE) {
    RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc_), hInstance: hi, lpszClassName: w!("DriftCarGallery"), hCursor: LoadCursorW(None, IDC_HAND).unwrap_or_default(), ..Default::default() });
}

fn cell(i: usize, r: &RECT) -> RECT {
    let (w, h) = (r.right / COLS, r.bottom / ROWS);
    let (x, y) = (i as i32 % COLS * w, i as i32 / COLS * h - TOP.get());
    let g = (w / 26).max(2);
    RECT { left: x + g, top: y + g, right: x + w - g, bottom: y + h - g }
}

/// Прокрутить к положению `to` (в пикселях) и обновить полосу.
unsafe fn scroll(h: HWND, to: i32) {
    let mut r = RECT::default();
    let _ = GetClientRect(h, &mut r);
    let all = (count() as i32 + COLS - 1) / COLS * (r.bottom / ROWS);
    TOP.set(to.clamp(0, (all - r.bottom / ROWS * ROWS).max(0)));
    let i = SCROLLINFO { cbSize: std::mem::size_of::<SCROLLINFO>() as u32, fMask: SIF_PAGE | SIF_POS | SIF_RANGE, nMin: 0, nMax: all - 1, nPage: (r.bottom / ROWS * ROWS) as u32, nPos: TOP.get(), nTrackPos: 0 };
    SetScrollInfo(h, SB_VERT, &i, true);
    let _ = InvalidateRect(h, None, false);
}

unsafe fn hit(h: HWND) -> Option<usize> {
    let mut p = POINT::default();
    let _ = GetCursorPos(&mut p);
    if WindowFromPoint(p) != h { return None; }
    let _ = ScreenToClient(h, &mut p);
    let mut r = RECT::default();
    let _ = GetClientRect(h, &mut r);
    (0..count()).find(|i| { let c = cell(*i, &r); p.x >= c.left && p.x < c.right && p.y >= c.top && p.y < c.bottom })
}

fn dot(c: &RECT) -> RECT { let d = (c.right - c.left) / 5; RECT { left: c.left + 4, top: c.top + 4, right: c.left + 4 + d, bottom: c.top + 4 + d } }
fn rgb(r: u32, g: u32, b: u32) -> COLORREF { COLORREF(r | g << 8 | b << 16) }

unsafe fn paint(h: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let dc = BeginPaint(h, &mut ps);
    let mut r = RECT::default();
    let _ = GetClientRect(h, &mut r);
    let mem = CreateCompatibleDC(dc);
    let bmp = CreateCompatibleBitmap(dc, r.right, r.bottom);
    let old = SelectObject(mem, bmp);
    FillRect(mem, &r, GetSysColorBrush(COLOR_WINDOW));
    SetBkMode(mem, TRANSPARENT);
    let mine = settings::skins();
    let who = neon::who();
    ST.with(|s| {
        let mut s = s.borrow_mut();
        let Some(s) = s.as_mut() else { return };
        s.tiles.resize_with(count().max(s.tiles.len()), || None);
        for i in 0..count() {
            let c = cell(i, &r);
            if !RectVisible(dc, &c).as_bool() { continue; }
            let (picked, over) = (mine.iter().position(|k| *k == i), s.hover == Some(i));
            let bg = if picked.is_some() { [226u32, 238, 253] } else if over { [240, 242, 246] } else { [247, 248, 250] };
            let line = if picked.is_some() { rgb(38, 112, 220) } else if over { rgb(160, 168, 182) } else { rgb(222, 226, 232) };
            let (br, pen) = (CreateSolidBrush(rgb(bg[0], bg[1], bg[2])), CreatePen(PS_SOLID, if picked.is_some() { 2 } else { 1 }, line));
            let (ob, op) = (SelectObject(mem, br), SelectObject(mem, pen));
            let rad = (c.right - c.left) / 9;
            let _ = RoundRect(mem, c.left, c.top, c.right, c.bottom, rad, rad);
            SelectObject(mem, ob); SelectObject(mem, op);
            let _ = DeleteObject(br); let _ = DeleteObject(pen);

            // машина
            let w = c.right - c.left;
            let scale = w as f32 * 0.42;
            let t = s.tiles[i].get_or_insert_with(|| Tile { art: Art::new(i), drawn: false });
            if over || !t.drawn { t.art.draw(scale, REST + if over { s.turn } else { 0.0 }); t.drawn = !over; }
            let sp = &t.art.sprite;
            let (glow, head) = (settings::neon(i), REST + if over { s.turn } else { 0.0 });
            let unit = scale * skin(i).size;
            let toon = driftcar::skins::is_toon(i);
            let n = w.min(sp.size as i32) - 4;
            let o = (sp.size as i32 - n) / 2;
            let px: Vec<u32> = (0..n * n).map(|k| {
                let q = ((k / n + o) * sp.size as i32 + k % n + o) as usize;
                let sh = sp.shadow[q] as u32 * 80 / 255;
                let (p, a) = (sp.argb[q], 255 - (sp.argb[q] >> 24));
                let mut bg = bg.map(|b| b * (255 - sh) / 255);
                if glow > 0 && a > 0 { // неон под машиной
                    let (x, y) = ((k % n - n / 2) as f32 / unit, (k / n - n / 2) as f32 / unit);
                    let y = if toon { (y - 0.18) / driftcar::car3d::KY } else { y };
                    let (c, g) = swatch(glow, x, y, head, s.turn);
                    for k in 0..3 { bg[k] = (bg[k] as f32 * (1.0 - g) + c[k] * g) as u32; }
                }
                let mix = |b: u32, s: u32| (p >> s & 255) + b * a / 255;
                mix(bg[0], 16).min(255) << 16 | mix(bg[1], 8).min(255) << 8 | mix(bg[2], 0).min(255)
            }).collect();
            let bi = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: n, biHeight: -n, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() }, ..Default::default() };
            let room = (c.bottom - c.top) * 70 / 100;
            // квадрат выше отведённого места: сверху и снизу у него фон, лишнее срезаем
            let (cut, y) = (((n - room) / 2).max(0), c.top + 2 + ((room - n) / 2).max(0));
            let hh = n - cut * 2;
            SetDIBitsToDevice(mem, c.left + (w - n) / 2, y, n as u32, hh as u32, 0, cut, 0, n as u32, px.as_ptr() as _, &bi, DIB_RGB_COLORS);

            SelectObject(mem, s.font);
            SetTextColor(mem, rgb(40, 44, 52));
            let mut name: Vec<u16> = skin(i).name.encode_utf16().collect();
            let mut tr = RECT { left: c.left + 1, top: c.top + room, right: c.right - 1, bottom: c.bottom - 2 };
            DrawTextW(mem, &mut name, &mut tr, DT_CENTER | DT_NOPREFIX);

            if picked.is_some() { // кружок неона: щелчок выбирает машину для полоски внизу
                let d = dot(&c);
                let col = if glow > 0 { let c = driftcar::glow::neon_color(glow, 0.25, 0.0, 0); rgb(c[0] as u32, c[1] as u32, c[2] as u32) } else { rgb(250, 251, 253) };
                let (br, pen) = (CreateSolidBrush(col), CreatePen(PS_SOLID, if who == i { 3 } else { 1 }, if who == i { rgb(38, 112, 220) } else { rgb(150, 158, 172) }));
                let (ob, op) = (SelectObject(mem, br), SelectObject(mem, pen));
                let _ = Ellipse(mem, d.left, d.top, d.right, d.bottom);
                SelectObject(mem, ob); SelectObject(mem, op);
                let _ = DeleteObject(br); let _ = DeleteObject(pen);
            }
            if let Some(k) = picked { // номер в очереди
                let d = w / 5;
                let (br, pen) = (CreateSolidBrush(rgb(38, 112, 220)), CreatePen(PS_SOLID, 1, rgb(38, 112, 220)));
                let (ob, op) = (SelectObject(mem, br), SelectObject(mem, pen));
                let mut b = RECT { left: c.right - d - 4, top: c.top + 4, right: c.right - 4, bottom: c.top + 4 + d };
                let _ = Ellipse(mem, b.left, b.top, b.right, b.bottom);
                SelectObject(mem, ob); SelectObject(mem, op);
                let _ = DeleteObject(br); let _ = DeleteObject(pen);
                SelectObject(mem, s.bold);
                SetTextColor(mem, rgb(255, 255, 255));
                let mut t: Vec<u16> = (k + 1).to_string().encode_utf16().collect();
                DrawTextW(mem, &mut t, &mut b, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            }
        }
    });
    let _ = BitBlt(dc, 0, 0, r.right, r.bottom, mem, 0, 0, SRCCOPY);
    SelectObject(mem, old);
    let _ = DeleteObject(bmp);
    let _ = DeleteDC(mem);
    let _ = EndPaint(h, &ps);
}

unsafe extern "system" fn proc_(h: HWND, msg: u32, wp: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_CREATE => {
            let px = GetDpiForSystem() as i32;
            let f = |size: i32, weight: i32| CreateFontW(-size * px / 96, 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET.0 as u32, 0, 0, CLEARTYPE_QUALITY.0 as u32, 0, w!("Segoe UI"));
            ST.with(|s| *s.borrow_mut() = Some(St { rev: 0, tiles: (0..count()).map(|_| None).collect(), hover: None, turn: 0.0, font: f(12, 400), bold: f(12, 700) }));
            SetTimer(h, 1, 30, None);
            TOP.set(0);
            LRESULT(0)
        }
        WM_TIMER => {
            if !IsWindowVisible(h).as_bool() { return LRESULT(0); }
            if ST.with(|s| s.borrow().as_ref().is_some_and(|s| s.tiles.len() != count())) { // приехали новые машины
                ST.with(|s| if let Some(s) = s.borrow_mut().as_mut() { s.tiles.resize_with(count(), || None) });
                scroll(h, TOP.get());
            }
            let now = hit(h);
            let mut r = RECT::default();
            let _ = GetClientRect(h, &mut r);
            ST.with(|s| {
                let Ok(mut s) = s.try_borrow_mut() else { return };
                let Some(s) = s.as_mut() else { return };
                let rev = settings::SET.skins_rev.load(std::sync::atomic::Ordering::Relaxed);
                if s.rev != rev { s.rev = rev; let _ = InvalidateRect(h, None, false); } // сменили неон
                if s.hover != now {
                    if let Some(i) = s.hover { if let Some(t) = &mut s.tiles[i] { t.drawn = false; } let _ = InvalidateRect(h, Some(&cell(i, &r)), false); }
                    s.hover = now; s.turn = 0.0;
                }
                if let Some(i) = now { s.turn += 0.07; let _ = InvalidateRect(h, Some(&cell(i, &r)), false); }
            });
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            if let Some(i) = hit(h) {
                let mut v = settings::skins();
                let mut r = RECT::default();
                let _ = GetClientRect(h, &mut r);
                let d = dot(&cell(i, &r));
                let (x, y) = ((l.0 & 0xffff) as i32, (l.0 >> 16 & 0xffff) as i32);
                if v.contains(&i) && x < d.right + 3 && y < d.bottom + 3 { // щёлкнули по кружку неона
                    neon::WHO.store(i, std::sync::atomic::Ordering::Relaxed);
                    let _ = InvalidateRect(h, None, false);
                    return LRESULT(0);
                }
                if !v.contains(&i) { neon::WHO.store(i, std::sync::atomic::Ordering::Relaxed); }
                match v.iter().position(|k| *k == i) { Some(p) if v.len() > 1 => { v.remove(p); } Some(_) => {} None => v.push(i) }
                settings::set_skins(v);
                settings::save();
                tray::refresh();
                let _ = InvalidateRect(h, None, false);
            }
            LRESULT(0)
        }
        WM_SIZE => { scroll(h, TOP.get()); LRESULT(0) }
        WM_MOUSEWHEEL => { scroll(h, TOP.get() - (wp.0 >> 16) as i16 as i32 * GetDpiForSystem() as i32 / 96 * 110 / 120); LRESULT(0) }
        WM_VSCROLL => {
            let mut r = RECT::default();
            let _ = GetClientRect(h, &mut r);
            let mut i = SCROLLINFO { cbSize: std::mem::size_of::<SCROLLINFO>() as u32, fMask: SIF_TRACKPOS, ..Default::default() };
            let _ = GetScrollInfo(h, SB_VERT, &mut i);
            let row = r.bottom / ROWS;
            match SCROLLBAR_COMMAND((wp.0 & 0xffff) as i32) {
                SB_LINEUP => scroll(h, TOP.get() - row), SB_LINEDOWN => scroll(h, TOP.get() + row),
                SB_PAGEUP => scroll(h, TOP.get() - row * ROWS), SB_PAGEDOWN => scroll(h, TOP.get() + row * ROWS),
                SB_THUMBTRACK | SB_THUMBPOSITION => scroll(h, i.nTrackPos), _ => {}
            }
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => { paint(h); LRESULT(0) }
        WM_DESTROY => { if let Some(s) = ST.with(|s| s.borrow_mut().take()) { let _ = DeleteObject(s.font); let _ = DeleteObject(s.bold); } LRESULT(0) }
        _ => DefWindowProcW(h, msg, wp, l),
    }
}
