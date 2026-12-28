//! Статус в Discord: какие машины сейчас дрифтуют. Discord слушает локальный канал \\.\pipe\discord-ipc-0..9,
//! программа шлёт ему готовый текст. Вход в аккаунт не нужен, прочитать что-нибудь из Discord так нельзя.
use super::settings::{self, SET};
use driftcar::skins::skin;
use std::fs::File;
use std::io::{Read, Write};
use std::os::windows::io::AsRawHandle;
use std::sync::{atomic::Ordering::Relaxed, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows::Win32::{Foundation::HANDLE, System::Pipes::PeekNamedPipe};

/// Номер приложения DriftCar на discord.com/developers. Это не секрет, он виден всем.
const APP: &str = "1587238136524574853";
const PIC: &str = "https://raw.githubusercontent.com/BogRati0ne/driftcar/main/assets/discord.png";

fn app() -> String { let a = SET.discord_id.lock().unwrap().clone(); if a.is_empty() { APP.into() } else { a } }

/// Что сейчас на экране. None: машин не видно, статус убрать.
#[derive(Clone, PartialEq, Default)]
pub struct Now { pub cars: Vec<usize>, pub moving: bool, pub driver: Option<usize> }
static NOW: Mutex<Option<Now>> = Mutex::new(None);
pub fn tell(n: Option<Now>) { *NOW.lock().unwrap() = n; }

fn name(i: usize) -> String { skin(i).name.replace('\n', " ") }
fn plural(n: usize) -> &'static str { match n { 1 => "машина", 2..=4 => "машины", _ => "машин" } }

/// Две строки статуса.
fn words(n: &Now) -> (String, String) {
    let top = match n.driver.and_then(|k| n.cars.get(k)) {
        Some(c) => format!("За рулём: {}", name(*c)),
        None if !n.moving => "Ждут музыку".into(),
        None if n.cars.len() == 1 => "Дрифтует под музыку".into(),
        None => format!("Дрифтуют {} {}", n.cars.len(), plural(n.cars.len())),
    };
    // одинаковые машины одной записью
    let mut v: Vec<(usize, usize)> = vec![];
    for c in &n.cars { match v.iter_mut().find(|x| x.0 == *c) { Some(x) => x.1 += 1, None => v.push((*c, 1)) } }
    let all: Vec<String> = v.iter().map(|(c, k)| if *k > 1 { format!("{} ×{k}", name(*c)) } else { name(*c) }).collect();
    // у Discord предел 128 знаков: не влезло, пишем, сколько ещё
    let mut s = String::new();
    for (i, a) in all.iter().enumerate() {
        if s.chars().count() + a.chars().count() > 110 { s += &format!(" и ещё {}", all.len() - i); break; }
        if i > 0 { s += ", "; }
        s += a;
    }
    (top, s)
}

fn quote(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() { match c { '"' => o += "\\\"", '\\' => o += "\\\\", c if (c as u32) < 32 => o += &format!("\\u{:04x}", c as u32), c => o.push(c) } }
    o + "\""
}

struct Pipe { f: File, n: u32 }
impl Pipe {
    fn open(id: &str) -> Option<Pipe> {
        for i in 0..10 {
            let Ok(f) = std::fs::OpenOptions::new().read(true).write(true).open(format!(r"\\.\pipe\discord-ipc-{i}")) else { continue };
            let mut p = Pipe { f, n: 0 };
            p.send(0, &format!("{{\"v\":1,\"client_id\":{}}}", quote(id)))?;
            // на чужой или неверный номер Discord отвечает отказом (код 2) и закрывает канал
            let (op, t) = p.take(Duration::from_secs(5))?;
            if op == 1 { return Some(p); }
            settings::log(&format!("Discord не принял: {}", t.chars().take(200).collect::<String>()));
            return None;
        }
        None
    }
    fn send(&mut self, op: u32, t: &str) -> Option<()> {
        let mut b = op.to_le_bytes().to_vec();
        b.extend((t.len() as u32).to_le_bytes());
        b.extend(t.as_bytes());
        self.f.write_all(&b).ok()
    }
    /// Сколько байт уже пришло. None: канал закрыт.
    fn waiting(&self) -> Option<u32> {
        let mut n = 0;
        unsafe { PeekNamedPipe(HANDLE(self.f.as_raw_handle() as _), None, 0, None, Some(&mut n), None).ok()? };
        Some(n)
    }
    fn take(&mut self, wait: Duration) -> Option<(u32, String)> {
        let t = Instant::now();
        while self.waiting()? < 8 { if t.elapsed() > wait { return None; } std::thread::sleep(Duration::from_millis(30)); }
        let mut h = [0u8; 8];
        self.f.read_exact(&mut h).ok()?;
        let (op, n) = (u32::from_le_bytes(h[..4].try_into().unwrap()), u32::from_le_bytes(h[4..].try_into().unwrap()));
        if n > 64 * 1024 { return None; }
        while self.waiting()? < n { if t.elapsed() > wait { return None; } std::thread::sleep(Duration::from_millis(10)); }
        let mut b = vec![0; n as usize];
        self.f.read_exact(&mut b).ok()?;
        Some((op, String::from_utf8_lossy(&b).into_owned()))
    }
    /// Разобрать всё, что пришло: ответить на проверку связи, заметить закрытие.
    fn drain(&mut self) -> Option<()> {
        while self.waiting()? >= 8 {
            let (op, t) = self.take(Duration::from_secs(2))?;
            match op { 2 => return None, 3 => self.send(4, &t)?, _ => if t.contains("\"evt\":\"ERROR\"") { settings::log(&format!("Discord: {}", t.chars().take(300).collect::<String>())); } }
        }
        Some(())
    }
    fn show(&mut self, n: Option<&Now>, since: u64) -> Option<()> {
        self.n += 1;
        let act = match n {
            None => "null".to_string(),
            Some(n) => {
                let (a, b) = words(n);
                format!("{{\"type\":0,\"details\":{},\"state\":{},\"timestamps\":{{\"start\":{since}}},\"assets\":{{\"large_image\":{},\"large_text\":{}}},\"instance\":false}}",
                    quote(&a), quote(&b), quote(PIC), quote(&format!("DriftCar {}", super::update::VERSION)))
            }
        };
        self.send(1, &format!("{{\"cmd\":\"SET_ACTIVITY\",\"args\":{{\"pid\":{},\"activity\":{act}}},\"nonce\":\"{}\"}}", std::process::id(), self.n))
    }
}

pub fn start() {
    std::thread::spawn(|| {
        let since = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
        let (mut pipe, mut id): (Option<Pipe>, String) = (None, String::new());
        let (mut shown, mut sent, mut retry): (Option<Now>, Option<Instant>, Instant) = (None, None, Instant::now());
        loop {
            std::thread::sleep(Duration::from_millis(500));
            let now_id = app();
            if now_id.is_empty() { continue; }
            if now_id != id { id = now_id; pipe = None; }
            let on = SET.discord.load(Relaxed);
            if !on {
                // канал закрылся, и Discord сам убирает статус
                if let Some(mut p) = pipe.take() { let _ = p.show(None, since); let _ = p.take(Duration::from_secs(1)); shown = None; }
                continue;
            }
            let Some(p) = &mut pipe else {
                if Instant::now() < retry { continue; }
                pipe = Pipe::open(&id);
                shown = None;
                retry = Instant::now() + Duration::from_secs(10); // Discord закрыт: заглядываем изредка
                continue;
            };
            if p.drain().is_none() { pipe = None; continue; }
            let want = NOW.lock().unwrap().clone();
            // Discord пускает не больше пяти смен за 20 секунд
            if want == shown || sent.is_some_and(|t| t.elapsed() < Duration::from_secs(5)) { continue; }
            if p.show(want.as_ref(), since).is_none() { pipe = None; continue; }
            (shown, sent) = (want, Some(Instant::now()));
        }
    });
}
