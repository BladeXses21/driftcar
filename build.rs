use std::{env, process::Command};
// Вшиваем иконку, если под рукой есть windres (MinGW). Без него всё соберётся, просто без иконки.
fn main() {
    println!("cargo:rerun-if-changed=assets");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") || env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("gnu") { return; }
    let o = format!("{}/car.o", env::var("OUT_DIR").unwrap());
    for t in ["x86_64-w64-mingw32-windres", "windres"] {
        if Command::new(t).args(["assets/car.rc", "-O", "coff", "-o", &o]).status().map(|s| s.success()).unwrap_or(false) {
            println!("cargo:rustc-link-arg-bin=DriftCar={o}");
            return;
        }
    }
}
