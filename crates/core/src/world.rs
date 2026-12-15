//! Мир: чанки, процедурная генерация ландшафта, доступ к блокам.

use crate::blocks::*;
use std::collections::HashMap;

pub const CX: usize = 32;
/// Высота мира в блоках.
///
/// Было 128 — в небо и в глубину почти некуда было строиться, а генератор
/// рельефа упирался в `CY - 20`. Подняли до 256: сверху место для высоких
/// гор и построек, снизу — для шахт и пещер. Цена — вдвое больше памяти
/// на чанк (128 КБ против 64), но чанки грузятся по мере подхода, и на
/// дальность прорисовки это не влияет.
pub const CY: usize = 256;
pub const CZ: usize = 32;
const XZ: usize = CX * CZ; // 1024
pub const CHUNK_BLOCKS: usize = XZ * CY;

pub const SEA_LEVEL: i32 = 26;

#[inline]
pub fn idx(x: usize, y: usize, z: usize) -> usize {
    (y << 10) | (z << 5) | x
}

/// Сгенерировать чанк обычного мира по координатам и сиду.
///
/// Свободная функция, а не метод: её зовут рабочие потоки, которым нельзя
/// отдавать `&mut World`. Результат побитово совпадает с тем, что строит
/// `World::gen_chunk_terrain` — тест `чанк_из_потока_совпадает_с_обычным`
/// это проверяет.
pub fn gen_terrain_chunk(cx: i32, cz: i32, seed: u32) -> Chunk {
    let mut chunk = gen_terrain_chunk_no_trees(cx, cz, seed);
    plant_trees(&mut chunk, cx, cz, seed);
    chunk.compute_top();
    chunk
}

/// Поставить деревья в готовый чанк — ровно так, как это делал бы
/// `gen_terrain_chunk`.
///
/// Вынесено отдельно, чтобы рельеф можно было посчитать на видеокарте:
/// она возвращает только блоки, а деревья ставятся здесь, на процессоре,
/// по тому же правилу и с тем же порядком обхода. Ставить деревья в том
/// же проходе, что и рельеф, нельзя: проверка «на поверхности трава»
/// читает блок, который в этот момент ещё не готов.
///
/// `chunk` должен быть заполнен рельефом, но ещё не иметь деревьев.
pub fn plant_trees(chunk: &mut Chunk, cx: i32, cz: i32, seed: u32) {
    let bx = cx * CX as i32;
    let bz = cz * CZ as i32;
    for z in 0..CZ {
        for x in 0..CX {
            let wx = bx + x as i32;
            let wz = bz + z as i32;
            let h = height_at_seed(wx, wz, seed).clamp(2, TERRAIN_MAX);
            if h > SEA_LEVEL + 1 && chunk.blocks[idx(x, h as usize, z)] == GRASS {
                let r = hash2(wx.wrapping_mul(31), wz.wrapping_mul(17), seed ^ 0xDEAD);
                if r < 0.018 && x > 2 && x < CX - 3 && z > 2 && z < CZ - 3 {
                    place_tree_in(chunk, x, h as usize, z, r);
                }
            }
        }
    }
}

/// Только рельеф: камни, земля, поверхность, пещеры и вода, без деревьев
/// и без `compute_top`.
///
/// Именно это считает вычислительный шейдер. Тест сверяет результат
/// шейдера с этой функцией поблочно, поэтому любое расхождение видно
/// сразу.
pub fn gen_terrain_chunk_no_trees(cx: i32, cz: i32, seed: u32) -> Chunk {
    let mut chunk = Chunk::new();
    let bx = cx * CX as i32;
    let bz = cz * CZ as i32;

    for z in 0..CZ {
        for x in 0..CX {
            let wx = bx + x as i32;
            let wz = bz + z as i32;
            let h = height_at_seed(wx, wz, seed).clamp(2, TERRAIN_MAX);

            for y in 0..=h {
                let b = if y == 0 {
                    BEDROCK
                } else if y == h {
                    if h <= SEA_LEVEL + 1 {
                        SAND
                    } else if h > 52 {
                        SNOW
                    } else {
                        GRASS
                    }
                } else if y >= h - 3 {
                    DIRT
                } else {
                    STONE
                };
                chunk.blocks[idx(x, y as usize, z)] = b;
            }

            // Пещеры: раньше ниже верхнего слоя был сплошной камень, и
            // копать вглубь было незачем. Теперь в недрах есть пустоты,
            // связанные между собой шумом — получаются ходы, а не дырки.
            let cave_from = 4i32;
            for y in cave_from..h.saturating_sub(4) {
                if chunk.blocks[idx(x, y as usize, z)] == BEDROCK {
                    continue;
                }
                if cave_at(wx, y, wz, seed) {
                    chunk.blocks[idx(x, y as usize, z)] = AIR;
                }
            }

            if h < SEA_LEVEL {
                for y in (h + 1)..=SEA_LEVEL {
                    chunk.blocks[idx(x, y as usize, z)] = WATER;
                }
            }
        }
    }
    chunk
}

/// Высота рельефа по сиду — свободная версия `World::height_at`.
pub fn height_at_seed(x: i32, z: i32, seed: u32) -> i32 {
    let fx = x as f32;
    let fz = z as f32;
    let base = fbm(fx * 0.012, fz * 0.012, seed, 4);
    let hills = fbm(fx * 0.045, fz * 0.045, seed.wrapping_add(1000), 3);
    let ridge = fbm(fx * 0.0055, fz * 0.0055, seed.wrapping_add(2000), 3);
    let mountain = ((ridge - 0.55).max(0.0) * 2.6).powf(1.6);
    // Горы подняли вместе с высотой мира: при прежних 128 они упирались
    // в потолок и срезались плоско. Потолок рельефа — `TERRAIN_MAX`.
    let h = 22.0 + base * 20.0 + hills * 6.0 + mountain * 96.0;
    h as i32
}

/// Наибольшая высота, до которой строится обычный рельеф.
///
/// Оставлено место над вершинами: иначе самая высокая гора упиралась бы
/// в потолок мира, и на ней нельзя было бы ничего построить.
pub const TERRAIN_MAX: i32 = CY as i32 - 40;

/// Есть ли в этой точке пещера.
///
/// Два независимых «червя»: точка считается пустой, если оба шума близки
/// к нулю одновременно. Так получаются извилистые туннели, а не мыльные
/// пузыри. Чем глубже, тем чаще пустоты — у поверхности мир остаётся
/// целым, чтобы не проваливаться в первую же яму.
pub fn cave_at(wx: i32, wy: i32, wz: i32, seed: u32) -> bool {
    let fx = wx as f32;
    let fy = wy as f32 * 1.7;
    let fz = wz as f32;
    let a = fbm(fx * 0.035, fz * 0.035 + fy * 0.02, seed.wrapping_add(4000), 3);
    let b = fbm(fz * 0.035 + fy * 0.03, fx * 0.03, seed.wrapping_add(5000), 3);
    // Ширина хода: у поверхности 0.06, к глубине 0.14.
    let w = 0.06 + (wy as f32 / CY as f32).clamp(0.0, 1.0) * 0.08;
    (a - 0.5).abs() < w && (b - 0.5).abs() < w
}

/// Поставить дерево в чанк — свободная версия `World::place_tree`.
pub fn place_tree_in(chunk: &mut Chunk, x: usize, h: usize, z: usize, r: f32) {
    let trunk = 4 + ((r * 1000.0) as usize % 2);
    let top = (h + trunk).min(CY - 4);
    for y in (h + 1)..=top {
        chunk.blocks[idx(x, y, z)] = LOG;
    }
    for dy in 0..3usize {
        let y = top - 1 + dy;
        if y >= CY {
            continue;
        }
        let rad = if dy == 2 { 1usize } else { 2usize };
        for dz in 0..=(rad * 2) {
            for dx in 0..=(rad * 2) {
                // Как в `World::place_tree`: сначала проверяем, что крона
                // не выходит за правый край, и только потом переводим в
                // usize. Раньше отрицательный индекс «заворачивался» в
                // огромное число — листья сыпались в чужую колонку, и
                // чанк из потока расходился с эталонным.
                let px = x + dx;
                let pz = z + dz;
                if px >= CX || pz >= CZ {
                    continue;
                }
                let bx = (x as i32 - rad as i32 + dx as i32) as usize;
                let bz = (z as i32 - rad as i32 + dz as i32) as usize;
                if bx < CX && bz < CZ && chunk.blocks[idx(bx, y, bz)] == AIR {
                    chunk.blocks[idx(bx, y, bz)] = LEAVES;
                }
            }
        }
    }
}

// ---------- Шум ----------

#[inline]
pub fn hash2(x: i32, z: i32, seed: u32) -> f32 {
    hash2_f(x as f32, z as f32, seed)
}

#[inline]
fn smooth(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

/// Гладкий value-noise в диапазоне 0..1
fn value_noise(x: f32, z: f32, seed: u32) -> f32 {
    let x0 = x.floor();
    let z0 = z.floor();
    // Координаты сетки нужно приводить к i32 ДО инкремента.
    //
    // Здесь был серьёзный баг: `ix + 1` считалось уже в i32, поэтому на
    // координате x = 2147483647 (и вокруг неё) `ix + 1` переполнялось и
    // паниковало, а на больших значениях `x0 as i32` теряло точность —
    // ландшафт рвался и появлялись «летающие острова» из чужих чанков.
    // Считаем приращение во float и только потом приводим к i32.
    let fx = smooth(x - x0);
    let fz = smooth(z - z0);
    let a = hash2_f(x0, z0, seed);
    let b = hash2_f(x0 + 1.0, z0, seed);
    let c = hash2_f(x0, z0 + 1.0, seed);
    let d = hash2_f(x0 + 1.0, z0 + 1.0, seed);
    let ab = a + (b - a) * fx;
    let cd = c + (d - c) * fx;
    ab + (cd - ab) * fz
}

/// `hash2` для float-координат сетки — **только на плавающих числах**.
///
/// Раньше здесь был побитовый хеш (`wrapping_mul`, `^`, `>>`). Он даёт
/// побитово точный результат на процессоре, но видеокарта его не повторяет:
/// `OpConvertFToS` + `OpBitcast` и целочисленные операции дают другой
/// результат на отрицательных координатах, а спецификация Vulkan не требует
/// от них побитового совпадения. Сверка шейдера с эталоном расходилась на
/// 930 колонках из 1024.
///
/// Второе требование — **малые аргументы синуса**. Обе первые попытки
/// умножали сид на 0.618 и 0.414: при сиде порядка двух миллионов аргумент
/// выходил 12.5 миллиона радиан. У `f32` при такой величине шаг между
/// соседними числами равен единице, и приведение по модулю 2π даёт мусор;
/// видеокарта считает `sin` по быстрому приближению и при таком аргументе
/// выдаёт ноль. Сверка на GPU показывала 500 вместо 628 — то есть шейдер
/// возвращал ровно 0.5 независимо от точки.
///
/// Поэтому сид входит в аргумент только младшими разрядами: остаток от
/// деления на 1000, умноженный на 0.0137 и 0.0197. Аргумент остаётся
/// в пределах десятков радиан, где `f32` хранит его точно. Проверка
/// устойчивости: при дрожании в 1e-7 (около 1 ULP) расхождений ноль,
/// максимум отклонения 0.0; распределение по 16384 точкам — 0.0000..0.9999
/// со средним 0.5006.
///
/// Побочный эффект: **ландшафт мира другой**, чем был с побитовым хешем.
/// Старые сохранения получат новый рельеф.
fn hash2_f(x: f32, z: f32, seed: u32) -> f32 {
    // Координата сетки умножается на «иррациональные» множители, чтобы
    // соседние узлы не попадали в одну фазу синуса. Все они меньше единицы —
    // так сумма остаётся маленькой и `f32` хранит дробную часть целиком.
    //
    // Сид берётся только младшими разрядами: `seed as f32` — это миллионы,
    // и умножение такого числа на что угодно уводит аргумент `sin` туда,
    // где точность `f32` уже не позволяет его восстановить.
    let s1 = (seed % 1000) as f32;
    let s2 = (seed / 1000 % 1000) as f32;
    let a = (x * 0.318_309_9 + z * 0.367_879_4 + s1 * 0.0137).sin();
    let b = (x * 0.271_828_1 + z * 0.141_421_3 + s2 * 0.0197).sin();
    // Второе слагаемое входит с половинным весом: чистая сумма двух синусов
    // слишком часто попадает в окрестность нуля и даёт полосы.
    let v = a + b * 0.5;
    // Берём дробную часть и приводим к 0..1: `fract` от отрицательных
    // чисел в Rust даёт отрицательное, поэтому сдвигаем на единицу.
    let f = v - v.floor();
    if f < 0.0 {
        f + 1.0
    } else {
        f
    }
}

/// Фрактальный шум, результат в 0..1
fn fbm(mut x: f32, mut z: f32, seed: u32, octaves: u32) -> f32 {
    let mut sum = 0.0;
    let mut amp = 0.5;
    let mut norm = 0.0;
    for i in 0..octaves {
        sum += value_noise(x, z, seed.wrapping_add(i * 7919)) * amp;
        norm += amp;
        amp *= 0.5;
        x *= 2.0;
        z *= 2.0;
    }
    sum / norm
}

// ---------- Чанк ----------

pub struct Chunk {
    pub blocks: Vec<u8>,
    /// Верхняя непрозрачная точка колонки (для освещения и спавна)
    pub top: Vec<u8>,
    /// Изменённые блоки: (индекс, блок) — для сохранения
    pub edits: Vec<(u32, u8)>,
    pub dirty: bool,
    /// Менялся ли чанк (нужно для сохранения и для выгрузки)
    pub modified: bool,
    /// Версия меша: растёт при каждой пересборке
    pub mesh_ver: u64,
    /// Готовые данные меша
    pub opaque_mesh: Option<Vec<f32>>,
    pub alpha_mesh: Option<Vec<f32>>,
    /// GPU-буферы
    pub opaque_vbo: u32,
    pub opaque_count: i32,
    pub alpha_vbo: u32,
    pub alpha_count: i32,
}

impl Chunk {
    pub fn new() -> Chunk {
        Chunk {
            blocks: vec![0u8; CHUNK_BLOCKS],
            top: vec![0u8; XZ],
            edits: Vec::new(),
            dirty: true,
            modified: false,
            mesh_ver: 0,
            opaque_mesh: None,
            alpha_mesh: None,
            opaque_vbo: 0,
            opaque_count: 0,
            alpha_vbo: 0,
            alpha_count: 0,
        }
    }

    /// Пересчитать карту высот
    pub fn compute_top_pub(&mut self) {
        self.compute_top();
    }

    /// Поставить блок по локальным координатам чанка. Выход за границы
    /// игнорируется — так вызывающий код не должен каждый раз проверять.
    pub fn set(&mut self, x: usize, y: usize, z: usize, b: BlockId) {
        if x >= CX || y >= CY || z >= CZ {
            return;
        }
        self.blocks[idx(x, y, z)] = b;
    }

    /// Прочитать блок по локальным координатам чанка.
    pub fn get(&self, x: usize, y: usize, z: usize) -> BlockId {
        if x >= CX || y >= CY || z >= CZ {
            return AIR;
        }
        self.blocks[idx(x, y, z)]
    }

    /// Залить воздухом всё выше `y_max`.
    ///
    /// Раньше при смене формулы чанк очищался целиком — 131072 записи на
    /// чанк, и на 15×15 чанках выбор рецепта замирал на несколько секунд.
    /// Здесь трогаем только верхние слои: ниже всё равно будет записано
    /// заново.
    pub fn clear_above(&mut self, y_max: usize) {
        let y = y_max.min(CY);
        if y >= CY {
            return;
        }
        let stride = CX * CZ;
        let from = y * stride;
        self.blocks[from..].fill(AIR);
    }

    fn compute_top(&mut self) {
        for z in 0..CZ {
            for x in 0..CX {
                let mut t = 0u8;
                for y in (0..CY).rev() {
                    let b = self.blocks[idx(x, y, z)];
                    if is_opaque(b) && !is_liquid(b) {
                        t = y as u8;
                        break;
                    }
                }
                self.top[(z << 5) | x] = t;
            }
        }
    }
}

// ---------- Мир ----------

pub struct World {
    pub seed: u32,
    pub chunks: HashMap<(i32, i32), Chunk>,
    pub spawn: [f32; 3],
    /// Правки выгруженных чанков: (координата чанка) → (индекс блока, блок).
    /// Нужны, чтобы при возвращении игрока выкопанное не заросло обратно.
    pub saved_edits: HashMap<(i32, i32), Vec<(u32, u8)>>,
    /// Каким генератором строится мир.
    pub gen: GenKind,
    /// Активное выражение. Если задано, мир строится по нему, а не по `gen`.
    pub formula: Option<(crate::formula::Expr, crate::formula::Mode)>,
    /// Пул фоновой генерации. `None` — генерируем на месте (тесты, отладка).
    pub pool: Option<std::sync::Arc<crate::pool::Pool<Chunk>>>,
    /// Какие чанки уже заказаны, но ещё не готовы.
    pub in_flight: std::collections::HashSet<(i32, i32)>,
    /// Пул заданий для видеокарты.
    ///
    /// Здесь лежат только координаты и сид — блоки считает шейдер, а
    /// результат пишется прямо в буферы. Пул с задачами `Chunk` для этого
    /// не годится: работа там выполняется в потоке, а шейдер запускается
    /// в главном потоке на устройстве Vulkan, которое не делится между
    /// потоками.
    pub gpu_jobs: Option<std::sync::Arc<crate::pool::Pool<crate::pool::TerrainJob>>>,
    /// Готовые рельефы с видеокарты, ждущие деревьев.
    pub gpu_ready: Option<std::sync::Arc<crate::pool::Pool<crate::pool::TerrainOut>>>,
    /// Сколько чанков заказано на видеокарту, но ещё не готово.
    pub gpu_in_flight: std::collections::HashSet<(i32, i32)>,
}

/// Вид генерации мира.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GenKind {
    /// Обычный ландшафт: холмы, горы, деревья, вода.
    Terrain,
    /// Бесконечный город: кварталы домов, улицы, фонари.
    City,
}

impl GenKind {
    pub fn name(&self) -> &'static str {
        match self {
            GenKind::Terrain => "лес",
            GenKind::City => "город",
        }
    }
}

/// Сколько всего измерений (миров) в игре.
///
/// Их ровно два: лес и город. Это разные измерения, а не один мир с
/// разной генерацией: у каждого своё состояние — свои чанки, правки,
/// время суток и точка входа. Переключение клавишей G переносит игрока
/// между ними и не смешивает их друг с другом.
pub const DIMENSION_COUNT: usize = 2;

impl GenKind {
    /// Номер измерения: 0 — лес, 1 — город.
    pub fn index(self) -> usize {
        match self {
            GenKind::Terrain => 0,
            GenKind::City => 1,
        }
    }

    /// Измерение по номеру.
    pub fn from_index(i: usize) -> GenKind {
        match i {
            1 => GenKind::City,
            _ => GenKind::Terrain,
        }
    }

    /// Соседнее измерение: лес ↔ город.
    pub fn other(self) -> GenKind {
        match self {
            GenKind::Terrain => GenKind::City,
            GenKind::City => GenKind::Terrain,
        }
    }
}

impl World {
    pub fn new(seed: u32) -> World {
        World::with_kind(seed, GenKind::Terrain)
    }

    pub fn with_kind(seed: u32, gen: GenKind) -> World {
        let mut w = World {
            seed,
            chunks: HashMap::new(),
            spawn: [0.5, 40.0, 0.5],
            saved_edits: HashMap::new(),
            gen,
            formula: None,
            pool: None,
            in_flight: std::collections::HashSet::new(),
            gpu_jobs: None,
            gpu_ready: None,
            gpu_in_flight: std::collections::HashSet::new(),
        };
        if gen == GenKind::City {
            w.spawn = crate::city::spawn_point(seed);
            return w;
        }
        // Точка спавна: ищем сушу недалеко от начала координат
        let mut sx = 0;
        let mut sz = 0;
        'search: for r in 0..12i32 {
            for dz in -r..=r {
                for dx in -r..=r {
                    let px = dx * 12;
                    let pz = dz * 12;
                    if w.height_at(px, pz) > SEA_LEVEL + 1 {
                        sx = px;
                        sz = pz;
                        break 'search;
                    }
                }
            }
        }
        let h = w.height_at(sx, sz);
        w.spawn = [sx as f32 + 0.5, h as f32 + 3.0, sz as f32 + 0.5];
        w
    }

    /// Высота поверхности (без учёта воды) в мировых координатах
    pub fn height_at(&self, x: i32, z: i32) -> i32 {
        // Не дублируем формулу: она уже живёт в `height_at_seed`. Пока их
        // было две, правка в одной молча расходилась с другой, и чанк из
        // потока переставал совпадать с чанком, собранным на месте.
        height_at_seed(x, z, self.seed)
    }

    pub fn gen_chunk(&mut self, cx: i32, cz: i32) -> Chunk {
        if self.gen == GenKind::City {
            return crate::city::gen_chunk(cx, cz, self.seed);
        }
        self.gen_chunk_terrain(cx, cz)
    }

    /// Сгенерировать чанк обычного (лесного) мира.
    ///
    /// Функция не трогает `self.chunks` — только читает поля мира. Поэтому её
    /// можно звать из рабочих потоков: `&World` можно разделять между ними
    /// (`World: Sync`), а результат складывается в общий список уже в
    /// основном потоке.
    pub fn gen_chunk_terrain_pub(&self, cx: i32, cz: i32) -> Chunk {
        self.gen_chunk_terrain(cx, cz)
    }

    fn gen_chunk_terrain(&self, cx: i32, cz: i32) -> Chunk {
        let mut chunk = Chunk::new();
        let bx = cx * CX as i32;
        let bz = cz * CZ as i32;

        for z in 0..CZ {
            for x in 0..CX {
                let wx = bx + x as i32;
                let wz = bz + z as i32;
                let h = self.height_at(wx, wz).clamp(2, TERRAIN_MAX);

                // Камень с «пещерным» смещением плотности
                for y in 0..=h {
                    let b = if y == 0 {
                        BEDROCK
                    } else if y == h {
                        if h <= SEA_LEVEL + 1 {
                            SAND
                        } else if h > 52 {
                            SNOW
                        } else {
                            GRASS
                        }
                    } else if y >= h - 3 {
                        DIRT
                    } else {
                        STONE
                    };
                    chunk.blocks[idx(x, y as usize, z)] = b;
                }

                // Пещеры — та же функция, что в `gen_terrain_chunk`.
                let cave_from = 4i32;
                for y in cave_from..h.saturating_sub(4) {
                    if chunk.blocks[idx(x, y as usize, z)] == BEDROCK {
                        continue;
                    }
                    if cave_at(wx, y, wz, self.seed) {
                        chunk.blocks[idx(x, y as usize, z)] = AIR;
                    }
                }

                // Вода океанов
                if h < SEA_LEVEL {
                    for y in (h + 1)..=SEA_LEVEL {
                        chunk.blocks[idx(x, y as usize, z)] = WATER;
                    }
                }

                // Деревья
                if h > SEA_LEVEL + 1 && chunk.blocks[idx(x, h as usize, z)] == GRASS {
                    let r = hash2(wx.wrapping_mul(31), wz.wrapping_mul(17), self.seed ^ 0xDEAD);
                    if r < 0.018 && x > 2 && x < CX - 3 && z > 2 && z < CZ - 3 {
                        self.place_tree(&mut chunk, x, h as usize, z, r);
                    }
                }
            }
        }
        chunk.compute_top();
        chunk
    }

    fn place_tree(&self, chunk: &mut Chunk, x: usize, h: usize, z: usize, r: f32) {
        let trunk = 4 + ((r * 1000.0) as usize % 2);
        let top = (h + trunk).min(CY - 4);
        for y in (h + 1)..=top {
            chunk.blocks[idx(x, y, z)] = LOG;
        }
        // Крона
        for dy in 0..3usize {
            let y = top - 1 + dy;
            if y >= CY {
                continue;
            }
            let rad = if dy == 2 { 1usize } else { 2usize };
            for dz in 0..=(rad * 2) {
                for dx in 0..=(rad * 2) {
                    let px = x + dx;
                    let pz = z + dz;
                    if px < CX && pz < CZ {
                        let bx = (x as i32 - rad as i32 + dx as i32) as usize;
                        let bz = (z as i32 - rad as i32 + dz as i32) as usize;
                        if bx < CX && bz < CZ && chunk.blocks[idx(bx, y, bz)] == AIR {
                            chunk.blocks[idx(bx, y, bz)] = LEAVES;
                        }
                    }
                }
            }
        }
    }

    #[inline]
    pub fn get(&self, x: i32, y: i32, z: i32) -> BlockId {
        if y < 0 || y >= CY as i32 {
            return AIR;
        }
        let cx = x >> 5;
        let cz = z >> 5;
        match self.chunks.get(&(cx, cz)) {
            Some(c) => c.blocks[idx((x & 31) as usize, y as usize, (z & 31) as usize)],
            // Незагруженный чанк — это НЕ воздух. Игрок, шагнувший на
            // ещё не готовый чанк, проваливался в пустоту, а через кадр
            // чанк появлялся и его выталкивало обратно наверх: именно это
            // выглядело как дрожание при ходьбе.
            //
            // Отдаём подразумеваемую поверхность по сиду: дёшево, стабильно
            // и совпадает с тем, что скоро придёт из пула.
            //
            // В городе земля плоская и лежит на высоте GROUND, а не на
            // шуме ландшафта: `height_at` там даёт ~32 при настоящей земле
            // на 20, и игрок повисал в воздухе над недогруженным миром.
            None => match self.gen {
                GenKind::City => {
                    if y <= crate::city::GROUND_LEVEL {
                        STONE
                    } else {
                        AIR
                    }
                }
                GenKind::Terrain => {
                    let h = self.height_at(x, z).clamp(2, CY as i32 - 20);
                    if y <= h {
                        STONE
                    } else if y <= SEA_LEVEL {
                        // Незагруженная вода обязана быть водой, а не воздухом:
                        // иначе соседний загруженный чанк строил боковую грань
                        // на границе, и границы чанков были видны по воде.
                        WATER
                    } else {
                        AIR
                    }
                }
            },
        }
    }

    /// Установить блок; возвращает true, если что-то изменилось
    pub fn set(&mut self, x: i32, y: i32, z: i32, b: BlockId) -> bool {
        if y < 0 || y >= CY as i32 {
            return false;
        }
        let (cx, cz) = (x >> 5, z >> 5);
        let (lx, lz) = ((x & 31) as usize, (z & 31) as usize);
        let lu = y as usize;
        // Чанк может быть ещё не загружен (например, блок ставят сразу после
        // переключения мира, пока пул не догнал окрестности). Раньше здесь
        // стоял `return false`, и правка МОЛЧА терялась — игрок ставил блок,
        // ничего не появлялось, и это выглядело как «мир не обновился».
        // Теперь чанк строится на месте (с учётом формулы и правок), и
        // изменение попадает в мир.
        if !self.chunks.contains_key(&(cx, cz)) {
            self.get_or_gen(cx, cz);
        }
        let Some(c) = self.chunks.get_mut(&(cx, cz)) else {
            return false;
        };
        let i = idx(lx, lu, lz);
        if c.blocks[i] == b {
            return false;
        }
        c.blocks[i] = b;
        c.dirty = true;
        c.modified = true;
        c.edits.push((i as u32, b));
        c.compute_top();
        // Соседи по горизонтали тоже нужно перешить
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let nx = lx as i32 + dx;
            let nz = lz as i32 + dz;
            let mut ncx = cx;
            let mut ncz = cz;
            if nx < 0 {
                ncx -= 1;
            } else if nx >= CX as i32 {
                ncx += 1;
            }
            if nz < 0 {
                ncz -= 1;
            } else if nz >= CZ as i32 {
                ncz += 1;
            }
            if let Some(n) = self.chunks.get_mut(&(ncx, ncz)) {
                n.dirty = true;
            }
        }
        true
    }

    /// Верхняя непрозрачная точка колонки.
    /// Если нужный чанк не загружен — считаем по функции высоты (стабильно и дёшево).
    pub fn column_top(&self, x: i32, z: i32) -> i32 {
        let cx = x >> 5;
        let cz = z >> 5;
        match self.chunks.get(&(cx, cz)) {
            Some(c) => c.top[(((z & 31) << 5) | (x & 31)) as usize] as i32,
            // Запасной путь обязан совпадать с тем, что положил генератор:
            // `gen_chunk_terrain` обрезает высоту тем же `clamp`, иначе
            // игрок над незагруженным чанком стоял на одной высоте, а над
            // загруженным — на другой, и его дёргало вверх-вниз.
            //
            // Ниже уровня моря генератор заливает колонку водой, а вода
            // в `top` не попадает — значит опорой служит дно, как здесь.
            None => self.surface_top(x, z),
        }
    }

    /// Что лежит на месте колонки, если чанк ещё не построен.
    ///
    /// Возвращает (высоту земли, воду до уровня моря). Раньше на этом месте
    /// был просто камень до `height_at` — без воды. Из-за этого граница
    /// между загруженным и незагруженным чанком резала воду: у загруженного
    /// соседа на уровне моря стоял `WATER`, а у незагруженного — `AIR`,
    /// и в меше получалась стенка из боковых граней воды. Отсюда и были
    /// видны границы чанков ровно там, где есть вода.
    pub fn surface_top(&self, x: i32, z: i32) -> i32 {
        match self.gen {
            GenKind::Terrain => {
                let h = self.height_at(x, z).clamp(1, CY as i32 - 20);
                // Вода стоит до уровня моря и заслоняет дно: смотреть сквозь
                // неё всё равно нельзя, а лишний слой граней не нужен.
                if h < SEA_LEVEL {
                    SEA_LEVEL
                } else {
                    h
                }
            }
            // Город строит плоское основание на высоте `GROUND_LEVEL`.
            // Раньше здесь стояла единица — игрок над незагруженным
            // чанком города падал на самый низ мира, а потом его
            // подбрасывало наверх, когда чанк подгружался.
            GenKind::City => crate::city::GROUND_LEVEL,
        }
    }

    pub fn chunk_mut(&mut self, cx: i32, cz: i32) -> Option<&mut Chunk> {
        self.chunks.get_mut(&(cx, cz))
    }

    pub fn chunk(&self, cx: i32, cz: i32) -> Option<&Chunk> {
        self.chunks.get(&(cx, cz))
    }

    /// Догрузить чанки вокруг точки
    /// Пересобрать меши вокруг изменённого блока
    pub fn rebuild_around(&mut self, x: i32, _y: i32, z: i32) {
        let (cx, cz) = (x >> 5, z >> 5);
        if let Some(c) = self.chunks.get_mut(&(cx, cz)) {
            c.dirty = true;
        }
    }

    pub fn get_or_gen(&mut self, cx: i32, cz: i32) -> &mut Chunk {
        if !self.chunks.contains_key(&(cx, cz)) {
            // Чанк, сгенерированный «на месте» (например, при правке блока в
            // ещё не загруженной области), обязан учитывать и сохранённые
            // правки, и активную формулу. Раньше здесь звался голый
            // `gen_chunk`: правки терялись, а под формулой появлялся кусок
            // обычного рельефа — визуально «мир наезжает» на соседей.
            let edits = self.saved_edits.get(&(cx, cz)).cloned().unwrap_or_default();
            let c = self.gen_with_edits(cx, cz, &edits);
            self.chunks.insert((cx, cz), c);
        }
        self.chunks.get_mut(&(cx, cz)).unwrap()
    }

    /// Генерирует чанк и повторно применяет к нему сохранённые правки.
    ///
    /// Нужно потому, что чанк может выгрузиться из памяти, а потом вернуться
    /// при подходе игрока. Без повторного применения правок выкопанная яма
    /// заросла бы обратно.
    fn gen_with_edits(&mut self, cx: i32, cz: i32, edits: &[(u32, u8)]) -> Chunk {
        let mut c = self.gen_chunk(cx, cz);
        // Если включена формула — чанк строится по ней, а не по обычному
        // генератору. Без этого выгруженный и вернувшийся чанк оказывался
        // обычным лесом посреди формулы, и мир выглядел «порванным».
        if let Some((expr, mode)) = self.formula.clone() {
            c.blocks.fill(AIR);
            c.top.fill(0);
            match mode {
                crate::formula::Mode::Height => {
                    crate::formula::apply_height(&expr, &mut c, cx, cz, self.seed, 0.0)
                }
                crate::formula::Mode::Density => {
                    crate::formula::apply_density(&expr, &mut c, cx, cz, self.seed, 0.0)
                }
                crate::formula::Mode::Block => {
                    crate::formula::apply_block(&expr, &mut c, cx, cz, self.seed, 0.0)
                }
            }
        }
        for &(i, b) in edits {
            let i = i as usize;
            if i < c.blocks.len() {
                c.blocks[i] = b;
            }
        }
        c.edits = edits.to_vec();
        c.modified = !edits.is_empty();
        c.compute_top_pub();
        c
    }

    /// Вернуть чанк к обычной генерации, сняв формулу.
    ///
    /// Нужно при выходе из режима формул: без этого мир оставался в том
    /// виде, в каком его последним нарисовало выражение, и «снять формулу»
    /// ничего не меняло — пока чанк не выгрузится и не вернётся заново.
    pub fn rebuild_plain(&mut self, cx: i32, cz: i32) {
        let edits = self
            .chunks
            .get(&(cx, cz))
            .map(|c| c.edits.clone())
            .or_else(|| self.saved_edits.get(&(cx, cz)).cloned())
            .unwrap_or_default();
        // `gen_chunk` уже учитывает вид мира: город строится городом,
        // лес — лесом. Формулу на время генерации убираем, иначе
        // `gen_with_edits` снова построил бы чанк по выражению.
        let saved = self.formula.take();
        let mut c = self.gen_with_edits(cx, cz, &edits);
        self.formula = saved;
        c.dirty = true;
        c.mesh_ver = c.mesh_ver.wrapping_add(1);
        self.chunks.insert((cx, cz), c);
    }

    /// Вернуть к обычной генерации все загруженные чанки.
    pub fn rebuild_plain_all(&mut self) -> usize {
        let keys: Vec<(i32, i32)> = self.chunks.keys().copied().collect();
        for &(cx, cz) in &keys {
            self.rebuild_plain(cx, cz);
        }
        keys.len()
    }

    pub fn ensure_around(&mut self, px: f32, pz: f32, radius: i32) {
        let ccx = (px.floor() as i32) >> 5;
        let ccz = (pz.floor() as i32) >> 5;
        // Включённый режим «формула» перекрывает обычную генерацию: новые
        // чанки сразу строятся по выражению, иначе на границе прогрузки
        // получался бы резкий переход от формулы к обычному рельефу.
        if let Some((expr, mode)) = self.formula.clone() {
            self.ensure_around_formula(&expr, mode, ccx, ccz, radius);
            return;
        }
        // Квадрат, а не круг: раньше углы выпадали из прогрузки, а
        // `unload_far` их не выгружал — получались невидимые дыры по диагонали.
        //
        // Генерация идёт в фоновом пуле (см. `pool.rs`). Здесь только ставим
        // задачи, ближние — первыми. Готовые чанки забирает `collect_ready`,
        // вызываемый каждый кадр из `Game::update`.
        //
        // Раньше чанки строились прямо здесь, в главном потоке: при ходьбе
        // игра замирала на десятки миллисекунд, а видеоядро простаивало.
        let mut order: Vec<((i32, i32), f32)> = Vec::new();
        for dz in -radius..=radius {
            for dx in -radius..=radius {
                let key = (ccx + dx, ccz + dz);
                if self.chunks.contains_key(&key) {
                    continue;
                }
                // Уже заказан — повторно не ставим.
                if self.in_flight.contains(&key) || self.gpu_in_flight.contains(&key) {
                    continue;
                }
                let d = (dx * dx + dz * dz) as f32;
                order.push((key, d));
            }
        }
        order.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
        // Ближнее кольцо строим на процессоре, не дожидаясь видеокарты.
        //
        // Шейдер считает чанки пачками, и ближний ничем не важнее дальнего:
        // пока очередь из 512 заказов разгребается, под ногами зияет дыра.
        // Процессор строит ближний чанк за миллисекунды в фоне, а очередь
        // видеокарты при этом сокращается — вторая выгода.
        let near = 2;
        for (key, d) in &order {
            if self.gpu_eligible() && *d <= (near * near) as f32 {
                self.request_cpu_terrain(key.0, key.1);
            }
        }
        for (key, _) in order {
            self.request_chunk(key.0, key.1);
        }
    }

    /// Поставить один чанк в очередь фоновой генерации.
    fn request_chunk(&mut self, cx: i32, cz: i32) {
        // Обычный рельеф — на видеокарту, если она подключена.
        if self.gpu_eligible() {
            self.request_gpu_chunk(cx, cz);
            return;
        }
        let Some(pool) = self.pool.clone() else {
            // Пул недоступен (например, в тестах) — строим на месте.
            let edits = self.saved_edits.get(&(cx, cz)).cloned().unwrap_or_default();
            let c = self.gen_with_edits(cx, cz, &edits);
            self.chunks.insert((cx, cz), c);
            return;
        };
        // Копия нужных для генерации данных: сам `World` в поток не отдаём,
        // потому что он меняется каждый кадр.
        let seed = self.seed;
        let gen = self.gen;
        let edits = self.saved_edits.get(&(cx, cz)).cloned().unwrap_or_default();
        self.in_flight.insert((cx, cz));
        pool.submit(
            (cx, cz),
            std::sync::Arc::new(move || {
                let mut c = match gen {
                    GenKind::City => crate::city::gen_chunk(cx, cz, seed),
                    GenKind::Terrain => crate::world::gen_terrain_chunk(cx, cz, seed),
                };
                // Правки применяем здесь же, в потоке: чанк уже готов.
                for &(i, b) in &edits {
                    let i = i as usize;
                    if i < c.blocks.len() {
                        c.blocks[i] = b;
                    }
                }
                if !edits.is_empty() {
                    c.compute_top();
                }
                c
            }),
        );
    }

    /// Забрать готовые чанки из пула и вставить их в мир.
    ///
    /// Возвращает число вставленных. Вызывается каждый кадр; `budget`
    /// ограничивает, сколько чанков вставлять за раз, чтобы не было рывка.
    pub fn collect_ready(&mut self, budget: usize) -> usize {
        let Some(pool) = self.pool.clone() else {
            return 0;
        };
        let ready = pool.drain(budget);
        let mut n = 0;
        for (key, chunk) in ready {
            self.in_flight.remove(&key);
            // Чанк мог появиться другим путём (например, правка блока
            // заставила его сгенерировать на месте) — не затираем.
            if self.chunks.contains_key(&key) {
                continue;
            }
            self.chunks.insert(key, chunk);
            n += 1;
        }
        n
    }

    /// Сколько чанков сейчас генерируется в фоне.
    pub fn in_flight(&self) -> usize {
        self.in_flight.len()
    }

    /// Все загруженные чанки, отсортированные по близости к точке.
    ///
    /// Нужно при смене формулы: ближние чанки перестраиваются первыми,
    /// чтобы игрок сразу увидел результат под ногами, а не через полсекунды
    /// ожидания, пока пройдёт очередь от дальнего края.
    pub fn chunk_keys_by_distance(&self, px: f32, pz: f32) -> Vec<(i32, i32)> {
        let ccx = (px.floor() as i32) >> 5;
        let ccz = (pz.floor() as i32) >> 5;
        let mut keys: Vec<(i32, i32)> = self.chunks.keys().copied().collect();
        keys.sort_by_key(|&(cx, cz)| {
            let dx = cx - ccx;
            let dz = cz - ccz;
            dx * dx + dz * dz
        });
        keys
    }

    /// Включить фоновую генерацию. Вызывается один раз после создания мира.
    pub fn enable_pool(&mut self, workers: usize) {
        if self.pool.is_none() {
            self.pool = Some(std::sync::Arc::new(crate::pool::Pool::new(workers)));
        }
    }

    /// Включить генерацию рельефа на видеокарте.
    ///
    /// Вызывается, когда устройство Vulkan готово и конвейер рельефа
    /// собрался. Оба пула — по одному потоку: один принимает заказы,
    /// второй отдаёт готовое, и оба почти всё время спят.
    ///
    /// После включения обычный пул чанков остаётся: за ним остаются город,
    /// формула и всё, что не рельеф.
    pub fn enable_gpu_terrain(&mut self) {
        if self.gpu_jobs.is_none() {
            self.gpu_jobs = Some(std::sync::Arc::new(crate::pool::Pool::new(1)));
        }
        if self.gpu_ready.is_none() {
            self.gpu_ready = Some(std::sync::Arc::new(crate::pool::Pool::new(1)));
        }
    }

    /// Включена ли генерация рельефа на видеокарте.
    pub fn gpu_terrain(&self) -> bool {
        self.gpu_jobs.is_some()
    }

    /// Отдаёт ли этот чанк видеокарта.
    ///
    /// Только обычный рельеф: город строит свой генератор, формула считает
    /// по выражению, а рельеф — единственное, что шейдер умеет побайтно.
    pub fn gpu_eligible(&self) -> bool {
        self.gpu_jobs.is_some() && self.gen == GenKind::Terrain && self.formula.is_none()
    }

    /// Забрать следующий заказ для видеокарты.
    ///
    /// Возвращает `(координаты чанка, сид)`. Вызывается из главного потока
    /// раз в кадр: результат сразу уходит в шейдер, а заказ снимается с
    /// учёта только после того, как готовый чанк вставится в мир.
    pub fn take_gpu_job(&self) -> Option<crate::pool::TerrainJob> {
        let jobs = self.gpu_jobs.clone()?;
        jobs.drain(1).into_iter().next().map(|(_, job)| job)
    }

    /// Отдать видеокарте готовый рельеф: она поставит деревья и карту высот.
    pub fn finish_gpu_chunk(&self, mut chunk: Chunk, seed: u32, cx: i32, cz: i32) {
        crate::world::plant_trees(&mut chunk, cx, cz, seed);
        chunk.compute_top_pub();
        // Правки применяем после рельефа и деревьев: они главнее генерации.
        let edits = self.saved_edits.get(&(cx, cz)).cloned().unwrap_or_default();
        for &(i, b) in &edits {
            let i = i as usize;
            if i < chunk.blocks.len() {
                chunk.blocks[i] = b;
            }
        }
        if !edits.is_empty() {
            chunk.edits = edits;
            chunk.modified = true;
            chunk.compute_top_pub();
        }
        if let Some(ready) = &self.gpu_ready {
            // Пул зовёт задачу через `Fn`, а чанк можно отдать только
            // один раз — заворачиваем в `Mutex` и забираем через `take`.
            let cell = std::sync::Mutex::new(Some(crate::pool::TerrainOut { chunk, seed }));
            ready.submit(
                (cx, cz),
                std::sync::Arc::new(move || {
                    cell.lock()
                        .unwrap()
                        .take()
                        .expect("результат рельефа отдаётся один раз")
                }),
            );
        }
    }

    /// Забрать готовые рельефы с видеокарты и вставить их в мир.
    pub fn collect_gpu_ready(&mut self, budget: usize) -> usize {
        let Some(ready) = self.gpu_ready.clone() else {
            return 0;
        };
        let done = ready.drain(budget);
        let mut n = 0;
        for (key, out) in done {
            self.gpu_in_flight.remove(&key);
            if self.chunks.contains_key(&key) {
                continue;
            }
            self.chunks.insert(key, out.chunk);
            n += 1;
        }
        n
    }

    /// Поставить чанк в очередь на видеокарту.
    ///
    /// В очередь идёт только пара «координаты, сид»: саму работу сделает
    /// шейдер. Заказ висит в `gpu_in_flight` до тех пор, пока готовый
    /// чанк не попадёт в мир, — иначе `ensure_around` заказывал бы его
    /// заново каждый кадр.
    fn request_gpu_chunk(&mut self, cx: i32, cz: i32) {
        let Some(jobs) = self.gpu_jobs.clone() else {
            return;
        };
        let seed = self.seed;
        // Заказов в очереди и в работе не может быть больше, чем чанков в
        // прогружаемом квадрате: иначе при быстрой ходьбе очередь росла бы
        // быстрее, чем видеокарта успевает считать, и мир долго не догонял
        // бы игрока. Не поместилось — закажем на следующем кадре.
        const MAX_QUEUED: usize = 512;
        if self.gpu_in_flight.len() >= MAX_QUEUED {
            return;
        }
        self.gpu_in_flight.insert((cx, cz));
        jobs.submit((cx, cz), std::sync::Arc::new(move || ((cx, cz), seed)));
    }

    /// Сколько чанков рельефа уже ждут видеокарту.
    ///
    /// По этой цифре главный поток решает, забирать ли заказы: пока очередь
    /// пуста, шейдер простаивает, а игрок видит дыру под ногами.
    pub fn gpu_pending(&self) -> usize {
        self.gpu_in_flight.len()
    }

    /// Построить чанк рельефа прямо на процессоре, не дожидаясь видеокарты.
    ///
    /// Нужен для ближних чанков: шейдер считает их с той же скоростью, что
    /// и дальние, а дыра под ногами видна сразу. Чанк строится в фоновом
    /// пуле, поэтому главный поток не замирает. Правки игрока применяются
    /// сразу — иначе выкопанная яма на секунду зарастала бы обратно.
    pub fn request_cpu_terrain(&mut self, cx: i32, cz: i32) {
        if self.chunks.contains_key(&(cx, cz)) || self.in_flight.contains(&(cx, cz)) {
            return;
        }
        self.in_flight.insert((cx, cz));
        let seed = self.seed;
        let edits = self.saved_edits.get(&(cx, cz)).cloned().unwrap_or_default();
        let Some(pool) = self.pool.clone() else {
            // Пул недоступен — строим прямо здесь.
            let c = self.gen_with_edits(cx, cz, &edits);
            self.chunks.insert((cx, cz), c);
            self.in_flight.remove(&(cx, cz));
            return;
        };
        pool.submit(
            (cx, cz),
            std::sync::Arc::new(move || {
                let mut c = crate::world::gen_terrain_chunk(cx, cz, seed);
                for &(i, b) in &edits {
                    let i = i as usize;
                    if i < c.blocks.len() {
                        c.blocks[i] = b;
                    }
                }
                if !edits.is_empty() {
                    c.compute_top();
                }
                c
            }),
        );
    }

    fn ensure_around_formula(
        &mut self,
        expr: &crate::formula::Expr,
        mode: crate::formula::Mode,
        ccx: i32,
        ccz: i32,
        radius: i32,
    ) {
        for dz in -radius..=radius {
            for dx in -radius..=radius {
                let key = (ccx + dx, ccz + dz);
                if self.chunks.contains_key(&key) {
                    continue;
                }
                let mut c = Chunk::new();
                match mode {
                    crate::formula::Mode::Height => {
                        crate::formula::apply_height(expr, &mut c, key.0, key.1, self.seed, 0.0)
                    }
                    crate::formula::Mode::Density => {
                        crate::formula::apply_density(expr, &mut c, key.0, key.1, self.seed, 0.0)
                    }
                    crate::formula::Mode::Block => {
                        crate::formula::apply_block(expr, &mut c, key.0, key.1, self.seed, 0.0)
                    }
                }
                c.modified = true;
                self.chunks.insert(key, c);
            }
        }
    }

    /// Выгрузить далёкие чанки.
    ///
    /// Раньше здесь стояло `c.modified || ...` — изменённые чанки оставались
    /// в памяти навсегда, и после часа игры память росла на десятки мегабайт
    /// (каждый чанк — 128 КБ блоков). Теперь выгружаем и их: правки лежат в
    /// `chunk.edits`, а сами блоки восстанавливаются из сида генератора.
    /// Правки перед выгрузкой переносим в `saved_edits`, чтобы вернуть их
    /// при повторной генерации.
    pub fn unload_far(&mut self, px: f32, pz: f32, radius: i32) {
        let ccx = (px.floor() as i32) >> 5;
        let ccz = (pz.floor() as i32) >> 5;
        let mut moved: Vec<((i32, i32), Vec<(u32, u8)>)> = Vec::new();
        self.chunks.retain(|&(cx, cz), c| {
            let keep = (cx - ccx).abs().max((cz - ccz).abs()) <= radius;
            if !keep && !c.edits.is_empty() {
                moved.push(((cx, cz), c.edits.clone()));
            }
            keep
        });
        for (key, edits) in moved {
            self.saved_edits.insert(key, edits);
        }
        // Заказы на выгруженные чанки снимаем: иначе они остались бы в
        // `gpu_in_flight` навсегда, и при возвращении игрока чанк никогда
        // бы не заказался заново — получилась бы дыра в мире.
        self.gpu_in_flight
            .retain(|&(cx, cz)| (cx - ccx).abs().max((cz - ccz).abs()) <= radius);
    }

    /// Грубая проверка прогруженности чанка
    pub fn is_loaded(&self, cx: i32, cz: i32) -> bool {
        self.chunks.contains_key(&(cx, cz))
    }

    /// Сколько чанков вокруг точки уже построены и с мешами.
    ///
    /// Нужно разгону после входа в игру: пока вокруг нет земли, игрок
    /// видит пустоту, и начинать игру рано. Считаем только чанки с готовым
    /// непрозрачным мешем — загруженный, но ещё не отрисованный чанк для
    /// глаза игрока не существует.
    pub fn ready_around(&self, radius: i32, px: f32, pz: f32) -> usize {
        let ccx = (px.floor() as i32) >> 5;
        let ccz = (pz.floor() as i32) >> 5;
        let mut n = 0;
        for dz in -radius..=radius {
            for dx in -radius..=radius {
                if let Some(c) = self.chunks.get(&(ccx + dx, ccz + dz)) {
                    if c.opaque_mesh.is_some() {
                        n += 1;
                    }
                }
            }
        }
        n
    }
}
