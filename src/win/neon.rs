//! Полоска под скинами: цвет неона для выбранной машины.
use super::settings;
use driftcar::{glow::{neon_color, NEONS}, skins::skin};
use std::cell::RefCell;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Чей неон меняем: номер скина.
pub static WHO: AtomicUsize = AtomicUsize::new(usize::MAX);
pub fn who() -> usize {
    let (k, mine) = (WHO.load(Relaxed), settings::skins());
    if mine.contains(&k) { k } else { mine.first().copied().unwrap_or(0) }
}
struct St { hover: Option<usize>, t: f32, seen: (usize, usize), font: HFONT, bold: HFONT }
thread_local! { static ST: RefCell<Option<St>> = const { RefCell::new(None) }; }
const LEFT: i32 = 236; // место под подпись

pub unsafe fn register(hi: HINSTANCE) {
    RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc_), hInstance: hi, lpszClassName: w!("DriftCarNeon"), hCursor: LoadCursorW(None, IDC_HAND).unwrap_or_default(), ..Default::default() });
}
fn px(v: i32) -> i32 { v * unsafe { GetDpiForSystem() } as i32 / 96 }
fn cell(i: usize, r: &RECT) -> RECT {
    let d = px(26);
    let w = (r.right - px(LEFT)) / NEONS.len() as i32;
    let x = px(LEFT) + w * i as i32 + (w - d) / 2;
    RECT { left: x, top: (r.bottom - d) / 2, right: x + d, bottom: (r.bottom + d) / 2 }
}
unsafe fn hit(h: HWND) -> Option<usize> {
    let mut p = POINT::default();
    let _ = GetCursorPos(&mut p);
    if WindowFromPoint(p) != h { return None; }
    let _ = ScreenToClient(h, &mut p);
    let mut r = RECT::default();
    let _ = GetClientRect(h, &mut r);
    let m = px(3);
    (0..NEONS.len()).find(|i| { let c = cell(*i, &r); p.x >= c.left - m && p.x < c.right + m && p.y >= c.top - m && p.y < c.bottom + m })
}
fn rgb(c: [f32; 3]) -> COLORREF { COLORREF(c[0] as u32 | (c[1] as u32) << 8 | (c[2] as u32) << 16) }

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
    let car = who();
    let on = settings::neon(car);
    ST.with(|s| {
        let s = s.borrow();
        let Some(s) = s.as_ref() else { return };
        let of = SelectObject(mem, s.bold);
        SetTextColor(mem, rgb([40.0, 44.0, 52.0]));
        let line = |t: String, y: i32| { let mut t: Vec<u16> = t.encode_utf16().collect(); let mut q = RECT { left: px(6), top: y, right: px(LEFT - 4), bottom: y + px(18) }; DrawTextW(mem, &mut t, &mut q, DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS); };
        line(format!("Неон: {}", skin(car).name.replace('\n', " ")), r.bottom / 2 - px(18));
        SelectObject(mem, s.font);
        SetTextColor(mem, rgb([110.0, 116.0, 128.0]));
        line(NEONS[s.hover.unwrap_or(on)].1.to_string(), r.bottom / 2);
        for i in 0..NEONS.len() {
            let c = cell(i, &r);
            let (cx, cy, d) = ((c.left + c.right) / 2, (c.top + c.bottom) / 2, c.right - c.left);
            if i == on || s.hover == Some(i) { // обводка выбранного
                let g = px(4);
                let pen = CreatePen(PS_SOLID, px(2), if i == on { COLORREF(38 | 112 << 8 | 220 << 16) } else { COLORREF(0xc4bcb4) });
                let (op, ob) = (SelectObject(mem, pen), SelectObject(mem, GetStockObject(NULL_BRUSH)));
                let _ = Ellipse(mem, c.left - g, c.top - g, c.right + g, c.bottom + g);
                SelectObject(mem, op); SelectObject(mem, ob); let _ = DeleteObject(pen);
            }
            let color = |t: f32| neon_color(i, t, s.t, (s.t * 1.6) as u32);
            // живые цвета рисуем секторами
            let parts = match i { 10 => 2, 11 => 24, _ => 1 };
            for k in 0..parts {
                let t = if parts == 2 { [0.25, 0.75][k] } else { k as f32 / parts as f32 };
                let col = if i == 0 { rgb([246.0, 247.0, 249.0]) } else { rgb(color(t)) };
                let (br, pen) = (CreateSolidBrush(col), CreatePen(PS_SOLID, 1, if i == 0 || i == 9 { COLORREF(0xb4aaa0) } else { col }));
                let (ob, op) = (SelectObject(mem, br), SelectObject(mem, pen));
                if parts == 1 { let _ = Ellipse(mem, c.left, c.top, c.right, c.bottom); }
                else {
                    let p = |t: f32| { let a = t * std::f32::consts::TAU; (cx + (a.cos() * d as f32 * 4.0) as i32, cy + (a.sin() * d as f32 * 4.0) as i32) };
                    let (a, b) = (p(k as f32 / parts as f32), p((k + 1) as f32 / parts as f32));
                    let _ = Pie(mem, c.left, c.top, c.right, c.bottom, b.0, b.1, a.0, a.1);
                }
                SelectObject(mem, ob); SelectObject(mem, op); let _ = DeleteObject(br); let _ = DeleteObject(pen);
            }
            if i == 0 { // перечёркнутый кружок
                let pen = CreatePen(PS_SOLID, px(2), COLORREF(0x9c9288));
                let op = SelectObject(mem, pen);
                let q = d * 30 / 100;
                let _ = MoveToEx(mem, cx - q, cy + q, None); let _ = LineTo(mem, cx + q, cy - q);
                SelectObject(mem, op); let _ = DeleteObject(pen);
            }
            if i == 12 { // нота: цвет меняет музыка
                SetTextColor(mem, rgb([255.0; 3]));
                let mut t: Vec<u16> = "♪".encode_utf16().collect();
                let mut q = c;
                SelectObject(mem, s.bold);
                DrawTextW(mem, &mut t, &mut q, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            }
        }
        SelectObject(mem, of);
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
            let f = |size: i32, weight: i32| CreateFontW(-px(size), 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET.0 as u32, 0, 0, CLEARTYPE_QUALITY.0 as u32, 0, w!("Segoe UI"));
            ST.with(|s| *s.borrow_mut() = Some(St { hover: None, t: 0.0, seen: (0, 0), font: f(12, 400), bold: f(13, 600) }));
            SetTimer(h, 1, 50, None);
            LRESULT(0)
        }
        WM_TIMER => {
            if !IsWindowVisible(h).as_bool() { return LRESULT(0); }
            let (now, seen) = (hit(h), (who(), settings::neon(who())));
            let mut r = RECT::default();
            let _ = GetClientRect(h, &mut r);
            ST.with(|s| {
                let Ok(mut s) = s.try_borrow_mut() else { return };
                let Some(s) = s.as_mut() else { return };
                s.t += 0.05;
                if s.hover != now || s.seen != seen { s.hover = now; s.seen = seen; let _ = InvalidateRect(h, None, false); }
                else { for i in 11..13 { let _ = InvalidateRect(h, Some(&cell(i, &r)), false); } }
            });
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            if let Some(i) = hit(h) { settings::set_neon(who(), i); settings::save(); let _ = InvalidateRect(h, None, false); }
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => { paint(h); LRESULT(0) }
        WM_DESTROY => { if let Some(s) = ST.with(|s| s.borrow_mut().take()) { let _ = DeleteObject(s.font); let _ = DeleteObject(s.bold); } LRESULT(0) }
        _ => DefWindowProcW(h, msg, wp, l),
    }
}
