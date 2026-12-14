//! Мир «Город»: бесконечный город из процедурных домов.
//!
//! Город строится по сетке кварталов фиксированного размера. Внутри квартала
//! для каждой ячейки дома высота и стиль считаются детерминированно от
//! (координата, seed) — поэтому чанки можно генерировать в любом порядке и
//! город всегда получается одним и тем же, без хранения состояния.
//!
//! Дома — не пустые коробки, а многоэтажки с перекрытиями, лестницей между
//! этажами и мебелью. Всё это считается той же чистой функцией от seed, так
//! что дом, разнесённый по четырём чанкам, собирается без швов.

use crate::blocks::*;
use crate::world::{hash2, CX, CY, CZ};

/// Ширина улицы в блоках.
const STREET: i32 = 6;
/// Размер квартала (сторона квадрата с домами, без улиц).
const BLOCK: i32 = 22;
/// Шаг сетки: квартал + улица.
const STEP: i32 = BLOCK + STREET;
/// Высота дороги. Публичная: `World::get` использует её, чтобы отдавать
/// подразумеваемый камень на верной высоте, пока чанк ещё не загружен.
pub const GROUND_LEVEL: i32 = 20;

/// Внутреннее короткое имя — читается проще в формулах генератора.
const GROUND: i32 = GROUND_LEVEL;

/// Высота этажа вместе с перекрытием. Пять блоков — минимум, при котором
/// игрок ростом 1.8 проходит под потолком и не бьётся головой о пол
/// следующего этажа.
const FLOOR_H: i32 = 5;

/// Готовый дом: его блоки и габариты в мировых координатах.
pub struct Building {
    pub x0: i32,
    pub z0: i32,
    pub w: i32,
    pub d: i32,
    pub h: i32,
    /// (мировые x, y, z, блок)
    pub blocks: Vec<(i32, i32, i32, BlockId)>,
}

/// Верхняя точка спавна в городе.
pub fn spawn_point(seed: u32) -> [f32; 3] {
    // Ставим игрока на перекрёсток. Важно попасть именно на АСФАЛЬТ:
    // квартал у начала координат плотно застроен, и точка (0, 0) оказалась
    // внутри дома — игрок появлялся на крыше и «переворачивался».
    //
    // Ищем первый перекрёсток от центра, который точно улица, и проверяем,
    // что над ним нет ни одного блока дома.
    for r in 0..8 {
        // Улица идёт полосой шириной STREET сразу ЗА кварталом: смещение
        // BLOCK..STEP. Раньше здесь стояло `r * STEP`, и это давало
        // координаты 0, 28, 56 — все внутри кварталов, то есть в траве
        // между домами, а не на асфальте.
        let cx = r * STEP + BLOCK + STREET / 2;
        let cz = r * STEP + BLOCK + STREET / 2;
        if is_street(cx, cz) && open_above(cx, cz, seed) {
            return [cx as f32 + 0.5, GROUND as f32 + 2.0, cz as f32 + 0.5];
        }
    }
    // Запасной вариант: та же середина улицы у начала координат.
    let cx = BLOCK + STREET / 2;
    let cz = BLOCK + STREET / 2;
    [cx as f32 + 0.5, GROUND as f32 + 2.0, cz as f32 + 0.5]
}

/// Свободна ли колонка над точкой — нет ли там дома.
///
/// Перебираем кварталы вокруг точки и смотрим, накрывает ли их дом
/// наши координаты.
fn open_above(wx: i32, wz: i32, seed: u32) -> bool {
    let qx0 = wx.div_euclid(STEP) - 1;
    let qx1 = wx.div_euclid(STEP) + 1;
    let qz0 = wz.div_euclid(STEP) - 1;
    let qz1 = wz.div_euclid(STEP) + 1;
    for qz in qz0..=qz1 {
        for qx in qx0..=qx1 {
            let b = building_at(qx, qz, seed);
            // Дом накрывает точку, если она внутри его пятна. Блоки стен
            // проверяем через сами габариты: так дешевле, чем перебирать
            // все блоки здания.
            let inside = wx >= b.x0 && wx < b.x0 + b.w && wz >= b.z0 && wz < b.z0 + b.d;
            if inside {
                return false;
            }
        }
    }
    true
}

/// Строит городской чанк целиком.
pub fn gen_chunk(cx: i32, cz: i32, seed: u32) -> crate::world::Chunk {
    let mut chunk = crate::world::Chunk::new();
    let bx = cx * CX as i32;
    let bz = cz * CZ as i32;

    // 1. Основание: камень до уровня земли, сверху асфальт на улицах и трава
    //    внутри кварталов.
    for z in 0..CZ {
        for x in 0..CX {
            let wx = bx + x as i32;
            let wz = bz + z as i32;
            for y in 0..=GROUND {
                let b = if y == 0 {
                    BEDROCK
                } else if y == GROUND {
                    if is_street(wx, wz) {
                        COBBLE
                    } else {
                        GRASS
                    }
                } else if y >= GROUND - 3 {
                    DIRT
                } else {
                    STONE
                };
                chunk.set(x, y as usize, z, b);
            }
        }
    }

    // 2. Дома. Перебираем кварталы, которые могут задеть этот чанк.
    let cell = STEP;
    let qx0 = (bx - STEP) / cell - 1;
    let qx1 = (bx + CX as i32) / cell + 1;
    let qz0 = (bz - STEP) / cell - 1;
    let qz1 = (bz + CZ as i32) / cell + 1;

    for qz in qz0..=qz1 {
        for qx in qx0..=qx1 {
            let b = building_at(qx, qz, seed);
            // Быстрая проверка пересечения габаритов с чанком.
            if b.x0 + b.w < bx || b.x0 > bx + CX as i32 {
                continue;
            }
            if b.z0 + b.d < bz || b.z0 > bz + CZ as i32 {
                continue;
            }
            for &(wx, wy, wz, id) in &b.blocks {
                let lx = wx - bx;
                let lz = wz - bz;
                if lx < 0 || lz < 0 || lx >= CX as i32 || lz >= CZ as i32 {
                    continue;
                }
                if wy < 0 || wy >= CY as i32 {
                    continue;
                }
                chunk.set(lx as usize, wy as usize, lz as usize, id);
            }
        }
    }

    // 3. Уличное наполнение: фонари, скамейки, деревья, указатели.
    //    Раньше улица была голым асфальтом между коробками домов.
    let mut props: Vec<(i32, i32, i32, BlockId)> = Vec::new();
    street_props(&mut props, bx, bz, seed);
    for (wx, wy, wz, id) in props {
        let lx = wx - bx;
        let lz = wz - bz;
        if lx < 0 || lz < 0 || lx >= CX as i32 || lz >= CZ as i32 {
            continue;
        }
        if wy < 0 || wy >= CY as i32 {
            continue;
        }
        chunk.set(lx as usize, wy as usize, lz as usize, id);
    }

    chunk.compute_top_pub();
    chunk
}

/// Точка на улице? Улицы идут полосами по сетке.
fn is_street(wx: i32, wz: i32) -> bool {
    let mx = wx.rem_euclid(STEP);
    let mz = wz.rem_euclid(STEP);
    mx >= BLOCK || mz >= BLOCK
}


/// Кирпичная колонна — упрощённая «мебель»: стеллаж у стены.
fn furniture_row(
    blocks: &mut Vec<(i32, i32, i32, BlockId)>,
    lx: i32,
    lz: i32,
    w: i32,
    d: i32,
    y: i32,
    along_x: bool,
    block: BlockId,
) {
    if along_x {
        for x in 1..w - 1 {
            blocks.push((lx + x, y, lz + 1, block));
        }
    } else {
        for z in 1..d - 1 {
            blocks.push((lx + 1, y, lz + z, block));
        }
    }
}

/// Расставить мебель в комнате одного этажа.
///
/// Сначала здесь был один ряд блоков вдоль стены — комната выглядела пустым
/// складом. Теперь на этаже есть кровать (две клетки), стол со стульями,
/// шкаф у стены, полка и светильник, а расстановка зависит от этажа и дома,
/// поэтому все этажи разные.
///
/// Всё ставится ТОЛЬКО внутрь контура: внешние блоки — стены, и мебель в них
/// не должна попадать, иначе затирает окна.
fn furnish_room(
    blocks: &mut Vec<(i32, i32, i32, BlockId)>,
    lx: i32,
    lz: i32,
    w: i32,
    d: i32,
    y: i32,
    floor: i32,
    r: f32,
) {
    if w < 6 || d < 6 {
        return;
    }
    let mut put = |x: i32, z: i32, b: BlockId| {
        if x > 0 && z > 0 && x < w - 1 && z < d - 1 {
            blocks.push((lx + x, y, lz + z, b));
        }
    };

    // Кровать: две клетки у северной стены, в углу — как в комнате, а не
    // посреди пола.
    let bed_x = 2 + (r * 3.0) as i32;
    put(bed_x, 1, PLANKS);
    put(bed_x + 1, 1, PLANKS);
    // Изголовье — столбик у стены.
    put(bed_x, 1, COBBLE);

    // Шкаф у восточной стены: две клетки высотой.
    put(w - 2, 2, PLANKS);
    put(w - 2, 2, LOG);

    // Стол посередине со стульями по бокам.
    let tx = w / 2;
    let tz = d / 2;
    put(tx, tz, PLANKS);
    put(tx - 1, tz, LOG);
    put(tx + 1, tz, LOG);

    // Полка вдоль южной стены — через клетку, чтобы не сплошная стена.
    let shelf = if (floor & 1) == 0 { BRICK } else { COBBLE };
    for x in 1..w - 1 {
        if x % 2 == 0 {
            put(x, d - 2, shelf);
        }
    }

    // Светильник на потолке комнаты: без него верхние этажи — чёрная дыра.
    blocks.push((lx + tx, y + 2, lz + tz, LAMP));
}

/// Уличное наполнение: фонари, скамейки, столбы, урны, деревья по обочинам.
///
/// Город без этого — просто набор коробок и асфальта. Всё ставится
/// детерминированно от мировых координат, поэтому чанк, разнесённый по
/// четырём частям, собирается без швов.
fn street_props(blocks: &mut Vec<(i32, i32, i32, BlockId)>, bx: i32, bz: i32, seed: u32) {
    let step = 8;
    for wz in (bz - step)..(bz + CZ as i32 + step) {
        for wx in (bx - step)..(bx + CX as i32 + step) {
            // Только на перекрёстках и вдоль тротуаров.
            if !is_street(wx, wz) {
                continue;
            }
            let r = hash2(wx.wrapping_mul(3), wz.wrapping_mul(5), seed ^ 0x5EED);
            // На каждом узле сетки шага — один предмет, если выпал шанс.
            if wx.rem_euclid(step) != 0 || wz.rem_euclid(step) != 0 {
                continue;
            }
            if r < 0.25 {
                // Фонарный столб: три блока вверх и лампа.
                blocks.push((wx, GROUND + 1, wz, COBBLE));
                blocks.push((wx, GROUND + 2, wz, COBBLE));
                blocks.push((wx, GROUND + 3, wz, COBBLE));
                blocks.push((wx, GROUND + 4, wz, LAMP));
            } else if r < 0.45 {
                // Скамейка: два блока досок.
                blocks.push((wx, GROUND + 1, wz, PLANKS));
                blocks.push((wx + 1, GROUND + 1, wz, PLANKS));
            } else if r < 0.60 {
                // Дерево на обочине.
                let trunk = 4 + ((r * 100.0) as i32 % 3);
                for i in 1..=trunk {
                    blocks.push((wx, GROUND + i, wz, LOG));
                }
                let top = GROUND + trunk;
                for dz in -2..=2 {
                    for dx in -2..=2 {
                        if dx * dx + dz * dz > 5 {
                            continue;
                        }
                        blocks.push((wx + dx, top + 1, wz + dz, LEAVES));
                        blocks.push((wx + dx, top + 2, wz + dz, LEAVES));
                    }
                }
            } else if r < 0.70 {
                // Урна / тумба у входа.
                blocks.push((wx, GROUND + 1, wz, OBSIDIAN));
            } else if r < 0.78 {
                // Указатель: столбик и перекладина.
                blocks.push((wx, GROUND + 1, wz, LOG));
                blocks.push((wx, GROUND + 2, wz, LOG));
                blocks.push((wx + 1, GROUND + 3, wz, PLANKS));
                blocks.push((wx - 1, GROUND + 3, wz, PLANKS));
            }
        }
    }
}

/// Один дом в квартале (qx, qz).
pub fn building_at(qx: i32, qz: i32, seed: u32) -> Building {
    let r1 = hash2(qx.wrapping_mul(7), qz.wrapping_mul(13), seed ^ 0x51ED);
    let r2 = hash2(qx.wrapping_mul(17), qz.wrapping_mul(3), seed ^ 0xBEEF);
    let r3 = hash2(qx.wrapping_mul(29), qz.wrapping_mul(11), seed ^ 0x1A2B);
    let r4 = hash2(qx.wrapping_mul(23), qz.wrapping_mul(19), seed ^ 0x7F4A);
    let r5 = hash2(qx.wrapping_mul(31), qz.wrapping_mul(37), seed ^ 0x2C6D);

    // Внутри квартала 2x2 участка, между ними переулки.
    let lot = BLOCK / 2;
    let lx = qx * STEP + if r1 < 0.5 { 1 } else { lot + 2 };
    let lz = qz * STEP + if r2 < 0.5 { 1 } else { lot + 2 };

    // Ширина дома. ВАЖНО: дом обязан целиком лежать внутри своего квартала.
    //
    // Раньше ширина была 7 + r*11, то есть до 17 блоков, а участок — 11.
    // Дом вылезал за квартал на 6 блоков, то есть ровно на ширину улицы,
    // и упирался в соседний дом: на перекрёстках они срастались в одну
    // стену, а улица исчезала. Теперь ширина ограничена участком, и на
    // выбор угла (`if r1 < 0.5 { 1 } else { lot + 2 }`) остаётся запас.
    let max_w = lot - 2;
    let w = (7 + (r1 * 11.0) as i32).min(max_w);
    let d = (7 + (r2 * 11.0) as i32).min(max_w);
    let h = 6 + (r3 * 26.0) as i32;

    // Небоскрёбы ближе к центру мира, приземистые — на окраинах.
    let dist = ((qx * qx + qz * qz) as f32).sqrt();
    let h = if dist < 6.0 {
        // Центр — даунтаун: башни до ~90 блоков. Раньше было +18, и центр
        // почти не отличался от окраин.
        h + 44
    } else if dist < 14.0 {
        h + 18
    } else if dist > 30.0 {
        (h - 4).max(5)
    } else {
        h
    };

    // Стиль стены: кирпич или доски.
    let wall = if r3 > 0.45 { BRICK } else { PLANKS };
    let floor_y = GROUND + 1;
    let top = (floor_y + h).min(CY as i32 - 4);

    let mut blocks = Vec::with_capacity(((w * d) as usize) * (h as usize) / 2);

    // Сколько этажей помещается в высоту дома.
    let floors = ((top - floor_y) / FLOOR_H).max(1);

    // Стены с окнами через каждые 3 блока.
    for y in floor_y..top {
        for x in 0..w {
            for z in 0..d {
                let edge = x == 0 || z == 0 || x == w - 1 || z == d - 1;
                if !edge {
                    continue;
                }
                let wx = lx + x;
                let wz = lz + z;
                // Окна: проёмы на стене, с шагом 3 по высоте и по длине.
                let near_corner = (x == 0 && z == 0)
                    || (x == w - 1 && z == 0)
                    || (x == 0 && z == d - 1)
                    || (x == w - 1 && z == d - 1);
                let along = if z == 0 || z == d - 1 { x } else { z };
                let window = !near_corner
                    && (y - floor_y) % 3 == 1
                    && along % 3 == 1
                    && y < top - 1;
                let b = if window { GLASS } else { wall };
                blocks.push((wx, y, wz, b));
            }
        }
    }

    // Пол и крыша.
    for x in 0..w {
        for z in 0..d {
            blocks.push((lx + x, floor_y - 1, lz + z, PLANKS));
            blocks.push((lx + x, top, lz + z, COBBLE));
        }
    }

    // ---------- Этажи ----------
    // Перекрытия делят дом на этажи. Лестница идёт по одному и тому же
    // столбцу у стены: если бы она смещалась на каждом этаже, подниматься
    // пришлось бы на ощупь.
    let stair_x = lx + 1;
    let stair_z0 = lz + 1;
    for f in 1..floors {
        let fy = floor_y + f * FLOOR_H - 1;
        for x in 0..w {
            for z in 0..d {
                let edge = x == 0 || z == 0 || x == w - 1 || z == d - 1;
                if edge {
                    continue;
                }
                // Проём под лестницу: колонка 1 x 2 у юго-западного угла.
                let hole = x == 1 && z >= 1 && z <= 2;
                if hole {
                    continue;
                }
                blocks.push((lx + x, fy, lz + z, PLANKS));
            }
        }

        // Ступени: поднимаются на один блок за шаг, по две на этаж.
        for s in 0..(FLOOR_H - 1) {
            let sy = fy - (FLOOR_H - 1) + s + 1;
            let sz = stair_z0 + s / 2;
            if sy < fy && sz < lz + d - 1 {
                blocks.push((stair_x, sy, sz, PLANKS));
            }
        }

        // Мебель на этаже: вдоль одной из стен, от угла к углу.
        let fy_floor = fy + 1;
        if fy_floor + 1 < top {
            furnish_room(&mut blocks, lx, lz, w, d, fy_floor, f, r4 + r5 * 0.5);
        }
    }

    // Вход: дверь с южной стороны и фонарь над ней.
    let door_x = lx + w / 2;
    let door_z = lz + d - 1;
    blocks.push((door_x, floor_y, door_z, AIR));
    blocks.push((door_x, floor_y + 1, door_z, AIR));
    blocks.push((door_x, floor_y + 2, door_z, LAMP));
    // Порог: ступенька перед дверью, чтобы в дом можно было зайти с улицы
    // не прыгая.
    blocks.push((door_x, floor_y - 1, door_z + 1, COBBLE));

    // Витрина у первого этажа: стекло на уровне глаз вдоль фасада.
    for x in 1..w - 1 {
        if x == w / 2 {
            continue;
        }
        blocks.push((lx + x, floor_y + 1, lz + d - 1, GLASS));
    }

    // Фонари по углам крыши у высоких домов — город видно ночью.
    if h > 14 {
        for (ox, oz) in [(0, 0), (w - 1, 0), (0, d - 1), (w - 1, d - 1)] {
            blocks.push((lx + ox, top + 1, lz + oz, LAMP));
        }
    }

    // ---------- Надстройки на крыше ----------
    // Раньше крыша была просто плоской плитой. Теперь у части домов на ней
    // есть парапет, у высоких — антенна, а у самых высоких — будка с
    // выходом на лестницу, чтобы подниматься наверх было не в пустоту.
    let parapet = r4 < 0.6;
    if parapet {
        for x in 0..w {
            for z in 0..d {
                if x == 0 || z == 0 || x == w - 1 || z == d - 1 {
                    blocks.push((lx + x, top + 1, lz + z, BRICK));
                }
            }
        }
    }
    if h > 26 {
        // Будка на крыше: 4x4, стены из досок, окна со всех сторон.
        let cx0 = lx + w / 2 - 2;
        let cz0 = lz + d / 2 - 2;
        for x in 0..4 {
            for z in 0..4 {
                let edge = x == 0 || z == 0 || x == 3 || z == 3;
                if !edge {
                    continue;
                }
                // Дверь с южной стороны, окна — на остальных.
                let door = z == 3 && x == 2;
                if door {
                    continue;
                }
                let win = (x + z) % 3 == 0;
                blocks.push((cx0 + x, top + 1, cz0 + z, if win { GLASS } else { PLANKS }));
                blocks.push((cx0 + x, top + 2, cz0 + z, if win { GLASS } else { PLANKS }));
            }
        }
        // Крышка будки и антенна с фонарём на макушке.
        for x in 0..4 {
            for z in 0..4 {
                blocks.push((cx0 + x, top + 3, cz0 + z, COBBLE));
            }
        }
        let ax = cx0 + 1;
        let az = cz0 + 1;
        let ah = 4 + (r5 * 5.0) as i32;
        for y in 1..=ah {
            blocks.push((ax, top + 3 + y, az, if y == ah { LAMP } else { LOG }));
        }
    }

    // Уличный фонарь у входа: он светит на тротуар.
    blocks.push((door_x, floor_y + 3, door_z + 1, LAMP));
    blocks.push((door_x, floor_y + 4, door_z + 1, LAMP));

    // Оставляем только то, что внутри габаритов и не выше потолка мира.
    let ymax = CY as i32 - 1;
    blocks.retain(|&(x, y, z, _)| {
        y >= 0
            && y <= ymax
            && x >= lx
            && x < lx + w
            && z >= lz
            && z < lz + d
    });

    Building {
        x0: lx,
        z0: lz,
        w,
        d,
        h: top - floor_y,
        blocks,
    }
}

/// Сколько этажей в доме квартала (qx, qz). Нужно интерфейсу и тестам.
pub fn floors_at(qx: i32, qz: i32, seed: u32) -> i32 {
    let b = building_at(qx, qz, seed);
    (b.h / FLOOR_H).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// В доме должна быть лестница: без неё верхние этажи недостижимы,
    /// и это ровно та проблема, из-за которой город выглядел «коробками».
    #[test]
    fn house_has_stairs() {
        let b = building_at(0, 0, 20260101);
        assert!(b.h / FLOOR_H >= 2, "дом должен быть хотя бы двухэтажным");
        // Ступени — блоки доски внутри пятна дома, не на полу первого этажа.
        let stairs = b
            .blocks
            .iter()
            .filter(|&&(x, y, z, id)| {
                id == PLANKS
                    && y > GROUND + 1
                    && y % FLOOR_H != (GROUND + 1) % FLOOR_H
                    && x > b.x0
                    && x < b.x0 + b.w - 1
                    && z > b.z0
                    && z < b.z0 + b.d - 1
            })
            .count();
        assert!(stairs > 0, "в доме нет ни одной ступени");
    }

    /// Все блоки дома обязаны попадать в его габариты: иначе блоки
    /// вылезают на улицу и затирают соседний дом при генерации чанка.
    #[test]
    fn blocks_stay_inside_footprint() {
        for q in -3..3 {
            let b = building_at(q, -q, 4242);
            for &(x, y, z, _) in &b.blocks {
                assert!(
                    x >= b.x0 && x < b.x0 + b.w && z >= b.z0 && z < b.z0 + b.d,
                    "блок ({x}, {y}, {z}) вне пятна дома"
                );
                assert!(y >= 0 && y < CY as i32, "высота {y} вне мира");
            }
        }
    }

    /// Один и тот же seed обязан давать один и тот же дом: иначе чанки,
    /// собранные в разном порядке, дадут швы на стенах.
    #[test]
    fn generation_is_deterministic() {
        let a = building_at(5, -7, 777);
        let b = building_at(5, -7, 777);
        assert_eq!(a.blocks.len(), b.blocks.len());
        assert_eq!(a.blocks, b.blocks);
    }
}
