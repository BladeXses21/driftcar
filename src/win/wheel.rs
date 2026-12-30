//! «За рулём»: одной машиной управляют с клавиатуры.
//! Клавиши приходят в крошечное невидимое окно, пока фокус у него. Щёлкнул в другую программу —
//! фокус ушёл, руль отпущен, и печатать ничего не мешает. Чужой ввод программа не перехватывает.
use super::settings::{self, CARS, SET};
use driftcar::sim::Hands;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{CreateEllipticRgn, SetWindowRgn};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

static CAR: AtomicUsize = AtomicUsize::new(0);
static LOST: AtomicBool = AtomicBool::new(false);
static GRAB: AtomicBool = AtomicBool::new(false); // машину держат мышкой

pub struct Wheel { win: HWND, on: bool, asked: Option<Instant>, steer: f32, held: [bool; 4], bang: bool, at: [i32; 3] }

unsafe extern "system" fn proc_(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_HOTKEY => { SET.drive.fetch_xor(true, Relaxed); LRESULT(0) }
        WM_KEYDOWN | WM_SYSKEYDOWN => LRESULT(0), // клавиши опрашиваем сами, см. step
        WM_KILLFOCUS => { LOST.store(true, Relaxed); GRAB.store(false, Relaxed); LRESULT(0) }
        // это окошко лежит под машиной, которой рулят: нажали на него, значит схватили машину
        WM_LBUTTONDOWN => { GRAB.store(true, Relaxed); SetCapture(h); LRESULT(0) }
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
        Wheel { win, on: false, asked: None, steer: 0.0, held: [true; 4], bang: false, at: [0, 0, 1] }
    }
    pub fn on(&self) -> bool { self.on }

    /// Кем и как рулят в этом кадре. hidden: машины спрятаны.
    pub unsafe fn step(&mut self, dt: f32, hidden: bool) -> Option<(usize, Hands)> {
        let want = SET.drive.load(Relaxed) && !hidden;
        if hidden { SET.drive.store(false, Relaxed); }
        if want && !self.on {
            if self.asked.is_none() {
                self.asked = Some(Instant::now());
                let _ = ShowWindow(self.win, SW_SHOW);
                LOST.store(false, Relaxed);
            }
            let _ = SetForegroundWindow(self.win);
            let _ = SetFocus(self.win);
            if GetForegroundWindow() == self.win { self.on = true; self.asked = None; self.steer = 0.0; LOST.store(false, Relaxed); self.held = [true; 4]; super::tray::driving(); }
            else if self.asked.is_some_and(|t| t.elapsed() > Duration::from_millis(1500)) { SET.drive.store(false, Relaxed); self.asked = None; settings::log("руль: Windows не отдала фокус"); }
        }
        if self.on && LOST.swap(false, Relaxed) && GetForegroundWindow() != self.win { SET.drive.store(false, Relaxed); }
        if !SET.drive.load(Relaxed) {
            if self.on || self.asked.is_some() { self.on = false; self.asked = None; let _ = ShowWindow(self.win, SW_HIDE); if GRAB.swap(false, Relaxed) { let _ = ReleaseCapture(); } self.place([0, 0, 1]); }
            return None;
        }
        if !self.on { return None; }
        // нажатия: Esc, Tab, F, L. Буквы по месту на клавиатуре, раскладка не важна
        for (n, vk) in [VK_ESCAPE.0 as i32, VK_TAB.0 as i32, MapVirtualKeyW(0x21, MAPVK_VSC_TO_VK) as i32, MapVirtualKeyW(0x26, MAPVK_VSC_TO_VK) as i32].into_iter().enumerate() {
            let q = GetAsyncKeyState(vk);
            let fresh = !self.held[n] && (q < 0 || q & 1 != 0); // младший бит: успели нажать и отпустить между кадрами
            self.held[n] = q < 0;
            if !fresh { continue; }
            match n {
                0 => SET.drive.store(false, Relaxed),
                1 => { let n = SET.vals[CARS].load(Relaxed).max(1) as usize; CAR.store((CAR.load(Relaxed) + 1) % n, Relaxed); }
                2 => self.bang = true,
                _ => { SET.lamps.fetch_xor(true, Relaxed); settings::save(); }
            }
        }
        let b = |v: bool| v as u8 as f32;
        // клавиша не руль: поворачиваем плавно, возвращаем быстрее
        let to = b(down(0x20, VK_RIGHT)) - b(down(0x1e, VK_LEFT));
        let rate = if to == 0.0 || to * self.steer < 0.0 { 9.0 } else { 5.5 };
        self.steer += (to - self.steer).clamp(-rate * dt, rate * dt);
        Some((CAR.load(Relaxed), Hands { gas: b(down(0x11, VK_UP)), brake: b(down(0x1f, VK_DOWN)), steer: self.steer, raw: to, drag: None, hand: GetAsyncKeyState(VK_SPACE.0 as i32) < 0 }))
    }
    /// Подложить окошко под машину: середина и радиус в точках экрана. None: мышкой её не хватают.
    pub unsafe fn under(&mut self, car: Option<[i32; 3]>) {
        if !self.on || GRAB.load(Relaxed) { return; }
        self.place(car.map_or([0, 0, 1], |[x, y, r]| [x - r, y - r, r * 2]));
    }
    unsafe fn place(&mut self, q: [i32; 3]) {
        if q == self.at { return; }
        if q[2] != self.at[2] { let _ = SetWindowRgn(self.win, CreateEllipticRgn(0, 0, q[2] + 1, q[2] + 1), false); }
        let _ = SetWindowPos(self.win, None, q[0], q[1], q[2], q[2], SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOREDRAW | SWP_NOOWNERZORDER);
        self.at = q;
    }
    /// Где рука, если машину держат.
    pub unsafe fn hand(&self) -> Option<POINT> {
        let mut p = POINT::default();
        (self.on && GRAB.load(Relaxed) && GetCursorPos(&mut p).is_ok()).then_some(p)
    }
    pub fn bang(&mut self) -> bool { std::mem::take(&mut self.bang) }
}
