//! «Управление»: одной машиной рулят с клавиатуры или тянут её мышкой.
//! Пока человек за рулём, поверх экрана лежит почти прозрачное окно: оно держит фокус и забирает мышку,
//! поэтому щелчок не уводит в другую программу. Панель задач остаётся свободной. Выход по Esc.
//! Ушёл в другое окно сам (Alt+Tab): клавиши молчат, чтобы печатать не мешать, щелчок по полю возвращает руль.
use super::settings::{self, CARS, SET};
use driftcar::sim::Hands;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{CombineRgn, CreateRectRgn, DeleteObject, SetWindowRgn, RGN_OR};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

static CAR: AtomicUsize = AtomicUsize::new(0);
static GRAB: AtomicBool = AtomicBool::new(false); // машину держат мышкой

pub struct Wheel { win: HWND, on: bool, asked: Option<Instant>, held: [bool; 4], bang: bool, field: Vec<[i32; 4]> }

unsafe extern "system" fn proc_(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_HOTKEY => { SET.drive.store(true, Relaxed); LRESULT(0) }
        WM_KEYDOWN | WM_SYSKEYDOWN => LRESULT(0), // клавиши опрашиваем сами, см. step
        WM_KILLFOCUS => { GRAB.store(false, Relaxed); LRESULT(0) }
        WM_LBUTTONDOWN => { let _ = SetForegroundWindow(h); let _ = SetFocus(h); SetCapture(h); GRAB.store(true, Relaxed); LRESULT(0) }
        WM_LBUTTONUP => { GRAB.store(false, Relaxed); let _ = ReleaseCapture(); LRESULT(0) }
        WM_CAPTURECHANGED => { GRAB.store(false, Relaxed); LRESULT(0) }
        WM_SETCURSOR => { SetCursor(LoadCursorW(None, if GRAB.load(Relaxed) { IDC_SIZEALL } else { IDC_HAND }).unwrap_or_default()); LRESULT(1) }
        _ => DefWindowProcW(h, m, w, l),
    }
}

/// Нажата ли клавиша на этом месте клавиатуры (или её запасная стрелка).
unsafe fn down(scan: u32, or: VIRTUAL_KEY) -> bool {
    let k = MapVirtualKeyW(scan, MAPVK_VSC_TO_VK) as i32;
    GetAsyncKeyState(k) < 0 || GetAsyncKeyState(or.0 as i32) < 0
}

impl Wheel {
    pub unsafe fn new(hi: HINSTANCE) -> Wheel {
        let cls = w!("DriftCarWheel");
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc_), hInstance: hi, lpszClassName: cls, ..Default::default() });
        let win = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_TOPMOST, cls, w!("DriftCar"), WS_POPUP, 0, 0, 1, 1, None, None, hi, None).unwrap_or_default();
        let _ = SetLayeredWindowAttributes(win, COLORREF(0), 1, LWA_ALPHA);
        if RegisterHotKey(win, 1, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, 0x44).is_err() { settings::log("Ctrl+Alt+D занято другой программой"); }
        Wheel { win, on: false, asked: None, held: [true; 4], bang: false, field: vec![] }
    }
    pub fn on(&self) -> bool { self.on }

    /// Кем и как рулят в этом кадре. hidden: машины спрятаны. field: где ездят, по прямоугольнику на экран.
    pub unsafe fn step(&mut self, hidden: bool, field: impl Fn() -> Vec<[i32; 4]>) -> Option<(usize, Hands)> {
        if hidden { SET.drive.store(false, Relaxed); }
        if !SET.drive.load(Relaxed) {
            if self.on {
                self.on = false; self.asked = None; self.field.clear();
                if GRAB.swap(false, Relaxed) { let _ = ReleaseCapture(); }
                let _ = ShowWindow(self.win, SW_HIDE);
            }
            return None;
        }
        let f = field();
        if f != self.field { self.cover(f); }
        if !self.on {
            self.on = true; self.asked = Some(Instant::now()); self.held = [true; 4];
            let _ = ShowWindow(self.win, SW_SHOW);
            super::tray::driving();
        }
        let mine = GetForegroundWindow() == self.win;
        if mine { self.asked = None; }
        // первые мгновения просим фокус; не дали, его вернёт щелчок по экрану
        if self.asked.is_some_and(|t| t.elapsed() < Duration::from_millis(1500)) { let _ = SetForegroundWindow(self.win); let _ = SetFocus(self.win); }
        // нажатия: Esc, Tab, F, L. Буквы по месту на клавиатуре, раскладка не важна
        for (n, vk) in [VK_ESCAPE.0 as i32, VK_TAB.0 as i32, MapVirtualKeyW(0x21, MAPVK_VSC_TO_VK) as i32, MapVirtualKeyW(0x26, MAPVK_VSC_TO_VK) as i32].into_iter().enumerate() {
            let q = GetAsyncKeyState(vk);
            let fresh = !self.held[n] && (q < 0 || q & 1 != 0); // младший бит: успели нажать и отпустить между кадрами
            self.held[n] = q < 0;
            if !fresh || !mine && n != 0 { continue; } // Esc слышен всегда: это единственный выход
            match n {
                0 => SET.drive.store(false, Relaxed),
                1 => { let n = SET.vals[CARS].load(Relaxed).max(1) as usize; CAR.store((CAR.load(Relaxed) + 1) % n, Relaxed); }
                2 => self.bang = true,
                _ => { SET.lamps.fetch_xor(true, Relaxed); settings::save(); }
            }
        }
        if !mine { return Some((CAR.load(Relaxed), Hands::default())); }
        let b = |v: bool| v as u8 as f32;
        let to = b(down(0x20, VK_RIGHT)) - b(down(0x1e, VK_LEFT));
        Some((CAR.load(Relaxed), Hands { gas: b(down(0x11, VK_UP)), brake: b(down(0x1f, VK_DOWN)), steer: to, drag: None, hand: GetAsyncKeyState(VK_SPACE.0 as i32) < 0 }))
    }
    /// Накрыть места, где ездят машины.
    unsafe fn cover(&mut self, f: Vec<[i32; 4]>) {
        let (x, y) = (f.iter().map(|q| q[0]).min().unwrap_or(0), f.iter().map(|q| q[1]).min().unwrap_or(0));
        let (r, b) = (f.iter().map(|q| q[2]).max().unwrap_or(1), f.iter().map(|q| q[3]).max().unwrap_or(1));
        let all = CreateRectRgn(0, 0, 0, 0);
        for q in &f { let one = CreateRectRgn(q[0] - x, q[1] - y, q[2] - x, q[3] - y); CombineRgn(all, all, one, RGN_OR); let _ = DeleteObject(one); }
        let _ = SetWindowPos(self.win, HWND_TOPMOST, x, y, r - x, b - y, SWP_NOACTIVATE);
        SetWindowRgn(self.win, all, false); // область теперь принадлежит окну
        self.field = f;
    }
    /// Где рука, если машину тянут.
    pub unsafe fn hand(&self) -> Option<POINT> {
        let mut p = POINT::default();
        (self.on && GRAB.load(Relaxed) && GetCursorPos(&mut p).is_ok()).then_some(p)
    }
    pub fn bang(&mut self) -> bool { std::mem::take(&mut self.bang) }
}
