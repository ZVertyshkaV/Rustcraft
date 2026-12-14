# Таблица опкодов SPIR-V — сверено экспериментально

## Откуда эти числа

Все номера получены не по памяти, а через `spirv-as`:

1. Пишем `probe.asm` с нужной инструкцией (`OpFMul`, `OpConvertFToS`, …).
2. `spirv-as --target-env spv1.0 probe.asm -o probe.spv`.
3. Читаем слова файла: `op = word & 0xFFFF`, `wc = word >> 16`.

Ошибка на единицу в номере даёт ложную диагностику: валидатор говорит
«Invalid instruction OpImage», хотя в коде написан `OpFMul`. Поэтому
числа надо брать только отсюда или из `spirv.core.grammar.json`.

---

## Арифметика с плавающей точкой

| Инструкция | Номер | Операнды |
|---|---|---|
| `OpFNegate` | 127 | `тип, id, операнд` |
| `OpFAdd` | **129** | `тип, id, a, b` |
| `OpFSub` | **131** | `тип, id, a, b` |
| `OpFMul` | **133** | `тип, id, a, b` |
| `OpFDiv` | **136** | `тип, id, a, b` |
| `OpVectorTimesScalar` | **142** | `тип, id, вектор, скаляр` |
| `OpMatrixTimesVector` | **143** | `тип, id, матрица, вектор` |

## Целочисленная арифметика

| Инструкция | Номер | Операнды |
|---|---|---|
| `OpIAdd` | **128** | `тип, id, a, b` |
| `OpISub` | **130** | `тип, id, a, b` |
| `OpIMul` | **132** | `тип, id, a, b` |
| `OpUDiv` | **134** | `тип, id, a, b` |
| `OpUMod` | 137 | `тип, id, a, b` |
| `OpSRem` | 139 | `тип, id, a, b` |

## Побитовые

| Инструкция | Номер | Операнды |
|---|---|---|
| `OpShiftRightLogical` | 194 | `тип, id, a, b` |
| `OpShiftRightArithmetic` | **195** | `тип, id, a, b` |
| `OpShiftLeftLogical` | 196 | `тип, id, a, b` |
| `OpBitwiseOr` | 197 | `тип, id, a, b` |
| `OpBitwiseXor` | 198 | `тип, id, a, b` |
| `OpBitwiseAnd` | 199 | `тип, id, a, b` |
| `OpNot` | 200 | `тип, id, операнд` |

## Сравнения

| Инструкция | Номер | Операнды |
|---|---|---|
| `OpIEqual` | **170** | `тип, id, a, b` |
| `OpINotEqual` | **171** | `тип, id, a, b` |
| `OpUGreaterThan` | 172 | `тип, id, a, b` |
| `OpSGreaterThan` | **173** | `тип, id, a, b` |
| `OpUGreaterThanEqual` | 174 | `тип, id, a, b` |
| `OpSGreaterThanEqual` | 175 | `тип, id, a, b` |
| `OpULessThan` | **176** | `тип, id, a, b` |
| `OpSLessThan` | **177** | `тип, id, a, b` |
| `OpULessThanEqual` | 178 | `тип, id, a, b` |
| `OpSLessThanEqual` | 179 | `тип, id, a, b` |
| `OpFOrdEqual` | 180 | `тип, id, a, b` |
| `OpFOrdLessThan` | **184** | `тип, id, a, b` |
| `OpFOrdGreaterThan` | **186** | `тип, id, a, b` |
| `OpFOrdLessThanEqual` | 188 | `тип, id, a, b` |
| `OpFOrdGreaterThanEqual` | 190 | `тип, id, a, b` |

## Конверсии

| Инструкция | Номер | Операнды |
|---|---|---|
| `OpConvertFToU` | **109** | `тип, id, значение` |
| `OpConvertFToS` | **110** | `тип, id, значение` |
| `OpConvertSToF` | **111** | `тип, id, значение` |
| `OpConvertUToF` | **112** | `тип, id, значение` |
| `OpBitcast` | 124 | `тип, id, значение` |

## Композитные значения

| Инструкция | Номер | Операнды |
|---|---|---|
| `OpCompositeConstruct` | 80 | `тип, id, части...` |
| `OpCompositeExtract` | 81 | `тип, id, объект, индексы...` |
| `OpCompositeInsert` | 82 | `тип, id, объект, композит, индексы...` |
| `OpVectorExtractDynamic` | 77 | `тип, id, вектор, индекс` |
| `OpVectorShuffle` | 79 | `тип, id, в1, в2, компоненты...` |

## Память и указатели

| Инструкция | Номер | Операнды |
|---|---|---|
| `OpLoad` | 61 | `тип, id, указатель` |
| `OpStore` | 62 | `указатель, значение` |
| `OpAccessChain` | 65 | `тип, id, база, индексы...` |
| `OpInBoundsAccessChain` | 66 | `тип, id, база, индексы...` |
| `OpArrayLength` | 68 | `тип, id, структура, член` |
| `OpCopyMemory` | 63 | `цель, источник` |

## Модуль и типы

| Инструкция | Номер | Операнды |
|---|---|---|
| `OpExtInstImport` | **11** | `id, "имя"` |
| `OpExtInst` | **12** | `тип, id, набор, инструкция, аргументы...` |
| `OpEntryPoint` | 15 | `модель, функция, "имя", интерфейс...` |
| `OpExecutionMode` | 16 | `функция, режим, литералы...` |
| `OpCapability` | 17 | `возможность` |
| `OpMemoryModel` | 14 | `модель, модель` |
| `OpTypeVoid` | 19 | `id` |
| `OpTypeBool` | 20 | `id` |
| `OpTypeInt` | 21 | `id, разрядность, знаковость` |
| `OpTypeFloat` | 22 | `id, разрядность` |
| `OpTypeVector` | 23 | `id, компонентный тип, количество` |
| `OpTypeMatrix` | 24 | `id, тип столбца, столбцов` |
| `OpTypeImage` | 25 | `id, ...` |
| `OpTypeArray` | 28 | `id, тип элемента, длина` |
| `OpTypeRuntimeArray` | 29 | `id, тип элемента` |
| `OpTypeStruct` | 30 | `id, типы членов...` |
| `OpTypePointer` | 32 | `id, класс хранения, тип` |
| `OpTypeFunction` | 33 | `id, возврат, параметры...` |
| `OpConstant` | 43 | `тип, id, значение` |
| `OpConstantTrue` | 41 | `тип, id` |
| `OpConstantFalse` | 42 | `тип, id` |
| `OpConstantComposite` | 44 | `тип, id, составляющие...` |

## Декорации

| Инструкция | Номер | Операнды |
|---|---|---|
| `OpDecorate` | **71** | `цель, декорация, значения...` |
| `OpMemberDecorate` | **72** | `структура, член, декорация, значения...` |

Номера декораций:

| Декорация | Номер |
|---|---|
| `Block` | 2 |
| `RowMajor` | 4 |
| `ArrayStride` | **6** |
| `BuiltIn` | 11 |
| `Location` | 30 |
| `Binding` | 33 |
| `DescriptorSet` | 34 |
| `Offset` | 35 |

## Функции и управление потоком

| Инструкция | Номер | Операнды |
|---|---|---|
| `OpFunction` | 54 | `тип возврата, id, управление, тип функции` |
| `OpFunctionParameter` | 55 | `тип, id` |
| `OpFunctionEnd` | 56 | — |
| `OpFunctionCall` | 57 | `тип, id, функция, аргументы...` |
| `OpVariable` | 59 | `тип, id, класс [, начальное значение]` |
| `OpLabel` | 248 | `id` |
| `OpBranch` | 249 | `метка` |
| `OpBranchConditional` | 250 | `условие, истинная, ложная` |
| `OpSwitch` | 251 | `селектор, значение по умолчанию, пары...` |
| `OpKill` | 252 | — |
| `OpReturn` | 253 | — |
| `OpReturnValue` | 254 | `значение` |
| `OpUnreachable` | 255 | — |
| `OpSelectionMerge` | 247 | `метка слияния, флаги` |
| `OpLoopMerge` | 246 | `метка слияния, метка продолжения, флаги` |
| `OpPhi` | 245 | `тип, id, значения и метки...` |
| `OpControlBarrier` | 224 | `исполнение, память, память` |

## Классы хранения

| Класс | Номер |
|---|---|
| `UniformConstant` | 0 |
| `Input` | 1 |
| `Uniform` | 2 |
| `Output` | 3 |
| `Workgroup` | 4 |
| `CrossWorkgroup` | 5 |
| `Private` | 6 |
| `Function` | 7 |
| `Generic` | 8 |
| `PushConstant` | 9 |
| `AtomicCounter` | 10 |
| `Image` | 11 |
| `StorageBuffer` | 12 |

---

## Пять ловушек, на которых я потерял время

1. **Номер опкода на единицу мимо** — валидатор говорит про *другую*
   инструкцию (`OpImage` вместо `OpFMul`), и искать ошибку в своём коде
   бесполезно. Числа берём только из эксперимента.

2. **`OpEntryPoint`: имя — это байты, а не слово.** Пишется как
   `модель, функция, байты имени (4 байта на слово, с нулём), интерфейс...`.
   Если упаковать строку в одно слово `u32` — валидатор ругается на
   `Id is 0`, потому что операнды разъезжаются.

3. **`OpVariable` без начального значения.** Операнд `init`
   необязателен: если значения нет — его **не пишем**. Запись `0`
   читается как «ссылка на id 0» → `Id is 0`.

4. **`ArrayStride` — декорация типа массива**, не члена структуры.
   На члене она превращает номер декорации в «второе определение id» →
   `Id 6 is defined more than once`.

5. **Порядок разделов модуля**:
   `возможности → модель памяти → точка входа → режимы выполнения →
   импорты → типы и константы → переменные → декорации → функции`.
   `OpVariable` нельзя писать в раздел типов «по месту вызова»: она
   ссылается вперёд на свой тип.

---

## Как проверить свой модуль

```powershell
# сборка + валидация + показ места ошибки
.\spvcheck.ps1

# только валидация готового файла
spirv-val --target-env vulkan1.1 full.spv

# прочитать инструкции N..M с именами
.\dis2.ps1 -Path full.spv -From 370 -To 400
```
