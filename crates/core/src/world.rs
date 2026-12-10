//! Мир: чанки, процедурная генерация ландшафта, доступ к блокам.

use crate::blocks::*;
use std::collections::HashMap;

pub const CX: usize = 32;
pub const CY: usize = 128;
pub const CZ: usize = 32;
const XZ: usize = CX * CZ; // 1024
pub const CHUNK_BLOCKS: usize = XZ * CY;

pub const SEA_LEVEL: i32 = 26;

#[inline]
pub fn idx(x: usize, y: usize, z: usize) -> usize {
    (y << 10) | (z << 5) | x
}

// ---------- Шум ----------

#[inline]
fn hash2(x: i32, z: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x27d4_eb2d) ^ (z as u32).wrapping_mul(0x1657_4b1b) ^ seed.wrapping_mul(0x9e37_79b9);
    h ^= h >> 15;
    h = h.wrapping_mul(0x85eb_ca6b);
    h ^= h >> 13;
    h = h.wrapping_mul(0xc2b2_ae35);
    h ^= h >> 16;
    (h & 0x00ff_ffff) as f32 / 16_777_216.0
}

#[inline]
fn smooth(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

/// Гладкий value-noise в диапазоне 0..1
fn value_noise(x: f32, z: f32, seed: u32) -> f32 {
    let x0 = x.floor();
    let z0 = z.floor();
    let fx = smooth(x - x0);
    let fz = smooth(z - z0);
    let (ix, iz) = (x0 as i32, z0 as i32);
    let a = hash2(ix, iz, seed);
    let b = hash2(ix + 1, iz, seed);
    let c = hash2(ix, iz + 1, seed);
    let d = hash2(ix + 1, iz + 1, seed);
    let ab = a + (b - a) * fx;
    let cd = c + (d - c) * fx;
    ab + (cd - ab) * fz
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
    fn new() -> Chunk {
        Chunk {
            blocks: vec![0u8; CHUNK_BLOCKS],
            top: vec![0u8; XZ],
            edits: Vec::new(),
            dirty: true,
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
}

impl World {
    pub fn new(seed: u32) -> World {
        let mut w = World {
            seed,
            chunks: HashMap::new(),
            spawn: [0.5, 40.0, 0.5],
        };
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
        let fx = x as f32;
        let fz = z as f32;
        let base = fbm(fx * 0.012, fz * 0.012, self.seed, 4);
        let hills = fbm(fx * 0.045, fz * 0.045, self.seed.wrapping_add(1000), 3);
        let ridge = fbm(fx * 0.0055, fz * 0.0055, self.seed.wrapping_add(2000), 3);
        let mountain = ((ridge - 0.55).max(0.0) * 2.6).powf(1.6);
        let h = 22.0 + base * 20.0 + hills * 6.0 + mountain * 34.0;
        h as i32
    }

    pub fn gen_chunk(&mut self, cx: i32, cz: i32) -> Chunk {
        let mut chunk = Chunk::new();
        let bx = cx * CX as i32;
        let bz = cz * CZ as i32;

        for z in 0..CZ {
            for x in 0..CX {
                let wx = bx + x as i32;
                let wz = bz + z as i32;
                let h = self.height_at(wx, wz);
                let h = h.clamp(2, CY as i32 - 20);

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
            None => AIR,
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
        let Some(c) = self.chunks.get_mut(&(cx, cz)) else {
            return false;
        };
        let i = idx(lx, lu, lz);
        if c.blocks[i] == b {
            return false;
        }
        c.blocks[i] = b;
        c.dirty = true;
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
            None => self.height_at(x, z).clamp(1, CY as i32 - 2),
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
            let c = self.gen_chunk(cx, cz);
            self.chunks.insert((cx, cz), c);
        }
        self.chunks.get_mut(&(cx, cz)).unwrap()
    }

    pub fn ensure_around(&mut self, px: f32, pz: f32, radius: i32) {
        let ccx = (px.floor() as i32) >> 5;
        let ccz = (pz.floor() as i32) >> 5;
        for dz in -radius..=radius {
            for dx in -radius..=radius {
                if dx * dx + dz * dz > radius * radius + radius {
                    continue;
                }
                let key = (ccx + dx, ccz + dz);
                if !self.chunks.contains_key(&key) {
                    let c = self.gen_chunk(key.0, key.1);
                    self.chunks.insert(key, c);
                }
            }
        }
    }

    /// Грубая проверка прогруженности чанка
    pub fn is_loaded(&self, cx: i32, cz: i32) -> bool {
        self.chunks.contains_key(&(cx, cz))
    }
}





