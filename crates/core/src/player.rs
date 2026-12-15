//! Игрок: физика, коллизии, рейкаст по вокселям.

use crate::blocks::*;
use crate::math::V3;
use crate::world::{GenKind, World, CY, SEA_LEVEL};

pub const P_RADIUS: f32 = 0.30;
pub const P_HEIGHT: f32 = 1.75;
pub const P_EYE: f32 = 1.62;
pub const GRAVITY: f32 = 26.0;
pub const JUMP_V: f32 = 8.6;
pub const SPEED: f32 = 4.6;
pub const SPEED_SPRINT: f32 = 7.0;
pub const REACH: f32 = 5.5;
pub const SWIM_SPEED: f32 = 3.2;

/// Банихоп: сколько прибавки к скорости даёт каждый удачный прыжок.
pub const BUNNY_GAIN: f32 = 0.11;
/// Потолок разгона банихопом (множитель к обычной скорости бега).
pub const BUNNY_MAX: f32 = 2.35;
/// Сколько секунд после прыжка ещё засчитывается «удачный» банихоп.
/// Прыгнул сразу при касании земли — получил прибавку.
pub const BUNNY_WINDOW: f32 = 0.22;

pub struct Player {
    pub pos: V3,
    pub vel: V3,
    pub yaw: f32,
    pub pitch: f32,
    pub on_ground: bool,
    pub in_water: bool,
    pub head_in_water: bool,
    pub light: f32,
    /// Множитель скорости, накопленный банихопом. 1.0 — без разгона.
    pub bunny: f32,
    /// Сколько секунд осталось в окне «прыжок засчитан».
    pub bunny_window: f32,
    /// Был ли прыжок в прошлом кадре: чтобы прибавка не начислялась
    /// каждый кадр, пока кнопка зажата.
    pub jump_held: bool,
    /// Дополнительный множитель скорости из настроек (банихоп и бег).
    /// 1.0 — как раньше; ползунок в настройках может разогнать до 3x.
    pub speed_mult: f32,
}

impl Player {
    pub fn new(spawn: [f32; 3]) -> Player {
        Player {
            pos: V3::new(spawn[0], spawn[1], spawn[2]),
            vel: V3::new(0.0, 0.0, 0.0),
            yaw: 0.0,
            pitch: 0.0,
            on_ground: false,
            in_water: false,
            head_in_water: false,
            light: 1.0,
        bunny: 1.0,
        bunny_window: 0.0,
        jump_held: false,
        speed_mult: 1.0,
    }
    }

    pub fn eye(&self) -> V3 {
        V3::new(self.pos.x, self.pos.y + P_EYE, self.pos.z)
    }

    pub fn dir(&self) -> V3 {
        let cp = self.pitch.cos();
        V3::new(
            -self.yaw.sin() * cp,
            self.pitch.sin(),
            -self.yaw.cos() * cp,
        )
    }

    /// Пересечение AABB игрока с твёрдыми блоками
    fn collides(world: &World, x: f32, y: f32, z: f32) -> bool {
        let r = P_RADIUS;
        let x0 = (x - r).floor() as i32;
        let x1 = (x + r).floor() as i32;
        let y0 = (y + 0.001).floor() as i32;
        // Небольшой зазор под макушкой. Без него блок, в который игрок
        // упирается головой (низкий потолок, нависание), считался
        // столкновением при ЛЮБОМ горизонтальном шаге — игрок не мог
        // сдвинуться вообще, хотя падение и прыжок работали.
        let y1 = (y + P_HEIGHT - 0.05).floor() as i32;
        let z0 = (z - r).floor() as i32;
        let z1 = (z + r).floor() as i32;
        for by in y0..=y1 {
            for bz in z0..=z1 {
                for bx in x0..=x1 {
                    if is_solid(world.get(bx, by, bz)) {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// Свободно ли место ровно в этой точке (весь объём игрока).
    /// Нужно для «авто-шага»: если стоящее препятствие впереди низкое,
    /// игрок должен подняться на него, а не упираться навсегда.
    fn fits(world: &World, x: f32, y: f32, z: f32) -> bool {
        !Self::collides(world, x, y, z)
    }

    /// Стоит ли игрок на твёрдом блоке прямо сейчас.
    ///
    /// Проверяем ровно под ступнями, с крошечным зазором вниз: если там
    /// твёрдый блок — опора есть.
    fn on_floor(&self, world: &World) -> bool {
        Self::collides(world, self.pos.x, self.pos.y - 0.02, self.pos.z)
    }

    /// Высота грани блока, на который игрок может встать.
    ///
    /// Ищем ближайший твёрдый блок под ступнями и возвращаем его верх.
    /// Если под ногами пусто — отдаём пол, чтобы не улететь вниз.
    fn floor_below(&self, world: &World) -> f32 {
        let mut y = self.pos.y.floor() as i32;
        // Полблока вниз — уже достаточно: снап нужен на грань того блока,
        // в который мы упёрлись, а не на дно мира.
        let limit = (y - 2).max(0);
        while y >= limit {
            if is_solid(world.get(
                self.pos.x.floor() as i32,
                y,
                self.pos.z.floor() as i32,
            )) {
                return (y + 1) as f32;
            }
            y -= 1;
        }
        self.pos.y
    }

    /// Попытка сдвинуться по горизонтали с автоматическим шагом на 1 блок.
    ///
    /// Раньше при любом столкновении скорость обнулялась, и уступ в один
    /// блок останавливал игрока навсегда. Теперь сначала пробуем обычный
    /// шаг, потом — шаг с подъёмом на 1.05 блока (как в Minecraft).
    fn try_move(&mut self, world: &World, dx: f32, dz: f32) {
        if dx == 0.0 && dz == 0.0 {
            return;
        }
        let (px, py, pz) = (self.pos.x, self.pos.y, self.pos.z);
        // Обычный шаг.
        if Self::fits(world, px + dx, py, pz + dz) {
            self.pos.x += dx;
            self.pos.z += dz;
            return;
        }
        // Шаг с подъёмом на блок.
        //
        // Раньше подъём был ровно 1.05: игрок вставал на 5 сотых блока
        // выше поверхности, падал на неё за один кадр и — если продолжал
        // идти вдоль уступа — поднимался снова. На ступеньках это давало
        // заметное дёрганье. Теперь поднимаем ровно на грань блока плюс
        // крошечный зазор, чтобы `collides` не срабатывал.
        let up = py.floor() + 1.0 + 0.002;
        if Self::fits(world, px, up, pz) && Self::fits(world, px + dx, up, pz + dz) {
            self.pos.x += dx;
            self.pos.z += dz;
            self.pos.y = up;
            self.on_ground = false;
            return;
        }
        // Не прошли — гасим скорость по той оси, куда не пускают.
        if !Self::fits(world, px + dx, py, pz) {
            self.vel.x = 0.0;
        }
        if !Self::fits(world, px, py, pz + dz) {
            self.vel.z = 0.0;
        }
    }

    fn overlaps_block(&self, bx: i32, by: i32, bz: i32) -> bool {
        let r = P_RADIUS;
        let p = self.pos;
        (bx as f32 + 1.0) > p.x - r
            && (bx as f32) < p.x + r
            && (by as f32 + 1.0) > p.y
            && (by as f32) < p.y + P_HEIGHT
            && (bz as f32 + 1.0) > p.z - r
            && (bz as f32) < p.z + r
    }

    pub fn can_place(&self, bx: i32, by: i32, bz: i32) -> bool {
        !self.overlaps_block(bx, by, bz)
    }

    fn liquid_at(world: &World, p: V3) -> Option<BlockId> {
        let b = world.get(p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32);
        if is_liquid(b) {
            Some(b)
        } else {
            None
        }
    }

    /// Обновить физику. `wish` — желаемое направление (x — вправо, z — вперёд),
    /// `wish` уже нормализовано или нулевое. `jump` — нажата кнопка прыжка.
    pub fn update(&mut self, world: &World, dt: f32, wish: [f32; 2], jump: bool, sprint: bool) {
        let dt = dt.min(0.05);
        let feet = Self::liquid_at(world, self.pos);
        let head = Self::liquid_at(world, V3::new(self.pos.x, self.pos.y + P_EYE, self.pos.z));
        self.in_water = feet.is_some();
        self.head_in_water = head == Some(WATER);

        let speed = if self.in_water {
            SWIM_SPEED
        } else if sprint {
            SPEED_SPRINT
        } else {
            SPEED
        };
        // Банихоп разгоняет сверх обычной скорости, но только на земле/в
        // воздухе, не в воде.
        let speed = if self.in_water {
            speed
        } else {
            speed * self.bunny * self.speed_mult.max(0.5)
        };

        // Окно «удачного» прыжка тикает вниз. Если игрок долго стоит на
        // земле, разгон постепенно сходит: банихоп — это про непрерывный
        // бег, а не про то, что можно разогнаться и потом стоять быстрым.
        if self.bunny_window > 0.0 {
            self.bunny_window -= dt;
        }
        if self.on_ground && self.bunny_window <= 0.0 && !jump {
            // Медленно теряем накопленный разгон: за секунду без прыжков
            // уходит примерно десятая часть прибавки.
            let decay = 1.0 - 0.12 * dt;
            self.bunny = (1.0 + (self.bunny - 1.0) * decay).max(1.0);
        }

        // Направление движения в мире.
        // Взгляд при yaw=0 смотрит в −Z, значит «вперёд» — это −Z, а не +Z.
        let s = self.yaw.sin();
        let c = self.yaw.cos();
        let (wx, wz) = (wish[0], wish[1]);
        let mvx = wx * c - wz * s;
        let mvz = -wx * s - wz * c;

        let accel = if self.on_ground { 42.0 } else if self.in_water { 18.0 } else { 12.0 };
        let target_vx = mvx * speed;
        let target_vz = mvz * speed;
        let k = (accel * dt).min(1.0);
        self.vel.x += (target_vx - self.vel.x) * k;
        self.vel.z += (target_vz - self.vel.z) * k;

        // Гравитация / плавучесть
        if self.in_water {
            self.vel.y -= GRAVITY * 0.16 * dt;
            self.vel.y *= 0.92;
            if jump {
                self.vel.y = 3.4;
            }
            self.vel.y = self.vel.y.max(-3.0);
        } else {
            self.vel.y -= GRAVITY * dt;
        }

        // Перемещение по горизонтали: с авто-шагом на уступ в один блок.
        let (step_x, step_z) = (self.vel.x * dt, self.vel.z * dt);
        self.try_move(world, step_x, step_z);

        // Вертикальное перемещение.
        //
        // Устройство простое и намеренно «глупое»: пока внизу есть место —
        // падаем; упёрлись — встаём ровно на грань блока и гасим скорость.
        // Никаких подтягиваний к полу «на всякий случай»: именно они
        // превращались в качели, когда игрок уже стоит на земле. Снап
        // выполняется ТОЛЬКО в момент, когда шаг вниз упёрся в препятствие.
        let step_y = self.vel.y * dt;
        if step_y == 0.0 {
            // Стоим. Опора проверяется отдельно, чтобы `on_ground` не врал
            // после авто-шага: если под ногами блок, мы на земле.
            self.on_ground = self.on_floor(world);
        } else if !Self::collides(world, self.pos.x, self.pos.y + step_y, self.pos.z) {
            self.pos.y += step_y;
            if self.vel.y < 0.0 {
                self.on_ground = false;
            }
        } else {
            if self.vel.y < 0.0 {
                self.on_ground = true;
                // Приземление: ставим на грань блока под ногами.
                // floor, а не round: с round игрок подтягивался до целой
                // высоты и висел в воздухе на блок над землёй.
                self.pos.y = (self.pos.y + step_y).max(self.floor_below(world));
            }
            self.vel.y = 0.0;
        }

        // Прыжок
        //
        // Банихоп: пока кнопка прыжка зажата, игрок прыгает сам, едва
        // коснувшись земли. Каждый прыжок, сделанный сразу после
        // приземления, добавляет немного скорости. Нажал и держишь —
        // разгоняешься. Отпустил — прыжки прекращаются, разгон тает.
        let jump_now = if jump && self.on_ground {
            // Успел ли в окно после приземления?
            let chained = self.bunny_window > 0.0;
            self.vel.y = JUMP_V;
            self.on_ground = false;
            if chained && !self.in_water {
                self.bunny = (self.bunny + BUNNY_GAIN).min(BUNNY_MAX);
            }
            true
        } else {
            false
        };
        let _ = jump_now;
        // Окно открывается, пока игрок в воздухе: прыгнул — и при
        // следующем касании земли прыжок опять засчитается.
        if !self.on_ground && self.vel.y < 0.0 {
            self.bunny_window = BUNNY_WINDOW;
        }
        self.jump_held = jump;

        // Горизонталь при банихопе не гасится: обычная физика выше уже
        // подтянула скорость к цели, а цель теперь умножена на `bunny`.

        // Падение в пустоту
        if self.pos.y < -20.0 {
            self.pos = V3::new(0.5, 90.0, 0.5);
            self.vel = V3::new(0.0, 0.0, 0.0);
        }

        // Освещение на игроке (для затемнения под землёй)
        let top = world.column_top(self.pos.x.floor() as i32, self.pos.z.floor() as i32);
        self.light = if (self.pos.y as i32) >= top {
            1.0
        } else {
            (1.0 - (top - self.pos.y as i32) as f32 * 0.05).clamp(0.35, 1.0)
        };
    }

    pub fn spawn_for(world: &World) -> [f32; 3] {
        let (sx, sz) = (world.spawn[0], world.spawn[2]);
        let mut y = CY as i32 - 8;
        while y > 1 {
            if is_solid(world.get(sx as i32, y, sz as i32)) {
                break;
            }
            y -= 1;
        }
        // Если опоры так и не нашли (y сполз до 1) — доверяем высоте из
        // `world.spawn`: генератор знает свою поверхность лучше, чем
        // перебор сверху вниз. Иначе в городе, где земля ниже уровня
        // моря, игрока ставило на 32 при настоящей земле на 20 —
        // он оказывался в воздухе и падал, а камера смотрела вниз.
        //
        // `SEA_LEVEL` подмешиваем только для обычного ландшафта: в городе
        // вода не заливает улицы, и поднимать игрока незачем.
        let ground = if y > 1 { y } else { world.spawn[1].floor() as i32 - 3 };
        let y = if world.gen == GenKind::Terrain {
            ground.max(SEA_LEVEL)
        } else {
            ground
        };
        let y = y.max(1) + 2;
        [sx, y as f32 + 0.1, sz]
    }
}

/// Что нашли лучом
#[derive(Clone, Copy)]
pub struct RayHit {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub nx: i32,
    pub ny: i32,
    pub nz: i32,
    pub block: BlockId,
}

/// DDA-рейкаст по сетке блоков
pub fn raycast(world: &World, origin: V3, dir: V3, max_dist: f32) -> Option<RayHit> {
    let mut x = origin.x.floor() as i32;
    let mut y = origin.y.floor() as i32;
    let mut z = origin.z.floor() as i32;

    let sx = if dir.x > 0.0 { 1 } else { -1 };
    let sy = if dir.y > 0.0 { 1 } else { -1 };
    let sz = if dir.z > 0.0 { 1 } else { -1 };

    let dxi = if dir.x.abs() > 1e-6 { 1.0 / dir.x.abs() } else { f32::INFINITY };
    let dyi = if dir.y.abs() > 1e-6 { 1.0 / dir.y.abs() } else { f32::INFINITY };
    let dzi = if dir.z.abs() > 1e-6 { 1.0 / dir.z.abs() } else { f32::INFINITY };

    let mut t_max_x = if dir.x.abs() > 1e-6 {
        let next = if sx > 0 { (x + 1) as f32 } else { x as f32 };
        (next - origin.x).abs() * dxi
    } else {
        f32::INFINITY
    };
    let mut t_max_y = if dir.y.abs() > 1e-6 {
        let next = if sy > 0 { (y + 1) as f32 } else { y as f32 };
        (next - origin.y).abs() * dyi
    } else {
        f32::INFINITY
    };
    let mut t_max_z = if dir.z.abs() > 1e-6 {
        let next = if sz > 0 { (z + 1) as f32 } else { z as f32 };
        (next - origin.z).abs() * dzi
    } else {
        f32::INFINITY
    };

    let mut nx = 0;
    let mut ny = 0;
    let mut nz = 0;
    let mut t = 0.0f32;

    while t <= max_dist {
        let b = world.get(x, y, z);
        if b != AIR && !is_liquid(b) {
            return Some(RayHit { x, y, z, nx, ny, nz, block: b });
        }
        if t_max_x < t_max_y && t_max_x < t_max_z {
            x += sx;
            t = t_max_x;
            t_max_x += dxi;
            nx = -sx;
            ny = 0;
            nz = 0;
        } else if t_max_y < t_max_z {
            y += sy;
            t = t_max_y;
            t_max_y += dyi;
            nx = 0;
            ny = -sy;
            nz = 0;
        } else {
            z += sz;
            t = t_max_z;
            t_max_z += dzi;
            nx = 0;
            ny = 0;
            nz = -sz;
        }
    }
    None
}
