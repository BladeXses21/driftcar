//! Прозрачное окно на весь рабочий стол, которое пропускает клики насквозь.
mod capture;
mod gallery;
mod panel;
mod settings;
mod tray;
mod update;

use driftcar::{audio::Features, scene::*, skins::top_view, sim::Rect, world::World};
use settings::{val, AGGR, CARS, DIST, MARKS, SET, SILENT, SIZE};
use std::sync::{atomic::Ordering::Relaxed, Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::{Dwm::DwmFlush, Gdi::*};
use windows::Win32::Media::timeBeginPeriod;
use windows::Win32::System::{LibraryLoader::GetModuleHandleW, Threading::CreateMutexW};
use windows::Win32::UI::{HiDpi::*, WindowsAndMessaging::*};

/// DIB, в который рисует Scene.
struct Canvas { dc: HDC, bmp: HBITMAP, old: HGDIOBJ, px: *mut u32, w: usize, h: usize }
impl Canvas {
    unsafe fn new(w: usize, h: usize) -> Option<Canvas> {
        let dc = CreateCompatibleDC(None);
        let bi = BITMAPINFO { bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: w as i32, biHeight: -(h as i32),
            biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() }, ..Default::default() };
        let mut p = std::ptr::null_mut();
        let Ok(bmp) = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut p, None, 0) else { let _ = DeleteDC(dc); return None };
        let old = SelectObject(dc, bmp);
        Some(Canvas { dc, bmp, old, px: p as *mut u32, w, h })
    }
    fn buf(&mut self) -> &mut [u32] { unsafe { std::slice::from_raw_parts_mut(self.px, self.w * self.h) } }
}
impl Drop for Canvas { fn drop(&mut self) { unsafe { SelectObject(self.dc, self.old); let _ = DeleteObject(self.bmp); let _ = DeleteDC(self.dc); } } }

unsafe extern "system" fn mon(hm: HMONITOR, _: HDC, _: *mut RECT, l: LPARAM) -> BOOL {
    let v = &mut *(l.0 as *mut Vec<RECT>);
    let mut i = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    if GetMonitorInfoW(hm, &mut i).as_bool() {
        // основной монитор первым
        if i.dwFlags & 1 != 0 { v.insert(0, i.rcWork) } else { v.push(i.rcWork) }
    }
    TRUE
}

#[derive(PartialEq, Clone)]
struct Screen { x: i32, y: i32, w: i32, h: i32, dpi: u32, mons: Vec<RECT> }
unsafe fn screen() -> Screen {
    let mut mons: Vec<RECT> = vec![];
    let _ = EnumDisplayMonitors(None, None, Some(mon), LPARAM(&mut mons as *mut _ as isize));
    let m = |i| GetSystemMetrics(i);
    let (x, y, w, h) = (m(SM_XVIRTUALSCREEN), m(SM_YVIRTUALSCREEN), m(SM_CXVIRTUALSCREEN).max(1), m(SM_CYVIRTUALSCREEN).max(1));
    if mons.is_empty() { mons.push(RECT { left: x, top: y, right: x + w, bottom: y + h }); }
    Screen { x, y, w, h, dpi: GetDpiForSystem(), mons }
}
impl Screen {
    fn rects(&self) -> Vec<Rect> {
        self.mons.iter().map(|r| Rect { x0: (r.left - self.x) as f32, y0: (r.top - self.y) as f32, x1: (r.right - self.x) as f32, y1: (r.bottom - self.y) as f32 }).collect()
    }
    fn scale(&self) -> f32 { (if top_view(&settings::skins()) { 64.0 } else { 54.0 }) * val(SIZE) * self.dpi as f32 / 96.0 }
}

unsafe fn class_of(h: HWND) -> String { let mut b = [0u16; 64]; let n = GetClassNameW(h, &mut b); String::from_utf16_lossy(&b[..n as usize]) }

/// На переднем плане игра или видео на весь экран.
unsafe fn fullscreen_app() -> bool {
    let f = GetForegroundWindow();
    if f.is_invalid() || f == GetDesktopWindow() || f == GetShellWindow() { return false; }
    if ["Progman", "WorkerW", "Shell_TrayWnd", "DriftCar", "DriftCarTray", "DriftCarPanel", "XamlExplorerHostIslandWindow"].contains(&class_of(f).as_str()) { return false; }
    let style = GetWindowLongW(f, GWL_STYLE) as u32;
    if style & WS_CAPTION.0 == WS_CAPTION.0 { return false; }
    let mut r = RECT::default();
    let mut i = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    if GetWindowRect(f, &mut r).is_err() || !GetMonitorInfoW(MonitorFromWindow(f, MONITOR_DEFAULTTONEAREST), &mut i).as_bool() { return false; }
    let m = i.rcMonitor;
    r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom
}

/// Win+D поднимает рабочий стол над обычными окнами. Проверяем, не накрыл ли он нас.
unsafe fn under_desktop(h: HWND) -> bool {
    let mut p = h;
    for _ in 0..2000 {
        match GetWindow(p, GW_HWNDPREV) {
            Ok(q) if !q.is_invalid() => { p = q; if IsWindowVisible(p).as_bool() && ["Progman", "WorkerW"].contains(&class_of(p).as_str()) { return true; } }
            _ => return false,
        }
    }
    false
}

unsafe extern "system" fn proc_(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_CLOSE | WM_ENDSESSION => { SET.quit.store(true, Relaxed); LRESULT(0) }
        _ => DefWindowProcW(h, m, w, l),
    }
}

unsafe fn present(h: HWND, c: &Canvas, s: &Screen, dirty: &[IRect]) {
    let (pos, size, src) = (POINT { x: s.x, y: s.y }, SIZE { cx: s.w, cy: s.h }, POINT::default());
    let bf = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
    for r in dirty {
        if r.is_empty() { continue; }
        let rc = RECT { left: r.x0, top: r.y0, right: r.x1, bottom: r.y1 };
        let i = UPDATELAYEREDWINDOWINFO {
            cbSize: std::mem::size_of::<UPDATELAYEREDWINDOWINFO>() as u32, hdcDst: HDC::default(), pptDst: &pos, psize: &size,
            hdcSrc: c.dc, pptSrc: &src, crKey: COLORREF(0), pblend: &bf, dwFlags: ULW_ALPHA, prcDirty: &rc,
        };
        let _ = UpdateLayeredWindowIndirect(h, &i);
    }
}

pub fn run() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        // после обновления ждём, пока прежняя версия закроется
        let updated = std::env::args().any(|a| a == "--updated");
        let mut tries = if updated { 60 } else { 1 };
        let _mutex = loop {
            let m = CreateMutexW(None, true, w!("Local\\DriftCarSingleInstance"));
            if GetLastError() != ERROR_ALREADY_EXISTS { break m; }
            if let Ok(h) = m { let _ = CloseHandle(h); }
            tries -= 1;
            if tries == 0 { return; }
            std::thread::sleep(Duration::from_millis(250));
        };
        timeBeginPeriod(1);
        settings::load();

        let feats = Arc::new(Mutex::new(Features { silent: true, ..Default::default() }));
        capture::spawn(feats.clone());
        tray::spawn();
        update::spawn();
        if updated { update::cleanup(); }

        let hi: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
        let cls = w!("DriftCar");
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc_), hInstance: hi, lpszClassName: cls, ..Default::default() });
        let mut scr = screen();
        let Ok(hwnd) = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
            cls, w!("DriftCar"), WS_POPUP, scr.x, scr.y, scr.w, scr.h, None, None, hi, None) else { return };
        // чтобы панель задач не считала нас полноэкранной программой
        let _ = SetPropW(hwnd, w!("NonRudeHWND"), HANDLE(1 as _));

        let Some(mut cv) = Canvas::new(scr.w as usize, scr.h as usize) else { return };
        let mut scene = Scene::new(cv.w, cv.h);
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(7);
        let mut sim = World::new(scr.rects(), scr.scale(), top_view(&settings::skins()), seed);
        let mut dirty = vec![];
        scene.clear(cv.buf(), &mut dirty);
        present(hwnd, &cv, &scr, &dirty);
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);

        let (mut last, mut slow) = (Instant::now(), Instant::now() - Duration::from_secs(5));
        let (mut hidden, mut topmost) = (false, true);
        let started = Instant::now();
        let mut shown = 0; // сколько машин нарисовано в прошлый раз
        let mut look = (0u32, 0.0f32, 0.0f32);
        loop {
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() { let _ = TranslateMessage(&m); DispatchMessageW(&m); }
            if SET.quit.load(Relaxed) { break; }

            // редкие проверки: мониторы, полноэкранные программы, порядок окон
            if slow.elapsed() > Duration::from_millis(400) {
                slow = Instant::now();
                let s = screen();
                if s != scr {
                    if (s.w, s.h) != (scr.w, scr.h) {
                        let Some(c) = Canvas::new(s.w as usize, s.h as usize) else { std::thread::sleep(Duration::from_millis(500)); continue };
                        cv = c; scene = Scene::new(cv.w, cv.h); look.0 = 0;
                    }
                    scr = s;
                    sim.set_screen(scr.rects());
                    scene.clear(cv.buf(), &mut dirty);
                    present(hwnd, &cv, &scr, &dirty);
                }
                let hide = SET.paused.load(Relaxed) || fullscreen_app();
                if hide != hidden { hidden = hide; let _ = ShowWindow(hwnd, if hide { SW_HIDE } else { SW_SHOWNOACTIVATE }); last = Instant::now(); }
                let fl = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
                if SET.on_top.load(Relaxed) { let _ = SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, fl); topmost = true; }
                else {
                    let on_desktop = ["Progman", "WorkerW"].contains(&class_of(GetForegroundWindow()).as_str());
                    if topmost && !on_desktop {
                        let _ = SetWindowPos(hwnd, HWND_NOTOPMOST, 0, 0, 0, 0, fl);
                        let _ = SetWindowPos(hwnd, HWND_BOTTOM, 0, 0, 0, 0, fl);
                        topmost = false;
                    } else if !topmost && under_desktop(hwnd) { let _ = SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, fl); topmost = true; }
                }
            }
            if hidden { std::thread::sleep(Duration::from_millis(150)); continue; }

            let mut f = *feats.lock().unwrap();
            SET.heard.store(if f.silent { SILENT } else { (f.intensity * 100.0) as u32 }, Relaxed);
            // реакция на музыку: ниже 100% просто мягче, выше ещё и поднимает тихие места
            let g = val(AGGR);
            f.intensity = if g <= 1.0 { f.intensity * g } else { (f.intensity * (1.0 + (g - 1.0) * 0.7) + (g - 1.0) * 0.24).min(1.0) };
            if f.silent { f.intensity = 0.0; }

            let now_look = (SET.skins_rev.load(Relaxed), val(MARKS), scr.scale());
            let changed = now_look != look;
            if changed {
                look = now_look;
                scene.skins = settings::skins();
                if look.1 == 0.0 && scene.has_marks() { scene.clear(cv.buf(), &mut dirty); present(hwnd, &cv, &scr, &dirty); }
                scene.skid_life = 13.0 * look.1;
                scene.top_view = top_view(&scene.skins);
                sim.set_view(look.2, scene.top_view);
            }
            sim.set_count(SET.vals[CARS].load(Relaxed) as usize);
            sim.plan = SET.plan.load(Relaxed);
            sim.spacing = val(DIST);
            sim.set_tune(settings::tune());
            if SET.test_pop.swap(false, Relaxed) { sim.pop_now(); }
            let mut cur = POINT::default();
            let on = SET.follow.load(Relaxed) && GetCursorPos(&mut cur).is_ok();
            let cursor = on.then_some([(cur.x - scr.x) as f32, (cur.y - scr.y) as f32]);
            sim.peek_cursor(cursor);

            // тишина, машина стоит, следы исчезли: ничего не рисуем
            if f.silent && sim.idle() && !scene.has_marks() && !changed && started.elapsed() > Duration::from_millis(700) && sim.cars.len() == shown {
                std::thread::sleep(Duration::from_millis(40));
                last = Instant::now();
                continue;
            }

            // Держим около 60 кадров, попадая в обновление экрана.
            let _ = DwmFlush();
            while last.elapsed() < Duration::from_micros(12_500) { std::thread::sleep(Duration::from_millis(1)); }
            let dt = last.elapsed().as_secs_f32().min(0.05);
            last = Instant::now();
            shown = sim.cars.len();
            sim.step(dt, &f, cursor);
            scene.frame(&mut sim.cars, &f, dt, cv.buf(), &mut dirty);
            present(hwnd, &cv, &scr, &dirty);
        }
        tray::remove();
        let _ = DestroyWindow(hwnd);
    }
}
