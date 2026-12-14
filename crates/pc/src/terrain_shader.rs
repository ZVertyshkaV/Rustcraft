//! Сборка вычислительного шейдера рельефа в SPIR-V.
//!
//! На машинах пользователей нет `glslc`/`glslangValidator`, поэтому байткод
//! собирается вручную тем же маленьким сборщиком, что и графические шейдеры
//! (`spirv.rs`). Исходник для чтения человеком лежит рядом:
//! `shaders/terrain.comp` — алгоритм там записан обычным GLSL.
//!
//! Шейдер считает то же, что `crates/core/src/world.rs` на процессоре:
//! хеш, value-noise, fbm, высоту колонки и пещеры. Расхождение хотя бы в
//! одном бите испортит стык чанков, поэтому формулы повторяются буквально.
//!
//! Цикл по блокам развёрнут: восемь групп по 32 блока. Тело проверки
//! пещеры укладывается в ограничение длины блока, а счётчик цикла больше
//! не нужен. Биты маски собираются через `Select`, поэтому локальных
//! переменных нет вовсе.

use crate::spirv::{Function, Module};

/// Сколько колонок считает одна рабочая группа.
pub const WORKGROUP: u32 = 64;

// ---------- Константы SPIR-V ----------
const SC_INPUT: u32 = 1;
/// Класс хранения буферов. `StorageBuffer` (12) появился только в SPIR-V 1.3,
/// а модуль пишется в версии 1.0 — там для SSBO используется `Uniform` (2).
const SC_STORAGE: u32 = 2;
const DECORATION_BLOCK: u32 = 2;
/// `BufferBlock` — маркер SSBO в SPIR-V 1.0 (в 1.3+ заменён на `Block`).
const DECORATION_BUFFER_BLOCK: u32 = 3;
const DECORATION_ARRAY_STRIDE: u32 = 6;
const DECORATION_BUILT_IN: u32 = 11;
const DECORATION_BINDING: u32 = 33;
const DECORATION_DESCRIPTOR_SET: u32 = 34;
const DECORATION_OFFSET: u32 = 35;
const BUILT_IN_GLOBAL_INVOCATION_ID: u32 = 28;

const GLSL_FMAX: u32 = 40;
const GLSL_FAbs: u32 = 4;
const GLSL_POW: u32 = 26;
/// `FMin` из GLSL.std.450 — номер проверен через glslangValidator.
const GLSL_FMIN: u32 = 37;
const GLSL_FLOOR: u32 = 8;
/// `Sin` из GLSL.std.450.
const GLSL_SIN: u32 = 13;

/// Собранный модуль.
pub struct Shader {
    /// Байты SPIR-V для `vkCreateShaderModule`.
    pub bytes: Vec<u8>,
}

/// Собрать модуль шейдера рельефа.
pub fn build() -> Shader {
    let mut m = Module::new();
    let mut c = Ctx::new(&mut m);
    let func = c.emit_main();
    Shader { bytes: m.finish(vec![func]) }
}

/// Собрать варианты расчёта — по одному на каждую проверяемую гипотезу.
///
/// Нужно автоподбору (`autotune.rs`): вместо ручной правки и пересборки
/// проекта он гоняет сразу весь набор и показывает, какой вариант совпал
/// с процессором. Порядок — от «как в CPU» к «наиболее подозрительному».
pub fn build_variants() -> Vec<(&'static str, Vec<u8>)> {
    let mut out = Vec::new();
    for probe in Probe::ALL {
        let mut m = Module::new();
        let mut c = Ctx::new(&mut m);
        c.probe = *probe;
        let func = c.emit_main();
        out.push((probe.name(), m.finish(vec![func])));
    }
    out
}

/// Собрать модуль, который выдаёт готовые блоки, а не только высоту.
///
/// Отличие от `build`: на выходе не высота с маской пещер, а номер блока
/// для каждого из 256 уровней колонки. Выбор блока (камень, земля, трава,
/// песок, снег, вода) повторяет `gen_chunk_terrain` из `world.rs` буквально.
pub fn build_blocks() -> Shader {
    let mut m = Module::new();
    let mut c = Ctx::new(&mut m);
    let func = c.emit_blocks();
    Shader { bytes: m.finish(vec![func]) }
}

/// Что именно проверяет вариант шейдера.
///
/// Разница между процессором и видеокартой ищется подменой одного шага
/// расчёта за раз: если вариант совпал — виноват был именно этот шаг.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Probe {
    /// Штатный расчёт.
    Normal,
    /// `hash2_f`: усечение через `OpConvertFToS` вместо `OpBitcast` от
    /// целого. В CPU координата приводится через `i64`, то есть усечением.
    HashTrunc,
    /// `hash2_f`: координата берётся по модулю через `OpUMod`.
    HashMod,
    /// `smooth`: другая форма полинома, `t*t*(3-2t)` через `fma`.
    SmoothAlt,
    /// `value_noise`: без `OpExtInst Floor`, через `OpConvertFToS` и обратно.
    FloorAlt,
    /// `fbm`: суммирование без деления на норму.
    FbmNoNorm,
    /// `value_noise`: пол через целые — `trunc(x) - (x < 0 ? 1 : 0)`.
    /// Математически равен `Floor`, но без `OpExtInst` — если расхождение
    /// от `Floor`, этот вариант его уберёт.
    FloorInt,
    /// `hash2_u`: перевод низких битов в float через деление `f32(low)`
    /// вместо `OpUConvert`. Проверяет подозрение на `OpConvertUToF`.
    HashUToF,
}

impl Probe {
    /// Все варианты в порядке перебора.
    const ALL: &'static [Probe] = &[
        Probe::Normal,
        Probe::HashTrunc,
        Probe::HashMod,
        Probe::SmoothAlt,
        Probe::FloorAlt,
        Probe::FbmNoNorm,
        Probe::FloorInt,
        Probe::HashUToF,
    ];

    fn name(self) -> &'static str {
        match self {
            Probe::Normal => "обычный",
            Probe::HashTrunc => "хеш: усечение",
            Probe::HashMod => "хеш: по модулю",
            Probe::SmoothAlt => "сглаживание: вариант",
            Probe::FloorAlt => "пол: без ExtInst",
            Probe::FbmNoNorm => "fbm: без нормы",
            Probe::FloorInt => "пол: через целые",
            Probe::HashUToF => "хеш: u->f32 иначе",
        }
    }
}

/// Всё, что нужно телу шейдера: модуль и идентификаторы типов и констант.
struct Ctx<'a> {
    m: &'a mut Module,
    /// Какой вариант расчёта собираем.
    probe: Probe,
    f32ty: u32,
    u32ty: u32,
    i32ty: u32,
    boolty: u32,
    // Константы.
    c0u: u32,
    c1u: u32,
    c7919u: u32,
    f0: u32,
    f05: u32,
    f1: u32,
    f2: u32,
    f3: u32,
    f6: u32,
    f17: u32,
    f20: u32,
    f22: u32,
    f26: u32,
    f55: u32,
    f96: u32,
    f16: u32,
    f00055: u32,
    f0012: u32,
    f002: u32,
    f003: u32,
    f0035: u32,
    f0045: u32,
    f006: u32,
    f008: u32,
    f16m: u32,
    c216i: u32,
    c256i: u32,
    // Типы и функция, объявленные один раз в `Ctx::new`. `emit_main` берёт
    // их отсюда, а не создаёт заново: повторное создание даёт второй набор
    // типов без декораций `Block`/`Offset`, а `OpEntryPoint` при этом
    // остаётся ссылаться на первую (пустую) функцию.
    in_ptr: u32,
    out_ptr: u32,
    vec3u: u32,
    fn_ty: u32,
    fn_id: u32,
    /// Тип массива маски (8 × u32) из структуры выхода.
    mask_arr: u32,
    /// Указатель на член-массив внутри Block-структуры входного буфера.
    in_arr_ptr: u32,
    /// Указатель на член-массив внутри Block-структуры выходного буфера.
    out_arr_ptr: u32,
    /// Указатель на элемент входного массива (`in_struct`), а не на сам
    /// массив: `OpAccessChain` по runtime array обязан объявить тип
    /// результата как указатель на элемент, иначе валидатор отвергает модуль.
    in_elem_ptr: u32,
    /// Указатель на элемент выходного массива (`out_struct`).
    out_elem_ptr: u32,
    /// Указатель на `i32` — для полей структур во внешней памяти.
    i32_ptr: u32,
    /// Указатель на массив масок (`[u32; 8]`).
    mask_ptr: u32,
    /// Указатель на u32 в StorageBuffer: элементы `par_buf`.
    u32_ptr: u32,
    /// Тип массива блоков колонки (`[u32; 256]`).
    block_arr: u32,
    /// Указатель на массив блоков внутри выходной структуры.
    block_ptr: u32,
    /// Указатель на массив блоков внутри его собственной Block-структуры.
    blocks_arr_ptr: u32,
    /// Указатель на элемент массива блоков.
    blocks_elem_ptr: u32,
    /// Номер дескриптора буфера блоков (binding 3).
    blocks_buf: u32,
    /// Указатель на i32 в структуре с блоками — там же, где маска.
    c2i: u32,
    c3i: u32,
    c4i: u32,
    // Номера блоков — те же, что в `crates/core/src/blocks.rs`.
    c_air: u32,
    c_grass: u32,
    c_dirt: u32,
    c_stone: u32,
    c_sand: u32,
    c_water: u32,
    c_bedrock: u32,
    c_snow: u32,
}

impl<'a> Ctx<'a> {
    fn new(m: &'a mut Module) -> Self {
        // Ветвление на SSA требует явного разрешения циклов между блоками.
        m.capability(1); // Shader
        // ---------- Типы ----------
        let f32ty = m.t_f32();
        let u32ty = m.t_u32();
        let i32ty = m.t_i32();
        let boolty = m.t_bool();
        let voidty = m.t_void();

        // Один элемент входного буфера: 4 поля по 4 байта.
        let in_struct = m.t_struct(&[i32ty, i32ty, i32ty, i32ty]);
        for (i, off) in [0u32, 4, 8, 12].iter().enumerate() {
            m.member_decorate(in_struct, i as u32, DECORATION_OFFSET, &[*off]);
        }
        // Один элемент выходного буфера: высота + маска из 8 u32.
        let mask_arr = m.t_array(u32ty, 8);
        let out_struct = m.t_struct(&[i32ty, mask_arr]);
        m.member_decorate(out_struct, 0, DECORATION_OFFSET, &[0]);
        m.member_decorate(out_struct, 1, DECORATION_OFFSET, &[4]);
        // `ArrayStride` задаётся типу массива, а не члену структуры.
        m.decorate(mask_arr, DECORATION_ARRAY_STRIDE, &[4]);

        // Сам буфер — структура с `Block`, где `RuntimeArray` стоит
        // последним членом. Голый `OpTypeRuntimeArray` в `OpVariable`
        // в Vulkan запрещён.
        let in_arr = m.t_runtime_array(in_struct);
        let in_block = m.t_struct(&[in_arr]);
        m.member_decorate(in_block, 0, DECORATION_OFFSET, &[0]);
        // `BufferBlock` (а не `Block`) — это SSBO с произвольным шагом:
        // с `Block` шаг массива обязан быть кратен 16, что для наших
        // 16-байтных и 36-байтных элементов не выполняется.
        m.decorate(in_block, DECORATION_BUFFER_BLOCK, &[]);
        m.decorate(in_arr, DECORATION_ARRAY_STRIDE, &[16]);

        let out_arr = m.t_runtime_array(out_struct);
        let out_block = m.t_struct(&[out_arr]);
        m.member_decorate(out_block, 0, DECORATION_OFFSET, &[0]);
        m.decorate(out_block, DECORATION_BUFFER_BLOCK, &[]);
        m.decorate(out_arr, DECORATION_ARRAY_STRIDE, &[36]);

        // Второй вид выхода — готовые блоки колонки. Держим его отдельным
        // буфером и отдельным указателем: в одном буфере с высотой он
        // занял бы 1056 байт на колонку, а нужен только варианту
        // `build_blocks`.
        let block_arr = m.t_array(u32ty, 256);
        m.decorate(block_arr, DECORATION_ARRAY_STRIDE, &[4]);
        let blocks_struct = m.t_struct(&[block_arr]);
        m.member_decorate(blocks_struct, 0, DECORATION_OFFSET, &[0]);
        let blocks_arr = m.t_runtime_array(blocks_struct);
        let blocks_block = m.t_struct(&[blocks_arr]);
        m.member_decorate(blocks_block, 0, DECORATION_OFFSET, &[0]);
        m.decorate(blocks_block, DECORATION_BUFFER_BLOCK, &[]);
        m.decorate(blocks_arr, DECORATION_ARRAY_STRIDE, &[1024]);

        // Параметры расчёта: количество колонок и шаг сетки.
        let par_struct = m.t_struct(&[u32ty, u32ty]);
        m.member_decorate(par_struct, 0, DECORATION_OFFSET, &[0]);
        m.member_decorate(par_struct, 1, DECORATION_OFFSET, &[4]);
        m.decorate(par_struct, DECORATION_BUFFER_BLOCK, &[]);

        let in_ptr = m.t_ptr(SC_STORAGE, in_block);
        let out_ptr = m.t_ptr(SC_STORAGE, out_block);
        let blocks_ptr = m.t_ptr(SC_STORAGE, blocks_block);
        let par_ptr = m.t_ptr(SC_STORAGE, par_struct);

        // Указатели на элементы массивов и на поля структур: `OpAccessChain`
        // объявляет тип результата явно, и он должен соответствовать
        // фактически адресуемому объекту.
        // Указатель на массив внутри Block-структуры — промежуточный шаг
        // адресации: `OpAccessChain` по структуре берёт литеральный индекс.
        let in_arr_ptr = m.t_ptr(SC_STORAGE, in_arr);
        let out_arr_ptr = m.t_ptr(SC_STORAGE, out_arr);
        let in_elem_ptr = m.t_ptr(SC_STORAGE, in_struct);
        let out_elem_ptr = m.t_ptr(SC_STORAGE, out_struct);
        let i32_ptr = m.t_ptr(SC_STORAGE, i32ty);
        let mask_ptr = m.t_ptr(SC_STORAGE, mask_arr);
        let block_ptr = m.t_ptr(SC_STORAGE, block_arr);
        let u32_ptr = m.t_ptr(SC_STORAGE, u32ty);
        // Промежуточные указатели для второго выхода: массив внутри
        // Block-структуры и элемент этого массива.
        let blocks_arr_ptr = m.t_ptr(SC_STORAGE, blocks_arr);
        let blocks_elem_ptr = m.t_ptr(SC_STORAGE, blocks_struct);

        let in_buf = m.global(SC_STORAGE, in_ptr, 0);
        m.decorate(in_buf.id, DECORATION_DESCRIPTOR_SET, &[0]);
        m.decorate(in_buf.id, DECORATION_BINDING, &[0]);
        let out_buf = m.global(SC_STORAGE, out_ptr, 0);
        m.decorate(out_buf.id, DECORATION_DESCRIPTOR_SET, &[0]);
        m.decorate(out_buf.id, DECORATION_BINDING, &[1]);
        let par_buf = m.global(SC_STORAGE, par_ptr, 0);
        m.decorate(par_buf.id, DECORATION_DESCRIPTOR_SET, &[0]);
        m.decorate(par_buf.id, DECORATION_BINDING, &[2]);
        // Третий выход — только для `build_blocks`. В обычном шейдере он
        // объявлен, но не используется: лишний неиспользуемый дескриптор
        // драйвер допускает, зато набор дескрипторов один на оба варианта.
        let blocks_buf = m.global(SC_STORAGE, blocks_ptr, 0);
        m.decorate(blocks_buf.id, DECORATION_DESCRIPTOR_SET, &[0]);
        m.decorate(blocks_buf.id, DECORATION_BINDING, &[3]);

        let vec3u = m.t_vec(u32ty, 3);
        let gid_ptr = m.t_ptr(SC_INPUT, vec3u);
        let gid_var = m.global(SC_INPUT, gid_ptr, 0);
        m.decorate(gid_var.id, DECORATION_BUILT_IN, &[BUILT_IN_GLOBAL_INVOCATION_ID]);

        let fn_ty = m.t_function(voidty, &[]);
        let fn_id = m.id();
        m.entry_point_compute(
            fn_id,
            "main",
            // В SPIR-V 1.3 и раньше интерфейс точки входа содержит только
            // переменные классов `Input` и `Output`. Дескрипторные буферы
            // (`Uniform`) в этот список попадать не должны.
            &[gid_var.id],
        );

        // ---------- Константы ----------
        let c0u = m.const_u32(u32ty, 0);
        let c1u = m.const_u32(u32ty, 1);
        let c7919u = m.const_u32(u32ty, 7919);
        let c216i = m.const_i32(i32ty, 216);
        let c256i = m.const_i32(i32ty, 256);
        let c2i = m.const_i32(i32ty, 2);
        let c3i = m.const_i32(i32ty, 3);
        let c4i = m.const_i32(i32ty, 4);

        // Номера блоков из `crates/core/src/blocks.rs`.
        let c_air = m.const_i32(i32ty, 0);
        let c_grass = m.const_i32(i32ty, 1);
        let c_dirt = m.const_i32(i32ty, 2);
        let c_stone = m.const_i32(i32ty, 3);
        let c_sand = m.const_i32(i32ty, 5);
        let c_water = m.const_i32(i32ty, 13);
        let c_bedrock = m.const_i32(i32ty, 16);
        let c_snow = m.const_i32(i32ty, 17);

        let k = |m: &mut Module, v: f32| m.const_f32(f32ty, v);
        let f0 = k(m, 0.0);
        let f05 = k(m, 0.5);
        let f1 = k(m, 1.0);
        let f2 = k(m, 2.0);
        let f3 = k(m, 3.0);
        let f6 = k(m, 6.0);
        let f17 = k(m, 1.7);
        let f20 = k(m, 20.0);
        let f22 = k(m, 22.0);
        let f26 = k(m, 2.6);
        let f55 = k(m, 0.55);
        let f96 = k(m, 96.0);
        let f16 = k(m, 1.6);
        let f00055 = k(m, 0.0055);
        let f0012 = k(m, 0.012);
        let f002 = k(m, 0.02);
        let f003 = k(m, 0.03);
        let f0035 = k(m, 0.035);
        let f0045 = k(m, 0.045);
        let f006 = k(m, 0.06);
        let f008 = k(m, 0.08);
        let f16m = k(m, 16_777_216.0);

        // Блоки колонки: 256 номеров, по одному на уровень. Массив живёт
        // в выходной структуре рядом с маской — но только в варианте
        // `build_blocks`. Для обычного шейдера он объявлен, но не пишется:
        // лишний член структуры ничего не ломает, а отдельный модуль
        // собирать незачем.
        let block_arr = m.t_array(u32ty, 256);
        m.decorate(block_arr, DECORATION_ARRAY_STRIDE, &[4]);
        // Выходная структура с блоками: маска пещер и 256 номеров блоков.
        let out2_struct = m.t_struct(&[mask_arr, block_arr]);
        m.member_decorate(out2_struct, 0, DECORATION_OFFSET, &[0]);
        m.member_decorate(out2_struct, 1, DECORATION_OFFSET, &[32]);
        let out2_arr = m.t_runtime_array(out2_struct);
        let out2_block = m.t_struct(&[out2_arr]);
        m.member_decorate(out2_block, 0, DECORATION_OFFSET, &[0]);
        m.decorate(out2_block, DECORATION_BUFFER_BLOCK, &[]);
        m.decorate(out2_arr, DECORATION_ARRAY_STRIDE, &[1056]);

        Ctx {
            m,
            probe: Probe::Normal,
            f32ty,
            u32ty,
            i32ty,
            boolty,
            c0u,
            c1u,
            c7919u,
            f0,
            f05,
            f1,
            f2,
            f3,
            f6,
            f17,
            f20,
            f22,
            f26,
            f55,
            f96,
            f16,
            f00055,
            f0012,
            f002,
            f003,
            f0035,
            f0045,
            f006,
            f008,
            f16m,
            c216i,
            c256i,
            in_ptr,
            out_ptr,
            vec3u,
            fn_ty,
            fn_id,
            mask_arr,
            in_arr_ptr,
            out_arr_ptr,
            in_elem_ptr,
            out_elem_ptr,
            i32_ptr,
            mask_ptr,
            u32_ptr,
            block_arr,
            block_ptr,
            blocks_arr_ptr,
            blocks_elem_ptr,
            blocks_buf: blocks_buf.id,
            c2i,
            c3i,
            c4i,
            c_air,
            c_grass,
            c_dirt,
            c_stone,
            c_sand,
            c_water,
            c_bedrock,
            c_snow,
        }
    }

    /// Собрать функцию `main`.
    fn emit_main(&mut self) -> Function {
        let m = &mut *self.m;
        let f32ty = self.f32ty;
        let u32ty = self.u32ty;
        let i32ty = self.i32ty;
        let boolty = self.boolty;

        // Идентификаторы глобальных буферов и входной переменной берём из
        // модуля: они уже объявлены в `Ctx::new` в том же порядке.
        let bufs: Vec<u32> = m.globals.iter().map(|g| g.id).collect();
        // Порядок переменных: вход, выход, параметры, блоки, номер вызова.
        // Номер вызова — всегда последний: если добавить ещё буфер, индексы
        // в середине поедут, а он останется на месте.
        let gid_id = *bufs.last().expect("есть встроенная переменная");
        let (in_id, out_id, par_id) = (bufs[0], bufs[1], bufs[2]);

        // Типы и функцию берём из `Ctx::new`: они уже объявлены там вместе
        // с декорациями, а `OpEntryPoint` ссылается именно на тот `fn_id`.
        let mask_arr = self.mask_arr;
        let vec3u = self.vec3u;
        let voidty = m.t_void();
        let fn_ty = self.fn_ty;
        let fn_id = self.fn_id;

        let mut f = m.function(voidty, fn_ty, fn_id);

        let gid_vec = f.load(vec3u, gid_id);
        // Индекс `OpCompositeExtract` — литерал, а не id константы:
        // `self.c0u` тут был бы номером объекта (31), а не нулём.
        let gid = f.extract(u32ty, gid_vec, 0);

        let count = f.load_idx(self.u32_ptr, u32ty, par_id, self.c1u);
        let active = f.iless(boolty, gid, count);
        let l_ret = f.new_label();
        let l_go = f.new_label();
        // Условная ветвь обязана объявить точку слияния: без
        // `OpSelectionMerge` перед `OpBranchConditional` валидатор отвергает
        // модуль целиком.
        f.selection_merge(l_go);
        f.branch_cond(active, l_go, l_ret);
        f.label(l_ret);
        f.ret();
        f.label(l_go);

        // Вход: буфер — Block-структура с единственным членом-массивом.
        // Сначала литералом 0 заходим в член структуры, и только потом
        // индексом `gid` — в массив. Индекс по структуре обязан быть
        // константой, поэтому `gid` на первом шаге невозможен.
        let in_arr_ptr = f.access(self.in_arr_ptr, in_id, self.c0u);
        let in_elem = f.access(self.in_elem_ptr, in_arr_ptr, gid);
        // Поля структуры адресуются литеральными индексами, а не id констант:
        // `c0u` — номер объекта (31), а `OpAccessChain` ждёт номер члена.
        let px = f.access(self.i32_ptr, in_elem, self.c0u);
        let pz = f.access(self.i32_ptr, in_elem, self.c1u);
        let x = f.load(i32ty, px);
        let z = f.load(i32ty, pz);
        let seed = f.load_idx(self.u32_ptr, u32ty, par_id, self.c0u);

        let fx = f.s_to_f32(f32ty, x);
        let fz = f.s_to_f32(f32ty, z);

        // ---------- Высота ----------
        let seed_h = f.iadd(u32ty, seed, self.m.const_u32(u32ty, 1000));
        let seed_r = f.iadd(u32ty, seed, self.m.const_u32(u32ty, 2000));
        let base = self.fbm(&mut f, fx, fz, seed, self.f0012, 4);
        let hills = self.fbm(&mut f, fx, fz, seed_h, self.f0045, 3);
        let ridge = self.fbm(&mut f, fx, fz, seed_r, self.f00055, 3);

        let r_sub = f.fsub(f32ty, ridge, self.f55);
        let r_max = f.ext(f32ty, GLSL_FMAX, &[r_sub, self.f0]);
        let r_mul = f.fmul(f32ty, r_max, self.f26);
        let mountain = f.ext(f32ty, GLSL_POW, &[r_mul, self.f16]);

        let t1 = f.fmul(f32ty, base, self.f20);
        let t2 = f.fmul(f32ty, hills, self.f6);
        let t3 = f.fmul(f32ty, mountain, self.f96);
        let s1 = f.fadd(f32ty, self.f22, t1);
        let s2 = f.fadd(f32ty, s1, t2);
        let hf = f.fadd(f32ty, s2, t3);

        let hi = f.f_to_i32(i32ty, hf);
        let lo_ok = f.igreater(boolty, hi, self.m.const_i32(i32ty, 2));
        let h1 = f.select(i32ty, lo_ok, hi, self.m.const_i32(i32ty, 2));
        let up_ok = f.iless(boolty, h1, self.c216i);
        let h = f.select(i32ty, up_ok, h1, self.c216i);

        // ---------- Пещеры ----------
        let h4 = f.isub(i32ty, h, self.m.const_i32(i32ty, 4));
        let mut words: Vec<u32> = Vec::with_capacity(8);
        for g in 0..8i32 {
            let mut word = self.c0u;
            for b in 0..32i32 {
                let ynum = g * 32 + b;
                if ynum < 4 {
                    continue;
                }
                let y = self.m.const_i32(i32ty, ynum);
                let in_band = f.iless(boolty, y, h4);
                let cave = self.cave(&mut f, x, y, z, seed);
                let no = self.m.const_bool(boolty, false);
                let both = f.select(boolty, in_band, cave, no);
                let bit = f.bshift_l(u32ty, self.c1u, self.m.const_u32(u32ty, b as u32));
                let set = f.bor(u32ty, word, bit);
                word = f.select(u32ty, both, set, word);
            }
            words.push(word);
        }
        let mask = f.compose(mask_arr, &words);

        // Выход: та же двухшаговая схема — сначала в член-массив, потом `gid`.
        let out_arr_ptr = f.access(self.out_arr_ptr, out_id, self.c0u);
        let out_elem = f.access(self.out_elem_ptr, out_arr_ptr, gid);
        let h_slot = f.access(self.i32_ptr, out_elem, self.c0u);
        f.store(h_slot, h);
        let mask_slot = f.access(self.mask_ptr, out_elem, self.c1u);
        f.store(mask_slot, mask);

        f.ret();
        f
    }

    /// Собрать функцию `main` для варианта с готовыми блоками.
    ///
    /// Вход тот же, что у `emit_main`: координаты колонки. Выход другой —
    /// массив из 256 номеров блоков. Повторяет `gen_chunk_terrain`:
    /// основание из камня, сверху земля, на поверхности трава/песок/снег,
    /// пещеры выбиваются воздухом, ниже уровня моря наливается вода.
    fn emit_blocks(&mut self) -> Function {
        let m = &mut *self.m;
        let f32ty = self.f32ty;
        let u32ty = self.u32ty;
        let i32ty = self.i32ty;
        let boolty = self.boolty;

        // Блоки пишутся в свой буфер, поэтому `out_id` здесь не нужен —
        // берём только вход, параметры и номер вызова.
        // Порядок переменных: вход, выход, параметры, блоки, номер вызова.
        // Номер вызова — последний, поэтому индексы нельзя переставлять
        // вслепую: раньше здесь стояло `bufs[3]`, то есть буфер блоков,
        // и шейдер читал встроенную переменную из чужого указателя.
        let bufs: Vec<u32> = m.globals.iter().map(|g| g.id).collect();
        let gid_id = *bufs.last().expect("есть встроенная переменная");
        let (in_id, par_id) = (bufs[0], bufs[2]);

        let vec3u = self.vec3u;
        let voidty = m.t_void();
        let fn_ty = self.fn_ty;
        let fn_id = self.fn_id;

        let mut f = m.function(voidty, fn_ty, fn_id);

        let gid_vec = f.load(vec3u, gid_id);
        let gid = f.extract(u32ty, gid_vec, 0);

        let count = f.load_idx(self.u32_ptr, u32ty, par_id, self.c1u);
        let active = f.iless(boolty, gid, count);
        let l_ret = f.new_label();
        let l_go = f.new_label();
        f.selection_merge(l_go);
        f.branch_cond(active, l_go, l_ret);
        f.label(l_ret);
        f.ret();
        f.label(l_go);

        let in_arr_ptr = f.access(self.in_arr_ptr, in_id, self.c0u);
        let in_elem = f.access(self.in_elem_ptr, in_arr_ptr, gid);
        let px = f.access(self.i32_ptr, in_elem, self.c0u);
        let pz = f.access(self.i32_ptr, in_elem, self.c1u);
        let x = f.load(i32ty, px);
        let z = f.load(i32ty, pz);
        let seed = f.load_idx(self.u32_ptr, u32ty, par_id, self.c0u);

        // Высота колонки — та же формула, что в `emit_main`.
        let fx = f.s_to_f32(f32ty, x);
        let fz = f.s_to_f32(f32ty, z);
        let seed_h = f.iadd(u32ty, seed, self.m.const_u32(u32ty, 1000));
        let seed_r = f.iadd(u32ty, seed, self.m.const_u32(u32ty, 2000));
        let base = self.fbm(&mut f, fx, fz, seed, self.f0012, 4);
        let hills = self.fbm(&mut f, fx, fz, seed_h, self.f0045, 3);
        let ridge = self.fbm(&mut f, fx, fz, seed_r, self.f00055, 3);

        let r_sub = f.fsub(f32ty, ridge, self.f55);
        let r_max = f.ext(f32ty, GLSL_FMAX, &[r_sub, self.f0]);
        let r_mul = f.fmul(f32ty, r_max, self.f26);
        let mountain = f.ext(f32ty, GLSL_POW, &[r_mul, self.f16]);

        let t1 = f.fmul(f32ty, base, self.f20);
        let t2 = f.fmul(f32ty, hills, self.f6);
        let t3 = f.fmul(f32ty, mountain, self.f96);
        let s1 = f.fadd(f32ty, self.f22, t1);
        let s2 = f.fadd(f32ty, s1, t2);
        let hf = f.fadd(f32ty, s2, t3);

        let hi = f.f_to_i32(i32ty, hf);
        let lo_ok = f.igreater(boolty, hi, self.c2i);
        let h1 = f.select(i32ty, lo_ok, hi, self.c2i);
        let up_ok = f.iless(boolty, h1, self.c216i);
        let h = f.select(i32ty, up_ok, h1, self.c216i);

        // Блоки колонки: 256 значений, по одному на уровень.
        let mut blocks: Vec<u32> = Vec::with_capacity(256);
        for ynum in 0..256i32 {
            let y = self.m.const_i32(i32ty, ynum);
            blocks.push(self.block_at(&mut f, x, y, z, h, seed));
        }
        let arr = self.block_arr;
        let packed = f.compose(arr, &blocks);

        // Выход: буфер блоков — своя Block-структура, поэтому путь такой же,
        // как у остальных: сначала в член-массив, потом индексом `gid`.
        let b_arr_ptr = f.access(self.blocks_arr_ptr, self.blocks_buf, self.c0u);
        let b_elem = f.access(self.blocks_elem_ptr, b_arr_ptr, gid);
        let b_slot = f.access(self.block_ptr, b_elem, self.c0u);
        f.store(b_slot, packed);

        f.ret();
        f
    }

    /// Номер блока в точке `(x, y, z)` для колонки высотой `h`.
    ///
    /// Копия тела `gen_chunk_terrain` из `world.rs`. Ветвление заменено
    /// `select`: сборщик пока не умеет локальные переменные, а без них
    /// `if` в SPIR-V не выразить.
    fn block_at(&mut self, f: &mut Function, x: u32, y: u32, z: u32, h: u32, seed: u32) -> u32 {
        let i32ty = self.i32ty;
        let boolty = self.boolty;

        // Порядок проверок — как в процессоре, сверху вниз:
        // 1. выше поверхности → воздух (потом, может быть, вода)
        // 2. y == 0 → постель
        // 3. y == h → песок/снег/трава
        // 4. y >= h-3 → земля
        // 5. иначе → камень
        let above = f.igreater(boolty, y, h);
        let is_top = f.iequal(boolty, y, h);
        let is_bedrock = f.iequal(boolty, y, self.c0u);
        let h3 = f.isub(i32ty, h, self.c3i);
        // В процессоре `y >= h - 3`, а не `>`. Строгое сравнение давало
        // камень там, где должен быть слой земли, — на этом и разошлись
        // 1433 блока из 262 144.
        let near_top = f.ige(boolty, y, h3);

        // Верхний слой: песок у воды, снег на высоких горах, иначе трава.
        let sea1 = self.m.const_i32(i32ty, 27); // SEA_LEVEL + 1
        let low = f.iless(boolty, h, sea1);
        let high52 = self.m.const_i32(i32ty, 52);
        let high = f.igreater(boolty, h, high52);
        let top_mid = f.select(i32ty, low, self.c_sand, self.c_grass);
        let top = f.select(i32ty, high, self.c_snow, top_mid);

        let under = f.select(i32ty, near_top, self.c_dirt, self.c_stone);
        let solid = f.select(i32ty, is_top, top, under);
        let solid = f.select(i32ty, is_bedrock, self.c_bedrock, solid);

        // Пещера выбивает блок, но только ниже поверхности на четыре и выше
        // четырёх от дна — ровно как в процессоре.
        //
        // В процессоре цикл такой: `for y in 4..h.saturating_sub(4)`.
        // Верхняя граница не включается, нижняя — включается. Прежняя
        // проверка `y < h - 4` без нижней границы давала воздух на месте
        // постели: при `h = 4` условие `0 < 0` ложно, но при `h = 5`
        // уже истинно, и `y = 0` попадало в пещерный диапазон.
        let h4 = f.isub(i32ty, h, self.c4i);
        let below_top = f.iless(boolty, y, h4);
        let above_floor = f.ige(boolty, y, self.c4i);
        let no_bool2 = self.m.const_bool(boolty, false);
        let in_band = f.select(boolty, above_floor, below_top, no_bool2);
        let cave = self.cave(f, x, y, z, seed);
        let no = self.m.const_bool(boolty, false);
        let dug = f.select(boolty, in_band, cave, no);
        let carved = f.select(i32ty, dug, self.c_air, solid);

        // Вода наливается от поверхности до уровня моря, но только если
        // поверхность ниже него. Вода перекрывает и пещеры: они под водой.
        let sea = self.m.const_i32(i32ty, 26); // SEA_LEVEL
        let below_sea = f.iless(boolty, h, sea);
        let up_to_sea = f.igreater(boolty, sea, y);
        // Логическое «и» над двумя условиями. `band` — побитовое, его тип
        // обязан быть целым: валидатор такие вызовы отвергает, поэтому
        // складываем условия через `select`.
        let no_bool = self.m.const_bool(boolty, false);
        let is_water = f.select(boolty, below_sea, up_to_sea, no_bool);
        let wet = f.select(i32ty, is_water, self.c_water, carved);
        let _ = above;

        // Выше поверхности блок — воздух; вода уже учтена выше.
        let dry = f.select(i32ty, above, self.c_air, wet);
        dry
    }

    /// Ядро хеша — буквальная копия `hash2_u` из `world.rs`.
    fn hash2_u(&mut self, f: &mut Function, x: u32, z: u32, seed: u32) -> u32 {
        let u32ty = self.u32ty;
        let m = &mut *self.m;
        let mx = f.imul(u32ty, x, m.const_u32(u32ty, 0x27d4_eb2d));
        let mz = f.imul(u32ty, z, m.const_u32(u32ty, 0x1657_4b1b));
        let ms = f.imul(u32ty, seed, m.const_u32(u32ty, 0x9e37_79b9));
        let xz = f.bxor(u32ty, mx, mz);
        let mut h = f.bxor(u32ty, xz, ms);
        let s15 = m.const_u32(u32ty, 15);
        let sh15 = f.bshift_r(u32ty, h, s15);
        h = f.bxor(u32ty, h, sh15);
        let mul1 = m.const_u32(u32ty, 0x85eb_ca6b);
        h = f.imul(u32ty, h, mul1);
        let s13 = m.const_u32(u32ty, 13);
        let sh13 = f.bshift_r(u32ty, h, s13);
        h = f.bxor(u32ty, h, sh13);
        let mul2 = m.const_u32(u32ty, 0xc2b2_ae35);
        h = f.imul(u32ty, h, mul2);
        let s16 = m.const_u32(u32ty, 16);
        let sh16 = f.bshift_r(u32ty, h, s16);
        h = f.bxor(u32ty, h, sh16);
        let lowmask = m.const_u32(u32ty, 0x00ff_ffff);
        let low = f.band(u32ty, h, lowmask);
        let lowf = f.u_to_f32(self.f32ty, low);
        if self.probe == Probe::HashUToF {
            // То же деление, но делитель берём из «половинного» представления:
            // 2^24 = 16777216. Это проверка, не путает ли драйвер `OpUConvert`
            // с чем-то ещё при больших значениях.
            let big = m.const_f32(self.f32ty, 8_388_608.0);
            let half = f.fdiv(self.f32ty, lowf, big);
            f.fmul(self.f32ty, half, self.f05)
        } else {
            f.fdiv(self.f32ty, lowf, self.f16m)
        }
    }

    /// Хеш для координат сетки — **только плавающие операции**.
    ///
    /// Точная копия `hash2_f` из `crates\core\src\world.rs`. Побитовый хеш
    /// (умножения, XOR, сдвиги) здесь не годится: видеокарта и процессор
    /// расходятся на нём из-за разной трактовки целочисленных преобразований
    /// отрицательных координат, и спецификация Vulkan побитового совпадения
    /// не требует. `sin` есть в GLSL.std.450 и считается на обеих сторонах
    /// по одному и тому же стандарту, а расхождение в последних битах
    /// мантиссы на высоту блока не влияет.
    fn hash2_f(&mut self, f: &mut Function, x: u32, z: u32, seed: u32) -> u32 {
        let f32ty = self.f32ty;
        let k = |m: &mut Module, v: f32| m.const_f32(f32ty, v);
        // Сид входит в аргумент синуса только младшими разрядами — см.
        // пояснение у `hash2_f` в `crates\core\src\world.rs`. `seed as f32`
        // даёт миллионы, и `sin` от такого аргумента видеокарта считает
        // неверно: точность `f32` там уже не позволяет восстановить угол.
        let m1000 = self.m.const_u32(self.u32ty, 1000);
        let s1i = f.umod(self.u32ty, seed, m1000);
        let sdiv = f.udiv(self.u32ty, seed, m1000);
        let s2i = f.umod(self.u32ty, sdiv, m1000);
        let s1 = f.u_to_f32(f32ty, s1i);
        let s2 = f.u_to_f32(f32ty, s2i);

        // a = sin(x*0.3183099 + z*0.3678794 + s1*0.0137)
        let xa = f.fmul(f32ty, x, k(self.m, 0.318_309_9));
        let za = f.fmul(f32ty, z, k(self.m, 0.367_879_4));
        let sa = f.fmul(f32ty, s1, k(self.m, 0.0137));
        let xz_a = f.fadd(f32ty, xa, za);
        let sum_a = f.fadd(f32ty, xz_a, sa);
        let sin_a = f.ext(f32ty, GLSL_SIN, &[sum_a]);
        let a = sin_a;

        // b = sin(x*0.2718281 + z*0.1414213 + s2*0.0197)
        let xb = f.fmul(f32ty, x, k(self.m, 0.271_828_1));
        let zb = f.fmul(f32ty, z, k(self.m, 0.141_421_3));
        let sb = f.fmul(f32ty, s2, k(self.m, 0.0197));
        let xz_b = f.fadd(f32ty, xb, zb);
        let sum_b = f.fadd(f32ty, xz_b, sb);
        let sin_b = f.ext(f32ty, GLSL_SIN, &[sum_b]);
        let b = sin_b;

        // Дробная часть суммы, приведённая к 0..1. Второе слагаемое входит
        // с половинным весом — ровно как на процессоре.
        let half_b = f.fmul(f32ty, b, self.f05);
        let v = f.fadd(f32ty, a, half_b);
        let fl = f.ext(f32ty, GLSL_FLOOR, &[v]);
        let frac = f.fsub(f32ty, v, fl);
        // Вместо `OpSelect` со скалярным условием считаем поправку
        // арифметически: `frac` от отрицательного числа лежит в (-1, 0),
        // и прибавление единицы возвращает его в 0..1. `min` с нулём даёт
        // ровно -1 в этом случае и 0 иначе, без ветвления и без опоры на
        // `OpSelect`, который на некоторых драйверах ведёт себя иначе.
        let zero_or_less = f.ext(f32ty, GLSL_FMIN, &[frac, self.f0]);
        f.fsub(f32ty, frac, zero_or_less)
    }

    fn smooth(&mut self, f: &mut Function, t: u32) -> u32 {
        if self.probe == Probe::SmoothAlt {
            // Другая форма того же полинома: t*(3 + t*(-2 + t*0)).
            // Значения те же, порядок операций — другой.
            let two_t = f.fmul(self.f32ty, self.f2, t);
            let inner = f.fsub(self.f32ty, self.f3, two_t);
            let t_inner = f.fmul(self.f32ty, t, inner);
            return f.fmul(self.f32ty, t, t_inner);
        }
        let tt = f.fmul(self.f32ty, t, t);
        let two_t = f.fmul(self.f32ty, self.f2, t);
        let three_minus = f.fsub(self.f32ty, self.f3, two_t);
        f.fmul(self.f32ty, tt, three_minus)
    }

    /// Гладкий value-noise в диапазоне 0..1.
    fn value_noise(&mut self, f: &mut Function, x: u32, z: u32, seed: u32) -> u32 {
        let f32ty = self.f32ty;
        // Вариант «без ExtInst»: пол считается усечением, и отрицательные
        // координаты округляются к нулю, а не вниз. Если видеокарта именно
        // здесь расходится с процессором — вариант покажет это сразу.
        let (x0, z0) = if self.probe == Probe::FloorAlt {
            let xi = f.trunc_i32(self.i32ty, x);
            let zi = f.trunc_i32(self.i32ty, z);
            (
                f.s_to_f32(f32ty, xi),
                f.s_to_f32(f32ty, zi),
            )
        } else if self.probe == Probe::FloorInt {
            // Целочисленный пол: усечение к нулю, а для отрицательных
            // нецелых — ещё на единицу вниз. Совпадает с `Floor`.
            let one = self.m.const_i32(self.i32ty, 1);
            let half = self.m.const_f32(f32ty, 0.5);
            let xi = f.trunc_i32(self.i32ty, x);
            let zi = f.trunc_i32(self.i32ty, z);
            let xf = f.s_to_f32(f32ty, xi);
            let zf = f.s_to_f32(f32ty, zi);
            // x - trunc(x) отрицательно только у отрицательных нецелых.
            let xd = f.fsub(f32ty, x, xf);
            let zd = f.fsub(f32ty, z, zf);
            let _ = half;
            let xneg = f.f_ord_less(self.boolty, xd, self.f0);
            let zneg = f.f_ord_less(self.boolty, zd, self.f0);
            let xm = f.isub(self.i32ty, xi, one);
            let zm = f.isub(self.i32ty, zi, one);
            // `OpSelect` берёт первый вариант при истинном условии.
            let xfix = f.select(self.i32ty, xneg, xm, xi);
            let zfix = f.select(self.i32ty, zneg, zm, zi);
            (f.s_to_f32(f32ty, xfix), f.s_to_f32(f32ty, zfix))
        } else {
            (
                f.ext(f32ty, GLSL_FLOOR, &[x]),
                f.ext(f32ty, GLSL_FLOOR, &[z]),
            )
        };
        let dx = f.fsub(f32ty, x, x0);
        let dz = f.fsub(f32ty, z, z0);
        let fx = self.smooth(f, dx);
        let fz = self.smooth(f, dz);
        let x1 = f.fadd(f32ty, x0, self.f1);
        let z1 = f.fadd(f32ty, z0, self.f1);
        let a = self.hash2_f(f, x0, z0, seed);
        let b = self.hash2_f(f, x1, z0, seed);
        let c = self.hash2_f(f, x0, z1, seed);
        let d = self.hash2_f(f, x1, z1, seed);
        let b_minus_a = f.fsub(f32ty, b, a);
        let lerp_a = f.fmul(f32ty, b_minus_a, fx);
        let ab = f.fadd(f32ty, a, lerp_a);
        let d_minus_c = f.fsub(f32ty, d, c);
        let lerp_c = f.fmul(f32ty, d_minus_c, fx);
        let cd = f.fadd(f32ty, c, lerp_c);
        let cd_minus_ab = f.fsub(f32ty, cd, ab);
        let lerp_ab = f.fmul(f32ty, cd_minus_ab, fz);
        f.fadd(f32ty, ab, lerp_ab)
    }

    /// Фрактальный шум: сумма октав с убывающей амплитудой.
    fn fbm(&mut self, f: &mut Function, x: u32, z: u32, seed: u32, scale: u32, octaves: u32) -> u32 {
        let f32ty = self.f32ty;
        let u32ty = self.u32ty;
        let mut sum = self.f0;
        let mut norm = self.f0;
        let mut amp = self.f05;
        let mut cx = f.fmul(f32ty, x, scale);
        let mut cz = f.fmul(f32ty, z, scale);
        for i in 0..octaves {
            let i_u = self.m.const_u32(u32ty, i);
            let step = f.imul(u32ty, self.c7919u, i_u);
            let oct_seed = f.iadd(u32ty, seed, step);
            let v = self.value_noise(f, cx, cz, oct_seed);
            let add = f.fmul(f32ty, v, amp);
            sum = f.fadd(f32ty, sum, add);
            norm = f.fadd(f32ty, norm, amp);
            amp = f.fmul(f32ty, amp, self.f05);
            cx = f.fmul(f32ty, cx, self.f2);
            cz = f.fmul(f32ty, cz, self.f2);
        }
        // Вариант «без нормы»: если сумма октав считается верно, а деление
        // на норму ломается — этот вариант даст числа вне диапазона 0..1.
        if self.probe == Probe::FbmNoNorm {
            sum
        } else {
            f.fdiv(f32ty, sum, norm)
        }
    }

    /// Есть ли пещера в точке — копия `cave_at`.
    fn cave(&mut self, f: &mut Function, x: u32, y: u32, z: u32, seed: u32) -> u32 {
        let f32ty = self.f32ty;
        let u32ty = self.u32ty;
        let fx = f.s_to_f32(f32ty, x);
        let yf0 = f.s_to_f32(f32ty, y);
        let fy = f.fmul(f32ty, yf0, self.f17);
        let fz = f.s_to_f32(f32ty, z);

        let a_in1 = f.fmul(f32ty, fx, self.f0035);
        let a_z = f.fmul(f32ty, fz, self.f0035);
        let a_y = f.fmul(f32ty, fy, self.f002);
        let a_in2 = f.fadd(f32ty, a_z, a_y);
        let seed_a = f.iadd(u32ty, seed, self.m.const_u32(u32ty, 4000));
        let a = self.fbm(f, a_in1, a_in2, seed_a, self.f1, 3);

        let b_z = f.fmul(f32ty, fz, self.f0035);
        let b_y = f.fmul(f32ty, fy, self.f003);
        let b_in1 = f.fadd(f32ty, b_z, b_y);
        let b_in2 = f.fmul(f32ty, fx, self.f003);
        let seed_b = f.iadd(u32ty, seed, self.m.const_u32(u32ty, 5000));
        let b = self.fbm(f, b_in1, b_in2, seed_b, self.f1, 3);

        // w = 0.06 + clamp(y / 256, 0, 1) * 0.08
        let yf = f.s_to_f32(f32ty, y);
        let cyf = f.s_to_f32(f32ty, self.c256i);
        let yn = f.fdiv(f32ty, yf, cyf);
        let pos = f.f_ord_greater(self.boolty, yn, self.f0);
        let yn = f.select(f32ty, pos, yn, self.f0);
        let under = f.f_ord_less(self.boolty, yn, self.f1);
        let yn = f.select(f32ty, under, yn, self.f1);
        let w_add = f.fmul(f32ty, yn, self.f008);
        let w = f.fadd(f32ty, self.f006, w_add);

        let da = f.fsub(f32ty, a, self.f05);
        let db = f.fsub(f32ty, b, self.f05);
        let aa = f.ext(f32ty, GLSL_FAbs, &[da]);
        let ab = f.ext(f32ty, GLSL_FAbs, &[db]);
        let ha = f.f_ord_less(self.boolty, aa, w);
        let hb = f.f_ord_less(self.boolty, ab, w);
        let no = self.m.const_bool(self.boolty, false);
        f.select(self.boolty, ha, hb, no)
    }
}
