//! Сборка геометрии чанка: только видимые грани, мировые координаты, UV, свет.

use crate::blocks::*;
use crate::texgen::tile_uv;
use crate::world::{World, CX, CY, CZ, SEA_LEVEL};

/// Формат вершины (интерлив): pos3, uv2, light3
pub const FLOATS_PER_VERTEX: usize = 8;

/// Углы грани в локальных координатах куба (0..1).
///
/// Вершины идут парами `(u0, v0, u1, v1, u2, v2)`: порядок треугольников
/// против часовой стрелки, если смотреть снаружи. UV у каждой вершины свой —
/// раньше здесь был один общий массив `FACE_UV` на все грани, и все шесть
/// вершин получали один и тот же угол тайла. Отсюда «кирпичи сползают»:
/// текстура растягивалась из одной точки, а не ложилась на квадрат.
const FACE_CORNERS: [[[f32; 3]; 6]; 6] = [
    // +X: смотрим вправо, v растёт вверх по миру
    [
        [1.0, 0.0, 1.0],
        [1.0, 0.0, 0.0],
        [1.0, 1.0, 0.0],
        [1.0, 0.0, 1.0],
        [1.0, 1.0, 0.0],
        [1.0, 1.0, 1.0],
    ],
    // -X
    [
        [0.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
        [0.0, 1.0, 1.0],
        [0.0, 0.0, 0.0],
        [0.0, 1.0, 1.0],
        [0.0, 1.0, 0.0],
    ],
    // +Y: верхняя грань, u по x, v по z
    [
        [0.0, 1.0, 1.0],
        [1.0, 1.0, 1.0],
        [1.0, 1.0, 0.0],
        [0.0, 1.0, 1.0],
        [1.0, 1.0, 0.0],
        [0.0, 1.0, 0.0],
    ],
    // -Y: низ, порядок обратный верхнему
    [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [1.0, 0.0, 1.0],
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 1.0],
        [0.0, 0.0, 1.0],
    ],
    // +Z
    [
        [0.0, 0.0, 1.0],
        [1.0, 0.0, 1.0],
        [1.0, 1.0, 1.0],
        [0.0, 0.0, 1.0],
        [1.0, 1.0, 1.0],
        [0.0, 1.0, 1.0],
    ],
    // -Z
    [
        [1.0, 0.0, 0.0],
        [0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [1.0, 1.0, 0.0],
    ],
];

/// UV каждой вершины каждой грани: 0 — левый низ тайла, 1 — правый верх.
///
/// Порядок вершин совпадает с `FACE_CORNERS`. UV не общие на грань, а
/// поштучно: иначе квадрат текстуры не натягивается на квадрат грани.
const FACE_UVS: [[[f32; 2]; 6]; 6] = [
    // +X: (z, y)
    [
        [0.0, 1.0],
        [1.0, 1.0],
        [1.0, 0.0],
        [0.0, 1.0],
        [1.0, 0.0],
        [0.0, 0.0],
    ],
    // -X
    [
        [0.0, 1.0],
        [1.0, 1.0],
        [1.0, 0.0],
        [0.0, 1.0],
        [1.0, 0.0],
        [0.0, 0.0],
    ],
    // +Y: (x, z)
    [
        [0.0, 1.0],
        [1.0, 1.0],
        [1.0, 0.0],
        [0.0, 1.0],
        [1.0, 0.0],
        [0.0, 0.0],
    ],
    // -Y
    [
        [0.0, 0.0],
        [1.0, 0.0],
        [1.0, 1.0],
        [0.0, 0.0],
        [1.0, 1.0],
        [0.0, 1.0],
    ],
    // +Z: (x, y)
    [
        [0.0, 1.0],
        [1.0, 1.0],
        [1.0, 0.0],
        [0.0, 1.0],
        [1.0, 0.0],
        [0.0, 0.0],
    ],
    // -Z
    [
        [0.0, 1.0],
        [1.0, 1.0],
        [1.0, 0.0],
        [0.0, 1.0],
        [1.0, 0.0],
        [0.0, 0.0],
    ],
];

/// Освещение неба в точке (0..1). Чем глубже — тем темнее.
#[inline]
fn sky_light(top: i32, y: i32) -> f32 {
    if y > top {
        1.0
    } else if y == top {
        0.92
    } else {
        let depth = (top - y) as f32;
        (0.92 - depth * 0.045).max(0.52)
    }
}

/// Построить меш одного чанка: (непрозрачный, прозрачный)
pub fn build_mesh(world: &World, cx: i32, cz: i32) -> (Vec<f32>, Vec<f32>) {
    let mut opaque: Vec<f32> = Vec::with_capacity(32 * 1024);
    let mut alpha: Vec<f32> = Vec::with_capacity(4 * 1024);

    let bx = cx * CX as i32;
    let bz = cz * CZ as i32;

    let Some(chunk) = world.chunk(cx, cz) else {
        return (opaque, alpha);
    };
    let blocks = &chunk.blocks;

    // Быстрый доступ к блоку: внутри чанка — из массива, снаружи — через мир
    let get = |x: i32, y: i32, z: i32| -> BlockId {
        if y < 0 || y >= CY as i32 {
            return AIR;
        }
        if x >= 0 && x < CX as i32 && z >= 0 && z < CZ as i32 {
            blocks[(y as usize) << 10 | ((z as usize) << 5) | (x as usize)]
        } else {
            world.get(bx + x, y, bz + z)
        }
    };

    // Верхние точки колонок с рамкой в 1 блок
    let mut tops = [[0i32; CX + 2]; CZ + 2];
    for z in 0..(CZ + 2) {
        for x in 0..(CX + 2) {
            tops[z][x] = world.column_top(bx + x as i32 - 1, bz + z as i32 - 1);
        }
    }

    let mut y_max = 0usize;
    for z in 0..CZ {
        for x in 0..CX {
            let t = tops[z + 1][x + 1];
            if t as usize > y_max {
                y_max = t as usize;
            }
        }
    }
    // Запас в 4 блока: над самой высокой опорой есть крона и вода до уровня моря.
    y_max = (y_max + 4).max(SEA_LEVEL as usize + 1).min(CY - 1);

    for y in 0..=y_max {
        for z in 0..CZ {
            for x in 0..CX {
                let b = get(x as i32, y as i32, z as i32);
                if b == AIR {
                    continue;
                }
                let transparent = is_transparent(b);
                let out: &mut Vec<f32> = if transparent { &mut alpha } else { &mut opaque };

                for face in 0..6 {
                    let fv = FACE_VEC[face];
                    let nx = x as i32 + fv[0];
                    let ny = y as i32 + fv[1];
                    let nz = z as i32 + fv[2];
                    let nb = get(nx, ny, nz);
                    if !face_visible(b, nb) {
                        continue;
                    }
                    if b == WATER && nb == WATER && face == FACE_PY {
                        continue;
                    }

                    let uv = tile_uv(face_tile(b, face));
                    let shade_f = FACE_SHADE[face];

                    let ntop = if ny >= CY as i32 || ny < 0 {
                        ny
                    } else if nx < 0 || nx >= CX as i32 || nz < 0 || nz >= CZ as i32 {
                        world.column_top(bx + nx, bz + nz)
                    } else {
                        tops[(nz as usize) + 1][(nx as usize) + 1]
                    };
                    let light = sky_light(ntop, ny);
                    let emit = if light_emit(b) > 0 { 1.0 } else { 0.0 };

                    let corners = &FACE_CORNERS[face];
                    let uvs = &FACE_UVS[face];
                    for c in 0..6 {
                        let p = &corners[c];
                        let uvf = &uvs[c];
                        // UV берём из тайла в атласе и разводим по углам
                        // грани: `uv[0..2]` — левый низ тайла, `uv[2..4]` —
                        // правый верх.
                        let u = if uvf[0] > 0.5 { uv[2] } else { uv[0] };
                        let v = if uvf[1] > 0.5 { uv[3] } else { uv[1] };
                        // Мировые координаты — чанк смещён на своё место
                        out.push(bx as f32 + x as f32 + p[0]);
                        out.push(y as f32 + p[1]);
                        out.push(bz as f32 + z as f32 + p[2]);
                        out.push(u);
                        out.push(v);
                        out.push(shade_f);
                        out.push(light);
                        out.push(emit);
                    }
                }
            }
        }
    }
    (opaque, alpha)
}
