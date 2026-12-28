//! Окно настроек с ползунками. Всё применяется сразу, пока двигаешь.
use super::settings::{self, SET, SILENT, SLIDERS};
use std::cell::RefCell;
use std::sync::atomic::Ordering::Relaxed;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::WindowsAndMessaging::*;

const ID_TOP: usize = 200;
const ID_FOLLOW: usize = 201;
const ID_RESET: usize = 202;
const ID_POP: usize = 203;
// сообщения трекбара (WM_USER + n)
const GETPOS: u32 = 0x400;
const SETPOS: u32 = 0x405;
const SETRANGE: u32 = 0x406;
const SETPAGE: u32 = 0x415;
const SETLINE: u32 = 0x417;

#[derive(Default)]
struct Ui { win: HWND, bars: Vec<HWND>, vals: Vec<HWND>, top: HWND, follow: HWND, status: HWND, fonts: Vec<HFONT> }
thread_local! { static UI: RefCell<Ui> = RefCell::new(Ui::default()); }

pub fn window() -> HWND { UI.with(|u| u.try_borrow().map(|u| u.win).unwrap_or_default()) }

unsafe fn text(h: HWND, s: &str) { let _ = SetWindowTextW(h, &HSTRING::from(s)); }
fn shown(i: usize, v: u32) -> String { if v == 0 { "нет".into() } else { let _ = i; format!("{v}%") } }

pub unsafe fn open() {
    let old = window();
    if !old.is_invalid() { let _ = ShowWindow(old, SW_RESTORE); let _ = SetForegroundWindow(old); return; }
    let hi: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
    let _ = InitCommonControlsEx(&INITCOMMONCONTROLSEX { dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: ICC_BAR_CLASSES | ICC_STANDARD_CLASSES });
    let cls = w!("DriftCarPanel");
    RegisterClassW(&WNDCLASSW {
        lpfnWndProc: Some(proc_), hInstance: hi, lpszClassName: cls, hbrBackground: HBRUSH((COLOR_WINDOW.0 + 1) as _),
        hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), hIcon: LoadIconW(hi, PCWSTR(1 as _)).unwrap_or_default(), ..Default::default()
    });
    let dpi = GetDpiForSystem() as i32;
    let px = |v: i32| v * dpi / 96;
    let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
    let mut r = RECT { left: 0, top: 0, right: px(700), bottom: px(376) };
    let _ = AdjustWindowRectEx(&mut r, style, false, WINDOW_EX_STYLE(0));
    let mut wa = RECT::default();
    let _ = SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut wa as *mut _ as _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
    let (ww, wh) = (r.right - r.left, r.bottom - r.top);
    let Ok(win) = CreateWindowExW(WINDOW_EX_STYLE(0), cls, w!("Настройки машинки"), style,
        wa.left + (wa.right - wa.left - ww) / 2, (wa.top + (wa.bottom - wa.top - wh) / 2).max(wa.top), ww, wh, None, None, hi, None) else { return };

    let font = |size: i32, weight: i32| CreateFontW(-px(size), 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET.0 as u32, 0, 0, CLEARTYPE_QUALITY.0 as u32, 0, w!("Segoe UI"));
    let (body, bold) = (font(13, 400), font(14, 600));
    let add = |c: PCWSTR, s: &str, st: u32, x: i32, y: i32, w: i32, h: i32, id: usize, f: HFONT| -> HWND {
        let v = CreateWindowExW(WINDOW_EX_STYLE(0), c, &HSTRING::from(s), WS_CHILD | WS_VISIBLE | WINDOW_STYLE(st), px(x), px(y), px(w), px(h), win, HMENU(id as _), hi, None).unwrap_or_default();
        SendMessageW(v, WM_SETFONT, WPARAM(f.0 as usize), LPARAM(1));
        v
    };
    let (stat, btn, tab) = (w!("STATIC"), w!("BUTTON"), WS_TABSTOP.0);
    let mut ui = Ui { win, fonts: vec![body, bold], ..Default::default() };
    let cols: [(i32, &[(&str, std::ops::Range<usize>)]); 2] = [(20, &[("Езда", 0..6)]), (365, &[("Дым", 6..9), ("Выхлоп", 9..11)])];
    for (x, groups) in cols {
        let mut y = 14;
        for (title, range) in groups {
            add(stat, title, 0, x, y, 200, 22, 0, bold);
            y += 26;
            for i in range.clone() {
                let s = &SLIDERS[i];
                let v = SET.vals[i].load(Relaxed);
                add(stat, s.name, 0, x, y + 5, 124, 20, 0, body);
                let b = add(w!("msctls_trackbar32"), s.name, tab | 0x10, x + 124, y, 150, 28, 100 + i, body); // 0x10 = без делений
                SendMessageW(b, SETRANGE, WPARAM(1), LPARAM((s.min | s.max << 16) as isize));
                SendMessageW(b, SETLINE, WPARAM(0), LPARAM(5));
                SendMessageW(b, SETPAGE, WPARAM(0), LPARAM(20));
                SendMessageW(b, SETPOS, WPARAM(1), LPARAM(v as isize));
                ui.bars.push(b);
                ui.vals.push(add(stat, &shown(i, v), 0, x + 278, y + 5, 44, 20, 0, body));
                y += 34;
            }
            y += 10;
        }
    }
    ui.top = add(btn, "Поверх всех окон", tab | BS_AUTOCHECKBOX as u32, 20, 258, 200, 24, ID_TOP, body);
    ui.follow = add(btn, "Ехать за курсором", tab | BS_AUTOCHECKBOX as u32, 20, 286, 200, 24, ID_FOLLOW, body);
    add(btn, "Пробный выстрел", tab, 365, 280, 150, 30, ID_POP, body);
    add(btn, "Сбросить всё", tab, 527, 280, 128, 30, ID_RESET, body);
    ui.status = add(stat, "", 0, 20, 328, 660, 40, 0, body);
    UI.with(|u| *u.borrow_mut() = ui);
    sync();
    status();
    SetTimer(win, 1, 250, None);
    let _ = ShowWindow(win, SW_SHOW);
    let _ = SetForegroundWindow(win);
}

/// Галочки могли поменять из меню трея.
pub unsafe fn sync() {
    let (top, follow) = UI.with(|u| u.try_borrow().map(|u| (u.top, u.follow)).unwrap_or_default());
    if top.is_invalid() { return; }
    SendMessageW(top, BM_SETCHECK, WPARAM(SET.on_top.load(Relaxed) as usize), LPARAM(0));
    SendMessageW(follow, BM_SETCHECK, WPARAM(SET.follow.load(Relaxed) as usize), LPARAM(0));
}

unsafe fn status() {
    let s = match SET.heard.load(Relaxed) {
        SILENT => "Музыка: не слышу. Если она играет, значит, звук до машинки не доходит.".to_string(),
        v => format!("Музыка: слышу, накал {v}%.{}", if SET.follow.load(Relaxed) { " Машинка едет за курсором, поэтому сама не катается." } else { "" }),
    };
    let h = UI.with(|u| u.try_borrow().map(|u| u.status).unwrap_or_default());
    if h.is_invalid() { return; }
    let mut b = [0u16; 256];
    let n = GetWindowTextW(h, &mut b) as usize;
    if String::from_utf16_lossy(&b[..n]) != s { text(h, &s); }
}

unsafe extern "system" fn proc_(h: HWND, msg: u32, wp: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_HSCROLL => {
            let bar = HWND(l.0 as _);
            let hit = UI.with(|u| u.try_borrow().ok().and_then(|u| u.bars.iter().position(|b| *b == bar).map(|i| (i, u.vals[i]))));
            if let Some((i, lab)) = hit {
                let mut v = SendMessageW(bar, GETPOS, WPARAM(0), LPARAM(0)).0 as u32;
                if v.abs_diff(100) <= 3 { v = 100; } // около середины прилипает к исходному значению
                settings::put(i, v);
                text(lab, &shown(i, v));
                if wp.0 & 0xffff == 8 { settings::save(); } // отпустили
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            match wp.0 & 0xffff {
                ID_TOP => { SET.on_top.fetch_xor(true, Relaxed); settings::save(); sync(); }
                ID_FOLLOW => { SET.follow.fetch_xor(true, Relaxed); settings::save(); sync(); status(); }
                ID_POP => SET.test_pop.store(true, Relaxed),
                ID_RESET => {
                    let all = UI.with(|u| { let u = u.borrow(); u.bars.iter().copied().zip(u.vals.iter().copied()).collect::<Vec<_>>() });
                    for (i, (b, t)) in all.into_iter().enumerate() {
                        settings::put(i, 100);
                        SendMessageW(b, SETPOS, WPARAM(1), LPARAM(100));
                        text(t, &shown(i, 100));
                    }
                    settings::save();
                }
                2 => { let _ = DestroyWindow(h); } // Esc
                _ => {}
            }
            LRESULT(0)
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => LRESULT(GetSysColorBrush(COLOR_WINDOW).0 as isize),
        WM_TIMER => { status(); LRESULT(0) }
        WM_DESTROY => {
            settings::save();
            let u = UI.with(|u| std::mem::take(&mut *u.borrow_mut()));
            for f in u.fonts { let _ = DeleteObject(f); }
            LRESULT(0)
        }
        _ => DefWindowProcW(h, msg, wp, l),
    }
}
