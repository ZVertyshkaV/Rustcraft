//! RustCraft для ПК (Windows).
//!
//! `cargo run -p rustcraft-pc --release` — или готовый `rustcraft.exe`.

#![cfg_attr(not(windows), allow(unused))]

#[cfg(windows)]
mod app;
#[cfg(windows)]
mod win32;

#[cfg(windows)]
fn main() {
    app::run();
}

#[cfg(not(windows))]
fn main() {
    eprintln!("ПК-версия пока собрана только под Windows.");
    eprintln!("На Linux/macOS используйте Android-сборку или инструменты rustcraft-desktop.");
}
