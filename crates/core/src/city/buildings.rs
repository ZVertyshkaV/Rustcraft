//! Дома и общественные здания города.
//!
//! Всё здание целиком принадлежит своему кварталу `(qx, qz)`: его пятно
//! укладывается в квадрат `block_size`, поэтому здания не задевают улицы,
//! соседей и друг друга. Здание задаётся чистой функцией от
//! `(qx, qz, seed, CityConfig)`.
//!
//! `Plan` собирает для данного чанка те здания, которые его пересекают,
//! и раскладывает их блоки в готовый вид (мировые координаты).

use super::config::CityConfig;
use super::grid;
use super::terrain;
use super::zones::{self, Zone};
use crate::blocks::*;
use crate::world::CY;

/// Высота этажа вместе с перекрытием.
pub const FLOOR_H: i32 = 5;

/// Вид общественного здания.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CivicKind {
    School,
    Hospital,
    PowerPlant,
    Square,
    Stadium,
    Market,
    Station,
    FireStation,
}

impl CivicKind {
    pub fn name(self) -> &'static str {
        match self {
            CivicKind::School => "школа",
            CivicKind::Hospital => "больница",
            CivicKind::PowerPlant => "ТЭЦ",
            CivicKind::Square => "площадь",
            CivicKind::Stadium => "стадион",
            CivicKind::Market => "рынок",
            CivicKind::Station => "вокзал",
            CivicKind::FireStation => "пожарная часть",
        }
    }
}

/// Готовое здание: пятно в локальных координатах квартала (от его угла)
/// и блоки в мировых координатах.
#[derive(Clone, Debug)]
pub struct Structure {
    /// Квартал, которому принадлежит здание.
    pub qx: i32,
    pub qz: i32,
    /// Вид здания.
    pub kind: BuildingKind,
    /// Пятно в мировых координатах.
    pub x0: i32,
    pub z0: i32,
    pub w: i32,
    pub d: i32,
    /// Верх фундамента (низ стен).
    pub base: i32,
    /// Блоки в мировых координатах: `(x, y, z, блок)`.
    pub blocks: Vec<(i32, i32, i32, BlockId)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuildingKind {
    /// Жилой дом.
    House,
    /// Общественное здание.
    Civic(CivicKind),
}

impl BuildingKind {
    pub fn name(self) -> &'static str {
        match self {
            BuildingKind::House => "дом",
            BuildingKind::Civic(k) => k.name(),
        }
    }
}

/// Решение о застройке квартала: что здесь стоит.
#[derive(Clone, Debug)]
pub enum QuarterUse {
    /// Пусто: парк или квартал без здания.
    Empty,
    /// Жилой дом (один на квартал).
    House,
    /// Общественное здание.
    Civic(CivicKind),
}

/// Выбрать, что стоит в квартале.
pub fn quarter_use(qx: i32, qz: i32, seed: u32, cfg: &CityConfig) -> QuarterUse {
    let zone = zones::zone_at(qx, qz, seed, cfg);
    if zone == Zone::Park {
        return QuarterUse::Empty;
    }
    let dist = zones::distance_to_center(qx, qz);

    // Общественные здания: только если включены и квартал подходящий.
    if cfg.civic_enabled && dist >= cfg.civic_min_distance_from_center as f64 {
        if let Some(kind) = pick_civic(qx, qz, zone, dist, seed, cfg) {
            return QuarterUse::Civic(kind);
        }
    }

    // ТЭЦ идёт даже без общей вероятности: у неё свой шанс и свои правила.
    if cfg.power_plant_enabled
        && dist > cfg.power_plant_min_distance as f64
        && !zones::housing_nearby(qx, qz, cfg.power_plant_min_from_housing.ceil() as i32, seed, cfg)
        && chance(qx, qz, seed, 0x70A1, cfg.power_plant_chance)
    {
        return QuarterUse::Civic(CivicKind::PowerPlant);
    }

    // Жилой дом: только в жилой зоне (в коммерции — конторы, тоже дома).
    if matches!(zone, Zone::Residential | Zone::Commercial) {
        return QuarterUse::House;
    }
    QuarterUse::Empty
}

/// Выбрать общественное здание в квартале с учётом ворот (расстояние).
fn pick_civic(qx: i32, qz: i32, zone: Zone, dist: f64, seed: u32, cfg: &CityConfig) -> Option<CivicKind> {
    // Кандидаты в порядке приоритета: сначала крупные, потом мелкие.
    let candidates: [(CivicKind, bool, f32, f32); 7] = [
        (CivicKind::Stadium, cfg.stadium_enabled, cfg.stadium_min_distance, cfg.stadium_chance),
        (CivicKind::Station, cfg.station_enabled, cfg.station_min_distance, cfg.station_chance),
        (CivicKind::Hospital, cfg.hospital_enabled, cfg.hospital_min_distance, cfg.hospital_chance),
        (CivicKind::School, cfg.school_enabled, cfg.school_min_distance, cfg.school_chance),
        (CivicKind::Market, cfg.market_enabled, cfg.market_min_distance, cfg.market_chance),
        (CivicKind::FireStation, cfg.fire_station_enabled, cfg.fire_station_min_distance, cfg.fire_station_chance),
        (CivicKind::Square, cfg.square_enabled, cfg.square_min_distance, cfg.square_chance),
    ];
    for (i, (kind, enabled, min_d, chance_v)) in candidates.iter().enumerate() {
        if !*enabled || dist < *min_d as f64 {
            continue;
        }
        // Ворота по зоне: ТЭЦ отдельно, больницы не в парках, рынки — в жилых,
        // вокзал — в центре. Остальное допускается везде, кроме парка.
        let zone_ok = match kind {
            CivicKind::Market => zone != Zone::Industrial,
            CivicKind::Station => dist <= (cfg.center_radius as f64 * 2.0).max(10.0),
            CivicKind::FireStation => zone != Zone::Residential,
            _ => true,
        };
        if !zone_ok {
            continue;
        }
        let salt = 0xC1C1_0000_u32.wrapping_add(i as u32 * 0x9E37);
        if chance(qx, qz, seed, salt, *chance_v) {
            return Some(*kind);
        }
    }
    None
}

/// Вероятностное решение: хеш от (qx, qz, salt, seed) меньше `p`.
pub fn chance(qx: i32, qz: i32, seed: u32, salt: u32, p: f32) -> bool {
    if p <= 0.0 {
        return false;
    }
    let r = terrain::hash2f(qx, qz, seed ^ salt) as f32;
    r < p
}

/// Размеры и этажность здания.
pub fn dimensions_of(kind: BuildingKind, qx: i32, qz: i32, seed: u32, cfg: &CityConfig) -> (i32, i32, i32) {
    let max_side = cfg.block_size.min(cfg.max_footprint).max(4);
    match kind {
        BuildingKind::House => {
            // Ширина и глубина — от 60 до 100% квартала, но не больше
            // `max_footprint`.
            let r1 = terrain::hash2f(qx, qz, seed ^ 0x51ED) as f32;
            let r2 = terrain::hash2f(qx, qz, seed ^ 0xBEEF) as f32;
            let inner = max_side.max(4);
            let w = (inner as f32 * (0.60 + 0.40 * r1)) as i32;
            let d = (inner as f32 * (0.60 + 0.40 * r2)) as i32;
            let w = w.clamp(4, inner);
            let d = d.clamp(4, inner);
            let floors = house_floors(qx, qz, seed, cfg);
            (w, d, floors * FLOOR_H)
        }
        BuildingKind::Civic(k) => {
            let (w, d, floors) = civic_shape(k, cfg);
            let w = w.clamp(4, max_side);
            let d = d.clamp(4, max_side);
            (w, d, floors.max(1) * FLOOR_H)
        }
    }
}

/// Число этажей жилого дома: в центре много, на окраинах мало.
fn house_floors(qx: i32, qz: i32, seed: u32, cfg: &CityConfig) -> i32 {
    let dist = zones::distance_to_center(qx, qz);
    let c = cfg.center_radius.max(1.0) as f64;
    let t = (dist / c).clamp(0.0, 1.0) as f32;
    let floors = cfg.center_floors as f32 + (cfg.outskirts_floors - cfg.center_floors) as f32 * t;
    let r = terrain::hash2f(qx, qz, seed ^ 0x1A2B) as f32;
    let jitter = (r * 3.0).floor() as i32 - 1;
    (floors.round() as i32 + jitter).clamp(1, 40)
}

/// Форма общественного здания: (ширина, глубина, этажи).
fn civic_shape(kind: CivicKind, cfg: &CityConfig) -> (i32, i32, i32) {
    match kind {
        CivicKind::School => (cfg.school_width, cfg.school_depth, cfg.school_floors),
        CivicKind::Hospital => (cfg.hospital_width, cfg.hospital_depth, cfg.hospital_floors),
        CivicKind::PowerPlant => (cfg.power_plant_width, cfg.power_plant_depth, 4),
        CivicKind::Square => (cfg.square_width, cfg.square_depth, 1),
        CivicKind::Stadium => (cfg.stadium_width, cfg.stadium_depth, 3),
        CivicKind::Market => (cfg.market_width, cfg.market_depth, 2),
        CivicKind::Station => (cfg.station_width, cfg.station_depth, 3),
        CivicKind::FireStation => (cfg.fire_station_width, cfg.fire_station_depth, 2),
    }
}

/// Высота земли в квартале (средняя по центру пятна): фундамент здания
/// ставится ровно на неё.
fn quarter_ground(qx: i32, qz: i32, seed: u32, cfg: &CityConfig) -> Option<i32> {
    let cx = grid::quarter_center(qx, cfg);
    let cz = grid::quarter_center(qz, cfg);
    let h = super::ground_height(cx, cz, seed, cfg);
    // Здание ставится только на сушу квартала: вода и берег (понижение на
    // 1 блок) застройки не получают, чтобы дворы и стены не висели над водой.
    if h >= super::GROUND_LEVEL {
        Some(h)
    } else {
        None
    }
}

/// Пятно здания внутри квартала: отступ слева/сверху, чтобы здание не
/// прилипало к улице и стояло на «дворе».
fn footprint_origin(qx: i32, qz: i32, w: i32, d: i32, cfg: &CityConfig) -> (i32, i32) {
    let qx0 = qx * grid::step(cfg);
    let qz0 = qz * grid::step(cfg);
    // Случайный сдвиг внутри квартала: не больше, чем позволяет остаток.
    let spare_x = (cfg.block_size - w).max(0);
    let spare_z = (cfg.block_size - d).max(0);
    let sx = (terrain::hash2f(qx, qz, 0x0F00) as i32).abs() % (spare_x + 1);
    let sz = (terrain::hash2f(qx, qz, 0x0F01) as i32).abs() % (spare_z + 1);
    // Не прижимаем к улице: хотя бы 1 блок двора с краёв, если место есть.
    let off_x = if spare_x >= 2 { sx.clamp(1, spare_x - 1) } else { 0 };
    let off_z = if spare_z >= 2 { sz.clamp(1, spare_z - 1) } else { 0 };
    (qx0 + off_x, qz0 + off_z)
}

/// Построить здание квартала. `None` — строить нечего (парк, вода).
pub fn structure_at(qx: i32, qz: i32, seed: u32, cfg: &CityConfig) -> Option<Structure> {
    let kind = match quarter_use(qx, qz, seed, cfg) {
        QuarterUse::Empty => return None,
        QuarterUse::House => BuildingKind::House,
        QuarterUse::Civic(k) => BuildingKind::Civic(k),
    };
    let base = quarter_ground(qx, qz, seed, cfg)?;
    let (w, d, h) = dimensions_of(kind, qx, qz, seed, cfg);
    let (x0, z0) = footprint_origin(qx, qz, w, d, cfg);
    let base = base + 1;
    let mut blocks = Vec::new();
    match kind {
        BuildingKind::House => build_house(&mut blocks, x0, z0, w, d, base, h, qx, qz, seed, cfg),
        BuildingKind::Civic(k) => build_civic(&mut blocks, k, x0, z0, w, d, base, h, qx, qz, seed, cfg),
    }
    Some(Structure {
        qx,
        qz,
        kind,
        x0,
        z0,
        w,
        d,
        base: base - 1,
        blocks,
    })
}

// ---------- Жилой дом ----------

#[allow(clippy::too_many_arguments)]
fn build_house(
    out: &mut Vec<(i32, i32, i32, BlockId)>,
    x0: i32,
    z0: i32,
    w: i32,
    d: i32,
    floor_y: i32,
    h: i32,
    qx: i32,
    qz: i32,
    seed: u32,
    cfg: &CityConfig,
) {
    let top = (floor_y + h).min(CY as i32 - 4);
    if top <= floor_y + 2 || w < 4 || d < 4 {
        return;
    }
    let r3 = terrain::hash2f(qx, qz, seed ^ 0x1A2B) as f32;
    let r4 = terrain::hash2f(qx, qz, seed ^ 0x7F4A) as f32;
    // Стиль стен: кирпич, доски или камень — зависит от квартала.
    let wall = pick_wall(qx, qz, r3);
    let floors = ((top - floor_y) / FLOOR_H).max(1);

    // Фундамент: периметр и пол первого этажа на один блок ниже стен,
    // чтобы здание стояло на земле ровно и не плавало на склонах.
    for x in 0..w {
        for z in 0..d {
            let edge = x == 0 || z == 0 || x == w - 1 || z == d - 1;
            if edge {
                for y in (floor_y - 3)..floor_y {
                    out.push((x0 + x, y, z0 + z, STONE));
                }
            }
            out.push((x0 + x, floor_y - 1, z0 + z, PLANKS));
        }
    }

    // Стены с окнами.
    for y in floor_y..top {
        for x in 0..w {
            for z in 0..d {
                let edge = x == 0 || z == 0 || x == w - 1 || z == d - 1;
                if !edge {
                    continue;
                }
                let corner = (x == 0 || x == w - 1) && (z == 0 || z == d - 1);
                // Шаг окон по локальной координате: соседний чанк видит ту же
                // стену в тех же локальных координатах дома (дом целиком
                // строится одной структурой), поэтому стык совпадает.
                let along = if z == 0 || z == d - 1 { x } else { z };
                let window = !corner
                    && (y - floor_y) % FLOOR_H != 0
                    && (y - floor_y) % FLOOR_H != FLOOR_H - 1
                    && along % 3 == 1
                    && !(z == d - 1 && along == door_along(w, d) && y < floor_y + 2);
                let b = if window { GLASS } else { wall };
                out.push((x0 + x, y, z0 + z, b));
            }
        }
    }

    // Крыша.
    for x in 0..w {
        for z in 0..d {
            out.push((x0 + x, top, z0 + z, COBBLE));
        }
    }

    // Перекрытия между этажами, лестница и мебель.
    let stair_x = 1i32;
    let stair_z0 = 1i32;
    for f in 1..floors {
        let fy = floor_y + f * FLOOR_H - 1;
        if fy >= top {
            break;
        }
        for x in 1..w - 1 {
            for z in 1..d - 1 {
                // Проём под лестницу: колонка 1 x 2 у угла.
                let hole = x == stair_x && (z == stair_z0 || z == stair_z0 + 1);
                if hole {
                    continue;
                }
                out.push((x0 + x, fy, z0 + z, PLANKS));
            }
        }
        if cfg.interior_stairs {
            for s in 0..(FLOOR_H - 1) {
                let sy = fy - (FLOOR_H - 1) + s + 1;
                let sz = stair_z0 + s / 2;
                if sy < fy && sz < d - 1 {
                    out.push((x0 + stair_x, sy, z0 + sz, PLANKS));
                }
            }
        }
        let fy_floor = fy + 1;
        if cfg.interior_furniture && fy_floor + 1 < top && w >= 6 && d >= 6 {
            furnish_room(out, x0, z0, w, d, fy_floor, f, r4);
        }
    }

    // Вход: дверь с южной стороны и фонарь над ней.
    let door_x = (w / 2).clamp(1, (w - 2).max(1));
    let door_z = d - 1;
    out.push((x0 + door_x, floor_y, z0 + door_z, AIR));
    out.push((x0 + door_x, floor_y + 1, z0 + door_z, AIR));
    out.push((x0 + door_x, floor_y + 2, z0 + door_z, LAMP));

    // Крыша: парапет, а у высоких — будка с антенной.
    if r4 < 0.6 {
        for x in 0..w {
            for z in 0..d {
                let edge = x == 0 || z == 0 || x == w - 1 || z == d - 1;
                if edge {
                    out.push((x0 + x, top + 1, z0 + z, wall));
                }
            }
        }
    }
    if h > 26 && w >= 8 && d >= 8 {
        build_roof_hut(out, x0, z0, w, d, top, qx, qz, seed);
    }
    // Фонари по углам крыши у высоких домов — город видно ночью.
    if h > 14 {
        for (ox, oz) in [(0, 0), (w - 1, 0), (0, d - 1), (w - 1, d - 1)] {
            out.push((x0 + ox, top + 1, z0 + oz, LAMP));
        }
    }
}

/// Сдвиг двери по длинной стороне фасада.
fn door_along(w: i32, d: i32) -> i32 {
    let _ = d;
    (w / 2).clamp(1, (w - 2).max(1))
}

/// Стиль стены дома по номеру квартала и случайному значению.
fn pick_wall(qx: i32, qz: i32, r: f32) -> BlockId {
    let mix = (terrain::hash2f(qx, qz, 0x3A11) as f32 + r) * 0.5;
    if mix < 0.40 {
        BRICK
    } else if mix < 0.80 {
        PLANKS
    } else {
        STONE
    }
}

/// Будка на крыше с антенной.
#[allow(clippy::too_many_arguments)]
fn build_roof_hut(
    out: &mut Vec<(i32, i32, i32, BlockId)>,
    x0: i32,
    z0: i32,
    w: i32,
    d: i32,
    top: i32,
    qx: i32,
    qz: i32,
    seed: u32,
) {
    let r5 = terrain::hash2f(qx, qz, seed ^ 0x2C6D) as f32;
    let cx0 = x0 + w / 2 - 2;
    let cz0 = z0 + d / 2 - 2;
    for x in 0..4 {
        for z in 0..4 {
            let edge = x == 0 || z == 0 || x == 3 || z == 3;
            if !edge {
                continue;
            }
            if z == 3 && x == 2 {
                continue; // дверь
            }
            let win = (x + z) % 3 == 0;
            let b = if win { GLASS } else { PLANKS };
            out.push((cx0 + x, top + 1, cz0 + z, b));
            out.push((cx0 + x, top + 2, cz0 + z, b));
        }
    }
    for x in 0..4 {
        for z in 0..4 {
            out.push((cx0 + x, top + 3, cz0 + z, COBBLE));
        }
    }
    let ax = cx0 + 1;
    let az = cz0 + 1;
    let ah = 4 + (r5 * 5.0) as i32;
    for y in 1..=ah {
        out.push((ax, top + 3 + y, az, if y == ah { LAMP } else { LOG }));
    }
}

/// Мебель в комнате одного этажа (внутри контура пятна).
#[allow(clippy::too_many_arguments)]
fn furnish_room(
    out: &mut Vec<(i32, i32, i32, BlockId)>,
    x0: i32,
    z0: i32,
    w: i32,
    d: i32,
    y: i32,
    floor: i32,
    r: f32,
) {
    let mut put = |x: i32, z: i32, b: BlockId| {
        if x > 0 && z > 0 && x < w - 1 && z < d - 1 {
            out.push((x0 + x, y, z0 + z, b));
        }
    };
    // Кровать у северной стены.
    let bed_x = 2 + (r * (w - 5).max(1) as f32) as i32;
    let bed_x = bed_x.clamp(1, w - 3);
    put(bed_x, 1, PLANKS);
    put(bed_x + 1, 1, PLANKS);
    put(bed_x, 1, COBBLE);
    // Стол посередине.
    let tx = (w / 2).clamp(2, w - 3);
    let tz = (d / 2).clamp(2, d - 3);
    put(tx, tz, PLANKS);
    put(tx - 1, tz, LOG);
    put(tx + 1, tz, LOG);
    // Полка вдоль южной стены.
    let shelf = if (floor & 1) == 0 { BRICK } else { COBBLE };
    for x in 1..w - 1 {
        if x % 2 == 0 {
            put(x, d - 2, shelf);
        }
    }
    // Светильник на потолке.
    out.push((x0 + tx, y + 2, z0 + tz, LAMP));
}

// ---------- Общественные здания ----------

#[allow(clippy::too_many_arguments)]
fn build_civic(
    out: &mut Vec<(i32, i32, i32, BlockId)>,
    kind: CivicKind,
    x0: i32,
    z0: i32,
    w: i32,
    d: i32,
    floor_y: i32,
    h: i32,
    qx: i32,
    qz: i32,
    seed: u32,
    cfg: &CityConfig,
) {
    match kind {
        CivicKind::PowerPlant => build_power_plant(out, x0, z0, w, d, floor_y, qx, qz, seed, cfg),
        CivicKind::Square => build_square(out, x0, z0, w, d, floor_y, qx, qz, seed),
        CivicKind::Stadium => build_stadium(out, x0, z0, w, d, floor_y, h),
        CivicKind::Hospital => {
            build_generic_civic(out, x0, z0, w, d, floor_y, h, BRICK, 0x40, seed);
        }
        CivicKind::School => {
            build_generic_civic(out, x0, z0, w, d, floor_y, h, PLANKS, 0x30, seed);
        }
        CivicKind::Market => {
            build_generic_civic(out, x0, z0, w, d, floor_y, h, PLANKS, 0x50, seed);
        }
        CivicKind::Station => {
            build_generic_civic(out, x0, z0, w, d, floor_y, h, STONE, 0x60, seed);
        }
        CivicKind::FireStation => {
            build_generic_civic(out, x0, z0, w, d, floor_y, h, BRICK, 0x70, seed);
        }
    }
}

/// Универсальное общественное здание: стены с крупными окнами, вход,
/// крыша. Несколько меньше «орнамента», чем дом.
#[allow(clippy::too_many_arguments)]
fn build_generic_civic(
    out: &mut Vec<(i32, i32, i32, BlockId)>,
    x0: i32,
    z0: i32,
    w: i32,
    d: i32,
    floor_y: i32,
    h: i32,
    wall: BlockId,
    door_offset: i32,
    seed: u32,
) {
    let top = (floor_y + h).min(CY as i32 - 3);
    if top <= floor_y + 2 || w < 4 || d < 4 {
        return;
    }
    // Фундамент.
    for x in 0..w {
        for z in 0..d {
            let edge = x == 0 || z == 0 || x == w - 1 || z == d - 1;
            if edge {
                for y in (floor_y - 3)..floor_y {
                    out.push((x0 + x, y, z0 + z, STONE));
                }
            }
            out.push((x0 + x, floor_y - 1, z0 + z, PLANKS));
        }
    }
    // Стены с окнами (широкие витрины на первом этаже).
    for y in floor_y..top {
        for x in 0..w {
            for z in 0..d {
                let edge = x == 0 || z == 0 || x == w - 1 || z == d - 1;
                if !edge {
                    continue;
                }
                let corner = (x == 0 || x == w - 1) && (z == 0 || z == d - 1);
                // Та же локальная координата, что в жилом доме: стык чанков
                // режет структуру, но не меняет локальные координаты дома.
                let along = if z == 0 || z == d - 1 { x } else { z };
                let first_floor = y < floor_y + FLOOR_H;
                let window = !corner
                    && (first_floor && along % 2 == 1 && y > floor_y
                        || !first_floor && along % 3 == 1 && (y - floor_y) % FLOOR_H > 0 && (y - floor_y) % FLOOR_H < FLOOR_H - 1);
                let b = if window { GLASS } else { wall };
                out.push((x0 + x, y, z0 + z, b));
            }
        }
    }
    // Центральная дверь.
    let door_x = (w / 2).clamp(1, (w - 2).max(1));
    let door_z = d - 1;
    out.push((x0 + door_x, floor_y, z0 + door_z, AIR));
    out.push((x0 + door_x, floor_y + 1, z0 + door_z, AIR));
    // Крыша и парапет.
    for x in 0..w {
        for z in 0..d {
            out.push((x0 + x, top, z0 + z, COBBLE));
            let edge = x == 0 || z == 0 || x == w - 1 || z == d - 1;
            if edge {
                out.push((x0 + x, top + 1, z0 + z, wall));
            }
        }
    }
    // Флаг/антенна в центре крыши у больших зданий.
    if (door_offset != 0) && w >= 6 && d >= 6 {
        let cx = x0 + w / 2;
        let cz = z0 + d / 2;
        let flag = if seed % 2 == 0 { LAMP } else { GLASS };
        out.push((cx, top + 2, cz, LOG));
        out.push((cx, top + 3, cz, flag));
    }
}

/// ТЭЦ: низкое здание, машинный зал, дымовые трубы.
#[allow(clippy::too_many_arguments)]
fn build_power_plant(
    out: &mut Vec<(i32, i32, i32, BlockId)>,
    x0: i32,
    z0: i32,
    w: i32,
    d: i32,
    floor_y: i32,
    qx: i32,
    qz: i32,
    seed: u32,
    cfg: &CityConfig,
) {
    // Машинный зал: коробка 4 этажа, кирпич.
    build_generic_civic(out, x0, z0, w, d, floor_y, 4 * FLOOR_H, BRICK, 0x80, seed);
    let top = (floor_y + 4 * FLOOR_H).min(CY as i32 - 3);
    // Трубы: от 1 до `chimney_count`, высота от min до max.
    let n = cfg.chimney_count.clamp(0, 8).max(1).min((w / 4).max(1));
    let hmin = cfg.chimney_height_min.max(10);
    let hmax = cfg.chimney_height_max.max(hmin);
    for i in 0..n {
        let fx = (i as f32 + 0.5) / n as f32;
        let cx = x0 + (w as f32 * fx) as i32;
        let cx = cx.clamp(x0 + 1, x0 + w - 2);
        let cz = z0 + d / 3;
        let r = terrain::hash2f(qx + i, qz, seed ^ 0xC11A) as f32;
        let ch_h = hmin + ((hmax - hmin) as f32 * r) as i32;
        for y in floor_y..(floor_y + ch_h).min(CY as i32 - 2) {
            out.push((cx, y, cz, BRICK));
        }
        let top_y = (floor_y + ch_h).min(CY as i32 - 2);
        out.push((cx, top_y, cz, STONE));
        out.push((cx, top_y + 1, cz, LAMP));
    }
    let _ = top;
}

/// Площадь: мощёная площадка с фонтаном в центре.
#[allow(clippy::too_many_arguments)]
fn build_square(
    out: &mut Vec<(i32, i32, i32, BlockId)>,
    x0: i32,
    z0: i32,
    w: i32,
    d: i32,
    floor_y: i32,
    qx: i32,
    qz: i32,
    seed: u32,
) {
    for x in 0..w {
        for z in 0..d {
            let edge = x == 0 || z == 0 || x == w - 1 || z == d - 1;
            // Мощение и бордюр.
            out.push((x0 + x, floor_y - 1, z0 + z, if edge { STONE } else { COBBLE }));
        }
    }
    // Фонтан: чаша 3x3 с водой и столбик в центре.
    let cx = x0 + w / 2;
    let cz = z0 + d / 2;
    for dx in -1..=1 {
        for dz in -1..=1 {
            let b = if dx == 0 && dz == 0 { STONE } else { WATER };
            out.push((cx + dx, floor_y, cz + dz, b));
            out.push((cx + dx, floor_y - 1, cz + dz, STONE));
        }
    }
    out.push((cx, floor_y + 1, cz, STONE));
    out.push((cx, floor_y + 2, cz, STONE));
    out.push((cx, floor_y + 3, cz, LAMP));
    // Деревья по углам площади.
    for (ox, oz) in [(1, 1), (w - 2, 1), (1, d - 2), (w - 2, d - 2)] {
        if w >= 5 && d >= 5 {
            let r = terrain::hash2f(qx + ox, qz + oz, seed ^ 0x7EE5);
            if r > 0.35 {
                let tx = x0 + ox;
                let tz = z0 + oz;
                for y in 0..4 {
                    out.push((tx, floor_y + y, tz, LOG));
                }
                for dx in -2..=2 {
                    for dz in -2..=2 {
                        if dx * dx + dz * dz <= 5 {
                            out.push((tx + dx, floor_y + 4, tz + dz, LEAVES));
                            out.push((tx + dx, floor_y + 5, tz + dz, LEAVES));
                        }
                    }
                }
            }
        }
    }
}

/// Стадион: чаша трибун и зелёное поле.
#[allow(clippy::too_many_arguments)]
fn build_stadium(
    out: &mut Vec<(i32, i32, i32, BlockId)>,
    x0: i32,
    z0: i32,
    w: i32,
    d: i32,
    floor_y: i32,
    h: i32,
) {
    let rows = 4i32;
    for x in 0..w {
        for z in 0..d {
            let edge_x = (x).min(w - 1 - x);
            let edge_z = (z).min(d - 1 - z);
            let ring = edge_x.min(edge_z);
            if ring < rows {
                // Трибуны поднимаются к краю.
                let height = (rows - ring).min(h / FLOOR_H - 1).max(1);
                for y in 0..height {
                    out.push((x0 + x, floor_y + y, z0 + z, STONE));
                }
                out.push((x0 + x, floor_y + height, z0 + z, COBBLE));
            } else {
                // Поле — трава, борозды через 3.
                let field = if (x / 3 + z / 3) % 2 == 0 { GRASS } else { COBBLE };
                out.push((x0 + x, floor_y - 1, z0 + z, field));
            }
        }
    }
    // Табло над северной трибуной.
    let cx = x0 + w / 2;
    let cz = z0 + 1;
    let ty = floor_y + rows + 2;
    for dx in -2..=2 {
        for dy in 0..3 {
            out.push((cx + dx, ty + dy, cz, if dy == 1 { LAMP } else { STONE }));
        }
    }
}

// ---------- План чанка ----------

/// Колонка плана: все блоки одного `(wx, wz)`.
#[derive(Clone, Debug)]
pub struct PlanColumn {
    pub wx: i32,
    pub wz: i32,
    pub blocks: Vec<(i32, BlockId)>,
}

/// План застройки для чанка: какие здания его пересекают и какие блоки
/// они кладут. Отдельно хранит "перекрывающие" блоки (двери `AIR`), которые
/// нужно ставить после стен.
pub struct Plan {
    columns: Vec<PlanColumn>,
    overrides: Vec<(i32, i32, i32, BlockId)>,
    /// Битовая карта занятых домом колонок локально в чанке (для быстрой
    /// проверки спавна и размещения).
    occupied: Vec<u8>,
    bx: i32,
    bz: i32,
}

impl Plan {
    /// Собрать план для чанка, лежащего в (bx, bz).
    pub fn new(bx: i32, bz: i32, seed: u32, cfg: &CityConfig) -> Plan {
        let mut columns: Vec<(i32, i32, Vec<(i32, BlockId)>)> = Vec::new();
        let mut overrides = Vec::new();
        let mut occupied = vec![0u8; (crate::world::CX) * (crate::world::CZ)];

        let step = grid::step(cfg).max(1);
        let qx0 = (bx - cfg.max_footprint - 1).div_euclid(step);
        let qx1 = (bx + crate::world::CX as i32 + cfg.max_footprint).div_euclid(step);
        let qz0 = (bz - cfg.max_footprint - 1).div_euclid(step);
        let qz1 = (bz + crate::world::CZ as i32 + cfg.max_footprint).div_euclid(step);

        for qz in qz0..=qz1 {
            for qx in qx0..=qx1 {
                let Some(st) = structure_at(qx, qz, seed, cfg) else {
                    continue;
                };
                // Быстрое отсечение. Порог 1: колонки вплотную за границей
                // чанка нужны, чтобы стена на стыке была одинаковой.
                if st.x0 + st.w <= bx - 1 || st.x0 >= bx + crate::world::CX as i32 + 1 {
                    continue;
                }
                if st.z0 + st.d <= bz - 1 || st.z0 >= bz + crate::world::CZ as i32 + 1 {
                    continue;
                }
                for &(wx, y, wz, b) in &st.blocks {
                    let lx = wx - bx;
                    let lz = wz - bz;
                    // Только колонки внутри этого чанка: соседний чанк сам
                    // видит их со своего края (структуры детерминированы по
                    // мировым координатам), так что швы совпадают.
                    if lx < 0 || lz < 0 || lx >= crate::world::CX as i32 || lz >= crate::world::CZ as i32 {
                        continue;
                    }
                    occupied[lz as usize * crate::world::CX + lx as usize] = 1;
                    if b == AIR {
                        overrides.push((wx, y, wz, AIR));
                        continue;
                    }
                    let idx = columns.iter().position(|(x, z, _)| *x == wx && *z == wz);
                    match idx {
                        Some(i) => columns[i].2.push((y, b)),
                        None => columns.push((wx, wz, vec![(y, b)])),
                    }
                }
            }
        }

        Plan {
            columns: columns
                .into_iter()
                .map(|(wx, wz, blocks)| {
                    let mut blocks = blocks;
                    blocks.sort_by_key(|&(y, _)| y);
                    PlanColumn { wx, wz, blocks }
                })
                .collect(),
            overrides,
            occupied,
            bx,
            bz,
        }
    }

    pub fn columns(&self) -> &[PlanColumn] {
        &self.columns
    }

    pub fn overrides(&self) -> &[(i32, i32, i32, BlockId)] {
        &self.overrides
    }

    /// Занята ли колонка зданием (в координатах этого плана).
    pub fn blocks_in_column(&self, wx: i32, wz: i32) -> bool {
        let lx = wx - self.bx;
        let lz = wz - self.bz;
        if lx < 0 || lz < 0 || lx >= crate::world::CX as i32 || lz >= crate::world::CZ as i32 {
            return false;
        }
        self.occupied[lz as usize * crate::world::CX + lx as usize] != 0
    }
}
