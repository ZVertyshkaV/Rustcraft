//! Сохранение мира: RLE-сжатие изменённых блоков.

use crate::player::Player;
use crate::world::{World, CHUNK_BLOCKS};

const MAGIC: &[u8; 4] = b"RCW4";
/// Предыдущая версия: те же правки, но без времени суток и сумки.
const MAGIC_V2: &[u8; 4] = b"RCW2";
/// Старая версия файла — читаем, но пишем уже в RCW4.
const MAGIC_OLD: &[u8; 4] = b"RCW1";
/// Версия с двумя измерениями: те же поля, но в хвосте лежит второе
/// измерение (лес или город) со своим временем и позицией входа.
const MAGIC_V3: &[u8; 4] = b"RCW3";

/// Дополнительное состояние игры, которое тоже надо помнить между
/// запусками. Раньше сохранялись только мир и игрок: при перезапуске
/// время суток прыгало на утро, а весь собранный инвентарь пропадал —
/// это выглядело как обнуление прогресса.
pub struct Extras<'a> {
    pub time: f32,
    pub hotbar: &'a [(u8, u32)],
    pub bag: &'a [(u8, u32)],
    /// Запасное измерение (второй мир), если оно есть.
    pub stash: Option<&'a StashExtra<'a>>,
}

/// Что сохраняется о запасном измерении — почти всё, что нужно, чтобы
/// вернуть игрока туда же после перезапуска.
pub struct StashExtra<'a> {
    pub world: &'a World,
    pub pos: [f32; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub time: f32,
    pub hotbar: &'a [(u8, u32)],
    pub bag: &'a [(u8, u32)],
}

/// Записать одно измерение (шапка, позиция игрока, время, правки).
///
/// Используется и для основного мира, и для запасного измерения: формат
/// у них одинаковый, отличает их только байт вида генерации.
fn write_dimension(out: &mut Vec<u8>, world: &World, pos: [f32; 3], yaw: f32, pitch: f32, time: f32,
                    hotbar: &[(u8, u32)], bag: &[(u8, u32)]) {
    out.extend_from_slice(&world.seed.to_le_bytes());
    // Вид генерации: без него город после перезапуска становился лесом.
    out.push(match world.gen {
        crate::world::GenKind::Terrain => 0u8,
        crate::world::GenKind::City => 1u8,
    });
    out.extend_from_slice(&pos[0].to_le_bytes());
    out.extend_from_slice(&pos[1].to_le_bytes());
    out.extend_from_slice(&pos[2].to_le_bytes());
    out.extend_from_slice(&yaw.to_le_bytes());
    out.extend_from_slice(&pitch.to_le_bytes());
    out.extend_from_slice(&time.to_le_bytes());
    for slots in [hotbar, bag] {
        out.extend_from_slice(&(slots.len() as u32).to_le_bytes());
        for (icon, count) in slots {
            out.push(*icon);
            out.extend_from_slice(&count.to_le_bytes());
        }
    }
    // Правки из ДВУХ мест: загруженные чанки и те, что уже выгружены
    // в `saved_edits`. Раньше брались только загруженные, и всё, что
    // изменили вдали от себя, пропадало из файла.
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
        if world.chunks.contains_key(&key) {
            continue;
        }
        all.push((key, edits.clone()));
    }
    out.extend_from_slice(&(all.len() as u32).to_le_bytes());
    for ((cx, cz), chunk) in all {
        out.extend_from_slice(&cx.to_le_bytes());
        out.extend_from_slice(&cz.to_le_bytes());
        let mut rle = Vec::new();
        rle.extend_from_slice(&(chunk.len() as u32).to_le_bytes());
        for &(i, b) in chunk.iter() {
            rle.extend_from_slice(&i.to_le_bytes());
            rle.push(b);
        }
        out.extend_from_slice(&(rle.len() as u32).to_le_bytes());
        out.extend_from_slice(&rle);
    }
}

/// Записать мир в байты.
///
/// Формат RCW4: основное измерение (как в RCW3) + хвост со запасным
/// измерением, если оно есть. Так игра помнит оба мира сразу: лес и город
/// остаются разными измерениями со своими постройками и временем суток.
pub fn save(world: &World, player: &Player, extras: &Extras) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    out.extend_from_slice(MAGIC);
    write_dimension(
        &mut out,
        world,
        [player.pos.x, player.pos.y, player.pos.z],
        player.yaw,
        player.pitch,
        extras.time,
        extras.hotbar,
        extras.bag,
    );
    // Запасное измерение: 0 — его нет, 1 — в хвосте идёт второе.
    match extras.stash {
        None => out.push(0),
        Some(s) => {
            out.push(1);
            write_dimension(
                &mut out,
                s.world,
                s.pos,
                s.yaw,
                s.pitch,
                s.time,
                s.hotbar,
                s.bag,
            );
        }
    }
    out
}

/// Второе измерение, сохранённое рядом с основным.
pub struct StashSave {
    pub world: World,
    pub pos: [f32; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub time: f32,
    pub hotbar: Vec<(u8, u32)>,
    pub bag: Vec<(u8, u32)>,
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
    /// Второе измерение, если оно сохранено (RCW4).
    pub stash: Option<StashSave>,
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

/// Прочитать одно измерение начиная с позиции `o`. Возвращает разобранное
/// состояние и новую позицию чтения.
fn read_dimension(
    data: &[u8],
    mut o: usize,
    new_format: bool,
    default_seed: u32,
) -> (World, [f32; 3], f32, f32, f32, Vec<(u8, u32)>, Vec<(u8, u32)>, usize) {
    let seed = rd_u32(data, o);
    o += 4;
    // В RCW2+ сразу после сида лежит байт вида генерации.
    let gen = if new_format {
        let g = match data.get(o) {
            Some(1) => crate::world::GenKind::City,
            _ => crate::world::GenKind::Terrain,
        };
        o += 1;
        g
    } else {
        crate::world::GenKind::Terrain
    };
    let mut world = World::with_kind(seed, gen);
    let mut px = world.spawn[0];
    let mut py = world.spawn[1];
    let mut pz = world.spawn[2];
    let mut yaw = 0.0f32;
    let mut pitch = 0.0f32;
    let mut time = 0.0f32;
    let mut hotbar: Vec<(u8, u32)> = Vec::new();
    let mut bag: Vec<(u8, u32)> = Vec::new();
    if data.len() < o + 20 {
        return (world, [px, py, pz], yaw, pitch, time, hotbar, bag, o);
    }
    px = rd_f32(data, o);
    py = rd_f32(data, o + 4);
    pz = rd_f32(data, o + 8);
    yaw = rd_f32(data, o + 12);
    pitch = rd_f32(data, o + 16);
    o += 20;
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
    let _ = default_seed;
    if o + 4 > data.len() {
        return (world, [px, py, pz], yaw, pitch, time, hotbar, bag, o);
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
            // RCW2+: список правок (индекс, блок). Чанк генерируется заново,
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
    (world, [px, py, pz], yaw, pitch, time, hotbar, bag, o)
}

/// Загрузить мир из байтов. Если данных нет/они битые — создаёт новый мир.
pub fn load(data: &[u8], default_seed: u32) -> Loaded {
    let magic_ok = data.len() >= 8
        && (&data[0..4] == MAGIC
            || &data[0..4] == MAGIC_V3
            || &data[0..4] == MAGIC_V2
            || &data[0..4] == MAGIC_OLD);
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
            stash: None,
            ok: false,
        };
    }
    // RCW4 и RCW3 читаются одинаково; отличие только в хвосте со вторым
    // измерением, который есть лишь в RCW4.
    let new_format = &data[0..4] == MAGIC || &data[0..4] == MAGIC_V3;
    let has_two_dims = &data[0..4] == MAGIC;
    let (world, pos, yaw, pitch, time, hotbar, bag, o) =
        read_dimension(data, 4, new_format, default_seed);
    // Запасное измерение: байт-флаг 0/1, затем второе измерение тем же
    // форматом. Если байта нет (старые версии) — второго измерения нет.
    let mut stash = None;
    if has_two_dims && o + 1 <= data.len() && data[o] == 1 {
        let (sw, spos, syaw, spitch, stime, shot, sbag, _) =
            read_dimension(data, o + 1, true, default_seed);
        stash = Some(StashSave {
            world: sw,
            pos: spos,
            yaw: syaw,
            pitch: spitch,
            time: stime,
            hotbar: shot,
            bag: sbag,
        });
    }
    Loaded { world, player_pos: pos, yaw, pitch, time, hotbar, bag, stash, ok: true }
}
