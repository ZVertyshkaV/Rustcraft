//! Процедурная генерация текстурного атласа (без внешних файлов).
//! Атлас 256x256, сетка 8x8 по 32x32 пикселя.

use crate::blocks::*;

pub const TILE: usize = 32;
pub const GRID: usize = 8;
pub const ATLAS: usize = TILE * GRID; // 256

#[inline]
fn h2(x: u32, y: u32, s: u32) -> u32 {
    let mut v = x.wrapping_mul(0x9E37_79B9) ^ y.wrapping_mul(0x85EB_CA6B) ^ s.wrapping_mul(0xC2B2_AE35);
    v ^= v >> 13;
    v = v.wrapping_mul(0x27D4_EB2D);
    v ^= v >> 16;
    v
}

#[inline]
fn rnd(x: u32, y: u32, s: u32) -> f32 {
    (h2(x, y, s) & 0xffff) as f32 / 65535.0
}

#[inline]
fn put(buf: &mut [u8], x: usize, y: usize, r: u8, g: u8, b: u8, a: u8) {
    let i = (y * ATLAS + x) * 4;
    buf[i] = r;
    buf[i + 1] = g;
    buf[i + 2] = b;
    buf[i + 3] = a;
}

#[inline]
fn mix(a: (u8, u8, u8), b: (u8, u8, u8), t: f32) -> (u8, u8, u8) {
    let t = t.clamp(0.0, 1.0);
    (
        (a.0 as f32 + (b.0 as f32 - a.0 as f32) * t) as u8,
        (a.1 as f32 + (b.1 as f32 - a.1 as f32) * t) as u8,
        (a.2 as f32 + (b.2 as f32 - a.2 as f32) * t) as u8,
    )
}

#[inline]
fn shade(c: (u8, u8, u8), k: f32) -> (u8, u8, u8) {
    (
        (c.0 as f32 * k).min(255.0) as u8,
        (c.1 as f32 * k).min(255.0) as u8,
        (c.2 as f32 * k).min(255.0) as u8,
    )
}

pub struct Painter<'a> {
    pub buf: &'a mut [u8],
    pub ox: usize,
    pub oy: usize,
}

impl<'a> Painter<'a> {
    pub fn px(&mut self, x: usize, y: usize, c: (u8, u8, u8), a: u8) {
        if x < TILE && y < TILE {
            put(self.buf, self.ox + x, self.oy + y, c.0, c.1, c.2, a);
        }
    }
    /// Заливка плитки функцией от координат
    pub fn fill<F: Fn(usize, usize) -> ((u8, u8, u8), u8)>(&mut self, f: F) {
        for y in 0..TILE {
            for x in 0..TILE {
                let (c, a) = f(x, y);
                self.px(x, y, c, a);
            }
        }
    }
}

/// Сгенерировать атлас RGBA
pub fn build_atlas() -> Vec<u8> {
    let mut buf = vec![0u8; ATLAS * ATLAS * 4];
    for tile in 0..TILE_COUNT {
        let ox = (tile % GRID) * TILE;
        let oy = (tile / GRID) * TILE;
        let mut p = Painter { buf: &mut buf, ox, oy };
        paint_tile(tile as u8, &mut p);
    }
    buf
}

fn noise_col(x: usize, y: usize, base: (u8, u8, u8), amp: f32, seed: u32) -> (u8, u8, u8) {
    let r = rnd(x as u32, y as u32, seed);
    shade(base, 1.0 - amp * 0.5 + r * amp)
}

fn paint_tile(tile: u8, p: &mut Painter) {
    match tile {
        // Тайлы спрайтов сущностей: человечек, машина, грузовик, танк,
        // бомба, термит и ядерный заряд. Раньше всё это рисовалось
        // плоскими цветными прямоугольниками, и на Vulkan «текстура»
        // попадала в атлас случайным тайлом. Теперь у каждой сущности
        // своя узнаваемая картинка.
        T_NPC_TOP => p.fill(|x, y| {
            if x < 5 || x > 26 || y < 5 || y > 26 {
                ((0, 0, 0), 0)
            } else {
                // лицо: глаза и рот
                let eye = (y == 12 && (x == 10 || x == 21))
                    || (y == 13 && (x == 10 || x == 21));
                let mouth = y == 20 && x >= 13 && x <= 18;
                if eye || mouth {
                    ((40, 30, 25), 255)
                } else {
                    (noise_col(x, y, (232, 190, 150), 0.12, 501), 255)
                }
            }
        }),
        T_NPC_BODY => p.fill(|x, y| {
            if x < 5 || x > 26 || y < 5 || y > 26 {
                ((0, 0, 0), 0)
            } else if y < 12 {
                // волосы
                (noise_col(x, y, (74, 54, 36), 0.25, 502), 255)
            } else if y < 26 {
                // одежда
                let collar = y < 15 && (x < 12 || x > 19);
                if collar {
                    ((214, 220, 228), 255)
                } else {
                    (noise_col(x, y, (60, 110, 200), 0.22, 503), 255)
                }
            } else {
                ((0, 0, 0), 0)
            }
        }),
        T_CAR => p.fill(|x, y| {
            if x < 2 || x > 29 || y < 6 || y > 25 {
                ((0, 0, 0), 0)
            } else if y < 12 {
                // крыша и стёкла
                if x > 8 && x < 23 {
                    ((110, 160, 210), 255)
                } else {
                    ((160, 30, 30), 255)
                }
            } else if y < 22 {
                (noise_col(x, y, (190, 40, 40), 0.15, 504), 255)
            } else {
                // колёса
                if (x > 3 && x < 9) || (x > 22 && x < 28) {
                    ((25, 25, 28), 255)
                } else {
                    ((120, 120, 125), 255)
                }
            }
        }),
        T_TRUCK => p.fill(|x, y| {
            if x < 2 || x > 29 || y < 4 || y > 26 {
                ((0, 0, 0), 0)
            } else if y < 12 {
                // кабина
                if x > 5 && x < 16 {
                    ((130, 180, 225), 255)
                } else {
                    ((40, 75, 150), 255)
                }
            } else if y < 22 {
                // кузов
                (noise_col(x, y, (230, 230, 235), 0.10, 505), 255)
            } else if (x > 3 && x < 9) || (x > 21 && x < 28) {
                ((25, 25, 28), 255)
            } else {
                ((90, 90, 95), 255)
            }
        }),
        T_TANK => p.fill(|x, y| {
            if x < 2 || x > 29 || y < 6 || y > 26 {
                ((0, 0, 0), 0)
            } else if y < 13 {
                // башня
                if x > 11 && x < 21 {
                    ((45, 70, 35), 255)
                } else {
                    ((70, 95, 55), 255)
                }
            } else if y < 21 {
                (noise_col(x, y, (78, 100, 58), 0.20, 506), 255)
            } else {
                // гусеницы
                if (y % 4) == 0 {
                    ((30, 32, 28), 255)
                } else {
                    ((55, 58, 50), 255)
                }
            }
        }),
        T_BOMB_TNT => p.fill(|x, y| {
            if x < 5 || x > 26 || y < 5 || y > 26 {
                ((0, 0, 0), 0)
            } else if y >= 9 && y <= 22 {
                // красная обёртка с жёлтой полосой
                if y >= 13 && y <= 18 {
                    ((240, 210, 40), 255)
                } else {
                    (noise_col(x, y, (190, 40, 30), 0.18, 507), 255)
                }
            } else {
                ((0, 0, 0), 0)
            }
        }),
        T_BOMB_THERM => p.fill(|x, y| {
            if x < 5 || x > 26 || y < 5 || y > 26 {
                ((0, 0, 0), 0)
            } else {
                // белый корпус с оранжевой искрой
                let spark = (x as i32 - 16).abs() + (y as i32 - 16).abs() < 5;
                if spark {
                    ((255, 140, 20), 255)
                } else {
                    (noise_col(x, y, (235, 235, 240), 0.08, 508), 255)
                }
            }
        }),
        T_BOMB_NUKE => p.fill(|x, y| {
            if x < 5 || x > 26 || y < 5 || y > 26 {
                ((0, 0, 0), 0)
            } else {
                // зелёный корпус с жёлтым знаком
                let mark = (x as i32 - 16).abs() < 2 && (y as i32 - 16).abs() < 6;
                if mark {
                    ((250, 230, 40), 255)
                } else {
                    (noise_col(x, y, (40, 160, 50), 0.18, 509), 255)
                }
            }
        }),
        T_GRASS_TOP => p.fill(|x, y| {
            let c = noise_col(x, y, (96, 156, 68), 0.30, 11);
            let c = if rnd(x as u32, y as u32, 12) > 0.93 { (78, 132, 56) } else { c };
            (c, 255)
        }),
        T_GRASS_SIDE => p.fill(|x, y| {
            if y < 7 || (y < 11 && rnd(x as u32, 0, 21) > 0.55) {
                (noise_col(x, y, (92, 148, 64), 0.28, 31), 255)
            } else {
                (noise_col(x, y, (134, 96, 67), 0.22, 32), 255)
            }
        }),
        T_DIRT => p.fill(|x, y| {
            let mut c = noise_col(x, y, (134, 96, 67), 0.26, 41);
            if rnd(x as u32, y as u32, 42) > 0.9 {
                c = shade(c, 0.78);
            }
            (c, 255)
        }),
        T_STONE => p.fill(|x, y| {
            let mut c = noise_col(x, y, (128, 128, 130), 0.20, 51);
            if (x * 7 + y * 13) % 29 == 0 {
                c = shade(c, 0.82);
            }
            (c, 255)
        }),
        T_COBBLE => p.fill(|x, y| {
            // Камни со швами
            let cx = x / 8;
            let cy = y / 8;
            let jitter = rnd(cx as u32, cy as u32, 61);
            let edge = x % 8 == 0 || y % 8 == 0 || (x % 8 == 7 && jitter > 0.5);
            if edge {
                ((60, 60, 62), 255)
            } else {
                let base = mix((110, 110, 112), (150, 150, 152), jitter);
                (noise_col(x, y, base, 0.18, 62), 255)
            }
        }),
        T_SAND => p.fill(|x, y| (noise_col(x, y, (222, 208, 150), 0.14, 71), 255)),
        T_LOG_SIDE => p.fill(|x, y| {
            let stripe = ((x as f32 * 0.9).sin() * 0.5 + 0.5) * 0.25;
            let mut c = mix((92, 66, 40), (124, 90, 56), stripe);
            c = noise_col(x, y, c, 0.16, 81);
            if x % 11 == 3 {
                c = shade(c, 0.82);
            }
            (c, 255)
        }),
        T_LOG_TOP => p.fill(|x, y| {
            let dx = x as f32 - 15.5;
            let dy = y as f32 - 15.5;
            let d = (dx * dx + dy * dy).sqrt();
            let ring = ((d * 1.6).sin() * 0.5 + 0.5) * 0.3;
            let c = mix((150, 116, 74), (110, 82, 50), ring);
            if d > 13.5 {
                ((86, 62, 38), 255)
            } else {
                (noise_col(x, y, c, 0.12, 82), 255)
            }
        }),
        T_PLANKS => p.fill(|x, y| {
            let row = y / 8;
            let seam = y % 8 == 0 || (x + row * 9) % 16 == 0;
            if seam {
                ((112, 78, 46), 255)
            } else {
                (noise_col(x, y, (176, 136, 88), 0.12, 91 + row as u32), 255)
            }
        }),
        T_LEAVES => p.fill(|x, y| {
            let r = rnd(x as u32, y as u32, 101);
            let mut c = noise_col(x, y, (56, 118, 48), 0.35, 102);
            if r > 0.86 {
                c = shade(c, 0.72);
            }
            (c, 255)
        }),
        T_GLASS => p.fill(|x, y| {
            let border = x < 2 || y < 2 || x > TILE - 3 || y > TILE - 3;
            if border {
                ((206, 226, 236), 190)
            } else if rnd(x as u32, y as u32, 111) > 0.985 {
                ((220, 240, 250), 120)
            } else {
                ((255, 255, 255), 0)
            }
        }),
        T_BRICK => p.fill(|x, y| {
            let row = y / 8;
            let off = if row % 2 == 0 { 0 } else { 8 };
            let mortar = y % 8 == 0 || (x + off) % 16 == 0;
            if mortar {
                ((186, 176, 168), 255)
            } else {
                (noise_col(x, y, (158, 74, 58), 0.14, 121 + row as u32), 255)
            }
        }),
        T_OBSIDIAN => p.fill(|x, y| {
            let c = noise_col(x, y, (26, 16, 42), 0.5, 131);
            if rnd(x as u32, y as u32, 132) > 0.97 {
                ((62, 34, 96), 255)
            } else {
                (c, 255)
            }
        }),
        T_LAVA => p.fill(|x, y| {
            let w = ((x as f32 * 0.4).sin() + (y as f32 * 0.31).cos()) * 0.25 + 0.5;
            let c = mix((190, 60, 10), (255, 190, 40), w + rnd(x as u32, y as u32, 141) * 0.3);
            (c, 255)
        }),
        T_WATER => p.fill(|x, y| {
            let w = ((x as f32 * 0.5 + y as f32 * 0.2).sin() * 0.5 + 0.5) * 0.2;
            let c = mix((40, 90, 190), (70, 130, 220), w);
            let c = noise_col(x, y, c, 0.08, 151);
            (c, 165)
        }),
        T_PORTAL => p.fill(|x, y| {
            let dx = x as f32 - 15.5;
            let dy = y as f32 - 15.5;
            let d = (dx * dx + dy * dy).sqrt();
            let sw = ((d * 0.7 - (x + y) as f32 * 0.15).sin() * 0.5 + 0.5) * 0.6;
            let c = mix((96, 30, 168), (196, 120, 255), sw);
            (c, 200)
        }),
        T_LAMP => p.fill(|x, y| {
            let grid = (x % 8 == 0) || (y % 8 == 0);
            if grid {
                ((150, 120, 60), 255)
            } else {
                let c = mix((255, 240, 170), (255, 214, 96), rnd(x as u32, y as u32, 161));
                (c, 255)
            }
        }),
        T_BEDROCK => p.fill(|x, y| {
            let r = rnd(x as u32 / 3, y as u32 / 3, 171);
            let c = mix((44, 44, 46), (96, 96, 98), r);
            (noise_col(x, y, c, 0.2, 172), 255)
        }),
        T_SNOW => p.fill(|x, y| (noise_col(x, y, (238, 244, 250), 0.08, 181), 255)),
        T_SNOW_SIDE => p.fill(|x, y| {
            if y < 6 {
                (noise_col(x, y, (238, 244, 250), 0.08, 182), 255)
            } else {
                (noise_col(x, y, (134, 96, 67), 0.22, 183), 255)
            }
        }),
        // ТНТ: красные полосы с белыми вставками, как в оригинале.
        T_TNT => p.fill(|x, y| {
            // Сверху и снизу — белая полоса, середина — красная с буквами.
            if y < 4 || y > 27 {
                (noise_col(x, y, (232, 232, 232), 0.06, 201), 255)
            } else {
                (noise_col(x, y, (200, 40, 30), 0.12, 202), 255)
            }
        }),
        T_TNT_SIDE => p.fill(|x, y| {
            // Бок: красный фон, в середине белая лента с чёрными «ТНТ».
            if (y >= 12 && y <= 19) && (x >= 3 && x <= 28) {
                // Белая лента с надписью: тёмные штрихи образуют буквы.
                let letter = ((x - 3) / 5) % 3;
                let inside = (x - 3) % 5;
                let dark = inside <= 1 || (inside == 3 && (y == 13 || y == 17));
                let _ = letter;
                if dark {
                    ((26, 26, 26), 255)
                } else {
                    ((236, 236, 236), 255)
                }
            } else {
                (noise_col(x, y, (200, 40, 30), 0.12, 203), 255)
            }
        }),
        T_SUN => p.fill(|x, y| {
            let dx = x as f32 - 15.5;
            let dy = y as f32 - 15.5;
            let d = (dx * dx + dy * dy).sqrt();
            if d < 9.0 {
                ((255, 250, 210), 255)
            } else if d < 11.5 {
                ((255, 236, 150), 180)
            } else {
                ((0, 0, 0), 0)
            }
        }),
        T_MOON => p.fill(|x, y| {
            let dx = x as f32 - 15.5;
            let dy = y as f32 - 15.5;
            let d = (dx * dx + dy * dy).sqrt();
            if d < 8.5 {
                let c = mix((228, 232, 240), (196, 202, 214), rnd(x as u32 / 4, y as u32 / 4, 191));
                (c, 255)
            } else {
                ((0, 0, 0), 0)
            }
        }),
        _ => p.fill(|_, _| ((255, 0, 255), 255)),
    }
}

/// UV-координаты тайла (min_u, min_v, max_u, max_v)
pub fn tile_uv(tile: u8) -> [f32; 4] {
    let g = tile as usize % GRID;
    let r = tile as usize / GRID;
    let s = 1.0 / GRID as f32;
    // Отступ ровно в один тексель внутрь тайла. Меньше нельзя: при выборке
    // на границе сэмплер задевает соседний тайл атласа, и по краю каждой
    // грани проступает тёмная сетка.
    let pad = 1.0 / ATLAS as f32;
    [
        g as f32 * s + pad,
        r as f32 * s + pad,
        (g + 1) as f32 * s - pad,
        (r + 1) as f32 * s - pad,
    ]
}
