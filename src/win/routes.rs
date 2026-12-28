//! Плитки маршрутов: линия и точки, которые по ней едут.
use super::{panel, settings, settings::SET};
use driftcar::route::{preview, FREE, MIX, ROUTES};
use std::cell::RefCell;
use std::sync::atomic::Ordering::Relaxed;
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::WindowsAndMessaging::*;

const COLS: i32 = 5;
struct St { hover: Option<usize>, t: f32, font: HFONT }
thread_local! { static ST: RefCell<Option<St>> = const { RefCell::new(None) }; }

pub unsafe fn register(hi: HINSTANCE) {
    RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc_), hInstance: hi, lpszClassName: w!("DriftCarRoutes"), hCursor: LoadCursorW(None, IDC_HAND).unwrap_or_default(), ..Default::default() });
}
fn cell(i: usize, r: &RECT) -> RECT {
    let (w, h) = (r.right / COLS, r.bottom / 2);
    let g = (w / 40).max(2);
    let (x, y) = (i as i32 % COLS * w, i as i32 / COLS * h);
    RECT { left: x + g, top: y + g, right: x + w - g, bottom: y + h - g }
}
unsafe fn hit(h: HWND) -> Option<usize> {
    let mut p = POINT::default();
    let _ = GetCursorPos(&mut p);
    if WindowFromPoint(p) != h { return None; }
    let _ = ScreenToClient(h, &mut p);
    let mut r = RECT::default();
    let _ = GetClientRect(h, &mut r);
    (0..ROUTES.len()).find(|i| { let c = cell(*i, &r); p.x >= c.left && p.x < c.right && p.y >= c.top && p.y < c.bottom })
}
fn rgb(r: u32, g: u32, b: u32) -> COLORREF { COLORREF(r | g << 8 | b << 16) }

/// Линии плитки: (маршрут, центр по x, ширина, высота).
fn parts(i: usize, w: f32, h: f32) -> Vec<(Vec<[f32; 2]>, f32)> {
    match i {
        FREE => { // свободная езда: дуги разного размера
            let mut v = vec![];
            for (x, y, r, a, b) in [(-0.30, 0.05, 0.42, 0.4, 6.2), (0.12, -0.12, 0.30, 3.3, 8.4), (0.34, 0.14, 0.34, 2.2, 7.6)] {
                v.push(((0..60).map(|k| { let t: f32 = a + (b - a) * k as f32 / 59.0; [x * w + r * h * t.cos(), y * h + r * h * t.sin()] }).collect(), 0.0));
            }
            v
        }
        MIX => [(3usize, -0.32f32), (6, 0.0), (5, 0.32)].iter().map(|(k, x)| (preview(*k, w * 0.27, h * 0.62), x * w)).collect(),
        _ => vec![(preview(i, w, h), 0.0)],
    }
}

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
    let on = SET.route.load(Relaxed);
    let dpi = GetDpiForSystem() as f32 / 96.0;
    ST.with(|s| {
        let s = s.borrow();
        let Some(s) = s.as_ref() else { return };
        for i in 0..ROUTES.len() {
            let c = cell(i, &r);
            let (picked, over) = (on == i, s.hover == Some(i));
            let bg = if picked { rgb(226, 238, 253) } else if over { rgb(240, 242, 246) } else { rgb(247, 248, 250) };
            let line = if picked { rgb(38, 112, 220) } else if over { rgb(160, 168, 182) } else { rgb(222, 226, 232) };
            let (br, pen) = (CreateSolidBrush(bg), CreatePen(PS_SOLID, if picked { 2 } else { 1 }, line));
            let (ob, op) = (SelectObject(mem, br), SelectObject(mem, pen));
            let q = (c.right - c.left) / 12;
            let _ = RoundRect(mem, c.left, c.top, c.right, c.bottom, q, q);
            SelectObject(mem, ob); SelectObject(mem, op);
            let _ = DeleteObject(br); let _ = DeleteObject(pen);
            let (w, hh) = ((c.right - c.left) as f32, (c.bottom - c.top) as f32);
            let (cx, cy) = (c.left as f32 + w / 2.0, c.top as f32 + hh * 0.42);
            let ink = if picked { rgb(38, 112, 220) } else { rgb(120, 128, 142) };
            let pen = CreatePen(PS_SOLID, (2.0 * dpi).round() as i32, ink);
            let op = SelectObject(mem, pen);
            let lines = parts(i, w * 0.72, hh * 0.56);
            for (p, dx) in &lines {
                let mut pts: Vec<POINT> = p.iter().map(|q| POINT { x: (cx + dx + q[0]).round() as i32, y: (cy + q[1]).round() as i32 }).collect();
                if i != FREE { pts.push(pts[0]); }
                let _ = Polyline(mem, &pts);
            }
            SelectObject(mem, op);
            let _ = DeleteObject(pen);
            // едут по выбранной и по той, что под мышью
            if picked || over {
                let (br, pen) = (CreateSolidBrush(rgb(240, 96, 32)), CreatePen(PS_SOLID, 1, rgb(240, 96, 32)));
                let (ob, op) = (SelectObject(mem, br), SelectObject(mem, pen));
                let rr = 3.2 * dpi;
                for (p, dx) in &lines { for k in 0..if i == FREE || i == MIX { 1 } else { 3 } {
                    let u = (s.t * if i == MIX { 0.35 } else { 0.16 } - 0.055 * k as f32).rem_euclid(1.0);
                    let u = if i == FREE { let v = u * 2.0; if v > 1.0 { 2.0 - v } else { v } } else { u };
                    let q = p[((u * p.len() as f32) as usize).min(p.len() - 1)];
                    let (x, y) = (cx + dx + q[0], cy + q[1]);
                    let _ = Ellipse(mem, (x - rr) as i32, (y - rr) as i32, (x + rr + 1.0) as i32, (y + rr + 1.0) as i32);
                }}
                SelectObject(mem, ob); SelectObject(mem, op);
                let _ = DeleteObject(br); let _ = DeleteObject(pen);
            }
            SelectObject(mem, s.font);
            SetTextColor(mem, rgb(40, 44, 52));
            let mut t: Vec<u16> = ROUTES[i].encode_utf16().collect();
            let mut tr = RECT { left: c.left, top: c.top + (hh * 0.77) as i32, right: c.right, bottom: c.bottom };
            DrawTextW(mem, &mut t, &mut tr, DT_CENTER | DT_NOPREFIX | DT_SINGLELINE);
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
            let f = CreateFontW(-12 * GetDpiForSystem() as i32 / 96, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET.0 as u32, 0, 0, CLEARTYPE_QUALITY.0 as u32, 0, w!("Segoe UI"));
            ST.with(|s| *s.borrow_mut() = Some(St { hover: None, t: 0.0, font: f }));
            SetTimer(h, 1, 33, None);
            LRESULT(0)
        }
        WM_TIMER => {
            if !IsWindowVisible(h).as_bool() { return LRESULT(0); }
            let now = hit(h);
            let mut r = RECT::default();
            let _ = GetClientRect(h, &mut r);
            ST.with(|s| {
                let Ok(mut s) = s.try_borrow_mut() else { return };
                let Some(s) = s.as_mut() else { return };
                s.t += 0.033;
                for i in [s.hover, now, Some(SET.route.load(Relaxed))].into_iter().flatten() { let _ = InvalidateRect(h, Some(&cell(i.min(MIX), &r)), false); }
                s.hover = now;
            });
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            if let Some(i) = hit(h) {
                settings::set_route(i);
                settings::save();
                panel::sync();
                let _ = InvalidateRect(h, None, false);
            }
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => { paint(h); LRESULT(0) }
        WM_DESTROY => { if let Some(s) = ST.with(|s| s.borrow_mut().take()) { let _ = DeleteObject(s.font); } LRESULT(0) }
        _ => DefWindowProcW(h, msg, wp, l),
    }
}
