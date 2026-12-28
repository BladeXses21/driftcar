//! Проверка без Windows: кадры в PPM.
use driftcar::{audio::*, car3d::*, scene::*, sim::*, world::*, route::ROUTES};
use std::io::Write;
fn save(path: &str, w: usize, h: usize, buf: &[u32], bg: impl Fn(usize, usize) -> [u32; 3]) {
    let mut o = format!("P6\n{w} {h}\n255\n").into_bytes();
    for y in 0..h { for x in 0..w { let p = buf[y*w+x]; let a = 255-(p>>24); let b = bg(x,y);
        for (k, sh) in [16,8,0].iter().enumerate() { o.push(((p>>sh&255) + b[k]*a/255).min(255) as u8); } } }
    std::fs::File::create(path).unwrap().write_all(&o).unwrap();
}
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let dark = std::env::var_os("DARK").is_some();
    let bg = |x: usize, y: usize| if dark { [22 + (x / 90) as u32, 24 + (y / 90) as u32, 44 + (x / 120) as u32] } else { [60 + (x / 24) as u32 % 120, 110 + (y / 12) as u32, 160] };
    match a[1].as_str() {
        "sheet" => {
            let (n, m, sc) = (4, 3, 110.0f32);
            let sz = CarRenderer::sprite_size(sc);
            let (w, h) = (sz * n, sz * m);
            let mut buf = vec![0u32; w * h];
            let mut r = CarRenderer::new();
            let mut s = Sprite { size: 0, argb: vec![], shadow: vec![] };
            for i in 0..n * m {
                let p = Pose { heading: i as f32 / 8.0 * std::f32::consts::TAU + 0.2, color: COLORS[if i < 8 { 0 } else { i - 7 }].1, steer: 0.4, ..Default::default() };
                r.render(&p, sc, &mut s);
                for y in 0..sz { for x in 0..sz { let px = s.argb[y*sz+x]; let sh = (s.shadow[y*sz+x] as u32*80/255)<<24;
                    buf[(i/n*sz+y)*w+i%n*sz+x] = if px>>24 > 127 { px } else { sh }; } }
            }
            save(&a[2], w, h, &buf, bg);
        }
        "icon" => {
            let mut o = vec![]; for p in driftcar::skins::Art::icon(0, 256) { let al = (p>>24).max(1); for sh in [16,8,0] { o.push(((p>>sh&255)*255/al).min(255) as u8); } o.push((p>>24) as u8); }
            std::fs::write(&a[2], o).unwrap();
        }
        "pops" => { // кто и когда стреляет: доля выстрелов в компании и общих залпов
            let d = std::fs::read(&a[2]).unwrap();
            for plan in 0..5 { for route in [0usize, 3] { let mut an = Analyzer::new(48000.0); let n = 4; let mut wd = World::new(vec![Rect { x0: 0.0, y0: 0.0, x1: 1920.0, y1: 1040.0 }], 64.0, true, 99); wd.set_count(n); wd.plan = plan; wd.route = route;
                let mut ev: Vec<(f32, usize)> = vec![]; let mut t = 0.0;
                for q in d.chunks_exact(3200).skip(44 * 60).take(60 * 46) { for q in q.chunks_exact(4) { an.push(f32::from_le_bytes(q.try_into().unwrap())); } t += 1.0/60.0;
                    wd.step(1.0/60.0, &an.out, None); for (k, c) in wd.cars.iter_mut().enumerate() { c.skids.clear(); for f in &c.flames { if f.age < 0.0167 { ev.push((t, k)); } } } }
                let per: Vec<usize> = (0..n).map(|k| ev.iter().filter(|e| e.1 == k).count()).collect();
                let mut both = 0; for e in &ev { let others = (0..n).filter(|k| *k != e.1 && ev.iter().any(|o| o.1 == *k && (o.0 - e.0).abs() < 0.034)).count(); if others > 0 { both += 1; } }
                println!("{:<22} маршрут {route}: выстрелов по машинам {per:?}, одновременных {:.0}%, залпов {}", PLANS[plan].0, both as f32 / ev.len().max(1) as f32 * 100.0, wd.salvos); } }
        }
        "manual" => { // сценарий езды руками: газ, повороты, ручник, задний ход; числа и кадр
            let (w, h) = (1920usize, 1040usize); let mut wd = World::new(vec![Rect { x0: 0.0, y0: 0.0, x1: w as f32, y1: h as f32 }], 64.0, true, 5); let n: usize = a[3].parse().unwrap(); wd.set_count(n);
            let mut s = Scene::new(w, h); s.skins = vec![8, 0, 12, 6]; s.neon = vec![10, 6, 11, 4]; s.lamps = true; let mut buf = vec![0; w*h]; let mut dirty = vec![]; let mut cr = driftcar::audio::Cruise::new(); let mut path = vec![]; let mut near = 0;
            for fr in 0..60 * 22 { let t = fr as f32 / 60.0; let mut m = Hands::default();
                match t as u32 { 0..=1 => m.gas = 1.0, 2..=4 => { m.gas = 1.0; m.steer = 1.0 } 5 => { m.steer = -1.0; m.gas = 1.0 } 6..=7 => { m.gas = 1.0; m.steer = -1.0; m.hand = t < 6.5 } 8..=9 => m.brake = 1.0, 10 => { m.brake = 1.0; m.steer = 1.0 } 11..=13 => { m.gas = 1.0; m.steer = 0.6 } 14..=15 => {} _ => { m.gas = 1.0; m.steer = (t * 1.3).sin() } }
                wd.driver = (t < 20.0).then_some((0, m)); let f = cr.step(1.0/60.0); wd.step(1.0/60.0, &f, None); s.frame(&mut wd.cars, &f, 1.0/60.0, &mut buf, &mut dirty);
                let c = &wd.cars[0]; assert!(c.x.is_finite() && c.v.is_finite()); path.push([c.x, c.y]); for o in &wd.cars[1..] { if (o.x-c.x).hypot(o.y-c.y) < 64.0 * 1.2 { near += 1; } }
                if fr % 30 == 0 { println!("{t:>4.1} газ {:.0} тормоз {:.0} руль {:+.1} ручник {} | v {:+.1} занос {:+.0}° ({:.0},{:.0}) {:?}", m.gas, m.brake, m.steer, m.hand as u8, c.v / 64.0, c.beta.to_degrees(), c.x, c.y, c.mode); }
                if a[4..].iter().any(|x| (x.parse::<f32>().unwrap() * 60.0) as usize == fr) { save(&format!("{}_{fr:05}.ppm", a[2]), w, h, &buf, bg); } }
            println!("впритык {near} кадров");
        }
        "race" => { // гонка: race out машин секунд top hands? кадры...: держатся ли дороги, дрифтуют ли, сколько стоит кадр
            let (w, h) = (1920usize, 1040usize); let (n, secs, top): (usize, u32, bool) = (a[3].parse().unwrap(), a[4].parse().unwrap(), a[5] == "1");
            let seed = std::env::var("SEED").ok().and_then(|v| v.parse().ok()).unwrap_or(5); let sc: f32 = std::env::var("SCALE").ok().and_then(|v| v.parse().ok()).unwrap_or(64.0);
            let mut wd = World::new(vec![Rect { x0: 0.0, y0: 0.0, x1: w as f32, y1: h as f32 }], sc, top, seed); wd.set_count(n); wd.racing = true;
            let sp = |k: &str| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(1.0f32); wd.set_tune(Tune { speed: sp("SPEED"), drift: sp("DRIFT"), weight: sp("WEIGHT"), ..Default::default() });
            let mut s = Scene::new(w, h); s.top_view = top; s.skins = if top { vec![8, 0, 12, 6, 10, 3] } else { vec![0] }; let (mut buf, mut shown, mut dirty) = (vec![0; w*h], vec![0; w*h], vec![]); let mut cr = driftcar::audio::Cruise::new();
            let mut feel = vec![(0.0f32, 0.0f32, 0usize, 0usize, 0.0f32); n]; let (mut off, mut drift, mut ms, mut worst, mut mis, mut jump, mut old, mut area, mut far) = (0, 0, 0.0f32, 0.0f32, 0, 0.0f32, [0.0f32; 2], 0i64, 0.0f32); let total = secs * 60;
            for fr in 0..total { let t = fr as f32 / 60.0;
                wd.driver = (std::env::var("HANDS").is_ok_and(|v| v != "swap" || t % 5.0 < 2.0)).then_some((0, Hands { gas: 1.0, steer: (t * 1.1).sin(), ..Default::default() }));
                let f = cr.step(1.0/60.0); wd.step(1.0/60.0, &f, None); if let Some(r) = &mut wd.race { r.style = sp("ROAD") as usize; r.score.on = std::env::var("SCORE").is_ok(); } let t0 = std::time::Instant::now();
                s.frame_on(wd.race.as_ref(), &mut wd.cars, &f, 1.0/60.0, &mut buf, &mut dirty); let q = t0.elapsed().as_secs_f32() * 1000.0; ms += q; worst = worst.max(q);
                for r in &dirty { area += ((r.x1-r.x0)*(r.y1-r.y0)) as i64; for y in r.y0..r.y1 { let (p, q) = (y as usize*w+r.x0 as usize, y as usize*w+r.x1 as usize); shown[p..q].copy_from_slice(&buf[p..q]); } }
                if fr % 53 == 0 && shown != buf { mis += 1; }
                let c = &wd.cars[0]; if fr > 0 { jump = jump.max((c.x-old[0]).hypot(c.y-old[1])); } old = [c.x, c.y]; let r = wd.race.as_ref().unwrap();
                for (k, c) in wd.cars.iter().enumerate() { assert!(c.x.is_finite() && c.v.is_finite()); let o = r.offset(k).abs(); if o > 1.0 { off += 1; } far = far.max(o); if c.beta.abs() > 0.35 { drift += 1; }
                    // feel: последний экстремум, направление, сколько раз кузов качнулся больше чем на 8°, число заносов, их время
                    let q = &mut feel[k]; let d = c.beta - q.0; if q.1 == 0.0 { q.1 = 1.0; }
                    if d * q.1 > 0.0 { q.0 = c.beta; } else if d.abs() > 0.14 { q.2 += 1; q.1 = -q.1; q.0 = c.beta; }
                    if c.beta.abs() > 0.30 { if q.4 >= 0.0 { q.3 += 1; q.4 = -q.4 - 1e-3; } q.4 -= 1.0 / 60.0; } else if q.4 < 0.0 && c.beta.abs() < 0.22 { q.4 = -q.4; } }
                if a[6..].iter().any(|x| (x.parse::<f32>().unwrap() * 60.0) as u32 == fr) { save(&format!("{}_{fr:05}.ppm", a[2]), w, h, &buf, bg); } }
            let k = (total as usize * n) as f32; println!("дорога задела себя {} раз", wd.race.as_ref().unwrap().crossed); println!("очков {:.0}", wd.race.as_ref().unwrap().score.total()); println!("кузов меняет направление {:.2} раз/с, занос держится {:.2} с", feel.iter().map(|q| q.2).sum::<usize>() as f32 / k * 60.0, feel.iter().map(|q| q.4.abs()).sum::<f32>() / feel.iter().map(|q| q.3).sum::<usize>().max(1) as f32); println!("машин {n}: за дорогой {:.1}% (дальше всего {far:.2}), в заносе {:.0}%, проехали {:.0}, кадр {:.1} мс (худший {worst:.1}), обновляем {:.0}% экрана, скачок {jump:.0}, mis={mis}", off as f32 / k * 100.0, drift as f32 / k * 100.0, wd.race.as_ref().unwrap().distance(), ms / total as f32, area as f32 / total as f32 / (w*h) as f32 * 100.0);
            wd.racing = false; for _ in 0..600 { let f = cr.step(1.0/60.0); wd.step(1.0/60.0, &f, None); s.frame_on(wd.race.as_ref(), &mut wd.cars, &f, 1.0/60.0, &mut buf, &mut dirty); } assert!(wd.cars.iter().all(|c| c.x > 0.0 && c.x < w as f32 && c.y * c.ky > 0.0 && c.y * c.ky < h as f32), "после гонки машина за экраном");
        }
        "wheel" => { // ощущение от руля без стен
            for (name, m) in [("газ + руль", Hands { gas: 1.0, steer: 1.0, ..Default::default() }), ("руль без газа", Hands { steer: 1.0, ..Default::default() }), ("газ + руль + ручник", Hands { gas: 1.0, steer: 1.0, hand: true, ..Default::default() }), ("полруля с газом", Hands { gas: 1.0, steer: 0.5, ..Default::default() }), ("отпустил руль", Hands { gas: 1.0, ..Default::default() }), ("тормоз", Hands { brake: 1.0, ..Default::default() })] {
                let mut c = Sim::new(vec![Rect { x0: 0.0, y0: 0.0, x1: 90000.0, y1: 90000.0 }], 64.0, true, 5); let f = Features::default();
                c.hands = Some(Hands { gas: 1.0, ..Default::default() }); for _ in 0..150 { c.step(1.0/60.0, &f); } if name == "отпустил руль" { c.hands = Some(Hands { gas: 1.0, steer: 1.0, ..Default::default() }); for _ in 0..90 { c.step(1.0/60.0, &f); } }
                print!("{name:<20}"); let mut h0 = c.heading(); c.hands = Some(m); for k in 1..=150 { c.step(1.0/60.0, &f); if k % 25 == 0 { let h = c.heading(); print!(" | v{:+.1} занос{:+.0}° поворот {:.0}°/с", c.v / 64.0, c.beta.to_degrees(), ((h - h0 + 9.42477) % 6.28318 - 3.14159).to_degrees() / 25.0 * 60.0); h0 = h; } } println!(); }
        }
        "lights" => { // крупно: фары и весь неон на тёмном и светлом
            let (w, h) = (1920usize, 1040usize); let dark = |x: usize, _: usize| if x < 960 { [22, 24, 32] } else { [214, 220, 228] };
            let mut s = Scene::new(w, h); s.skins = (0..12).map(|k| [8, 3, 12, 6, 10, 11][k % 6]).collect(); s.neon = (1..13).collect(); s.lamps = true; let mut buf = vec![0; w*h]; let mut d = vec![]; let f = Features { bass: 0.3, beats: 4, ..Default::default() };
            let mut cars: Vec<Sim> = (0..12).map(|k| { let mut c = Sim::new(vec![Rect { x0: 0.0, y0: 0.0, x1: w as f32, y1: h as f32 }], 80.0, true, 5); c.x = 130.0 + 480.0 * (k % 4) as f32; c.y = 170.0 + 340.0 * (k / 4) as f32; c.phi = 0.12; c }).collect();
            for _ in 0..60 { s.frame(&mut cars, &f, 1.0/60.0, &mut buf, &mut d); } save(&a[2], w, h, &buf, dark);
            let t = std::time::Instant::now(); for _ in 0..200 { s.frame(&mut cars[..6], &f, 1.0/60.0, &mut buf, &mut d); } let on = t.elapsed(); s.lamps = false; s.neon = vec![0; 12]; for _ in 0..60 { s.frame(&mut cars[..6], &f, 1.0/60.0, &mut buf, &mut d); }
            let t = std::time::Instant::now(); for _ in 0..200 { s.frame(&mut cars[..6], &f, 1.0/60.0, &mut buf, &mut d); } println!("6 машин: со светом {:.1} мс/кадр, без {:.1}", on.as_secs_f32() * 5.0, t.elapsed().as_secs_f32() * 5.0);
        }
        "plume" => { // дым крупно: прямая, занос, выход из заноса. plume out кадр...
            let (w, h) = (2400usize, 1500usize); let mut wd = World::new(vec![Rect { x0: 0.0, y0: 0.0, x1: w as f32, y1: h as f32 }], 90.0, true, 5);
            (wd.cars[0].x, wd.cars[0].y, wd.cars[0].phi) = (330.0, 420.0, 0.0);
            let mut s = Scene::new(w, h); s.skins = vec![std::env::var("SKINS").ok().and_then(|v| v.parse().ok()).unwrap_or(8)]; let mut buf = vec![0; w*h]; let mut dirty = vec![]; let f = Features { intensity: 0.8, ..Default::default() }; let mut ms = 0.0;
            for fr in 0..60 * 9 { let t = fr as f32 / 60.0;
                let m = if t < 1.0 { Hands { gas: 1.0, ..Default::default() } } else if t < 5.0 { Hands { gas: 1.0, steer: 1.0, hand: t < 1.35, ..Default::default() } } else { Hands { gas: 1.0, steer: if t < 5.25 { -0.5 } else { 0.0 }, ..Default::default() } };
                wd.driver = Some((0, m)); wd.step(1.0/60.0, &f, None); wd.cars[0].letgo = true; let t0 = std::time::Instant::now(); s.frame(&mut wd.cars, &f, 1.0/60.0, &mut buf, &mut dirty); wd.cars[0].letgo = false; ms += t0.elapsed().as_secs_f32() * 1000.0;
                if fr % 60 == 30 { println!("{t:.1} c: клубов {}, v {:.1}, занос {:.0}°", wd.cars[0].smoke.len(), wd.cars[0].v / 90.0, wd.cars[0].beta.to_degrees()); }
                if a[3..].iter().any(|x| (x.parse::<f32>().unwrap() * 60.0) as usize == fr) { println!("@ {fr:05} {:.0} {:.0}", wd.cars[0].x, wd.cars[0].y); save(&format!("{}_{fr:05}.ppm", a[2]), w, h, &buf, bg); } }
            println!("{:.1} мс на кадр", ms / 540.0);
        }
        "mic" => { // комната: шум, потом та же музыка тихо из колонок, потом хлопки
            let d = std::fs::read(&a[2]).unwrap(); let m: Vec<f32> = d.chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect();
            let vol: f32 = a[3].parse().unwrap(); let noise: f32 = a[4].parse().unwrap();
            let mut an = Analyzer::microphone(48000.0); let mut r = Rng(3); let mut b0 = 0;
            for i in 0..48000 * 80 { let t = i / 48000; let mut x = (r.f() - 0.5) * 3.46 * noise;
                if (15..50).contains(&t) { x += m[i + 48000 * 15] * vol; } // 30 лёгкий, 45 хаус, 65 жёстко
                if (60..70).contains(&t) && i % 33600 < 900 { x += (r.f() - 0.5) * 0.5 * (1.0 - (i % 33600) as f32 / 900.0); }
                an.push(x);
                if i % 240000 == 239999 { print!("{}s {} I={:.2} b={:.1} | ", t + 1, if an.out.silent { "тихо" } else { "звук" }, an.out.intensity, (an.out.beats - b0) as f32 / 5.0); b0 = an.out.beats; } }
            println!();
        }
        "hear" => { // hear файлы...: что слышно в настоящей музыке при разной громкости проигрывателя
            for p in &a[2..] { let d = std::fs::read(p).unwrap(); print!("{:<10}", std::path::Path::new(p).file_stem().unwrap().to_string_lossy());
                for vol in [1.0f32] { let mut an = Analyzer::new(48000.0); let mut v = vec![]; let mut b0 = 0; let mut ru = 0.0;
                    for (i, c) in d.chunks_exact(4).enumerate() { an.push(f32::from_le_bytes(c.try_into().unwrap()) * vol); if i == 480000 { b0 = an.out.beats; } if i > 480000 && i % 4800 == 0 { v.push(an.out.intensity); ru += an.out.rush; } }
                    let b = (an.out.beats - b0) as f32 / (v.len() as f32 / 10.0); v.sort_by(f32::total_cmp); let n = v.len();
                    print!(" | {vol:<4} I {:.2} {:.2} {:.2} уд/с {b:.1} дропов {} {}", v[n / 10], v[n / 2], v[n * 9 / 10], an.out.drops, an.debug()); print!(" напор средний {:.2}", ru / n as f32); }
                println!(); }
        }
        "react" => { // react n файлы...: как машины отзываются на настоящую музыку
            let n: usize = a[2].parse().unwrap();
            for vol in [1.0f32] { println!("громкость {vol}"); for p in &a[3..] { let d = std::fs::read(p).unwrap(); let (mut v, mut top, mut k, mut dr, mut pops) = (0.0f32, 0.0f32, 0, 0, 0);
                for seed in 1..=6 { let mut an = Analyzer::new(48000.0); let mut wd = World::new(vec![Rect { x0: 0.0, y0: 0.0, x1: 1920.0, y1: 1040.0 }], 60.0, true, seed); wd.set_count(n); wd.set_tune(Tune { smoke: 0.1, ..Default::default() }); let mut was = vec![0; n];
                    for (fr, q) in d.chunks_exact(3200).enumerate() { for q in q.chunks_exact(4) { an.push(f32::from_le_bytes(q.try_into().unwrap()) * vol); } let mut f = an.out; if let Ok(r) = std::env::var("RUSH") { f.rush = r.parse().unwrap(); } wd.step(1.0 / 60.0, &f, None);
                        for (c, w) in wd.cars.iter_mut().zip(&mut was) { c.skids.clear(); let l = c.flames.len(); if l > *w { pops += l - *w; } *w = l; if fr > 900 { v += c.v / 60.0; top = top.max(c.v / 60.0); k += 1; if c.beta.abs() > 0.3 { dr += 1; } } } } }
                println!("{:<9} скорость {:.1} (до {:.1}) занос {:>3.0}% хлопков в минуту на машину {:.0}", std::path::Path::new(p).file_stem().unwrap().to_string_lossy(), v / k as f32, top, dr as f32 / k as f32 * 100.0, pops as f32 / 6.0 / n as f32 / (d.len() as f32 / 192000.0 / 60.0)); } }
        }
        "audio" => { // сырой f32 mono 48k -> интенсивность раз в секунду
            let d = std::fs::read(&a[2]).unwrap(); let mut an = Analyzer::new(48000.0); let mut b0 = 0;
            for (i, c) in d.chunks_exact(4).enumerate() { an.push(f32::from_le_bytes(c.try_into().unwrap()));
                if i % 96000 == 95999 { println!("{:>3}s I={:.2} beats/s={:.1} drops={} silent={}", i/48000+1, an.out.intensity, (an.out.beats-b0) as f32/2.0, an.out.drops, an.out.silent); b0 = an.out.beats; } }
        }
        "group" => { // group music out plan n scale top shots...: держат ли строй, не врезаются ли
            let d = std::fs::read(&a[2]).unwrap(); let (w, h) = (1920usize, 1040usize);
            let (plan, n, sc, top): (usize, usize, f32, bool) = (a[4].parse().unwrap(), a[5].parse().unwrap(), a[6].parse().unwrap(), a[7] == "1");
            let shots: Vec<usize> = a[8..].iter().map(|s| (s.parse::<f32>().unwrap() * 60.0) as usize).collect();
            let mut an = Analyzer::new(48000.0); let mut wd = World::new(vec![Rect { x0: 0.0, y0: 0.0, x1: w as f32, y1: h as f32 }], sc, top, std::env::var("SEED").ok().and_then(|v| v.parse().ok()).unwrap_or(4242)); wd.set_count(n); wd.plan = plan; wd.set_tune(Tune::default()); if let Ok(r) = std::env::var("ROUTE") { wd.route = r.parse().unwrap(); } let mut idle = Cruise::new(); let calm = std::env::var_os("CALM").is_some();
            let mut s = Scene::new(w, h); s.top_view = top; s.skins = std::env::var("SKINS").map(|v| v.split(',').map(|x| x.parse().unwrap()).collect()).unwrap_or(vec![0, 1, 2, 3, 4, 5]);
            if std::env::var_os("LIT").is_some() { s.lamps = true; s.neon = vec![11, 6, 10, 12, 1, 9]; } let quick = shots.is_empty(); let fol = std::env::var_os("FOLLOW").is_some();
            let (mut buf, mut shown, mut dirty) = (vec![0; w*h], vec![0; w*h], vec![]); let (mut touch, mut deep, mut lock, mut out, mut fr_n, mut ms, mut mis) = (0, 0.0f32, 0.0, 0, 0, 0.0, 0); let mut modes = std::collections::BTreeMap::new(); let mut last = Style::Solo; let mut spread = [0.0f32; 2];
            for (fr, q) in d.chunks_exact(3200).skip(44 * 60).take(60 * 46).enumerate() {
                for q in q.chunks_exact(4) { an.push(f32::from_le_bytes(q.try_into().unwrap())); }
                let t = fr as f32 / 60.0; let c = if t % 16.0 < 7.0 { [600.0 + 90.0 * (t % 16.0), 300.0] } else { [1230.0, 300.0 + 60.0 * (t % 16.0 - 7.0).min(4.0)] };
                let af = if calm { idle.step(1.0/60.0) } else { an.out };
                wd.step(1.0/60.0, &af, fol.then_some(c));
                if wd.style != last { if quick { print!("[{:.0}s {:?}] ", t, wd.style); } last = wd.style; }
                if !quick { let t0 = std::time::Instant::now(); s.frame(&mut wd.cars, &af, 1.0/60.0, &mut buf, &mut dirty); ms += t0.elapsed().as_secs_f32() * 1000.0;
                    for r in &dirty { for y in r.y0..r.y1 { let (p, q) = (y as usize*w+r.x0 as usize, y as usize*w+r.x1 as usize); shown[p..q].copy_from_slice(&buf[p..q]); } }
                    if fr % 50 == 0 && shown != buf { mis += 1; } } else { for c in &mut wd.cars { c.skids.clear(); } }
                if shots.last().is_some_and(|l| fr > *l) { break; } // дальше последнего кадра смотреть незачем
                fr_n += 1; *modes.entry(format!("{:?}", wd.ghost_mode())).or_insert(0) += 1;
                for i in 0..n { let a = &wd.cars[i]; lock += a.locked / n as f32; assert!(a.x.is_finite());
                    let y = a.y * a.ky; if a.x < sc*0.55 || a.x > w as f32 - sc*0.55 || y < sc*0.55*a.ky || y > h as f32 - sc*0.55*a.ky { out += 1; }
                    for j in i+1..n { let b = &wd.cars[j]; let (ha, hb) = (a.heading(), b.heading());
                        // пересечение прямоугольников 2.0 x 0.92 по разделяющим осям
                        let mut pen = f32::MAX; for th in [ha, ha + 1.5708, hb, hb + 1.5708] { let ax = [th.cos(), th.sin()]; let r = |h: f32| (h.cos()*ax[0]+h.sin()*ax[1]).abs() + 0.46 * (-h.sin()*ax[0]+h.cos()*ax[1]).abs();
                            pen = pen.min(r(ha) + r(hb) - ((a.x-b.x)*ax[0]+(a.y-b.y)*ax[1]).abs() / sc); }
                        if pen > 0.10 && t > 3.0 { if std::env::var_os("WHY").is_some() && fr % 6 == 0 { println!("{t:.1} pen={pen:.2} lock {:.1} {:.1} ghost={:?} d={:.2}", a.locked, b.locked, wd.ghost_mode(), (a.x-b.x).hypot(a.y-b.y)/sc); } touch += 1; deep = deep.max(pen); } }
                    if a.locked > 0.8 { spread[0] += 1.0; spread[1] += a.beta.abs(); } }
                if shots.contains(&fr) { save(&format!("{}_{:05}.ppm", a[3], fr), w, h, &buf, bg); }
            }
            println!("{:<10} plan={plan} n={n} sc={sc}: в строю {:.0}% касаний {:.1}% (глубже всего {:.2}) у края {:.1}% угол {:.0}° {:.1} мс mis={mis}", ROUTES[wd.route], lock / fr_n as f32 * 100.0, touch as f32 / fr_n as f32 * 100.0, deep, out as f32 / (fr_n * n) as f32 * 100.0, (spread[1]/spread[0].max(1.0)).to_degrees(), ms / fr_n as f32); if std::env::var_os("MODES").is_some() { println!("  ведущий, кадров: {modes:?}"); }
        }
        "smooth" => { // плавность: ускорения кузова и траектории по видимому движению (только место и поворот машины)
            let d = std::fs::read(&a[2]).unwrap(); let mut an = Analyzer::new(48000.0); let only = a.get(3).cloned().unwrap_or_default(); let dt = 1.0f32 / 60.0;
            let feats: Vec<Features> = d.chunks_exact(3200).skip(44 * 60).take(60 * 70).map(|q| { for q in q.chunks_exact(4) { an.push(f32::from_le_bytes(q.try_into().unwrap())); } an.out }).collect();
            let env = |k: &str, v: f32| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(v); let tune = Tune { weight: env("WEIGHT", 1.0), speed: env("SPEED", 1.0), ..Tune::default() };
            // название, машин, план, маршрут, курсор (1 — плавный, 2 — рваный), смена плана и маршрута каждые 7 секунд
            let mut list: Vec<(String, usize, usize, usize, u8, bool)> = vec![("одна свободно".into(), 1, 0, 0, 0, false), ("одна за курсором".into(), 1, 0, 0, 1, false), ("одна, рваный курсор".into(), 1, 0, 0, 2, false), ("3 за курсором".into(), 3, 0, 0, 1, false), ("6, рваный курсор".into(), 6, 0, 0, 2, false), ("руками".into(), 1, 0, 0, 3, false), ("руками и ещё 3".into(), 4, 0, 0, 3, false)];
            for p in 1..5 { for n in [3, 6] { list.push((format!("{} x{n}", PLANS[p].0), n, p, 0, 0, false)); } }
            for (n, r) in [(3, 0), (6, 0), (4, 9)] { list.push((format!("Меняются x{n} м{r}"), n, 0, r, 0, false)); }
            for r in 1..9 { for (n, p) in [(1, 1), (4, 2)] { list.push((format!("{} x{n}", ROUTES[r]), n, p, r, 0, false)); } }
            for n in [1, 3, 6] { list.push((format!("смена каждые 7 с x{n}"), n, 1, 0, 0, true)); }
            println!("{:<26}|{:^23}|{:^23}|{:^11}|{:^17}|{:^11}|{:^17}|{:>6}|{:>10}|{:>5}|{:>5}", "", "поворот рад/с 95 99 макс", "ускор. рад/с2 95 99 макс", "рывок 95 99", "занос рад/с 95 99 м", "бок с/с2 99", "излом 99 макс, скачок", "дёргов", "занос", "скор", "касан");
            let mut sum = [0.0f32; 11]; let mut cnt = 0.0;
            for (name, n, plan, route, fol, switch) in list { if !only.is_empty() && !name.contains(&only) { continue; }
                let (mut yr, mut ya, mut yj, mut sr, mut la, mut kj, mut pj) = (vec![], vec![], vec![], vec![], vec![], vec![], 0.0f32); let (mut twitch, mut bs, mut bn, mut vs, mut time, mut hit) = (0, 0.0f32, 0, 0.0, 0.0f32, 0);
                for seed in [11u64, 57, 4242] { let sc = env("SCALE", 64.0); let mut wd = World::new(vec![Rect { x0: 0.0, y0: 0.0, x1: 1920.0, y1: 1040.0 }], sc, true, seed); wd.set_count(n); wd.plan = plan; wd.route = route; wd.set_tune(tune);
                    let mut h: Vec<Vec<[f32; 4]>> = vec![vec![]; n]; let mut sw = Rng(seed * 77 + 5);
                    for (fr, f) in feats.iter().enumerate() { let t = fr as f32 * dt;
                        if switch && fr % 420 == 419 { wd.plan = 1 + (sw.f() * 4.0) as usize % 4; wd.route = (sw.f() * 9.0) as usize % 9; }
                        if fol == 3 { let mut m = Hands::default(); let t = t % 22.0; match t as u32 { 0..=1 => m.gas = 1.0, 2..=4 => { m.gas = 1.0; m.steer = 1.0 } 5 => { m.steer = -1.0; m.gas = 1.0 } 6..=7 => { m.gas = 1.0; m.steer = -1.0; m.hand = t < 6.5 } 8..=9 => m.brake = 1.0, 10 => { m.brake = 1.0; m.steer = 1.0 } 11..=13 => { m.gas = 1.0; m.steer = 0.6 } 14..=15 => {} _ => { m.gas = 1.0; m.steer = (t * 1.3).sin() } } wd.driver = Some((0, m)); }
                        let c = match fol { 0 | 3 => None, 1 => Some(if t % 16.0 < 7.0 { [600.0 + 90.0 * (t % 16.0), 300.0] } else { [1230.0, 300.0 + 60.0 * (t % 16.0 - 7.0).min(4.0)] }), _ => { // прямая, дуга, стоим, угол, стоим у края
                            let t = t % 40.0; let g = |a: [f32; 2], b: [f32; 2], u: f32| [a[0] + (b[0] - a[0]) * u, a[1] + (b[1] - a[1]) * u];
                            Some(if t < 1.0 { [500.0, 300.0] } else if t < 3.0 { g([500.0, 300.0], [1300.0, 300.0], (t - 1.0) / 2.0) } else if t < 6.0 { let a = t - 3.0 - 1.5708; [1300.0 + 280.0 * a.cos(), 580.0 + 280.0 * a.sin()] } else if t < 20.0 { [1000.0, 520.0] } else if t < 21.0 { g([1000.0, 520.0], [400.0, 250.0], t - 20.0) } else if t < 22.5 { g([400.0, 250.0], [700.0, 900.0], (t - 21.0) / 1.5) } else { [1890.0, 1000.0] }) } };
                        wd.step(dt, f, c);
                        for (k, c) in wd.cars.iter_mut().enumerate() { c.skids.clear(); h[k].push([c.x / sc, c.y / sc, c.heading(), c.beta]); }
                        for i in 0..n { for j in i + 1..n { let (a, b) = (&wd.cars[i], &wd.cars[j]); let (ha, hb) = (a.heading(), b.heading()); let mut pen = f32::MAX;
                            for th in [ha, ha + 1.5708, hb, hb + 1.5708] { let ax = [th.cos(), th.sin()]; let r = |h: f32| (h.cos()*ax[0]+h.sin()*ax[1]).abs() + 0.46 * (-h.sin()*ax[0]+h.cos()*ax[1]).abs(); pen = pen.min(r(ha) + r(hb) - ((a.x-b.x)*ax[0]+(a.y-b.y)*ax[1]).abs() / sc); }
                            if pen > 0.10 && t > 3.0 { hit += 1; if std::env::var_os("WHY").is_some() && fr % 6 == 0 { println!("{seed} {t:.1} {i}-{j} глубина {pen:.2} в строю {:.1} {:.1} ведущий {:?} {:?} {:?}{:?}", a.locked, b.locked, wd.ghost_mode(), wd.style, a.mode, b.mode); } } } }
                    }
                    if let Some(p) = std::env::var_os("CSV") { let mut o = String::from("t,car,x,y,heading,beta\n"); for (k, h) in h.iter().enumerate() { for (i, q) in h.iter().enumerate() { o += &format!("{:.4},{k},{},{},{},{}\n", i as f32 * dt, q[0], q[1], q[2], q[3]); } } std::fs::write(p, o).unwrap(); return; }
                    let w = |a: f32| (a + 3.14159265).rem_euclid(6.2831853) - 3.14159265;
                    for h in &h { let (mut r0, mut a0, mut v0, mut k0) = (0.0f32, 0.0f32, [0.0f32; 2], 0.0f32); let mut peak = [(-9.0f32, 0.0f32); 2]; // последние сильные толчки в каждую сторону
                        for i in 1..h.len() { let (p, q) = (h[i - 1], h[i]); let t = i as f32 * dt;
                            let r = w(q[2] - p[2]) / dt; let ac = (r - r0) / dt; let j = (ac - a0) / dt; let v = [(q[0] - p[0]) / dt, (q[1] - p[1]) / dt]; let vv = v[0].hypot(v[1]);
                            let cr = v0[0] * v[1] - v0[1] * v[0]; let lat = cr / vv.max(0.3) / dt; let k = if vv > 1.0 { cr / vv.powi(3) / dt } else { k0 };
                            if i > 30 { yr.push(r.abs()); ya.push(ac.abs()); yj.push(j.abs()); sr.push((w(q[3] - p[3]) / dt).abs()); la.push(lat.abs()); kj.push((k - k0).abs() / dt); pj = pj.max((v[0] - v0[0]).hypot(v[1] - v0[1]) * dt);
                                // дёрг: сильный толчок кузова в одну сторону и сразу в другую
                                let s = (ac > 0.0) as usize; if ac.abs() > 8.0 { if t - peak[1 - s].0 < 0.25 { twitch += 1; peak[1 - s].0 = -9.0; } peak[s] = (t, ac); }
                                vs += vv; time += dt; if q[3].abs() > 0.3 && vv > 1.0 { bs += q[3].abs(); bn += 1; } }
                            (r0, a0, v0, k0) = (r, ac, v, k); } } }
                let q = |v: &mut Vec<f32>, u: f32| { v.sort_by(|a, b| a.total_cmp(b)); v[((v.len() - 1) as f32 * u) as usize] };
                let m = [q(&mut yr, 0.95), q(&mut yr, 0.99), q(&mut yr, 1.0), q(&mut ya, 0.95), q(&mut ya, 0.99), q(&mut ya, 1.0), q(&mut yj, 0.99), q(&mut sr, 0.99), q(&mut la, 0.99), q(&mut kj, 0.99), twitch as f32 / time * 60.0];
                for k in 0..11 { sum[k] += m[k]; } cnt += 1.0;
                println!("{name:<26}| {:>6.2} {:>6.2} {:>6.2}  | {:>6.1} {:>6.1} {:>6.1}  |{:>5.0}{:>6.0}|{:>5.2}{:>6.2}{:>6.2}|{:>7.1}    |{:>6.1}{:>6.0} {:>5.3}|{:>6.1}|{:>4.0}° {:>3.0}%|{:>5.1}|{:>4.1}%", m[0], m[1], m[2], m[3], m[4], m[5], q(&mut yj, 0.95), m[6], q(&mut sr, 0.95), m[7], q(&mut sr, 1.0), m[8], m[9], q(&mut kj, 1.0), pj, m[10], (bs / bn.max(1) as f32).to_degrees(), bn as f32 * dt / time * 100.0, vs * dt / time, hit as f32 / (feats.len() * 3) as f32 * 100.0); }
            println!("в среднем: поворот 99% {:.2}, ускорение 95/99/макс {:.1}/{:.1}/{:.1}, рывок 99% {:.0}, занос 99% {:.2}, бок 99% {:.1}, излом 99% {:.1}, дёргов в минуту {:.1}", sum[1]/cnt, sum[3]/cnt, sum[4]/cnt, sum[5]/cnt, sum[6]/cnt, sum[7]/cnt, sum[8]/cnt, sum[9]/cnt, sum[10]/cnt);
        }
        "park" => { // музыка кончилась: все остановились, успокоились и больше не тратят процессор
            for n in [1usize, 3, 6] { for (plan, route) in [(1, 0), (2, 0), (3, 0), (4, 0), (2, 3)] { for hands in [false, true] { let mut w = World::new(vec![Rect { x0: 0.0, y0: 0.0, x1: 1920.0, y1: 1040.0 }], 64.0, true, 7); w.set_count(n); w.plan = plan; w.route = route; let mut f = Features { intensity: 0.9, ..Default::default() };
                for i in 0..60 * 20 { if i % 28 == 0 { f.beats += 1; } if hands { w.driver = (i < 900).then_some((0, Hands { gas: 1.0, steer: (i as f32 / 60.0).sin(), ..Default::default() })); } w.step(1.0/60.0, &f, None); }
                f = Features { silent: true, beats: f.beats, ..Default::default() }; let mut at = None; for i in 0..60 * 30 { w.step(1.0/60.0, &f, None); for c in &mut w.cars { c.skids.clear(); } if w.idle() { at = Some(i as f32 / 60.0); break; } }
                println!("{:<22} маршрут {route} n={n} руками={hands}: {}", PLANS[plan].0, at.map_or("НЕ УСПОКОИЛИСЬ".into(), |t| format!("тихо через {t:.1} с"))); } } }
        }
        "rates" => { // та же езда при разной частоте кадров: ничего не раскачивается
            for fps in [20.0f32, 30.0, 60.0, 144.0, 240.0] { for (plan, route, n, w) in [(2usize, 0usize, 4usize, 0.5f32), (2, 0, 4, 1.0), (2, 4, 4, 0.5), (1, 0, 1, 0.5)] { let mut wd = World::new(vec![Rect { x0: 0.0, y0: 0.0, x1: 1920.0, y1: 1040.0 }], 64.0, true, 57); wd.set_count(n); wd.plan = plan; wd.route = route; wd.set_tune(Tune { weight: w, ..Tune::default() });
                let (mut f, mut lock, mut r0, mut acc) = (Features { intensity: 0.9, ..Default::default() }, 0.0, 0.0f32, vec![]); let steps = (40.0 * fps) as usize; let mut h0 = 0.0f32;
                for i in 0..steps { f.beats = (i as f32 / fps * 2.1) as u32; wd.step(1.0 / fps, &f, None); for c in &mut wd.cars { c.skids.clear(); lock += c.locked / n as f32; assert!(c.x.is_finite()); }
                    let h = wd.cars[0].heading(); let r = ((h - h0 + 9.42477).rem_euclid(6.28318) - 3.14159) * fps; if i > 2 { acc.push(((r - r0) * fps).abs()); } h0 = h; r0 = r; }
                acc.sort_by(|a, b| a.total_cmp(b)); println!("{fps:>4} к/с план {plan} маршрут {route} тяжесть {w}: в строю {:.0}% ускорение кузова 99% {:.1}", lock / steps as f32 * 100.0, acc[acc.len() * 99 / 100]); } }
        }
        "screens" => { // смена экранов на ходу: машины целы, на своих экранах, не в одной куче
            let d = std::fs::read(&a[2]).unwrap(); let mut an = Analyzer::new(48000.0); let mut r = Rng(5); let mut bad = 0;
            let (l, m, q) = (Rect { x0: 0.0, y0: 0.0, x1: 1920.0, y1: 1040.0 }, Rect { x0: 1920.0, y0: 100.0, x1: 4480.0, y1: 1500.0 }, Rect { x0: 0.0, y0: 0.0, x1: 2560.0, y1: 1400.0 });
            for n in 1..=6 { for plan in 0..5 { let mut w = World::new(vec![l, m], 64.0, true, n as u64 * 31 + plan as u64); w.set_count(n); w.plan = plan; let mut org = [0.0f32, 0.0]; let mut rects = vec![l, m];
                for (fr, c) in d.chunks_exact(3200).skip(62 * 60).take(60 * 24).enumerate() {
                    for c in c.chunks_exact(4) { an.push(f32::from_le_bytes(c.try_into().unwrap())); }
                    if fr % 180 == 179 { let (o, v) = match (r.f() * 3.0) as usize { 0 => ([0.0, 0.0], vec![l, m]), 1 => ([0.0, 0.0], vec![l]), _ => ([1920.0, 100.0], vec![q]) };
                        w.set_screen(v.clone(), [org[0] - o[0], org[1] - o[1]]); org = o; rects = v;
                        for i in 0..n { for j in i+1..n { if (w.cars[i].x - w.cars[j].x).hypot(w.cars[i].y - w.cars[j].y) < 20.0 { bad += 1; } } } }
                    w.step(1.0/60.0, &an.out, None); for c in &mut w.cars { c.skids.clear(); if !c.x.is_finite() || !rects.iter().any(|r| c.x >= r.x0 && c.x <= r.x1 && c.y >= r.y0 && c.y <= r.y1) { bad += 1; } }
                } } }
            println!("bad {bad}");
        }
        "toggle" => { // включаем и выключаем слежение в разных местах; потом машина обязана ездить сама
            let d = std::fs::read(&a[2]).unwrap(); let (mut bad, mut runs) = (0, 0);
            for sc in [46.0f32, 64.0, 96.0, 135.0] { for two in [false, true] { for seed in 0..12u64 {
                let mut rects = vec![Rect { x0: 0.0, y0: 0.0, x1: 1920.0, y1: 1040.0 }]; if two { rects.push(Rect { x0: 1920.0, y0: 200.0, x1: 3200.0, y1: 1180.0 }); }
                let mut an = Analyzer::new(48000.0); let mut sim = Sim::new(rects, sc, std::env::var_os("TOON").is_none(), seed * 7919 + 3); let mut r = Rng(seed * 31 + 11);
                let mut c = [900.0, 500.0]; let (mut bx, mut dr) = ([1e9f32, -1e9, 1e9, -1e9], 0);
                for (fr, q) in d.chunks_exact(3200).skip(45 * 60).take(60 * 50).enumerate() {
                    for q in q.chunks_exact(4) { an.push(f32::from_le_bytes(q.try_into().unwrap())); }
                    let t = fr as f32 / 60.0;
                    if t < 14.0 { if fr % 50 == 0 { c = [r.r(0.0, 1920.0), r.r(0.0, 1079.0)]; } } else { c = [1700.0, 1070.0]; } // к трею
                    sim.set_cursor((t < 17.0).then_some(c)); let mut f = an.out; if std::env::var_os("MAD").is_some() { f.intensity = (f.intensity * 1.35 + 0.12).min(1.0); } sim.step(1.0/60.0, &f); sim.skids.clear();
                    if t > 19.0 && t < 45.0 { bx = [bx[0].min(sim.x), bx[1].max(sim.x), bx[2].min(sim.y), bx[3].max(sim.y)]; dr += (sim.mode == Mode::Drift) as i32; }
                }
                runs += 1; let ok = bx[1]-bx[0] > sc*5.0 && bx[3]-bx[2] > sc*3.0 && dr > 200;
                if !ok { bad += 1; println!("BAD sc={sc} two={two} seed={seed} box={bx:?} drift={dr} mode={:?} v={}", sim.mode, sim.v); }
            } } }
            println!("bad {bad} of {runs}");
        }
        "tunes" => { // крайние положения всех ползунков: не вылетает, не застревает, остаётся на экране
            let d = std::fs::read(&a[2]).unwrap(); let mut r = Rng(99); let (w, h) = (1920usize, 1040usize);
            for n in 0..40u64 {
                let mut e = |lo: f32, hi: f32| { let q = r.f(); if q < 0.4 { lo } else if q < 0.8 { hi } else { 1.0 } };
                let t = Tune { speed: e(0.5, 1.7), drift: e(0.0, 1.5), weight: e(0.5, 2.0), smoke: e(0.0, 2.5), smoke_dens: e(0.3, 2.0), smoke_life: e(0.4, 2.0), fire: e(0.0, 2.0), fire_rate: e(0.0, 2.0) };
                let sc = [32.0, 64.0, 128.0][n as usize % 3];
                let mut an = Analyzer::new(48000.0); let mut sim = Sim::new(vec![Rect { x0: 0.0, y0: 0.0, x1: w as f32, y1: h as f32 }], sc, n % 2 == 0, n * 977 + 1); sim.tune = t;
                let mut s = Scene::new(w, h); let (mut buf, mut shown, mut dirty) = (vec![0; w*h], vec![0; w*h], vec![]); let (mut bx, mut wall, mut mis, mut frames, mut b) = ([1e9f32, -1e9, 1e9, -1e9], 0, 0, 0, 0.0f32);
                let t0 = std::time::Instant::now();
                for (fr, q) in d.chunks_exact(3200).skip(62 * 60).take(60 * 24).enumerate() {
                    for q in q.chunks_exact(4) { an.push(f32::from_le_bytes(q.try_into().unwrap())); }
                    sim.set_cursor((n % 4 == 3).then_some(if fr % 600 < 300 { [300.0, 900.0] } else { [1500.0, 200.0] }));
                    sim.step(1.0/60.0, &an.out); s.frame(std::slice::from_mut(&mut sim), &an.out, 1.0/60.0, &mut buf, &mut dirty);
                    for r in &dirty { for y in r.y0..r.y1 { let (p, q) = (y as usize*w+r.x0 as usize, y as usize*w+r.x1 as usize); shown[p..q].copy_from_slice(&buf[p..q]); } }
                    if fr % 97 == 0 && shown != buf { mis += 1; }
                    let y = sim.y * sim.ky; bx = [bx[0].min(sim.x), bx[1].max(sim.x), bx[2].min(y), bx[3].max(y)]; frames += 1; b = b.max(sim.beta.abs());
                    if sim.x < sc*0.52 || sim.x > w as f32 - sc*0.52 || y < sc*0.52*sim.ky || y > h as f32 - sc*0.52*sim.ky { wall += 1; }
                    assert!(sim.x.is_finite() && sim.v.is_finite());
                }
                let small = bx[1]-bx[0] < sc*4.0;
                if small || mis > 0 || wall > frames / 25 { println!("CHECK n={n} sc={sc} wall={wall}/{frames} mis={mis} box={bx:?} {t:?}"); }
                if n < 6 { println!("n={n} {:.1} ms/frame maxslip={:.0}", t0.elapsed().as_secs_f32()*1000.0/frames as f32, b.to_degrees()); }
            }
        }
        "close" => { // крупный план хлопка: несколько фаз рядом, на светлом и тёмном фоне
            let (w, h) = (1920, 1040); let mut sim = Sim::new(vec![Rect { x0: 0.0, y0: 0.0, x1: w as f32, y1: h as f32 }], a[3].parse().unwrap(), true, 5);
            sim.tune.fire = a.get(4).map_or(1.0, |v| v.parse().unwrap()); let mut s = Scene::new(w, h); let mut buf = vec![0; w*h]; let mut d = vec![]; let mut f = Features { intensity: 1.0, bass: 0.6, ..Default::default() };
            let (cw, ch) = (480, 400); let mut out = vec![[0u32; 3]; cw * 4 * ch * 2]; let mut k = 0; let mut base = 0;
            for i in 0..2000 { if i % 40 == 0 { f.beats += 1; }
                sim.step(1.0/60.0, &f); s.frame(std::slice::from_mut(&mut sim), &f, 1.0/60.0, &mut buf, &mut d);
                if base == 0 && i > 400 && i % 40 == 0 && !sim.flames.is_empty() && sim.x > 500.0 && sim.x < 1400.0 && sim.y > 300.0 && sim.y < 740.0 { base = i; }
                if base > 0 && [0, 1, 2, 3, 4, 5, 6, 8].contains(&(i - base)) && k < 8 {
                    let (sn, cs) = sim.heading().sin_cos(); let (cx, cy) = ((sim.x - cs * 110.0) as usize - cw/2, (sim.y - sn * 110.0) as usize - ch/2);
                    for y in 0..ch { for x in 0..cw { let p = buf[(cy+y)*w+cx+x]; let al = 255-(p>>24); let b = if k % 2 == 0 { [38, 42, 52] } else { [226, 229, 234] };
                        out[(k/4*ch+y)*cw*4+k%4*cw+x] = std::array::from_fn(|c| ((p >> (16 - 8*c) & 255) + b[c]*al/255).min(255)); } }
                    k += 1;
                } }
            let mut o = format!("P6\n{} {}\n255\n", cw*4, ch*2).into_bytes(); for p in out { for c in p { o.push(c as u8); } } std::fs::write(&a[2], o).unwrap();
        }
        "time" => { // чистое время кадра без анализа и проверок
            let (w, h) = (1920, 1040); let sc: f32 = a[2].parse().unwrap();
            let mut sim = Sim::new(vec![Rect { x0: 0.0, y0: 0.0, x1: w as f32, y1: h as f32 }], sc, true, 77);
            let mut s = Scene::new(w, h); let mut buf = vec![0; w*h]; let mut d = vec![]; let mut f = Features { intensity: 1.0, ..Default::default() };
            let t = std::time::Instant::now();
            for i in 0..3000 { if i % 24 == 0 { f.beats += 1; } sim.step(1.0/60.0, &f); s.frame(std::slice::from_mut(&mut sim), &f, 1.0/60.0, &mut buf, &mut d); }
            println!("scale {sc}: {:.2} ms/frame", t.elapsed().as_secs_f64() / 3.0);
        }
        "drive" => { // проезд по сырому аудио: статистика и кадры
            let d = std::fs::read(&a[2]).unwrap(); let (w, h) = (1920, 1040);
            let mut an = Analyzer::new(48000.0);
            let mut sim = Sim::new(vec![Rect { x0: 0.0, y0: 0.0, x1: w as f32, y1: h as f32 }], 64.0, true, 77);
            let mut sc = Scene::new(w, h); let mut buf = vec![0; w*h]; let mut dirty = vec![];
            let mut shown = vec![0u32; w*h]; let mut last_mode = Mode::Park;
            let shots: Vec<usize> = a[4..].iter().map(|s| (s.parse::<f32>().unwrap()*60.0) as usize).collect();
            let (mut vs, mut bs, mut out, mut n, mut area) = (0.0, 0.0f32, 0, 0, 0i64); let t0 = std::time::Instant::now();
            for (fr, c) in d.chunks_exact(3200).enumerate() {
                for q in c.chunks_exact(4) { an.push(f32::from_le_bytes(q.try_into().unwrap())); }
                if std::env::var_os("FOLLOW").is_some() { // сценарий: прямая, дуга, стоим, угол, стоим у края
                    let t = fr as f32 / 60.0 % 40.0; let g = |a: [f32;2], b: [f32;2], u: f32| [a[0]+(b[0]-a[0])*u, a[1]+(b[1]-a[1])*u];
                    let c = if t < 1.0 { [500.0,300.0] } else if t < 3.0 { g([500.0,300.0],[1300.0,300.0],(t-1.0)/2.0) } else if t < 6.0 { let a = (t-3.0)/3.0*3.0-1.5708; [1300.0+280.0*a.cos(), 580.0+280.0*a.sin()] } else if t < 20.0 { [1000.0,520.0] } else if t < 21.0 { g([1000.0,520.0],[400.0,250.0],t-20.0) } else if t < 22.5 { g([400.0,250.0],[700.0,900.0],(t-21.0)/1.5) } else { [1890.0,1000.0] };
                    sim.set_cursor(Some(c)); if fr % 30 == 0 { println!("t={t:.1} cur=({:.0},{:.0}) car=({:.0},{:.0}) v={:.0} slip={:.0}° {:?}", c[0], c[1], sim.x, sim.y, sim.v, sim.beta.to_degrees(), sim.mode); }
                }
                sim.step(1.0/60.0, &an.out); sc.frame(std::slice::from_mut(&mut sim), &an.out, 1.0/60.0, &mut buf, &mut dirty);
                for r in &dirty { area += ((r.x1-r.x0)*(r.y1-r.y0)) as i64; for y in r.y0..r.y1 { let (p,q)=(y as usize*w+r.x0 as usize, y as usize*w+r.x1 as usize); shown[p..q].copy_from_slice(&buf[p..q]); } }
                if fr % 30 == 0 && shown != buf { println!("DIRTY MISMATCH at {fr}"); }
                let y = sim.y*sim.ky; if sim.x < 25.0 || sim.x > w as f32-25.0 || y < 25.0 || y > h as f32-25.0 { out += 1; }
                vs += sim.v; bs += sim.beta.abs(); if std::env::var_os("MODES").is_some() && last_mode != sim.mode { println!("  {:.1}s {:?}", fr as f32/60.0, sim.mode); } last_mode = sim.mode; n += 1;
                if fr % 300 == 299 { println!("{:>3}s I={:.2} v={:.0} slip={:.0}° mode={:?} edge={} dirty={}k", fr/60+1, an.out.intensity, vs/n as f32, (bs/n as f32).to_degrees(), sim.mode, out, area/n as i64/1000); vs=0.0; bs=0.0; n=0; out=0; area=0; }
                if let Some(p) = std::env::var_os("RAW") { use std::fs::OpenOptions; let (a, b) = (a[4].parse::<usize>().unwrap()*60, a[5].parse::<usize>().unwrap()*60);
                    if fr >= a && fr < b && fr % 2 == 0 { let mut o = Vec::with_capacity(w*h*3); for y in 0..h { for x in 0..w { let p = buf[y*w+x]; let al = 255-(p>>24); let g = bg(x,y); for (k, sh) in [16,8,0].iter().enumerate() { o.push(((p>>sh&255) + g[k]*al/255).min(255) as u8); } } } OpenOptions::new().append(true).create(true).open(p).unwrap().write_all(&o).unwrap(); } }
                else if shots.contains(&fr) { save(&format!("{}_{:05}.ppm", a[3], fr), w, h, &buf, bg); }
            }
            println!("total {:?}", t0.elapsed());
        }
        _ => {}
    }
}
#[test] fn bench() {
    let mut r = CarRenderer::new(); let mut s = Sprite { size: 0, argb: vec![], shadow: vec![] };
    for sc in [50.0, 72.0, 105.0, 200.0] { let t = std::time::Instant::now(); for i in 0..200 { r.render(&Pose { heading: i as f32*0.1, ..Default::default() }, sc, &mut s); } println!("car {sc}: {:?}", t.elapsed()/200); }
}
