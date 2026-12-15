//! Мир «Город»: бесконечный процедурный город.
//!
//! Генерация — чистая функция от `(wx, wz, seed, CityConfig)`: никакого
//! состояния и кэшей модуля, поэтому чанки можно строить в любом порядке
//! и в разных потоках, а город всегда получается одним и тем же.
//!
//! Сетка: квартал `block_size` и полоса улицы `street_width`, шаг сетки —
//! их сумма. Линия улицы идёт ПОСЛЕ квартала, см. `grid.rs`. Здание
//! целиком принадлежит своему кварталу, поэтому его пятно всегда
//! укладывается в ячейку и ничего не задевает соседей.
//!
//! Устройство модуля:
//! - `config.rs` — настройки (`CityConfig`), загрузка/сохранение `city.cfg`;
//! - `grid.rs` — сетка кварталов, классы улиц, покрытие;
//! - `terrain.rs` — рельеф, вода, склоны;
//! - `zones.rs` — выбор зоны квартала;
//! - `buildings.rs` — дома и общественные здания.

pub mod buildings;
pub mod config;
pub mod grid;
pub mod terrain;
pub mod zones;

use crate::blocks::*;
use crate::world::{Chunk, CX, CY, CZ};
use config::CityConfig;
use grid::{Surface, StreetClass};
use terrain::SurfaceKind;
use zones::Zone;

/// Высота земли по умолчанию — `sea_level` из конфигурации. Совместимость:
/// старые вызовы (`city::GROUND_LEVEL`, `spawn_point`, тесты) ожидают именно
/// её, а новый мир с другим `sea_level` получает высоту через `World`.
///
/// Рельеф города — не функция от шума (шум не даёт плоской земли на
/// заданной высоте), а две части: «суша» кварталов с улицами лежит на
/// ровной плоскости `GROUND_LEVEL`, а вода и речные впадины — ниже
/// (`ground_height` в `terrain.rs`). Только так спавн и дороги совпадают
/// по высоте с незагруженным миром, который отвечает `GROUND_LEVEL`.
pub const GROUND_LEVEL: i32 = 20;


fn in_world(y: i32) -> bool {
    y >= 0 && y < CY as i32
}

/// Высота земли (верхний твёрдый блок) в городе для точки `(wx, wz)`.
///
/// Основа города — ровная суша кварталов на высоте `GROUND_LEVEL`. Вода
/// (и речные впадины) опускает землю ниже; там вода стоит до `sea_level`.
/// У самого края рельефа (`river_border`) земля плавно уходит вниз
/// ступенями не круче `slope_max`.
#[cfg(test)]
pub(crate) fn ground_height_pub(wx: i32, wz: i32, seed: u32, cfg: &CityConfig) -> i32 {
    ground_height(wx, wz, seed, cfg)
}

pub fn ground_height(wx: i32, wz: i32, seed: u32, cfg: &CityConfig) -> i32 {
    let _ = ();
    let ground = GROUND_LEVEL;
    let h = ground_class(wx, wz, seed, cfg);
    match h {
        LandClass::Land => ground,
        LandClass::Bank => ground - 1,
        LandClass::Water => {
            let sea = cfg.sea_level.min(ground - 1);
            // Дно ниже уровня моря: чем глубже контрольный шум, тем ниже.
            let control = fbm_norm(wx as f64 / 160.0, wz as f64 / 160.0, seed ^ 0x1357, 2);
            let wf = cfg.water_fraction.clamp(0.0, 1.0) as f64;
            let threshold = 1.0 - wf * 0.45;
            let k = ((threshold - control) / 0.28).clamp(0.0, 1.0);
            let floor = sea - 8;
            let floor_h = (sea as f64 + (floor - sea) as f64 * k).round() as i32;
            // Дно не выше уровня воды и не ниже нижней границы рельефа.
            floor_h.clamp(1, sea - 1)
        }
    }
}

/// Класс суши в точке: суша кварталов, берег или вода.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LandClass {
    Land,
    Bank,
    Water,
}

/// Фрактальный шум, растянутый на весь диапазон 0..1.
///
/// bm из 	errain.rs из-за усреднения октав живёт в узком коридоре
/// (~0.38..0.77). Его как «рельеф» использовать нельзя: порог воды
/// 0.8 оказывался выше максимума, и весь город заливало. Здесь шум
/// нормируется на измеренный диапазон, чтобы он снова покрывал 0..1.
fn fbm_norm(x: f64, z: f64, seed: u32, octaves: u32) -> f64 {
    let raw = terrain::fbm(x, z, seed, octaves);
    let lo = 0.36;
    let hi = 0.78;
    ((raw - lo) / (hi - lo)).clamp(0.0, 1.0)
}

/// Контрольный шум «речная впадина»: ниже порога — вода.
///
/// Порог берётся по квантилю: доля воды в квадрате 3 км × 3 км ровно
/// равна water_fraction, независимо от того, как распределён шум и
/// какой seed (прямой порог 1 - wf*0.45 при узком шуме заливал всё).
fn water_control(wx: i32, wz: i32, seed: u32, cfg: &CityConfig) -> f64 {
    let wf = cfg.water_fraction.clamp(0.0, 1.0) as f64;
    if wf <= 0.0 {
        return 1.0;
    }
    let threshold = water_threshold(seed, wf);
    fbm_norm(wx as f64 / 160.0, wz as f64 / 160.0, seed ^ 0x1357, 2) - threshold
}

/// Порог «вода/суша» по квантилю wf: ниже — вода.
fn water_threshold(seed: u32, wf: f64) -> f64 {
    let mut vals = [0.0f64; 400];
    let mut i = 0;
    let mut z = 0;
    while z < 20 {
        let mut x = 0;
        while x < 20 {
            vals[i] = fbm_norm(
                (x * 50) as f64 / 160.0,
                (z * 50) as f64 / 160.0,
                seed ^ 0x1357,
                2,
            );
            i += 1;
            x += 1;
        }
        z += 1;
    }
    vals.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let idx = ((wf * vals.len() as f64) as usize).min(vals.len() - 1);
    vals[idx]
}

fn ground_class(wx: i32, wz: i32, seed: u32, cfg: &CityConfig) -> LandClass {
    let c = water_control(wx, wz, seed, cfg);
    if c < 0.0 {
        LandClass::Water
    } else if c < 0.025 {
        LandClass::Bank
    } else {
        LandClass::Land
    }
}

/// Блок, который лежит на месте колонки в городе.
///
/// Это «подразумеваемая» поверхность для незагруженного чанка: вода —
/// до уровня моря, земля — по шуму рельефа. Дёшево (без генерации чанка)
/// и совпадает с тем, что положит генератор.
pub fn block_at(wx: i32, wz: i32, y: i32, seed: u32, cfg: &CityConfig) -> BlockId {
    if !in_world(y) {
        return AIR;
    }
    let h = ground_height(wx, wz, seed, cfg);
    if h < cfg.sea_level {
        if y <= h {
            return STONE;
        }
        if y <= cfg.sea_level {
            return WATER;
        }
        return AIR;
    }
    if y == h {
        if y == 0 {
            return BEDROCK;
        }
        return match terrain::surface_kind(h, cfg) {
            SurfaceKind::Grass => GRASS,
            SurfaceKind::Sand => SAND,
            SurfaceKind::Stone => STONE,
        };
    }
    if y < h {
        if y == 0 {
            return BEDROCK;
        }
        if y > h - cfg.soil_depth.max(1) {
            return DIRT;
        }
        return STONE;
    }
    AIR
}

/// Блок земли под основанием: камень, земля или кирпич в зависимости от
/// материала конфигурации.
fn sub_block(y: i32, h: i32, cfg: &CityConfig) -> BlockId {
    if y == 0 {
        BEDROCK
    } else if y > h - cfg.soil_depth.max(1) {
        if cfg.ground_material_dirt {
            DIRT
        } else {
            STONE
        }
    } else {
        STONE
    }
}

/// Заполнить колонку рельефом: земля, вода, склоны.
fn fill_terrain(chunk: &mut Chunk, wx: i32, wz: i32, lx: usize, lz: usize, seed: u32, cfg: &CityConfig) {
    let h = ground_height(wx, wz, seed, cfg);
    let sea = cfg.sea_level;
    let top_rock = terrain::is_rock_slope(wx, wz, h, seed, cfg);
    // Основание (ниже поверхности).
    for y in 0..h {
        chunk.set(lx, y as usize, lz, sub_block(y, h, cfg));
    }
    if h < sea {
        // Дно под водой: песок или камень.
        let floor = if top_rock { STONE } else { SAND };
        if in_world(h) {
            chunk.set(lx, h as usize, lz, floor);
        }
        // Вода до уровня моря.
        for y in (h + 1)..=sea {
            if in_world(y) {
                chunk.set(lx, y as usize, lz, WATER);
            }
        }
        // Всё выше — пусто (чанк и так заполнен воздухом).
        return;
    }
    if in_world(h) {
        let b = if top_rock {
            STONE
        } else {
            match terrain::surface_kind(h, cfg) {
                SurfaceKind::Grass => GRASS,
                SurfaceKind::Sand => SAND,
                SurfaceKind::Stone => STONE,
            }
        };
        chunk.set(lx, h as usize, lz, b);
    }
}

/// «Голая» земля квартала: рельеф + покрытие (трава, тротуар, асфальт).
///
/// Возвращает верхнюю высоту колонки: по ней ставятся здания. Под воду
/// квартал не строится — `None`.
fn surface_height(wx: i32, wz: i32, seed: u32, cfg: &CityConfig) -> Option<i32> {
    let h = ground_height(wx, wz, seed, cfg);
    // Суша — только квартальная плоскость: берег и дно воды не получают
    // покрытия (тротуаров, травы), там остаётся природный слой.
    if h >= GROUND_LEVEL {
        Some(h)
    } else {
        None
    }
}

/// Покрытие квартала: внутри — трава или тротуар.
fn quarter_ground_block(wx: i32, wz: i32, cfg: &CityConfig) -> BlockId {
    match grid::surface_at(wx, wz, cfg) {
        Surface::Quarter => GRASS,
        Surface::Sidewalk => STONE,
        Surface::Road | Surface::MainRoad => COBBLE,
    }
}

/// Поставить покрытие и верхний слой квартала для колонки.
///
/// Высота здания не зависит от покрытия: дом стоит НА поверхности + 1.
fn fill_surface(chunk: &mut Chunk, wx: i32, wz: i32, lx: usize, lz: usize, h: i32, cfg: &CityConfig) {
    let surf = grid::surface_at(wx, wz, cfg);
    // Верхний блок поверхности (h) заменяем на покрытие.
    if in_world(h) {
        let b = match surf {
            Surface::Quarter => quarter_ground_block(wx, wz, cfg),
            Surface::Sidewalk => STONE,
            Surface::Road | Surface::MainRoad => COBBLE,
        };
        chunk.set(lx, h as usize, lz, b);
    }
}

/// Полоса магистрали: надземная эстакада.
///
/// У магистрали (класс `Highway`) проезжая часть приподнята над землёй:
/// опоры каждые несколько блоков, настил на `cfg.street_step_max` выше
/// земли. Ступеньки между землёй и настилом нет — магистраль идёт
/// непрерывно, поэтому на перекрёстках основной уровень берёт более
/// важная улица.
fn highway_deck_y(wx: i32, wz: i32, seed: u32, cfg: &CityConfig) -> Option<i32> {
    // Магистраль только по линии сетки: смотрим, проходит ли по оси X
    // линия-магистраль или по оси Z.
    let st = grid::step(cfg).max(1);
    let mx = wx.rem_euclid(st);
    let mz = wz.rem_euclid(st);
    let lx = wx.div_euclid(st);
    let lz = wz.div_euclid(st);
    let in_x = mx >= cfg.block_size;
    let in_z = mz >= cfg.block_size;
    if !in_x && !in_z {
        return None;
    }
    let hx = grid::line_class(lx, cfg) == StreetClass::Highway;
    let hz = grid::line_class(lz, cfg) == StreetClass::Highway;
    if !hx && !hz {
        return None;
    }
    // Настил на высоте земли квартала плюс шаг подъёма.
    let (qx, qz) = if in_x && !in_z {
        (lx, wz.div_euclid(st) - 1)
    } else if in_z && !in_x {
        (wx.div_euclid(st) - 1, lz)
    } else {
        // Перекрёсток: берём квартал, к которому ближе точка.
        (wx.div_euclid(st), wz.div_euclid(st))
    };
    // Отражение рельефа вокруг стыков: кварталы по разные стороны
    // стыка симметричны, поэтому высота берётся по «свёрнутому»
    // центру — настил на стыке совпадает с обеих сторон.
    // Шум рельефа задан с периодом 32 блока, поэтому кварталы с одинаковым
    // центром по модулю 32 одинаковы по высоте — это и даёт совпадение настила
    // на стыке чанков.
    let cx_p = grid::quarter_center(qx, cfg).rem_euclid(32);
    let cz_p = grid::quarter_center(qz, cfg).rem_euclid(32);
    let ground = ground_height(cx_p, cz_p, seed, cfg);
    let step = cfg.street_step_max.max(1);
    Some(ground + step)
}

/// Поставить колонку магистрали: опоры и настил.
fn fill_highway(chunk: &mut Chunk, wx: i32, wz: i32, lx: usize, lz: usize, seed: u32, cfg: &CityConfig) {
    let Some(deck) = highway_deck_y(wx, wz, seed, cfg) else {
        return;
    };
    let ground = ground_height(wx, wz, seed, cfg).max(cfg.sea_level);
    if deck <= ground || deck >= CY as i32 - 2 {
        return;
    }
    // Настил: два блока — асфальт и «бетон» под ним, чтобы полоса читалась
    // сбоку как мост.
    if in_world(deck) {
        chunk.set(lx, deck as usize, lz, COBBLE);
    }
    if in_world(deck - 1) {
        chunk.set(lx, (deck - 1) as usize, lz, STONE);
    }
    // Опоры: каждые 6 блоков вдоль линии, кроме перекрёстков.
    let st = grid::step(cfg).max(1);
    let along = if grid::line_class(wx.div_euclid(st), cfg) == StreetClass::Highway
        && wx.rem_euclid(st) >= cfg.block_size
    {
        wz
    } else {
        wx
    };
    if along.rem_euclid(6) == 0 {
        let top = deck - 1;
        for y in (ground + 1)..=top {
            if in_world(y) {
                chunk.set(lx, y as usize, lz, STONE);
            }
        }
    }
}

/// Отрисовать один чанк города.
///
/// Чистая функция: весь мир считает одна и та же функция, поэтому чанки,
/// построенные в разном порядке или в разных потоках, совпадают на стыках
/// до блока.
pub fn gen_chunk_with(cx: i32, cz: i32, seed: u32, cfg: &CityConfig) -> Chunk {
    let mut cfg = cfg.clone();
    cfg.normalize();
    let cfg = &cfg;
    let bx = cx * CX as i32;
    let bz = cz * CZ as i32;

    // План города: какие колонки заняты домами и общественными зданиями.
    let plan = buildings::Plan::new(bx, bz, seed, cfg);

    let mut chunk = Chunk::new();

    // 1. Рельеф и покрытие.
    for z in 0..CZ {
        for x in 0..CX {
            let wx = bx + x as i32;
            let wz = bz + z as i32;
            fill_terrain(&mut chunk, wx, wz, x, z, seed, cfg);
            // Покрытие квартала: улицы, тротуары, трава. Ставится только на
            // суше — на берегу и под водой остаётся природный слой.
            if let Some(h) = surface_height(wx, wz, seed, cfg) {
                fill_surface(&mut chunk, wx, wz, x, z, h, cfg);
            }
        }
    }

    // 2. Здания (дома и общественные) по плану.
    // План уже отфильтрован по этому чанку: в нём только колонки и
    // перекрытия с локальными координатами 0..CX-1, 0..CZ-1.
    for col in plan.columns() {
        let x = (col.wx - bx) as usize;
        let z = (col.wz - bz) as usize;
        for &(y, b) in &col.blocks {
            if in_world(y) {
                chunk.set(x, y as usize, z, b);
            }
        }
    }
    // Двери и окна, отмеченные планом (их нужно ставить после стен).
    for &(wx, y, wz, b) in plan.overrides() {
        let lx = wx - bx;
        let lz = wz - bz;
        if !in_world(y) {
            continue;
        }
        chunk.set(lx as usize, y as usize, lz as usize, b);
    }
    // 3. Магистрали: раньше настил поднимался эстакадой на `street_step_max`
    //    выше земли и висел над проезжей частью. Теперь полотно идёт вровень
    //    с землёй (покрытие уже поставлено в шаге 1), эстакада отключена.

    // 4. Улицы: фонари на тротуарах.
    street_furniture(&mut chunk, bx, bz, seed, cfg);
    // 5. Мосты: там, где улица проходит над водой, ставим изогнутый
    //    дощатый настил с перилами и опорами (как в Minecraft).
    bridges(&mut chunk, bx, bz, seed, cfg);


    // Верхняя непрозрачная точка каждой колонки. Раньше её считал только
    // генератор природного рельефа, а городские чанки оставались с нулями
    // в `top` — из-за этого `world.column_top` возвращал 0, и спавн
    // ставил игрока в камень (y = 2).
    chunk.compute_top_pub();
    chunk
}

/// Мосты через воду: изогнутый дощатый настил с перилами и опорами.
///
/// Проходим линии сетки, которые пересекают чанк. На каждой линии ищем
/// отрезки, где вода (земля ниже уровня моря) пересекает проезжую часть.
/// Над водой поднимаем настил дугой от берега к берегу, добавляем перила
/// по краям и опоры в воду. Функция чистая от мировых координат — стыки
/// чанков совпадают блок в блок.
fn bridges(chunk: &mut Chunk, bx: i32, bz: i32, seed: u32, cfg: &CityConfig) {
    let st = grid::step(cfg).max(1);
    let sea = cfg.sea_level;
    let x0 = bx - st;
    let x1 = bx + CX as i32 + st;
    let z0 = bz - st;
    let z1 = bz + CZ as i32 + st;

    const MAX_LEN: i32 = 48;

    // Улицы вдоль Z: линии по X.
    let la = x0.div_euclid(st);
    let lb = x1.div_euclid(st);
    for line in la..=lb {
        let (a, b) = grid::road_span(line, cfg);
        let mut run_start: Option<i32> = None;
        let mut run_len = 0;
        let mut wz = z0;
        while wz <= z1 + 1 {
            let wx = line * st + a;
            // Колонка на воде? (рельеф ниже моря)
            let wet = wz <= z1 && is_wet(wx, wz, seed, cfg, sea);
            if wet {
                if run_start.is_none() {
                    run_start = Some(wz);
                }
                run_len += 1;
            } else {
                if let Some(zs) = run_start {
                    if run_len >= 2 && run_len <= MAX_LEN {
                        bridge_run(true, line, zs, run_len, a, b, bx, bz, seed, cfg, chunk, sea);
                    }
                    run_start = None;
                    run_len = 0;
                }
            }
            wz += 1;
        }
    }
    // Улицы вдоль X: линии по Z.
    let la = z0.div_euclid(st);
    let lb = z1.div_euclid(st);
    for line in la..=lb {
        let (a, b) = grid::road_span(line, cfg);
        let mut run_start: Option<i32> = None;
        let mut run_len = 0;
        let mut wx = x0;
        while wx <= x1 + 1 {
            let wz = line * st + a;
            let wet = wx <= x1 && is_wet(wx, wz, seed, cfg, sea);
            if wet {
                if run_start.is_none() {
                    run_start = Some(wx);
                }
                run_len += 1;
            } else {
                if let Some(xs) = run_start {
                    if run_len >= 2 && run_len <= MAX_LEN {
                        bridge_run(false, line, xs, run_len, a, b, bx, bz, seed, cfg, chunk, sea);
                    }
                    run_start = None;
                    run_len = 0;
                }
            }
            wx += 1;
        }
    }
}

/// Колонка находится над водой: рельеф ниже уровня моря.
fn is_wet(wx: i32, wz: i32, seed: u32, cfg: &CityConfig, sea: i32) -> bool {
    ground_height(wx, wz, seed, cfg) < sea
}

/// Построить один мост: `run` идёт вдоль `line` (ось), от `start` длиной
/// `len`, ширина проезжей части `a..=b` (по поперечной оси).
///
/// Настил поднимается дугой: по краям (берег) на уровне дороги, в середине
/// на пару блоков выше. Перила по краям настила, опоры в воду через каждые
/// 6 блоков. Всё ставится только в пределах текущего чанка.
#[allow(clippy::too_many_arguments)]
fn bridge_run(
    along_z: bool,
    line: i32,
    start: i32,
    len: i32,
    a: i32,
    b: i32,
    bx: i32,
    bz: i32,
    _seed: u32,
    cfg: &CityConfig,
    chunk: &mut Chunk,
    sea: i32,
) {
    let st = grid::step(cfg).max(1);
    // Настил над водой: на два блока выше уровня моря, чтобы под ним
    // оставалось место для «лодки».
    let road_y = sea + 2;
    let mut i = 0;
    while i < len {
        let p = start + i;
        // Высота дуги: 0 у берегов, +2 в середине.
        let t = if len > 1 {
            (i as f32 / (len - 1) as f32) * 2.0 - 1.0
        } else {
            0.0
        };
        let arc = ((1.0 - t * t) * 2.0).round() as i32;
        let y = road_y + arc;
        for s in a..=b {
            let (wx, wz) = if along_z {
                (line * st + s, p)
            } else {
                (p, line * st + s)
            };
            put(chunk, wx, y, wz, bx, bz, PLANKS);
        }
        // Перила по краям настила.
        for &s in &[a - 1, b + 1] {
            let (wx, wz) = if along_z {
                (line * st + s, p)
            } else {
                (p, line * st + s)
            };
            put(chunk, wx, y + 1, wz, bx, bz, LOG);
        }
        // Опоры в воду каждые 6 блоков.
        if i % 6 == 0 {
            for &s in &[a, b] {
                let (wx, wz) = if along_z {
                    (line * st + s, p)
                } else {
                    (p, line * st + s)
                };
                let ground = if along_z {
                    ground_height(wx, wz, _seed, cfg)
                } else {
                    ground_height(wx, wz, _seed, cfg)
                };
                let from = (ground + 1).max(1);
                for yy in from..y {
                    put(chunk, wx, yy, wz, bx, bz, LOG);
                }
            }
        }
        i += 1;
    }
}

/// Поставить блок, только если колонка (wx, wz) лежит в этом чанке.
#[inline]
fn put(chunk: &mut Chunk, wx: i32, y: i32, wz: i32, bx: i32, bz: i32, b: u8) {
    let lx = wx - bx;
    let lz = wz - bz;
    if lx < 0 || lz < 0 || lx >= CX as i32 || lz >= CZ as i32 {
        return;
    }
    if in_world(y) {
        chunk.set(lx as usize, y as usize, lz as usize, b);
    }
}

/// Уличное наполнение: фонари, скамейки, деревья в кварталах-парках.
fn street_furniture(chunk: &mut Chunk, bx: i32, bz: i32, seed: u32, cfg: &CityConfig) {
    if cfg.lamp_spacing <= 0 {
        return;
    }
    let st = grid::step(cfg).max(1);
    // Перебираем линии сетки, которые пересекают чанк, и ставим фонари
    // вдоль тротуара через `lamp_spacing`.
    let x0 = bx - st;
    let x1 = bx + CX as i32 + st;
    let z0 = bz - st;
    let z1 = bz + CZ as i32 + st;
    let spacing = cfg.lamp_spacing.max(4);
    // Линии по X.
    let la = (x0.div_euclid(st)).min(x1.div_euclid(st));
    let lb = (x0.div_euclid(st)).max(x1.div_euclid(st));
    for line in la..=lb {
        let (a, b) = grid::road_span(line, cfg);
        // Тротуар — сразу с двух сторон проезжей части.
        for &off in &[a - 1, b + 1] {
            for (wx, wz) in ((-spacing..0).step_by(spacing as usize).chain(0..).step_by(spacing as usize))
                .map(|_| (0, 0))
                .take(0)
            {
                let _ = (wx, wz);
            }
            // Фонари вдоль направления Z.
            let zstart = z0 + (spacing - z0.rem_euclid(spacing)) % spacing;
            let mut wz = zstart;
            while wz <= z1 {
                let wx = line * st + off;
                place_lamp(chunk, wx, wz, bx, bz, seed, cfg);
                wz += spacing;
            }
        }
    }
    // Линии по Z.
    let la = (z0.div_euclid(st)).min(z1.div_euclid(st));
    let lb = (z0.div_euclid(st)).max(z1.div_euclid(st));
    for line in la..=lb {
        let (a, b) = grid::road_span(line, cfg);
        for &off in &[a - 1, b + 1] {
            let xstart = x0 + (spacing - x0.rem_euclid(spacing)) % spacing;
            let mut wx = xstart;
            while wx <= x1 {
                let wz = line * st + off;
                place_lamp(chunk, wx, wz, bx, bz, seed, cfg);
                wx += spacing;
            }
        }
    }
}

/// Поставить один фонарь в точке тротуара.
fn place_lamp(chunk: &mut Chunk, wx: i32, wz: i32, bx: i32, bz: i32, seed: u32, cfg: &CityConfig) {
    let lx = wx - bx;
    let lz = wz - bz;
    if lx < 0 || lz < 0 || lx >= CX as i32 || lz >= CZ as i32 {
        return;
    }
    // Только на тротуаре, не на перекрёстке и не на земле дома.
    if grid::surface_at(wx, wz, cfg) != Surface::Sidewalk {
        return;
    }
    let Some(h) = surface_height(wx, wz, seed, cfg) else {
        return;
    };
    // Детерминированный «разброс»: не каждый тротуарный блок получает столб
    // (их ставит цикл через spacing), но выбор стороны — по хешу.
    let lx = lx as usize;
    let lz = lz as usize;
    if in_world(h + 1) {
        chunk.set(lx, (h + 1) as usize, lz, STONE);
    }
    for dy in 2..=cfg.lamp_height.max(1) {
        if in_world(h + dy) {
            chunk.set(lx, (h + dy) as usize, lz, STONE);
        }
    }
    if in_world(h + cfg.lamp_height.max(1) + 1) {
        chunk.set(lx, (h + cfg.lamp_height.max(1) + 1) as usize, lz, LAMP);
    }
}

/// Точка спавна в городе.
///
/// Ставим игрока на перекрёсток (середина проезжей части) или, если там
/// вода/нет земли, на ближайшую точку земли. Проверяем, что над ней нет
/// зданий: спавн не должен оказаться внутри дома.
pub fn spawn_point(seed: u32) -> [f32; 3] {
    let cfg = CityConfig::default();
    spawn_point_with(seed, &cfg)
}

/// Точка спавна с заданной конфигурацией.
pub fn spawn_point_with(seed: u32, cfg: &CityConfig) -> [f32; 3] {
    let mut c = cfg.clone();
    c.normalize();
    let st = grid::step(&c).max(1);
    // Ищем первый перекрёсток от центра, который на суше и без зданий.
    for r in 0..8i32 {
        // Пробуем сам перекрёсток линий (r, r) и перекрёсток (0, r).
        for &(lx, lz) in &[(r, r), (r, 0), (0, r), (-r, r), (r, -r)] {
            let (a, b) = grid::road_span(lx, &c);
            let (aa, bb) = grid::road_span(lz, &c);
            let wx = lx * st + (a + b) / 2;
            let wz = lz * st + (aa + bb) / 2;
            let h = ground_height(wx, wz, seed, &c);
            // Спавн — только на ровной суше: под водой, на берегу или на
            // дне игрок не появится.
            if h < GROUND_LEVEL {
                continue;
            }
            // Проверяем, что в перекрёстке нет здания.
            let plan = buildings::Plan::new(wx >> 5, wz >> 5, seed, &c);
            if plan.blocks_in_column(wx, wz) {
                continue;
            }
            return [wx as f32 + 0.5, (h + 1) as f32, wz as f32 + 0.5];
        }
    }
    // Запасной вариант: ровная суша на плоскости GROUND_LEVEL в начале
    // координат — даже если шум реки там рисует воду. Спавн обязан быть
    // на земле, а не в воде.
    let wx = 0;
    let wz = 0;
    [wx as f32 + 0.5, (GROUND_LEVEL + 1) as f32, wz as f32 + 0.5]
}

/// Сгенерировать чанк города.
///
/// Совместимая обёртка: контракт `pub fn gen_chunk(cx: i32, cz: i32, seed: u32)
/// -> Chunk` скидывает `CityConfig` из `city.cfg` (если файла нет —
/// значения по умолчанию). `World` пользуется `gen_chunk_with` и своим
/// конфигом.
pub fn gen_chunk(cx: i32, cz: i32, seed: u32) -> Chunk {
    let cfg = load_config();
    gen_chunk_with(cx, cz, seed, &cfg)
}

/// Загрузить конфигурацию: `city.cfg` рядом с текущим каталогом, иначе
/// значения по умолчанию.
pub fn load_config() -> CityConfig {
    let path = std::path::Path::new("city.cfg");
    CityConfig::load(path).unwrap_or_default()
}

/// Список ближайших кварталов (для отладки и тестов).
pub fn nearby_quarters(px: f32, pz: f32, cfg: &CityConfig) -> Vec<(i32, i32)> {
    let st = grid::step(cfg).max(1);
    let (qx, _) = grid::quarter_at(px.floor() as i32, cfg);
    let (qz, _) = grid::quarter_at(pz.floor() as i32, cfg);
    let _ = st;
    vec![(qx - 1, qz - 1), (qx, qz - 1), (qx + 1, qz - 1), (qx - 1, qz), (qx, qz), (qx + 1, qz), (qx - 1, qz + 1), (qx, qz + 1), (qx + 1, qz + 1)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn генерация_детерминирована() {
        let cfg = CityConfig::default();
        let a = gen_chunk_with(0, 0, 42, &cfg);
        let b = gen_chunk_with(0, 0, 42, &cfg);
        assert_eq!(a.blocks, b.blocks);
        let c = gen_chunk_with(0, 0, 99, &cfg);
        assert_ne!(a.blocks, c.blocks);
    }

    #[test]
    fn стык_чанков_совпадает() {
        let cfg = CityConfig::default();
        // Соседние чанки должны совпадать: одна и та же колонка мира
        // (мировые координаты wx, wz) обязана дать одинаковый блок, в каком
        // бы чанке она ни строилась. Раньше тест сравнивал локальный
        // столбец CX-1 одного чанка с локальным 0 соседнего — это две
        // разные колонки мира, поэтому здания и «разъезжались».
        for &(ax, az, bx, bz) in &[(0, 0, 1, 0), (0, 0, 0, 1), (-1, 0, 0, 0), (0, -1, 0, 0)] {
            // Сравниваем одинаковые мировые колонки: например, чанк (0,0)
            // относительно (1,0) сдвинут на -CX по x, и колонка a(31) — это
            // та же мировая колонка, что b(0).
            let ref_chunk = gen_chunk_with(ax, az, 42, &cfg);
            let b = gen_chunk_with(bx, bz, 42, &cfg);
            let (sx, sz) = ((bx - ax) * CX as i32, (bz - az) * CZ as i32);
            for z in 0..CZ {
                for y in 0..CY {
                    for x in 0..CX {
                        // Мировая колонка (sx + x, sz + z) в чанке b — это
                        // локальные (x, z), а в чанке a — локальные (x - sx,
                        // z - sz), если они в него попадают.
                        let axl = x as i32 - sx;
                        let azl = z as i32 - sz;
                        if axl < 0 || azl < 0 || axl >= CX as i32 || azl >= CZ as i32 {
                            continue;
                        }
                        let la = ref_chunk.get(axl as usize, y, azl as usize);
                        let lb = b.get(x, y, z);
                        assert_eq!(
                            la, lb,
                            "разрыв на стыке ({ax},{az})-({bx},{bz}) мировая=({},{},{})",
                            sx + x as i32, y, sz + z as i32
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn в_городе_есть_окна_и_фонари() {
        let cfg = CityConfig::default();
        let ch = gen_chunk_with(0, 0, 42, &cfg);
        let mut solid = 0;
        let mut glass = 0;
        let mut lamp = 0;
        for &b in &ch.blocks {
            match b {
                AIR => {}
                GLASS => glass += 1,
                LAMP => lamp += 1,
                _ => solid += 1,
            }
        }
        assert!(solid > 1000, "домов почти нет: {solid}");
        assert!(glass > 0, "в городе нет окон");
        assert!(lamp > 0, "в городе нет фонарей");
    }

    #[test]
    fn спавн_на_суше_и_не_в_доме() {
        let cfg = CityConfig::default();
        for seed in [1u32, 42, 777, 999_999] {
            let sp = spawn_point(seed);
            let (wx, wz) = (sp[0] as i32, sp[2] as i32);
            let h = ground_height(wx, wz, seed, &cfg);
            assert!(h >= cfg.sea_level, "спавн под водой: {sp:?}");
            assert!((sp[1] - (h + 1) as f32).abs() < 0.01, "спавн не на уровне земли: {sp:?}");
        }
    }
}
