//! Автоматическая сборка шейдеров.
//!
//! При каждом `cargo build` проверяет, не новее ли `.vert`/`.frag` файлы, чем
//! готовый `spirv_data.rs`. Если новее — пересобирает SPIR-V через glslangValidator
//! и перегенерирует `src/spirv_data.rs`.
//!
//! Почему так: раньше шейдеры собирались руками, и правка `.vert`/`.frag` тихо
//! не попадала в бинарник — собирался старый `spirv_data.rs`. Теперь это невозможно.
//!
//! Переменная окружения `GLSLANG_VALIDATOR` задаёт путь к glslangValidator.
//! Если компилятора нет, но `spirv_data.rs` уже есть — сборка идёт дальше
//! с предупреждением (чтобы не ломать машины без Vulkan SDK).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;

/// Шейдеры: (имя константы, файл, стадия).
const SHADERS: &[(&str, &str, &str)] = &[
    ("WORLD_VERT", "world.vert", "vert"),
    ("WORLD_FRAG", "world.frag", "frag"),
    ("UI_VERT", "ui.vert", "vert"),
    ("UI_FRAG", "ui.frag", "frag"),
];

fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("нет CARGO_MANIFEST_DIR"));
    let shader_dir = manifest.join("src").join("shaders");
    let out_file = manifest.join("src").join("spirv_data.rs");

    // Говорим cargo: если эти файлы изменились — перезапусти build.rs.
    println!("cargo:rerun-if-changed={}", shader_dir.display());
    println!("cargo:rerun-if-changed={}", out_file.display());
    println!("cargo:rerun-if-env-changed=GLSLANG_VALIDATOR");

    // Момент изменения самого нового шейдера.
    let mut newest: Option<SystemTime> = None;
    let mut list: Vec<(&str, &str, &str)> = Vec::new();
    for &(name, file, stage) in SHADERS {
        let path = shader_dir.join(file);
        println!("cargo:rerun-if-changed={}", path.display());
        match fs::metadata(&path).and_then(|m| m.modified()) {
            Ok(t) => {
                if newest.map_or(true, |n| t > n) {
                    newest = Some(t);
                }
                list.push((name, file, stage));
            }
            Err(e) => {
                // Шейдера нет — это уже ошибка: без него бинарник не соберётся.
                println!("cargo:warning=шейдер {file} не найден: {e}");
            }
        }
    }

    if list.is_empty() {
        return;
    }

    // Сравниваем время: если spirv_data.rs свежее всех шейдеров — ничего не делаем.
    let out_time = fs::metadata(&out_file).and_then(|m| m.modified()).ok();
    let need_rebuild = match (out_time, newest) {
        (Some(o), Some(n)) => o < n,
        (None, _) => true, // файла нет — надо собрать
        (Some(_), None) => false,
    };
    if !need_rebuild {
        return;
    }

    // Ищем компилятор.
    let glslang = match find_glslang() {
        Some(p) => p,
        None => {
            // Компилятора нет. Если spirv_data.rs уже есть — не валим сборку,
            // просто честно предупреждаем: шейдеры могли устареть.
            if out_file.exists() {
                println!(
                    "cargo:warning=glslangValidator не найден, shader'ы не пересобраны. \
                     Установите Vulkan SDK или задайте GLSLANG_VALIDATOR. \
                     Используется старый spirv_data.rs."
                );
                return;
            }
            panic!(
                "glslangValidator не найден, а spirv_data.rs отсутствует — \
                 собрать без шейдеров нельзя. Установите Vulkan SDK \
                 или задайте переменную GLSLANG_VALIDATOR."
            );
        }
    };

    let tmp = std::env::temp_dir().join("rustcraft_shaders");
    let _ = fs::create_dir_all(&tmp);

    let mut generated = String::from(
        "//! SPIR-V байткод шейдеров. Файл создан автоматически, не редактируйте руками.\n\
         //! Пересобирается `crates/pc/build.rs` при каждом `cargo build`,\n\
         //! если .vert/.frag новее этого файла.\n\n",
    );

    for (name, file, _stage) in &list {
        let src = shader_dir.join(file);
        let spv = tmp.join(format!("{}.spv", name.to_lowercase()));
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
            let text = format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
            panic!("шейдер {file} не скомпилировался:\n{text}");
        }
        let bytes = fs::read(&spv).unwrap_or_else(|e| panic!("не прочитал {spv:?}: {e}"));
        generated.push_str(&format!(
            "/// {file} ({} байт)\npub const {name}: [u8; {}] = [\n",
            bytes.len(),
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
    }

    fs::write(&out_file, generated).expect("не записался spirv_data.rs");
    println!("cargo:warning=шейдеры пересобраны → spirv_data.rs");
}

/// Ищет glslangValidator: переменная окружения, затем стандартные пути Vulkan SDK.
fn find_glslang() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("GLSLANG_VALIDATOR") {
        let path = Path::new(&p).to_path_buf();
        if path.exists() {
            return Some(path);
        }
    }

    // Пути по умолчанию: перебор известных версий SDK.
    let candidates = [
        r"C:\VulkanSDK\1.4.363.1\Bin\glslangValidator.exe",
        r"C:\VulkanSDK\1.4.321.1\Bin\glslangValidator.exe",
        r"C:\VulkanSDK\1.3.296.0\Bin\glslangValidator.exe",
    ];
    for c in candidates {
        let path = Path::new(c).to_path_buf();
        if path.exists() {
            return Some(path);
        }
    }

    // Последняя попытка — найти в PATH.
    if let Ok(path) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path) {
            for exe in ["glslangValidator.exe", "glslangValidator"] {
                let candidate = dir.join(exe);
                if candidate.exists() {
                    return Some(candidate);
                }
            }
        }
    }

    // Поиск по каталогам VulkanSDK любой версии.
    if let Ok(entries) = fs::read_dir(r"C:\VulkanSDK") {
        let mut found: Vec<PathBuf> = Vec::new();
        for e in entries.flatten() {
            let p = e.path().join("Bin").join("glslangValidator.exe");
            if p.exists() {
                found.push(p);
            }
        }
        // Берём лексикографически последний — обычно это самая свежая версия.
        found.sort();
        if let Some(p) = found.pop() {
            return Some(p);
        }
    }

    None
}
