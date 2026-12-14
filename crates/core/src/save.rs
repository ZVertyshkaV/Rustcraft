//! Сохранение мира: RLE-сжатие изменённых блоков.

use crate::player::Player;
use crate::world::{World, CHUNK_BLOCKS};

const MAGIC: &[u8; 4] = b"RCW3";
/// Предыдущая версия: те же правки, но без времени суток и сумки.
const MAGIC_V2: &[u8; 4] = b"RCW2";
/// Старая версия файла — читаем, но пишем уже в RCW3.
const MAGIC_OLD: &[u8; 4] = b"RCW1";

/// Дополнительное состояние игры, которое тоже надо помнить между
/// запусками. Раньше сохранялись только мир и игрок: при перезапуске
/// время суток прыгало на утро, а весь собранный инвентарь пропадал —
/// это выглядело как обнуление прогресса.
pub struct Extras<'a> {
    pub time: f32,
    pub hotbar: &'a [(u8, u32)],
    pub bag: &'a [(u8, u32)],
}

/// Записать мир в байты
pub fn save(world: &World, player: &Player, extras: &Extras) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&world.seed.to_le_bytes());
    // Вид генерации: без него город после перезапуска становился лесом.
    out.push(match world.gen {
        crate::world::GenKind::Terrain => 0u8,
        crate::world::GenKind::City => 1u8,
    });

    // Позиция и поворот игрока
    out.extend_from_slice(&player.pos.x.to_le_bytes());
    out.extend_from_slice(&player.pos.y.to_le_bytes());
    out.extend_from_slice(&player.pos.z.to_le_bytes());
    out.extend_from_slice(&player.yaw.to_le_bytes());
    out.extend_from_slice(&player.pitch.to_le_bytes());

    // Время суток — в хвост заголовка, до списка чанков.
    out.extend_from_slice(&extras.time.to_le_bytes());

    // Сумка и хотбар: список (иконка, количество). Пустые ячейки не пишем.
    for slots in [extras.hotbar, extras.bag] {
        out.extend_from_slice(&(slots.len() as u32).to_le_bytes());
        for (icon, count) in slots {
            out.push(*icon);
            out.extend_from_slice(&count.to_le_bytes());
        }
    }

    // Собираем правки из ДВУХ мест: загруженные чанки и те, что уже выгружены
    // в `saved_edits`. Раньше брались только загруженные, и всё, что игрок
    // изменил вдали от себя, пропадало из файла.
    let mut all: Vec<((i32, i32), Vec<(u32, u8)>)> = Vec::new();
    for (&key, chunk) in world.chunks.iter() {
        if !chunk.edits.is_empty() {
            all.push((key, chunk.edits.clone()));
        }
    }
    for (&key, edits) in world.saved_edits.iter() {
        if edits.is_empty() {
            continue;
        }
        // Загруженный чанк уже добавлен выше — его правки полнее, пропускаем.
        if world.chunks.contains_key(&key) {
            continue;
        }
        all.push((key, edits.clone()));
    }

    let chunks = all;
    out.extend_from_slice(&(chunks.len() as u32).to_le_bytes());
    for ((cx, cz), chunk) in chunks {
        out.extend_from_slice(&cx.to_le_bytes());
        out.extend_from_slice(&cz.to_le_bytes());
        // Пишем только сами правки, а не весь массив блоков: 128 КБ на чанк
        // ради десятка выкопанных блоков — слишком дорого.
        let mut rle = Vec::new();
        rle.extend_from_slice(&(chunk.len() as u32).to_le_bytes());
        for &(i, b) in chunk.iter() {
            rle.extend_from_slice(&i.to_le_bytes());
            rle.push(b);
        }
        out.extend_from_slice(&(rle.len() as u32).to_le_bytes());
        out.extend_from_slice(&rle);
    }
    out
}

/// RLE-кодирование полного массива блоков. Нужно только для чтения старых
/// файлов формата RCW1 — новый формат пишет список правок, а не весь чанк.
#[allow(dead_code)]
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
    // Пара (блок, длина) — ровно 3 байта. Раньше условие стояло как
    // `i + 2 < data.len() + 1`, что при i + 2 == data.len() читало data[i + 2]
    // за границей среза и паниковало на битом файле.
    while i + 3 <= data.len() && pos < out.len() {
        let b = data[i];
        let run = data[i + 1] as usize | ((data[i + 2] as usize) << 8);
        // run == 0 в битом файле зациклил бы while навсегда — пропускаем.
        if run == 0 {
            i += 3;
            continue;
        }
        let end = (pos + run).min(out.len());
        for slot in &mut out[pos..end] {
            *slot = b;
        }
        pos = end;
        i += 3;
    }
}

pub struct Loaded {
    pub world: World,
    pub player_pos: [f32; 3],
    pub yaw: f32,
    pub pitch: f32,
    /// Время суток; если в файле его не было — утро.
    pub time: f32,
    /// Хотбар: (иконка, количество).
    pub hotbar: Vec<(u8, u32)>,
    /// Сумка: (иконка, количество).
    pub bag: Vec<(u8, u32)>,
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
    let magic_ok = data.len() >= 8
        && (&data[0..4] == MAGIC || &data[0..4] == MAGIC_V2 || &data[0..4] == MAGIC_OLD);
    if !magic_ok {
        let mut w = World::new(default_seed);
        let (sx, sz) = (w.spawn[0], w.spawn[2]);
        w.ensure_around(sx, sz, 2);
        let spawn = Player::spawn_for(&w);
        return Loaded {
            world: w,
            player_pos: spawn,
            yaw: 0.0,
            pitch: 0.0,
            time: 0.0,
            hotbar: Vec::new(),
            bag: Vec::new(),
            ok: false,
        };
    }
    let new_format = &data[0..4] == MAGIC;
    let has_extras = new_format || &data[0..4] == MAGIC_V2;
    let seed = rd_u32(data, 4);
    let mut o = 8;

    // В RCW2 сразу после сида лежит байт вида генерации.
    let gen = if new_format {
        let g = match data.get(8) {
            Some(1) => crate::world::GenKind::City,
            _ => crate::world::GenKind::Terrain,
        };
        o += 1;
        g
    } else {
        crate::world::GenKind::Terrain
    };
    let mut world = World::with_kind(seed, gen);
    if data.len() < o + 24 {
        let spawn = Player::spawn_for(&world);
        return Loaded {
            world,
            player_pos: spawn,
            yaw: 0.0,
            pitch: 0.0,
            time: 0.0,
            hotbar: Vec::new(),
            bag: Vec::new(),
            ok: false,
        };
    }
    let px = rd_f32(data, o);
    let py = rd_f32(data, o + 4);
    let pz = rd_f32(data, o + 8);
    let yaw = rd_f32(data, o + 12);
    let pitch = rd_f32(data, o + 16);
    o += 20;

    // RCW3: время суток и содержимое сумки. Старые файлы этих полей
    // не содержат — читаем их с нулями, игра просто начнётся с утра.
    let mut time = 0.0f32;
    let mut hotbar: Vec<(u8, u32)> = Vec::new();
    let mut bag: Vec<(u8, u32)> = Vec::new();
    if new_format && o + 4 <= data.len() {
        time = rd_f32(data, o);
        o += 4;
        for dst in [&mut hotbar, &mut bag] {
            if o + 4 > data.len() {
                break;
            }
            let cnt = rd_u32(data, o) as usize;
            o += 4;
            for _ in 0..cnt {
                if o + 5 > data.len() {
                    break;
                }
                dst.push((data[o], rd_u32(data, o + 1)));
                o += 5;
            }
        }
    }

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
        let payload = &data[o..o + len];
        if new_format {
            // RCW2: список правок (индекс, блок). Чанк генерируется заново,
            // поэтому генератор всегда даёт базу, а правки накладываются сверху.
            let mut edits: Vec<(u32, u8)> = Vec::new();
            if payload.len() >= 4 {
                let cnt = rd_u32(payload, 0) as usize;
                let mut q = 4;
                for _ in 0..cnt {
                    if q + 5 > payload.len() {
                        break;
                    }
                    let idx = rd_u32(payload, q);
                    let b = payload[q + 4];
                    if (idx as usize) < CHUNK_BLOCKS {
                        edits.push((idx, b));
                    }
                    q += 5;
                }
            }
            if !edits.is_empty() {
                world.saved_edits.insert((cx, cz), edits);
            }
        } else {
            // RCW1: полный массив блоков под RLE. Старые файлы читаем как есть.
            let chunk = world.get_or_gen(cx, cz);
            let mut blocks = vec![0u8; CHUNK_BLOCKS];
            rle_decode(payload, &mut blocks);
            chunk.blocks = blocks;
            chunk.compute_top_pub();
            chunk.dirty = true;
            chunk.modified = true;
        }
        o += len;
    }
    let _ = has_extras;
    Loaded { world, player_pos: [px, py, pz], yaw, pitch, time, hotbar, bag, ok: true }
}
