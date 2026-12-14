//! RustCraft для ПК (Windows).
//!
//! `cargo run -p rustcraft-pc --release` — или готовый `rustcraft.exe`.
//!
//! Картинку рисует видеокарта через Vulkan (`gpu.rs` + `vk.rs` + готовый
//! байткод шейдеров в `spirv_data.rs`). Если Vulkan недоступен — игра
//! запускается с программным рендером и честно пишет об этом в заголовке.

#![cfg_attr(not(windows), allow(unused))]

#[cfg(windows)]
mod app;
#[cfg(windows)]
mod gpu;
#[cfg(windows)]
mod layout_probe;
#[cfg(windows)]
mod spirv_data;
#[cfg(windows)]
mod terrain_gpu;
#[cfg(windows)]
mod spirv;
#[cfg(windows)]
mod spirv_debug;
#[cfg(windows)]
mod terrain_shader;
mod autotune;
#[cfg(windows)]
mod vk;
#[cfg(windows)]
mod win32;

#[cfg(windows)]
fn main() {
    if std::env::var_os("RUSTCRAFT_LAYOUT").is_some() {
        layout_probe::report();
        return;
    }
    if std::env::var_os("RUSTCRAFT_GPU_TERRAIN").is_some() {
        terrain_gpu::self_test();
        return;
    }
    if std::env::var_os("RUSTCRAFT_AUTOTUNE").is_some() {
        autotune::autotune();
        return;
    }
    if std::env::var_os("RUSTCRAFT_SPV_DEBUG").is_some() {
        let a = spirv_debug::build_debug();
        std::fs::write("min.spv", &a).ok();
        let p = spirv_debug::build_plain();
        std::fs::write("plain.spv", &p).ok();
        println!("plain: {} байт, первый байт заголовка: {}", p.len(), p.first().copied().unwrap_or(0));
        let b = spirv_debug::build_full();
        std::fs::write("full.spv", &b).ok();
        println!("min: {} байт, full: {} байт", a.len(), b.len());
        match spirv_debug::find_undefined_id(&b) {
            None => println!("полный модуль: все ссылки на id объявлены"),
            Some(m) => println!("полный модуль: {m}"),
        }
        return;
    }
    app::run();
}

#[cfg(not(windows))]
fn main() {
    eprintln!("ПК-версия пока собрана только под Windows.");
    eprintln!("На Linux/macOS используйте Android-сборку или инструменты rustcraft-desktop.");
}
