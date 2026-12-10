//! Сохранение мира: RLE-сжатие изменённых блоков.

use crate::player::Player;
use crate::world::{World, CHUNK_BLOCKS};

const MAGIC: &[u8; 4] = b"RCW1";

/// Записать мир в байты
pub fn save(world: &World, player: &Player) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&world.seed.to_le_bytes());

    // Позиция и поворот игрока
    out.extend_from_slice(&player.pos.x.to_le_bytes());
    out.extend_from_slice(&player.pos.y.to_le_bytes());
    out.extend_from_slice(&player.pos.z.to_le_bytes());
    out.extend_from_slice(&player.yaw.to_le_bytes());
    out.extend_from_slice(&player.pitch.to_le_bytes());

    let chunks: Vec<_> = world.chunks.iter().filter(|(_, c)| !c.edits.is_empty()).collect();
    out.extend_from_slice(&(chunks.len() as u32).to_le_bytes());
    for ((cx, cz), chunk) in chunks {
        out.extend_from_slice(&cx.to_le_bytes());
        out.extend_from_slice(&cz.to_le_bytes());
        // RLE по полному массиву блоков
        let rle = rle_encode(&chunk.blocks);
        out.extend_from_slice(&(rle.len() as u32).to_le_bytes());
        out.extend_from_slice(&rle);
    }
    out
}

fn rle_encode(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() / 4);
    let mut i = 0;
    while i < data.len() {
        let b = data[i];
        let mut run = 1usize;
        while i + run < data.len() && data[i + run] == b && run < 0xFFFF {
            run += 1;
        }
        out.push(b);
        out.push((run & 0xFF) as u8);
        out.push((run >> 8) as u8);
        i += run;
    }
    out
}

fn rle_decode(data: &[u8], out: &mut [u8]) {
    let mut i = 0;
    let mut pos = 0usize;
    while i + 2 < data.len() + 1 && pos < out.len() {
        if i + 2 >= data.len() + 1 {
            break;
        }
        if i + 2 > data.len() {
            break;
        }
        let b = data[i];
        let run = data[i + 1] as usize | ((data[i + 2] as usize) << 8);
        for _ in 0..run {
            if pos < out.len() {
                out[pos] = b;
            }
            pos += 1;
        }
        i += 3;
    }
}

pub struct Loaded {
    pub world: World,
    pub player_pos: [f32; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub ok: bool,
}

fn rd_f32(d: &[u8], o: usize) -> f32 {
    f32::from_le_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]])
}

fn rd_i32(d: &[u8], o: usize) -> i32 {
    i32::from_le_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]])
}

fn rd_u32(d: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]])
}

/// Загрузить мир из байтов. Если данных нет/они битые — создаёт новый мир.
pub fn load(data: &[u8], default_seed: u32) -> Loaded {
    if data.len() < 8 || &data[0..4] != MAGIC {
        let w = World::new(default_seed);
        let spawn = Player::spawn_for(&w);
        return Loaded { world: w, player_pos: spawn, yaw: 0.0, pitch: 0.0, ok: false };
    }
    let seed = rd_u32(data, 4);
    let mut world = World::new(seed);
    let mut o = 8;
    let px = rd_f32(data, o);
    let py = rd_f32(data, o + 4);
    let pz = rd_f32(data, o + 8);
    let yaw = rd_f32(data, o + 12);
    let pitch = rd_f32(data, o + 16);
    o += 20;

    let n = rd_u32(data, o) as usize;
    o += 4;
    for _ in 0..n {
        if o + 12 > data.len() {
            break;
        }
        let cx = rd_i32(data, o);
        let cz = rd_i32(data, o + 4);
        let len = rd_u32(data, o + 8) as usize;
        o += 12;
        if o + len > data.len() {
            break;
        }
        let chunk = world.get_or_gen(cx, cz);
        let mut blocks = vec![0u8; CHUNK_BLOCKS];
        rle_decode(&data[o..o + len], &mut blocks);
        chunk.blocks = blocks;
        chunk.compute_top_pub();
        chunk.dirty = true;
        o += len;
    }
    Loaded { world, player_pos: [px, py, pz], yaw, pitch, ok: true }
}
