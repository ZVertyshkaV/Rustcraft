// Утилита для разработчика: собирает SPIR-V из шейдеров и пишет
// `crates/pc/src/spirv_data.rs` с готовыми массивами байт.
//
// Запускать вручную (в релизной сборке не нужен):
//   rustc shader_build.rs -o shader_build.exe && ./shader_build.exe

use std::fs;
use std::process::Command;

fn main() {
    // Путь к glslangValidator: переменная окружения или стандартный SDK.
    let glslang = std::env::var("GLSLANG_VALIDATOR").unwrap_or_else(|_| {
        r"C:\VulkanSDK\1.4.363.1\Bin\glslangValidator.exe".to_string()
    });

    let shaders: &[(&str, &str, &str)] = &[
        ("world_vert", "world.vert", "vert"),
        ("world_frag", "world.frag", "frag"),
        ("ui_vert", "ui.vert", "vert"),
        ("ui_frag", "ui.frag", "frag"),
    ];

    let out_dir = std::env::temp_dir().join("rustcraft_shaders");
    let _ = fs::create_dir_all(&out_dir);

    let mut generated = String::from(
        "//! SPIR-V байткод шейдеров. Файл создан автоматически, не редактируйте руками.\n\
         //! Пересобрать: `cargo run --bin shader_build` или утилитой из `tools/`.\n\n",
    );

    for (name, file, _stage) in shaders {
        let src = format!("crates/pc/src/shaders/{file}");
        let spv = out_dir.join(format!("{name}.spv"));
        let out = Command::new(&glslang)
            .arg("-V")
            .arg("--target-env")
            .arg("vulkan1.0")
            .arg(&src)
            .arg("-o")
            .arg(&spv)
            .output()
            .unwrap_or_else(|e| panic!("не удалось запустить glslangValidator: {e}"));
        if !out.status.success() {
            eprintln!("{}", String::from_utf8_lossy(&out.stdout));
            eprintln!("{}", String::from_utf8_lossy(&out.stderr));
            panic!("шейдер {file} не скомпилировался");
        }
        let bytes = fs::read(&spv).unwrap();
        generated.push_str(&format!(
            "/// {} ({} байт)\npub const {}: [u8; {}] = [\n",
            file,
            bytes.len(),
            name.to_uppercase(),
            bytes.len()
        ));
        for (i, b) in bytes.iter().enumerate() {
            if i % 16 == 0 {
                generated.push_str("    ");
            }
            generated.push_str(&format!("{b}, "));
            if i % 16 == 15 {
                generated.push('\n');
            }
        }
        generated.push_str("\n];\n\n");
        println!("{name}: {} байт", bytes.len());
    }

    fs::write("crates/pc/src/spirv_data.rs", generated).expect("не записался spirv_data.rs");
    println!("готово: crates/pc/src/spirv_data.rs");
}
