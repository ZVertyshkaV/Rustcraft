//! Проверка сборщика SPIR-V на пути, который реально запускает драйвер.
//!
//! Временный файл: собирает шейдер, пишет его на диск и сверяет с эталоном,
//! полученным из glslangValidator. Удаляется после отладки.

#![allow(dead_code)]

use crate::spirv::{Function, Module};

/// Собрать шейдер и вернуть байты.
pub fn build_debug() -> Vec<u8> {
    let mut m = Module::new();
    let f32ty = m.t_f32();
    let u32ty = m.t_u32();
    let i32ty = m.t_i32();
    let boolty = m.t_bool();
    let voidty = m.t_void();
    let _ = (f32ty, u32ty, i32ty, boolty);

    let in_struct = m.t_struct(&[i32ty, i32ty, i32ty, i32ty]);
    let mask_arr = m.t_array(u32ty, 8);
    let out_struct = m.t_struct(&[i32ty, mask_arr]);
    let par_struct = m.t_struct(&[u32ty, u32ty]);
    let _ = (in_struct, out_struct, par_struct);

    let fn_ty = m.t_function(voidty, &[]);
    let fn_id = m.id();
    m.entry_point(fn_id, "main", true, &[]);

    let _ = u32ty;

    let mut f = m.function(voidty, fn_ty, fn_id);
    f.ret();
    m.finish(vec![f])
}

/// Минимальный модуль по образцу glslang: только пустая функция.
pub fn build_plain() -> Vec<u8> {
    let mut m = Module::new();
    m.capability(1); // Shader
    let voidty = m.t_void();
    let fn_ty = m.t_function(voidty, &[]);
    let fn_id = m.id();
    println!("plain: voidty={voidty}, fn_ty={fn_ty}, fn_id={fn_id}");
    // Проверяем, что за строки попадают в точку входа.
    println!("plain: entry='main', шаблон='{}'", "main");
    m.entry_point(fn_id, "main", false, &[]);
    let mut f = m.function(voidty, fn_ty, fn_id);
    f.ret();
    m.finish(vec![f])
}

/// Настоящий шейдер рельефа — для сверки.
pub fn build_full() -> Vec<u8> {
    crate::terrain_shader::build().bytes
}

/// Найти в модуле идентификатор, который используется, но нигде не объявлен.
///
/// Возвращает первое нарушение в виде строки `инструкция N, слово K, id X`,
/// либо `None`, если все ссылки корректны. Проверка нужна потому, что
/// валидатор сообщает только «Id is 0» и не показывает место.
pub fn find_undefined_id(bytes: &[u8]) -> Option<String> {
    let words: Vec<u32> = bytes
        .chunks_exact(4)
        .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect();
    if words.len() < 5 {
        return None;
    }
    // Проход 1: собрать объявленные id.
    let mut declared = std::collections::HashSet::new();
    let mut pos = 5usize;
    while pos < words.len() {
        let wc = (words[pos] >> 16) as usize;
        let code = words[pos] & 0xFFFF;
        if wc == 0 || pos + wc > words.len() {
            break;
        }
        // Номер слова, где лежит объявленный id: у типов и констант это
        // второе слово, у остальных инструкций с результатом — третье.
        let slot = if matches!(code, 19..=32) || code == 43 { 1 } else { 2 };
        if wc > slot && matches!(code, 19..=32 | 43 | 15) || wc > slot + 1 {
            declared.insert(words[pos + slot]);
        }
        pos += wc;
    }
    // Проход 2: проверить ссылки на id. Операнд типа — второе слово,
    // остальные ссылки начинаются с четвёртого слова инструкции.
    let mut pos = 5usize;
    let mut num = 0usize;
    while pos < words.len() {
        let wc = (words[pos] >> 16) as usize;
        let code = words[pos] & 0xFFFF;
        num += 1;
        if wc == 0 || pos + wc > words.len() {
            break;
        }
        // Какие слова инструкции являются ссылками на id — явная таблица.
        // Без неё литералы (режимы, классы хранения, биты констант) дают
        // ложные срабатывания: в проверке не бывает «наверное, id».
        for k in id_operands(code, wc) {
            let v = words[pos + k];
            if v != 0 && !declared.contains(&v) {
                return Some(format!(
                    "инструкция {num}, слово {k}, op=0x{code:X}, id={v}"
                ));
            }
        }
        pos += wc;
    }
    None
}

/// Номера слов инструкции, которые обязаны ссылаться на объявленный id.
///
/// Перечислены только коды, которые встречаются в наших шейдерах: ошибка в
/// этой таблице сразу видна — проверка либо ругается на литерал, либо молчит
/// там, где должна ругаться.
/// Объявляет ли инструкция с таким кодом новый id.
fn has_result(code: u32) -> bool {
    matches!(
        code,
        19..=32 | 39 | 43 | 44 | 48 | 51 | 54 | 55 | 59 | 61..=66 | 80..=130
            | 140..=154 | 156..=161 | 164..=177 | 192..=213 | 248
            | 305..=332
    )
}

fn id_operands(code: u32, wc: usize) -> Vec<usize> {
    match code {
        // Константа: операнд типа во втором слове. Дальше результат и биты
        // значения — оба литералы, id не ссылаются.
        43 => vec![1],
        // Инструкции с результатом: тип во втором слове, дальше ссылки.
        // `OpLabel`, `OpFunction`, `OpFunctionEnd` операндов не имеют.
        c if matches!(c, 39 | 44 | 48 | 51 | 55 | 61..=66 | 80..=130
            | 140..=154 | 156..=161 | 164..=177 | 192..=213
            | 305..=332) => (1..wc).filter(|k| *k != 2).collect(),
        // Переменная: тип, результат, класс хранения (литерал), начальное
        // значение. Слово 4 — это литерал 0, если инициализатора нет.
        59 => if wc >= 5 { vec![1, 4] } else { vec![1] },
        // Тип функции: результат во втором слове, дальше типы параметров.
        33 => (1..wc).filter(|k| *k != 1).collect(),
        // Точка входа: слово 2 — функция, дальше имя строкой, потом
        // переменные интерфейса. Начало интерфейса зависит от длины имени,
        // поэтому не проверяем — ложные срабатывания дороже.
        15 => vec![2],
        _ => Vec::new(),
    }
}
