//! Блоки: идентификаторы, свойства, тайлы текстур.

pub type BlockId = u8;

pub const AIR: BlockId = 0;
pub const GRASS: BlockId = 1;
pub const DIRT: BlockId = 2;
pub const STONE: BlockId = 3;
pub const COBBLE: BlockId = 4;
pub const SAND: BlockId = 5;
pub const LOG: BlockId = 6;
pub const PLANKS: BlockId = 7;
pub const LEAVES: BlockId = 8;
pub const GLASS: BlockId = 9;
pub const BRICK: BlockId = 10;
pub const OBSIDIAN: BlockId = 11;
pub const LAVA: BlockId = 12;
pub const WATER: BlockId = 13;
pub const PORTAL: BlockId = 14;
pub const LAMP: BlockId = 15;
pub const BEDROCK: BlockId = 16;
pub const SNOW: BlockId = 17;

// Взрывчатка.
//
// Это те самые «бум-бум вещи»: раньше в игре были только заряды, которые
// приклеиваются к стене и взрываются через 3 секунды. Теперь есть блоки-
// взрывчатка, которые игроки ставят на карте, как в Minecraft: поджигаешь
// — взрывается через полсекунды, сносит всё вокруг.
pub const TNT: BlockId = 18;
/// Усилитель взрыва: взрывается вдвое сильнее TNT.
pub const TNT_BIG: BlockId = 19;

pub const NUM_BLOCKS: usize = 20;

// Индексы тайлов в атласе
pub const T_GRASS_TOP: u8 = 0;
pub const T_GRASS_SIDE: u8 = 1;
pub const T_DIRT: u8 = 2;
pub const T_STONE: u8 = 3;
pub const T_COBBLE: u8 = 4;
pub const T_SAND: u8 = 5;
pub const T_LOG_SIDE: u8 = 6;
pub const T_LOG_TOP: u8 = 7;
pub const T_PLANKS: u8 = 8;
pub const T_LEAVES: u8 = 9;
pub const T_GLASS: u8 = 10;
pub const T_BRICK: u8 = 11;
pub const T_OBSIDIAN: u8 = 12;
pub const T_LAVA: u8 = 13;
pub const T_WATER: u8 = 14;
pub const T_PORTAL: u8 = 15;
pub const T_LAMP: u8 = 16;
pub const T_BEDROCK: u8 = 17;
pub const T_SNOW: u8 = 18;
pub const T_SNOW_SIDE: u8 = 19;
pub const T_SUN: u8 = 20;
pub const T_MOON: u8 = 21;
// Взрывчатка.
pub const T_TNT: u8 = 22;
pub const T_TNT_SIDE: u8 = 23;

// Спрайты сущностей (билборды). Раньше их «текстура» была случайным
// тайлом атласа, поэтому человечки и машины выглядели как ходячие
// блоки. Теперь у каждой сущности свой тайл с узнаваемой картинкой.
pub const T_NPC_TOP: u8 = 24;
pub const T_NPC_BODY: u8 = 25;
pub const T_CAR: u8 = 26;
pub const T_TRUCK: u8 = 27;
pub const T_TANK: u8 = 28;
pub const T_BOMB_TNT: u8 = 29;
pub const T_BOMB_THERM: u8 = 30;
pub const T_BOMB_NUKE: u8 = 31;

pub const TILE_COUNT: usize = 32;

/// Случайный сид нового мира: берём текущее время в миллисекундах и
/// перемешиваем, чтобы два запуска подряд не давали одинаковый мир.
pub fn random_seed() -> u32 {
    use std::time::{SystemTime, UNIX_EPOCH};
    let ns = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9E3779B97F4A7C15);
    let mut x = ns ^ (0x9E3779B97F4A7C15u64.rotate_left(19));
    x ^= x >> 29;
    x = x.wrapping_mul(0xBF58476D1CE4E5B9);
    x ^= x >> 32;
    (x as u32).max(1)
}

/// Разобрать сид из строки, которую набрал игрок: числа в 10-й и 16-й
/// системе, либо хеш от слова. Пустая строка — случайный сид.
pub fn parse_seed(s: &str) -> u32 {
    let t = s.trim();
    if t.is_empty() {
        return random_seed();
    }
    if let Ok(v) = t.parse::<u32>() {
        return v.max(1);
    }
    if let Some(h) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        if let Ok(v) = u32::from_str_radix(h, 16) {
            return v.max(1);
        }
    }
    // Слово вроде «mama» превращаем в число (FNV-1a), иначе пусть остаётся
    // случайный: неверный сид хуже предсказуемого.
    let mut h: u32 = 0x811C9DC5;
    for b in t.as_bytes() {
        h ^= *b as u32;
        h = h.wrapping_mul(0x01000193);
    }
    h.max(1)
}

/// Грань куба
pub const FACE_PX: usize = 0;
pub const FACE_NX: usize = 1;
pub const FACE_PY: usize = 2;
pub const FACE_NY: usize = 3;
pub const FACE_PZ: usize = 4;
pub const FACE_NZ: usize = 5;

#[inline]
pub fn is_air(b: BlockId) -> bool {
    b == AIR
}

/// Твёрдый ли блок для столкновений
#[inline]
pub fn is_solid(b: BlockId) -> bool {
    !matches!(b, AIR | WATER | LAVA | PORTAL)
}

/// Непрозрачный: перекрывает соседние грани
#[inline]
pub fn is_opaque(b: BlockId) -> bool {
    !matches!(b, AIR | WATER | GLASS | PORTAL | LEAVES)
}

/// Блок, который нужно рисовать отдельным проходом с прозрачностью
#[inline]
pub fn is_transparent(b: BlockId) -> bool {
    matches!(b, WATER | GLASS | PORTAL | LAVA)
}

#[inline]
pub fn is_liquid(b: BlockId) -> bool {
    matches!(b, WATER | LAVA)
}

/// Источник света блока (0..15)
#[inline]
pub fn light_emit(b: BlockId) -> u8 {
    match b {
        LAMP | PORTAL => 15,
        LAVA => 12,
        _ => 0,
    }
}

/// Является ли грань блока видимой рядом с соседом `n`
#[inline]
pub fn face_visible(b: BlockId, n: BlockId) -> bool {
    if b == n && (is_transparent(b) || b == LEAVES) {
        return false;
    }
    !is_opaque(n)
}

/// Тайл текстуры для грани
#[inline]
pub fn face_tile(b: BlockId, face: usize) -> u8 {
    match b {
        GRASS => match face {
            FACE_PY => T_GRASS_TOP,
            FACE_NY => T_DIRT,
            _ => T_GRASS_SIDE,
        },
        DIRT => T_DIRT,
        STONE => T_STONE,
        COBBLE => T_COBBLE,
        SAND => T_SAND,
        LOG => {
            if face == FACE_PY || face == FACE_NY {
                T_LOG_TOP
            } else {
                T_LOG_SIDE
            }
        }
        PLANKS => T_PLANKS,
        LEAVES => T_LEAVES,
        GLASS => T_GLASS,
        BRICK => T_BRICK,
        OBSIDIAN => T_OBSIDIAN,
        LAVA => T_LAVA,
        WATER => T_WATER,
        PORTAL => T_PORTAL,
        LAMP => T_LAMP,
        BEDROCK => T_BEDROCK,
        TNT | TNT_BIG => {
            if face == FACE_PY || face == FACE_NY {
                T_TNT
            } else {
                T_TNT_SIDE
            }
        }
        SNOW => {
            if face == FACE_PY || face == FACE_NY {
                T_SNOW
            } else {
                T_SNOW_SIDE
            }
        }
        _ => T_STONE,
    }
}

/// Нормаль грани
pub const FACE_VEC: [[i32; 3]; 6] = [
    [1, 0, 0],
    [-1, 0, 0],
    [0, 1, 0],
    [0, -1, 0],
    [0, 0, 1],
    [0, 0, -1],
];

/// Затенение грани (имитация освещения)
pub const FACE_SHADE: [f32; 6] = [0.80, 0.72, 1.0, 0.50, 0.90, 0.66];

/// Названия для меню/справки
pub const BLOCK_NAMES: [&str; NUM_BLOCKS] = [
    "ВОЗДУХ",
    "ТРАВА",
    "ЗЕМЛЯ",
    "КАМЕНЬ",
    "БУЛЫЖНИК",
    "ПЕСОК",
    "ДЕРЕВО",
    "ДОСКИ",
    "ЛИСТВА",
    "СТЕКЛО",
    "КИРПИЧ",
    "ОБСИДИАН",
    "ЛАВА",
    "ВОДА",
    "ПОРТАЛ",
    "ФОНАРЬ",
    "ПОРОДА",
    "СНЕГ",
    "ТНТ",
    "ТНТ МЕГА",
];

/// Набор блоков в хотбаре (по порядку)
pub const HOTBAR: [BlockId; 12] = [
    GRASS, DIRT, STONE, COBBLE, SAND, LOG, PLANKS, LEAVES, GLASS, BRICK, OBSIDIAN, LAMP,
];
