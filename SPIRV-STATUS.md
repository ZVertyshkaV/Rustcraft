# SPIR-V: где мы застряли и что уже починено

Задача: RustCraft считает рельеф на видеокарте (compute-шейдер).
Шейдер генерируется кодом на Rust, валидируется через `spirv-val`.

Путь проекта: `C:\Users\VIP KAZAX\Documents\deepseek-harness\default-workspace\rustcraft`
Файлы: `crates\pc\src\spirv.rs` (генератор), `crates\pc\src\terrain_shader.rs` (сам шейдер).

---

## 1. ГЛАВНАЯ НАХОДКА — ошибка в коде шейдера

`crates\pc\src\terrain_shader.rs:141`

```rust
m.decorate(mask_arr, DECORATION_ARRAY_STRIDE, &[4]);
```

**Так нельзя.** Декорация `ArrayStride` (6) применяется к типу массива
инструкцией `OpDecorate`, но `mask_arr` — это `OpTypeArray`, вложенный
**внутрь структуры**. В SPIR-V 1.0 декорировать вложенный тип массива
нельзя: валидатор считает такую декорацию «инструкцией не из того
раздела» (`MemberDecorate is in an invalid layout section`).

Правильно — `OpMemberDecorate` на члене структуры, **а не** `ArrayStride`:

```rust
// массив фиксированной длины 8 внутри структуры:
m.member_decorate(out_struct, 1, DECORATION_OFFSET, &[4]);
// ArrayStride нужен ТОЛЬКО для RuntimeArray, а не для Array фиксированной длины
```

То есть строку 141 надо **удалить целиком**. Для `OpTypeArray` с известной
длиной `ArrayStride` не нужен вообще — он обязателен только для
`OpTypeRuntimeArray`.

Заодно проверить: если `mask_arr` — `t_array(u32ty, 8)`, то `36` байт
`out_struct` не сходится: `4 (i32) + 8*4 (массив) = 36` — верно, но выравнивание
`OpTypeArray` требует кратности 4, ок.

---

## 2. Что уже исправлено (список правок в `spirv.rs`)

### 2.1 Таблица опкодов — бралась по памяти и была неверной

Все номера перепроверены через `spirv-as` (собираем пробник → читаем
`op = word & 0xFFFF`). Исправлено:

| Константа | Было | Стало |
|---|---|---|
| `OP_FADD` | 96 | **129** |
| `OP_FSUB` | 98 | **131** |
| `OP_FMUL` | 100 | **133** |
| `OP_FDIV` | 103 | **136** |
| `OP_IADD` | 95 | **128** |
| `OP_ISUB` | 97 | **130** |
| `OP_IMUL` | 99 | **132** |
| `OP_UDIV` | 101 | **134** |
| `OP_IEQUAL` | 128 | **170** |
| `OP_INE` | 129 | **171** |
| `OP_SLESS` | 135 | **177** |
| `OP_ULESS` | 134 | **176** |
| `OP_SGREATER` | 131 | **173** |
| `OP_UGREATER_EQUAL` | 132 | **190** |
| `OP_F_ORD_LESS` | 142 | **184** |
| `OP_F_ORD_GREATER` | 144 | **186** |
| `OP_VECTOR_TIMES_SCALAR` | 109 | **142** |
| `OP_MATRIX_TIMES_VECTOR` | 112 | **143** |
| `OP_FLOAT_TO_SINT` | 171 | **110** |
| `OP_U_CONVERT` | 177 | **112** |
| `OP_BIT_AND` | 155 | **199** |
| `OP_BIT_OR` / `OP_I_OR` | 153 | **197** |
| `OP_BIT_XOR` | 154 | **198** |
| `OP_SHIFT_LEFT` | 152 | **196** |
| `OP_SHIFT_RIGHT_ARITH` | 151 | **195** |
| `OP_DECORATE` | 72 | **71** |
| `OP_MEMBER_DECORATE` | 73 | **72** |

**Урок:** ошибка на единицу даёт валидатору «другую» инструкцию
(`OpImage` вместо `OpFMul`) — искать в своём коде бесполезно.
Числа брать только из `spirv-as`/`spirv.core.grammar.json`.

### 2.2 `OpVariable` без начального значения

`spirv.rs` — `global()` и `variable()`: если `init == 0`, операнд
**не пишем**. Иначе ноль читается как «ссылка на id 0» → `Id is 0`.

### 2.3 Раздельные разделы модуля

- Добавлен `Module.variables: Vec<u32>` — `OpVariable` не пишется в раздел
  типов «по месту вызова» (ссылается вперёд на свой тип).
- Добавлен `Module.imports: Vec<u32>` + `glsl_import()` —
  `OpExtInstImport "GLSL.std.450"`.

Порядок разделов в `finish()`:

```
магия/версия
OpCapability
OpExtInstImport        ← до модели памяти
OpMemoryModel
OpEntryPoint
OpExecutionMode
типы и константы
OpDecorate / OpMemberDecorate
OpVariable
функции
```

### 2.4 `OpEntryPoint`: имя — байты, а не слово

`write_entry_point()`: имя пишется как байты с нулём и выравниванием
до 4 байт. Если упаковать строку в одно `u32` — операнды разъезжаются,
валидатор видит `Id is 0`.

### 2.5 `OpExtInst` — двойной id

Было:

```rust
let mut ops = vec![which, id];          // id дублировался
self.result(OP_EXT_INST, ty, id, &ops)
```

Стало:

```rust
let set = self.glsl_import;
let mut ops = vec![set, which];
ops.extend_from_slice(args);
```

### 2.6 `load_idx` / `store_idx` писались через `OpLoad`

`OP_LOAD_STORAGE = 61` — это `OpLoad` с 2 операндами, а передавались 3.
Переписано на явный `OpAccessChain` + `OpLoad`:

```rust
pub fn load_idx(&mut self, elem_ptr: u32, ty: u32, arr: u32, idx: u32) -> u32 {
    let addr = self.access(elem_ptr, arr, idx);
    self.load(ty, addr)
}
```

В `Ctx` добавлено поле `u32_ptr: u32` (`m.t_ptr(SC_STORAGE, u32ty)`).

### 2.7 Класс хранения `StorageBuffer` → `Uniform`

`terrain_shader.rs:24`: `SC_STORAGE = 12` → **`2`**.
`StorageBuffer` (12) появился только в SPIR-V 1.3, модуль пишется в 1.0.
Для SSBO в 1.0 используется `Uniform`.

### 2.8 Возможность `Addresses` → `Shader`

`terrain_shader.rs:117`: `m.capability(4)` → **`m.capability(1)`**.
4 — это `Addresses`, для compute нужна `Shader` (1).

---

## 3. Где сейчас ошибка

```
error: line 348: MemberDecorate is in an invalid layout section
  OpMemberDecorate %_struct_6 0 Offset 0
```

Строка 348 — это первая из четырёх `OpMemberDecorate %6 N Offset …`
для `in_struct` (4 поля `i32`). До неё — 347 инструкций констант.

Проверено: байты инструкции верные (`op=72, wc=5, ops=[6,0,35,0]`),
структура `%6` объявлена (`OpTypeStruct 6 [3,3,3,3]`), `OpDecorate %6 Block`
присутствует. Раздел аннотаций стоит правильно — до и после
`OpVariable` пробовал, ошибка не меняется.

**Наиболее вероятная причина** — пункт 1: декорация `ArrayStride` на
вложенном `OpTypeArray` (`mask_arr`) ломает разбор раздела аннотаций,
и валидатор «съезжает» на следующую инструкцию. Убрать строку 141
и перепроверить.

Если не поможет — следующая гипотеза: `out_struct` содержит
`OpTypeArray` фиксированной длины внутри `Block`-структуры, а Vulkan
требует, чтобы такие массивы были `OpTypeRuntimeArray` либо имели
`ArrayStride` на самом типе массива (тогда `mask_arr` надо декорировать
**до** структуры, а не после). Порядок в `Ctx::new`: декорации структур
идут на строках 130–145, а `m.decorate(mask_arr, …)` — на 141, то есть
до объявления `t_array`? Нет, `mask_arr` объявлен на 126 — раньше.

---

## 4. Как проверять

```powershell
cd C:\Users\VIP KAZAX\Documents\deepseek-harness\default-workspace\rustcraft
.\spvcheck.ps1
```

Скрипт собирает `rustcraft-pc --release`, гоняет с `RUSTCRAFT_SPV_DEBUG=1`,
вызывает `C:\VulkanSDK\1.4.363.1\Bin\spirv-val.exe --target-env vulkan1.1 full.spv`
и при ошибке печатает 8 инструкций вокруг указанной строки.

Полная сверенная таблица опкодов — в `SPIRV-OPCODES.md` рядом.

---

## 5. Чем читать дамп

`dis2.ps1` **сам содержит ошибку**: строка 27

```powershell
$names[72] = 'OpDecorate'; $names[73] = 'OpMemberDecorate'
```

должно быть `$names[72] = 'OpMemberDecorate'` и `$names[73] = ''`.
Из-за этого в дампе `OpMemberDecorate` печатается как `OpDecorate`,
и настоящая ошибка читается неправильно.

---

## 6. Минимальный пробник для отладки

Писать шейдер целиком и ждать 179 тысяч инструкций — медленно.
Собирать минимальный `.asm` и проверять гипотезу отдельно:

```powershell
$asm = @"
OpCapability Shader
OpMemoryModel Logical GLSL450
OpEntryPoint GLCompute %main "main"
OpExecutionMode %main LocalSize 1 1 1
OpDecorate %s Block
OpMemberDecorate %s 0 Offset 0
%void = OpTypeVoid
%fn = OpTypeFunction %void
%u32 = OpTypeInt 32 0
%s = OpTypeStruct %u32
%p = OpTypePointer Uniform %s
%v = OpVariable %p Uniform
%main = OpFunction %void None %fn
%l = OpLabel
OpReturn
OpFunctionEnd
"@
Set-Content 'probe.asm' $asm -NoNewline
spirv-as --target-env spv1.0 probe.asm -o probe.spv
spirv-val --target-env spv1.0 probe.spv
```
