//! Шейдеры RustCraft для Vulkan: исходник GLSL для справки и сборщик SPIR-V.
//!
//! `glslc`/`glslang` на машинах пользователей нет, поэтому SPIR-V байткод
//! генерируется этим модулем при старте (миллисекунды, без внешних утилит).
//! Порядок секций модуля строго по спецификации SPIR-V:
//! заголовок → возможности → модель памяти → точки входа → режимы →
//! объявления → аннотации → функции.

// ======================= ИСХОДНИК GLSL (для справки) =======================
//
// Мир:
//   layout(location = 0) in vec3 in_pos;
//   layout(location = 1) in vec2 in_uv;
//   layout(location = 2) in vec3 in_light; // затенение грани, небесный свет, свечение
//   layout(push_constant) uniform Push { mat4 vp; vec4 tint; vec4 fog; } pc;
//   v_light = in_light; v_uv = in_uv;
//   vec4 p = pc.vp * vec4(in_pos, 1.0); v_depth = p.w; gl_Position = p;
//
// Фрагмент мира:
//   vec4 tex = texture(atlas, v_uv);
//   vec3 c = tex.rgb * pc.tint.rgb * (v_light.x * v_light.y) + vec3(v_light.z);
//   float f = clamp((v_depth - pc.fog.z) / max(pc.fog.w - pc.fog.z, 0.001), 0.0, 1.0);
//   c = mix(c, pc.fog.rgb, f); out_color = vec4(c, tex.a);
//
// Интерфейс — обычный 2D: позиция в пикселях, UV, цвет; атлас шрифта.

// ======================= КОДЫ ОПЕРАЦИЙ SPIR-V =======================

const OP_NOP: u16 = 0;
const OP_MEMORY_MODEL: u16 = 14;
const OP_ENTRY_POINT: u16 = 15;
const OP_EXECUTION_MODE: u16 = 16;
const OP_CAPABILITY: u16 = 17;
const OP_TYPE_VOID: u16 = 19;
const OP_TYPE_BOOL: u16 = 20;
const OP_TYPE_INT: u16 = 21;
const OP_TYPE_FLOAT: u16 = 22;
const OP_TYPE_VECTOR: u16 = 23;
const OP_TYPE_MATRIX: u16 = 24;
const OP_TYPE_IMAGE: u16 = 25;
const OP_TYPE_SAMPLER: u16 = 26;
const OP_TYPE_SAMPLED_IMAGE: u16 = 27;
const OP_TYPE_STRUCT: u16 = 30;
const OP_TYPE_ARRAY: u16 = 28;
const OP_TYPE_RUNTIME_ARRAY: u16 = 29;
const OP_TYPE_POINTER: u16 = 32;
const OP_TYPE_FUNCTION: u16 = 33;
const OP_CONSTANT: u16 = 43;
/// Булевы константы идут отдельными опкодами: `OpConstant` для типа
/// `OpTypeBool` спецификацией запрещён, и валидатор отвергает модуль.
const OP_CONSTANT_TRUE: u16 = 41;
const OP_CONSTANT_FALSE: u16 = 42;
const OP_FUNCTION: u16 = 54;
const OP_FUNCTION_END: u16 = 56;
const OP_VARIABLE: u16 = 59;
const OP_LOAD: u16 = 61;
const OP_STORE: u16 = 62;
const OP_ACCESS_CHAIN: u16 = 65;
// ВНИМАНИЕ: номера ниже сверены с официальной таблицей SPIR-V 1.0
// (`spirv.core.grammar.json`). Раньше здесь стояли случайные значения —
// например `OpLoad` был объявлен как `OpCopyMemory`, а `OpFAdd` совпадал
// с `OpIAdd`. Драйвер такие модули отвергал целиком.
const OP_DECORATE: u16 = 71;
const OP_MEMBER_DECORATE: u16 = 72;
const OP_COMPOSITE_CONSTRUCT: u16 = 80;
const OP_COMPOSITE_EXTRACT: u16 = 81;
const OP_FNEGATE: u16 = 127;
// Номера арифметики и сравнений сверены экспериментально: пробный модуль
// собирался `spirv-as` и читался по словам. По памяти их восстанавливать
// нельзя — ошибка на единицу даёт «Invalid instruction OpImage» там, где
// на самом деле `OpFMul`.
const OP_FADD: u16 = 129;
const OP_FSUB: u16 = 131;
const OP_FMUL: u16 = 133;
const OP_FDIV: u16 = 136;
const OP_VECTOR_TIMES_SCALAR: u16 = 142;
const OP_MATRIX_TIMES_VECTOR: u16 = 145;
const OP_SELECT: u16 = 169;
const OP_IMAGE_SAMPLE_IMPLICIT_LOD: u16 = 87;
// Целочисленные операции и сравнения — нужны вычислительному шейдеру
// рельефа (`crates\pc\src\terrain_gpu.rs`), где вся арифметика индексов
// идёт в u32/i32.
const OP_LOAD_STORAGE: u16 = 61;
const OP_STORE_STORAGE: u16 = 62;
const OP_ARRAY_LENGTH: u16 = 68;
const OP_EXT_INST: u16 = 12;
const OP_EXT_INST_IMPORT: u16 = 11;
const OP_IADD: u16 = 128;
const OP_IMUL: u16 = 132;
const OP_UDIV: u16 = 134;
const OP_BIT_AND: u16 = 199;
const OP_BIT_OR: u16 = 197;
const OP_BIT_XOR: u16 = 198;
const OP_SHIFT_LEFT: u16 = 196;
const OP_SHIFT_RIGHT_ARITH: u16 = 195;
const OP_IEQUAL: u16 = 170;
const OP_ILESS: u16 = 177;
const OP_FLOAT_TO_SINT: u16 = 110;
const OP_FLOAT_TO_UINT: u16 = 109;
const OP_UGREATER_EQUAL: u16 = 174;
const OP_I_SUB: u16 = 130;
const OP_U_CONVERT: u16 = 112;
const OP_SELECT_I: u16 = 169;
const OP_CONTROL_BARRIER: u16 = 224;
const OP_U_LESS: u16 = 176;
const OP_I_N_E: u16 = 171;
const OP_I_GREATER: u16 = 173;
/// `OpIEqual` = 170, `OpINotEqual` = 171, `OpUGreaterThan` = 172,
/// `OpSGreaterThan` = 173, `OpUGreaterThanEqual` = 174,
/// `OpSGreaterThanEqual` = 175. Нам нужен знаковый вариант.
const OP_I_GREATER_THAN_EQUAL: u16 = 175;
const OP_F_ORD_LESS: u16 = 184;
const OP_F_ORD_GREATER: u16 = 186;
const OP_BITCAST: u16 = 124;
const OP_I_OR: u16 = 197;
const OP_LABEL_OP: u16 = 248;
const OP_BRANCH: u16 = 249;
const OP_BRANCH_CONDITIONAL: u16 = 250;
const OP_SELECTION_MERGE: u16 = 247;
const OP_LOOP_MERGE: u16 = 246;
const OP_U_MOD: u16 = 137;
/// `OpConvertSToF` — превращает целое со знаком в float.
const OP_S_CONVERT: u16 = 111;

const GLSL_FAbs: u32 = 4;
const GLSL_Sin: u32 = 13;
const GLSL_Cos: u32 = 14;
const GLSL_Sqrt: u32 = 31;
const GLSL_FMin: u32 = 37;
const GLSL_FMax: u32 = 40;
const GLSL_Floor: u32 = 8;
const GLSL_Fract: u32 = 10;
const GLSL_Trunc: u32 = 3;
const GLSL_RoundEven: u32 = 2;
const GLSL_Pow: u32 = 26;

const DECORATION_ROW_MAJOR: u32 = 4;
const DECORATION_BUILT_IN: u32 = 11;
const DECORATION_LOCATION: u32 = 30;
const DECORATION_BINDING: u32 = 33;
const DECORATION_DESCRIPTOR_SET: u32 = 34;
const DECORATION_OFFSET: u32 = 35;
const BUILT_IN_POSITION: u32 = 0;
const MODEL_VERTEX: u32 = 0;
const MODEL_FRAGMENT: u32 = 4;
const MODEL_GLCOMPUTE: u32 = 5;
const MODE_ORIGIN_UPPER_LEFT: u32 = 7;
const MODE_LOCAL_SIZE: u32 = 17;

// Классы хранения
const SC_UNIFORM_CONSTANT: u32 = 0;
const SC_INPUT: u32 = 1;
const SC_UNIFORM: u32 = 2;
const SC_OUTPUT: u32 = 3;
const SC_PUSH_CONSTANT: u32 = 9;

// ======================= СБОРЩИК МОДУЛЯ =======================

/// Секции модуля SPIR-V собираются по отдельности, затем склеиваются
/// в правильном порядке. Так не нужно держать в голове порядок вызовов.
#[derive(Default)]
pub struct Module {
    capabilities: Vec<u32>,
    entry_points: Vec<u32>,
    execution_modes: Vec<u32>,
    /// Раздел импортов (`OpExtInstImport`).
    imports: Vec<u32>,
    types: Vec<u32>,
    /// Глобальные переменные (`OpVariable` вне тела функции).
    ///
    /// Отдельный вектор, а не общий с `types`: по правилам SPIR-V раздел
    /// переменных идёт ПОСЛЕ всех типов и констант. Если писать их в `types`
    /// по месту вызова, переменная, объявленная до своего типа, ссылается
    /// вперёд — валидатор отвечает «Id N is defined more than once» или
    /// «Id is 0» в зависимости от того, что успело переопределиться.
    variables: Vec<u32>,
    /// Идентификатор следующего объекта; начинается с 1.
    next_id: u32,
    /// Общий счётчик id для модуля и тела функции.
    ///
    /// Раньше `Function` вёл свой счётчик, а `Module` — свой, и они
    /// расходились: константа, созданная во время генерации тела, получала
    /// номер, который в теле уже был занят другим объектом. Драйвер видел
    /// два разных объекта с одним id и отвергал модуль. Теперь оба пишут
    /// в этот общий счётчик.
    id_cell: std::rc::Rc<std::cell::Cell<u32>>,
    annotations: Vec<u32>,
    functions: Vec<u32>,
    /// Типы, уже объявленные (чтобы не дублировать).
    type_cache: Vec<u32>,
    /// Константы: (тип, биты) → id.
    const_cache: Vec<(u32, u32, u32)>,
    /// Объявленные переменные глобального уровня.
    pub globals: Vec<Global>,
    /// Идентификатор результата `OpExtInstImport "GLSL.std.450"`, если
    /// встроенные функции уже понадобились.
    ext_import: Option<u32>,
}

/// Глобальная переменная (вход, выход, uniform, push-константы).
#[derive(Clone, Copy)]
pub struct Global {
    pub id: u32,
    pub ptr_ty: u32,
    pub class: u32,
}

/// Похожа ли инструкция на объявление типа (`OpType*`). Нужна при поиске
/// в кэше: константы лежат в той же секции, но типами не являются.
fn is_type_instruction(code: u16) -> bool {
    matches!(
        code,
        OP_TYPE_VOID
            | OP_TYPE_BOOL
            | OP_TYPE_INT
            | OP_TYPE_FLOAT
            | OP_TYPE_VECTOR
            | OP_TYPE_MATRIX
            | OP_TYPE_IMAGE
            | OP_TYPE_SAMPLER
            | OP_TYPE_SAMPLED_IMAGE
            | OP_TYPE_ARRAY
            | OP_TYPE_RUNTIME_ARRAY
            | OP_TYPE_STRUCT
            | OP_TYPE_POINTER
            | OP_TYPE_FUNCTION
    )
}

fn op(words: &mut Vec<u32>, code: u16, operands: &[u32]) {
    let wc = (operands.len() + 1) as u16;
    words.push(((wc as u32) << 16) | code as u32);
    words.extend_from_slice(operands);
}

impl Module {
    pub fn new() -> Module {
        Module {
            next_id: 1,
            id_cell: std::rc::Rc::new(std::cell::Cell::new(1)),
            ..Default::default()
        }
    }

    pub fn id(&mut self) -> u32 {
        // Единый источник номеров: тело функции берёт id отсюда же.
        let id = self.id_cell.get().max(self.next_id);
        self.id_cell.set(id + 1);
        self.next_id = id + 1;
        id
    }

    pub fn capability(&mut self, cap: u32) {
        if !self.capabilities.contains(&cap) {
            self.capabilities.push(cap);
        }
    }

    /// Точка входа; `name` — имя функции для профилировщиков.
    pub fn entry_point(&mut self, func: u32, name: &str, is_vertex: bool, interfaces: &[u32]) {
        let model = if is_vertex { MODEL_VERTEX } else { MODEL_FRAGMENT };
        self.write_entry_point(model, func, name, interfaces);
        op(&mut self.execution_modes, OP_EXECUTION_MODE, &[func, MODE_ORIGIN_UPPER_LEFT]);
    }

    /// Общая часть `OpEntryPoint`: модель, функция, имя строкой, интерфейс.
    ///
    /// Строку упаковываем по четыре байта в слово — именно так SPIR-V хранит
    /// литералы. Байт на слово ломает разбор: драйвер читает модель
    /// выполнения из первых байтов имени и видит нули.
    fn write_entry_point(&mut self, model: u32, func: u32, name: &str, interfaces: &[u32]) {
        let mut ops = vec![model, func];
        let bytes = name.as_bytes();
        // Строковый операнд — это сами байты имени, выровненные до границы
        // слова, и хотя бы один завершающий нулевой байт. Поэтому копируем
        // байты вместе с нулём и режем на слова по четыре.
        let mut padded = Vec::with_capacity(bytes.len() + 4);
        padded.extend_from_slice(bytes);
        padded.push(0);
        while padded.len() % 4 != 0 {
            padded.push(0);
        }
        for chunk in padded.chunks(4) {
            let mut word = [0u8; 4];
            word.copy_from_slice(chunk);
            ops.push(u32::from_le_bytes(word));
        }
        ops.extend_from_slice(interfaces);
        op(&mut self.entry_points, OP_ENTRY_POINT, &ops);
    }

    /// Точка входа вычислительного шейдера.
    ///
    /// Отличие от `entry_point`: другая модель выполнения и обязательный
    /// режим `LocalSize` — без него драйвер откажется создавать конвейер.
    pub fn entry_point_compute(&mut self, func: u32, name: &str, interfaces: &[u32]) {
        self.write_entry_point(MODEL_GLCOMPUTE, func, name, interfaces);
        op(
            &mut self.execution_modes,
            OP_EXECUTION_MODE,
            &[func, MODE_LOCAL_SIZE, 64, 1, 1],
        );
    }

    // ---------- Типы ----------

    fn type_op(&mut self, code: u16, key: &[u32], operands: &[u32]) -> u32 {
        let _ = operands;
        // Кэш: ищем ту же самую инструкцию `OpType*`. Смещения берём из
        // `type_cache`, а не прибавляем длину инструкции к индексу — иначе
        // проход уезжает за границу списка и сборка портит идентификаторы.
        for &off in self.type_cache.clone().iter() {
            let start = off as usize;
            if start + 3 > self.types.len() {
                continue;
            }
            let wc = (self.types[start] >> 16) as usize;
            let found_code = (self.types[start] & 0xFFFF) as u16;
            // Длина 2 — это типы без операндов (`OpTypeVoid`, `OpTypeBool`,
            // `OpTypeSampler`). Порог 3 отбрасывал их, кэш их не видел, и
            // каждый вызов `t_void()`/`t_bool()` создавал второй экземпляр
            // типа — а дубликаты `OpTypeVoid` спецификацией запрещены.
            if wc < 2 || start + wc > self.types.len() {
                continue;
            }
            // В `type_cache` попадают и константы (`OpConstant`), у которых
            // длина инструкции 4. Без этой проверки такая инструкция
            // сравнивалась бы как тип: совпадёт код и операнды — вернётся
            // чужой id, и в модуле появляются ссылки на несуществующие типы.
            if !is_type_instruction(found_code) {
                continue;
            }
            if found_code != code {
                continue;
            }
            // Раскладка `OpType*`: [0] заголовок, [1] result id, [2..] операнды.
            // Раньше здесь стояло `start + 3`, и операнды сравнивались со
            // сдвигом на слово: `t_array` принимал длину за тип элемента и
            // возвращал чужой id — из-за этого указатель указывал не на массив.
            let have = &self.types[start + 2..start + wc];
            if have.len() == key.len() && have.iter().zip(key).all(|(a, b)| a == b) {
                if std::env::var_os("RUSTCRAFT_SPV_TRACE").is_some() {
                    eprintln!(
                        "[trace] кэш: code=0x{code:X} key={key:?} -> id={} (смещение {start})",
                        self.types[start + 1]
                    );
                }
                return self.types[start + 1];
            }
        }
        let id = self.id();
        let mut ops = vec![id];
        ops.extend_from_slice(key);
        let before = self.types.len();
        op(&mut self.types, code, &ops);
        if std::env::var_os("RUSTCRAFT_SPV_TRACE").is_some() {
            eprintln!("[type] code=0x{code:X} id={id} key={key:?} at={before}");
        }
        // Запоминаем смещение начала инструкции для кэша.
        self.type_cache.push(before as u32);
        id
    }

    pub fn t_void(&mut self) -> u32 {
        self.type_op(OP_TYPE_VOID, &[], &[])
    }
    pub fn t_bool(&mut self) -> u32 {
        self.type_op(OP_TYPE_BOOL, &[], &[])
    }
    pub fn t_f32(&mut self) -> u32 {
        self.type_op(OP_TYPE_FLOAT, &[32], &[])
    }
    pub fn t_u32(&mut self) -> u32 {
        self.type_op(OP_TYPE_INT, &[32, 0], &[])
    }
    pub fn t_i32(&mut self) -> u32 {
        self.type_op(OP_TYPE_INT, &[32, 1], &[])
    }
    pub fn t_vec(&mut self, comp: u32, n: u32) -> u32 {
        self.type_op(OP_TYPE_VECTOR, &[comp, n], &[])
    }
    pub fn t_mat(&mut self, col_ty: u32, rows: u32) -> u32 {
        self.type_op(OP_TYPE_MATRIX, &[col_ty, rows], &[])
    }
    pub fn t_ptr(&mut self, class: u32, pointee: u32) -> u32 {
        self.type_op(OP_TYPE_POINTER, &[class, pointee], &[])
    }
    pub fn t_struct(&mut self, members: &[u32]) -> u32 {
        self.type_op(OP_TYPE_STRUCT, members, &[])
    }
    /// Массив фиксированного размера: `OP_TypeArray`.
    pub fn t_array(&mut self, elem: u32, len: u32) -> u32 {
        let c = self.const_u32(elem, len);
        self.type_op(OP_TYPE_ARRAY, &[elem, c], &[])
    }
    /// Массив неопределённой длины: `OP_TypeRuntimeArray`.
    pub fn t_runtime_array(&mut self, elem: u32) -> u32 {
        self.type_op(OP_TYPE_RUNTIME_ARRAY, &[elem], &[])
    }
    pub fn t_function(&mut self, ret: u32, params: &[u32]) -> u32 {
        // Тип функции: результат и типы параметров. `type_op` пишет
        // операнды после идентификатора, поэтому склеиваем их заранее.
        let mut key = vec![ret];
        key.extend_from_slice(params);
        self.type_op(OP_TYPE_FUNCTION, &key, &[])
    }
    /// Тип изображения: `OP_TypeImage`.
    pub fn t_image(&mut self, sampled_ty: u32, dim: u32, depth: u32, arrayed: u32, ms: u32, sampled: u32, format: u32) -> u32 {
        let key = [sampled_ty, dim, depth, arrayed, ms, sampled, format];
        self.type_op(OP_TYPE_IMAGE, &key, &[])
    }
    /// Тип сэмплера: `OP_TypeSampler`.
    pub fn t_sampler(&mut self) -> u32 {
        self.type_op(OP_TYPE_SAMPLER, &[], &[])
    }
    /// Объединённый тип изображения и сэмплера: `OP_TypeSampledImage`.
    pub fn t_sampled_image(&mut self, image_ty: u32) -> u32 {
        self.type_op(OP_TYPE_SAMPLED_IMAGE, &[image_ty], &[])
    }

    // ---------- Аннотации ----------

    pub fn decorate(&mut self, id: u32, dec: u32, params: &[u32]) {
        let mut ops = vec![id, dec];
        ops.extend_from_slice(params);
        op(&mut self.annotations, OP_DECORATE, &ops);
    }

    pub fn member_decorate(&mut self, id: u32, member: u32, dec: u32, params: &[u32]) {
        let mut ops = vec![id, member, dec];
        ops.extend_from_slice(params);
        op(&mut self.annotations, OP_MEMBER_DECORATE, &ops);
    }

    // ---------- Константы ----------

    pub fn const_f32(&mut self, ty: u32, v: f32) -> u32 {
        self.const_u32_bits(ty, v.to_bits())
    }

    pub fn const_u32(&mut self, ty: u32, v: u32) -> u32 {
        self.const_u32_bits(ty, v)
    }

    /// Целочисленная константа со знаком.
    pub fn const_i32(&mut self, ty: u32, v: i32) -> u32 {
        self.const_u32_bits(ty, v as u32)
    }

    /// Булева константа `true`/`false`.
    ///
    /// Хранится в той же таблице констант: биты 0 и 1 не пересекаются с
    /// числовыми константами, потому что тип у них разный.
    pub fn const_bool(&mut self, ty: u32, v: bool) -> u32 {
        let bits = u32::from(v);
        for (t, b, id) in &self.const_cache {
            if *t == ty && *b == bits {
                return *id;
            }
        }
        let id = self.id();
        let opcode = if v { OP_CONSTANT_TRUE } else { OP_CONSTANT_FALSE };
        op(&mut self.types, opcode, &[ty, id]);
        self.const_cache.push((ty, bits, id));
        id
    }

    fn const_u32_bits(&mut self, ty: u32, bits: u32) -> u32 {
        for (t, b, id) in &self.const_cache {
            if *t == ty && *b == bits {
                return *id;
            }
        }
        let id = self.id();
        op(&mut self.types, OP_CONSTANT, &[ty, id, bits]);
        self.const_cache.push((ty, bits, id));
        id
    }

    // ---------- Глобальные переменные ----------

    /// Импорт набора встроенных функций GLSL (`GLSL.std.450`).
    ///
    /// Создаётся при первом обращении: инструкция `OpExtInstImport` идёт
    /// в раздел импортов, сразу после точки входа.
    fn glsl_import(&mut self) -> u32 {
        if let Some(id) = self.ext_import {
            return id;
        }
        let id = self.id();
        let mut ops = vec![id];
        let name = b"GLSL.std.450";
        let mut padded = Vec::with_capacity(name.len() + 4);
        padded.extend_from_slice(name);
        padded.push(0);
        while padded.len() % 4 != 0 {
            padded.push(0);
        }
        for chunk in padded.chunks(4) {
            let mut word = [0u8; 4];
            word.copy_from_slice(chunk);
            ops.push(u32::from_le_bytes(word));
        }
        op(&mut self.imports, OP_EXT_INST_IMPORT, &ops);
        self.ext_import = Some(id);
        id
    }

    pub fn global(&mut self, class: u32, ptr_ty: u32, init: u32) -> Global {
        let id = self.id();
        // Начальное значение — необязательный операнд. Если его нет (`init == 0`),
        // операнд писать нельзя: ноль будет прочитан как ссылка на id 0, и
        // валидатор сообщит «Id is 0».
        if init == 0 {
            op(&mut self.variables, OP_VARIABLE, &[ptr_ty, id, class]);
        } else {
            op(&mut self.variables, OP_VARIABLE, &[ptr_ty, id, class, init]);
        }
        let g = Global { id, ptr_ty, class };
        self.globals.push(g);
        g
    }

    // ---------- Функции ----------

    /// Начинает тело функции. Инструкции тела копятся в `Function`.
    ///
    /// `ret_ty` — тип возвращаемого значения (`OpTypeVoid` для наших шейдеров),
    /// `func_ty` — тип самой функции из `t_function`.
    pub fn function(&mut self, ret_ty: u32, func_ty: u32, func_id: u32) -> Function {
        // Импорт GLSL создаём заранее: внутри тела его уже не объявить —
        // `OpExtInstImport` живёт в разделе импортов модуля.
        let glsl = self.glsl_import();
        // Тело делит счётчик с модулем: константы и типы, созданные во время
        // генерации тела, обязаны получать свободные номера.
        let label = self.id();
        Function {
            ret_ty,
            func_ty,
            id: func_id,
            label,
            words: Vec::new(),
            id_cell: self.id_cell.clone(),
            glsl_import: glsl,
        }
    }

    /// Объявить локальную переменную функции (класс `Function`).
    ///
    /// Нужна для накопителей вроде маски пещер: значение меняется в цикле,
    /// поэтому без переменной не обойтись — SSA-значение переписать нельзя.
    pub fn variable(&mut self, class: u32, ptr_ty: u32) -> u32 {
        let id = self.id();
        op(&mut self.variables, OP_VARIABLE, &[ptr_ty, id, class]);
        id
    }

    pub fn finish(mut self, functions: Vec<Function>) -> Vec<u8> {
        let mut words: Vec<u32> = Vec::with_capacity(8192);
        // Граница id — строго больше любого используемого номера. Тело
        // функции нумерует объекты своим счётчиком, и модуль про него не
        // знает: без этой поправки заголовок обещает «id не больше N»,
        // а в теле встречаются номера в тысячи раз больше — драйвер такие
        // считает необъявленными и отвергает файл.
        // Счётчик общий с телом функции, поэтому здесь достаточно взять его
        // текущее значение: все выданные номера строго меньше него.
        let bound = self.id_cell.get().max(self.next_id);
        // Заголовок: магия, версия 1.0, генератор, граница id, схема
        words.extend_from_slice(&[0x0723_0203, 0x0001_0000, 0x0000_0008, bound, 0]);
        for c in &self.capabilities {
            op(&mut words, OP_CAPABILITY, &[*c]);
        }
        // Раскладка модуля по спецификации:
        // возможности → расширения → импорты → модель памяти →
        // точки входа → режимы → декорации → типы/константы →
        // переменные → функции.
        //
        // Декорации обязаны стоять ДО типов. Проверено на spirv-val:
        // декорация, встреченная после `OpType*`, даёт
        // «Decorate is in an invalid layout section».
        words.extend_from_slice(&self.imports);
        // Модель памяти GLSL450 + Vulkan
        op(&mut words, OP_MEMORY_MODEL, &[0, 1]);
        words.extend_from_slice(&self.entry_points);
        words.extend_from_slice(&self.execution_modes);
        words.extend_from_slice(&self.annotations);
        words.extend_from_slice(&self.types);
        words.extend_from_slice(&self.variables);
        for f in functions {
            // OpFunction: тип возврата, id функции, управление, тип функции.
            let mut ops = vec![f.ret_ty, f.id, 0, f.func_ty];
            op(&mut words, OP_FUNCTION, &ops);
            op(&mut words, OP_LABEL, &[f.label]);
            words.extend_from_slice(&f.words);
            op(&mut words, OP_FUNCTION_END, &[]);
            ops.clear();
        }
        let mut bytes = Vec::with_capacity(words.len() * 4);
        for w in &words {
            bytes.extend_from_slice(&w.to_le_bytes());
        }
        bytes
    }
}

/// Тело функции: каждая инструкция — отдельный вызов метода.
pub struct Function {
    ret_ty: u32,
    func_ty: u32,
    id: u32,
    label: u32,
    words: Vec<u32>,
    /// Общий с модулем счётчик id — см. `Module::id_cell`.
    id_cell: std::rc::Rc<std::cell::Cell<u32>>,
    /// Результат `OpExtInstImport "GLSL.std.450"` — нужен `OpExtInst`.
    glsl_import: u32,
}

impl Function {
    fn push(&mut self, code: u16, operands: &[u32]) {
        op(&mut self.words, code, operands);
    }

    fn result(&mut self, code: u16, ty: u32, id: u32, operands: &[u32]) {
        let mut ops = vec![ty, id];
        ops.extend_from_slice(operands);
        op(&mut self.words, code, &ops);
    }

    pub fn load(&mut self, ty: u32, ptr: u32) -> u32 {
        let id = self.next_id();
        self.result(OP_LOAD, ty, id, &[ptr]);
        id
    }

    pub fn store(&mut self, ptr: u32, value: u32) {
        self.push(OP_STORE, &[ptr, value]);
    }

    pub fn access(&mut self, ty: u32, base: u32, index: u32) -> u32 {
        let id = self.next_id();
        self.result(OP_ACCESS_CHAIN, ty, id, &[base, index]);
        id
    }

    /// `OpAccessChain` с литеральным индексом.
    ///
    /// Индекс по структуре — всегда константа в операндах самой инструкции,
    /// а не ссылка на объект. Передать сюда id константы нельзя: валидатор
    /// прочитает его как «Id is 0» или как номер члена вне диапазона.
    pub fn access_const(&mut self, ty: u32, base: u32, index: u32) -> u32 {
        let id = self.next_id();
        self.result(OP_ACCESS_CHAIN, ty, id, &[base, index]);
        id
    }

    pub fn compose(&mut self, ty: u32, parts: &[u32]) -> u32 {
        let id = self.next_id();
        self.result(OP_COMPOSITE_CONSTRUCT, ty, id, parts);
        id
    }

    pub fn extract(&mut self, ty: u32, vec: u32, index: u32) -> u32 {
        let id = self.next_id();
        self.result(OP_COMPOSITE_EXTRACT, ty, id, &[vec, index]);
        id
    }

    pub fn binop(&mut self, code: u16, ty: u32, a: u32, b: u32) -> u32 {
        let id = self.next_id();
        self.result(code, ty, id, &[a, b]);
        id
    }

    pub fn fadd(&mut self, ty: u32, a: u32, b: u32) -> u32 {
        self.binop(OP_FADD, ty, a, b)
    }
    pub fn fsub(&mut self, ty: u32, a: u32, b: u32) -> u32 {
        self.binop(OP_FSUB, ty, a, b)
    }
    pub fn fmul(&mut self, ty: u32, a: u32, b: u32) -> u32 {
        self.binop(OP_FMUL, ty, a, b)
    }
    pub fn fdiv(&mut self, ty: u32, a: u32, b: u32) -> u32 {
        self.binop(OP_FDIV, ty, a, b)
    }
    pub fn vmul_s(&mut self, ty: u32, v: u32, s: u32) -> u32 {
        self.binop(OP_VECTOR_TIMES_SCALAR, ty, v, s)
    }
    pub fn mat_vec(&mut self, ty: u32, m: u32, v: u32) -> u32 {
        self.binop(OP_MATRIX_TIMES_VECTOR, ty, m, v)
    }
    pub fn fnegate(&mut self, ty: u32, v: u32) -> u32 {
        let id = self.next_id();
        self.result(OP_FNEGATE, ty, id, &[v]);
        id
    }
    pub fn select(&mut self, ty: u32, cond: u32, a: u32, b: u32) -> u32 {
        let id = self.next_id();
        self.result(OP_SELECT, ty, id, &[cond, a, b]);
        id
    }
    pub fn sample(&mut self, ty: u32, sampled: u32, coords: u32) -> u32 {
        let id = self.next_id();
        self.result(OP_IMAGE_SAMPLE_IMPLICIT_LOD, ty, id, &[sampled, coords]);
        id
    }

    /// Возврат из функции (void).
    pub fn ret(&mut self) {
        self.push(OP_RETURN, &[]);
    }

    // ---------- Целочисленная арифметика (вычислительные шейдеры) ----------

    /// Загрузка из буфера: `arr[idx]`.
    ///
    /// В SPIR-V нет «загрузки с индексом» одним опкодом: сначала
    /// `OpAccessChain` вычисляет адрес элемента, затем `OpLoad` читает его.
    /// Тип указателя на элемент нужно передать снаружи — из базового типа
    /// его не вывести, потому что класс хранения и «массивность» зависят
    /// от объявления переменной.
    pub fn load_idx(&mut self, elem_ptr: u32, ty: u32, arr: u32, idx: u32) -> u32 {
        let addr = self.access(elem_ptr, arr, idx);
        self.load(ty, addr)
    }

    /// Запись в буфер: `arr[idx] = val`.
    pub fn store_idx(&mut self, elem_ptr: u32, arr: u32, idx: u32, val: u32) {
        let addr = self.access(elem_ptr, arr, idx);
        self.push(OP_STORE, &[addr, val]);
    }

    /// Размер массива неопределённой длины.
    pub fn array_length(&mut self, u32_ty: u32, struct_ptr: u32, member: u32) -> u32 {
        let id = self.next_id();
        self.result(OP_ARRAY_LENGTH, u32_ty, id, &[struct_ptr, member]);
        id
    }

    pub fn iadd(&mut self, ty: u32, a: u32, b: u32) -> u32 {
        self.binop(OP_IADD, ty, a, b)
    }
    pub fn imul(&mut self, ty: u32, a: u32, b: u32) -> u32 {
        self.binop(OP_IMUL, ty, a, b)
    }
    pub fn udiv(&mut self, ty: u32, a: u32, b: u32) -> u32 {
        self.binop(OP_UDIV, ty, a, b)
    }
    pub fn band(&mut self, ty: u32, a: u32, b: u32) -> u32 {
        self.binop(OP_BIT_AND, ty, a, b)
    }
    pub fn bor(&mut self, ty: u32, a: u32, b: u32) -> u32 {
        self.binop(OP_I_OR, ty, a, b)
    }
    pub fn bshift_l(&mut self, ty: u32, a: u32, b: u32) -> u32 {
        self.binop(OP_SHIFT_LEFT, ty, a, b)
    }
    pub fn bshift_r(&mut self, ty: u32, a: u32, b: u32) -> u32 {
        self.binop(OP_SHIFT_RIGHT_ARITH, ty, a, b)
    }
    pub fn bxor(&mut self, ty: u32, a: u32, b: u32) -> u32 {
        self.binop(OP_BIT_XOR, ty, a, b)
    }
    /// `u32 -> f32`.
    pub fn u_to_f32(&mut self, f32_ty: u32, v: u32) -> u32 {
        let id = self.next_id();
        self.result(OP_U_CONVERT, f32_ty, id, &[v]);
        id
    }
    /// `f32 -> i32` с усечением к нулю.
    pub fn trunc_i32(&mut self, i32_ty: u32, v: u32) -> u32 {
        let id = self.next_id();
        self.result(OP_FLOAT_TO_SINT, i32_ty, id, &[v]);
        id
    }
    /// `f32 -> u32` с усечением к нулю.
    ///
    /// Для отрицательных значений по SPIR-V результат не определён, поэтому
    /// это годится только как проверочный вариант, а не как штатный путь.
    pub fn f_to_u32(&mut self, u32_ty: u32, v: u32) -> u32 {
        let id = self.next_id();
        self.result(OP_FLOAT_TO_UINT, u32_ty, id, &[v]);
        id
    }
    pub fn iequal(&mut self, bool_ty: u32, a: u32, b: u32) -> u32 {
        self.binop(OP_IEQUAL, bool_ty, a, b)
    }
    pub fn iless(&mut self, bool_ty: u32, a: u32, b: u32) -> u32 {
        self.binop(OP_ILESS, bool_ty, a, b)
    }
    pub fn igreater(&mut self, bool_ty: u32, a: u32, b: u32) -> u32 {
        self.binop(OP_I_GREATER, bool_ty, a, b)
    }
    /// Не меньше: `OP_I_GREATER_THAN_EQUAL`.
    pub fn ige(&mut self, bool_ty: u32, a: u32, b: u32) -> u32 {
        self.binop(OP_I_GREATER_THAN_EQUAL, bool_ty, a, b)
    }
    /// Вычитание целых: `OP_ISub`.
    pub fn isub(&mut self, ty: u32, a: u32, b: u32) -> u32 {
        self.binop(OP_I_SUB, ty, a, b)
    }
    pub fn umod(&mut self, ty: u32, a: u32, b: u32) -> u32 {
        self.binop(OP_U_MOD, ty, a, b)
    }
    /// `i32 -> f32`.
    pub fn s_to_f32(&mut self, f32_ty: u32, v: u32) -> u32 {
        let id = self.next_id();
        self.result(OP_S_CONVERT, f32_ty, id, &[v]);
        id
    }
    pub fn f_ord_less(&mut self, bool_ty: u32, a: u32, b: u32) -> u32 {
        self.binop(OP_F_ORD_LESS, bool_ty, a, b)
    }
    pub fn f_ord_greater(&mut self, bool_ty: u32, a: u32, b: u32) -> u32 {
        self.binop(OP_F_ORD_GREATER, bool_ty, a, b)
    }
    /// `f32 -> i32` с усечением к нулю.
    pub fn f_to_i32(&mut self, i32_ty: u32, v: u32) -> u32 {
        let id = self.next_id();
        self.result(OP_FLOAT_TO_SINT, i32_ty, id, &[v]);
        id
    }
    /// Побитовая переинтерпретация `i32 -> u32` (и наоборот).
    pub fn bitcast(&mut self, ty: u32, v: u32) -> u32 {
        let id = self.next_id();
        self.result(OP_BITCAST, ty, id, &[v]);
        id
    }
    /// Вызов встроенной функции GLSL.
    ///
    /// `OpExtInst` ссылается на результат `OpExtInstImport` — без этой
    /// инструкции в модуле валидатор отвечает «set Id N does not reference
    /// an OpExtInstImport result Id». Импорт создаётся один раз и лежит в
    /// `ext_import`.
    pub fn ext(&mut self, ty: u32, which: u32, args: &[u32]) -> u32 {
        let set = self.glsl_import;
        let id = self.next_id();
        let mut ops = vec![set, which];
        ops.extend_from_slice(args);
        self.result(OP_EXT_INST, ty, id, &ops);
        id
    }

    // ---------- Управление потоком ----------

    /// Метка ветвления. Удобно получать пачкой: `let (a, b) = f.labels(2)`.
    pub fn new_label(&mut self) -> u32 {
        self.next_id()
    }

    pub fn label(&mut self, l: u32) {
        self.push(OP_LABEL, &[l]);
    }

    /// Безусловный переход.
    pub fn branch(&mut self, l: u32) {
        self.push(OP_BRANCH, &[l]);
    }

    /// Условный переход.
    pub fn branch_cond(&mut self, cond: u32, then_l: u32, else_l: u32) {
        // 250 — это `OpBranchConditional`. Раньше стояло 249 (`OpBranch`),
        // у которого нет условия: драйвер видел безусловный переход с
        // тремя операндами и отвергал модуль.
        self.push(OP_BRANCH_CONDITIONAL, &[cond, then_l, else_l]);
    }

    /// Слияние ветвей if/else.
    pub fn selection_merge(&mut self, merge: u32) {
        self.push(OP_SELECTION_MERGE, &[merge, 0]);
    }

    /// Слияние тела цикла.
    pub fn loop_merge(&mut self, merge: u32, cont: u32) {
        self.push(OP_LOOP_MERGE, &[merge, cont, 0]);
    }

    /// Номер из общего с модулем счётчика.
    fn next_id(&mut self) -> u32 {
        let id = self.id_cell.get();
        self.id_cell.set(id + 1);
        id
    }
}

const OP_LABEL: u16 = 248;
const OP_RETURN: u16 = 253;
