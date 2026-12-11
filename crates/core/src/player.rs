//! Игрок: физика, коллизии, рейкаст по вокселям.

use crate::blocks::*;
use crate::math::V3;
use crate::world::{World, CY, SEA_LEVEL};

pub const P_RADIUS: f32 = 0.30;
pub const P_HEIGHT: f32 = 1.75;
pub const P_EYE: f32 = 1.62;
pub const GRAVITY: f32 = 26.0;
pub const JUMP_V: f32 = 8.6;
pub const SPEED: f32 = 4.6;
pub const SPEED_SPRINT: f32 = 7.0;
pub const REACH: f32 = 5.5;
pub const SWIM_SPEED: f32 = 3.2;

pub struct Player {
    pub pos: V3,
    pub vel: V3,
    pub yaw: f32,
    pub pitch: f32,
    pub on_ground: bool,
    pub in_water: bool,
    pub head_in_water: bool,
    pub light: f32,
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
        let y1 = (y + P_HEIGHT - 0.001).floor() as i32;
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

        // Направление движения в мире.
        // Взгляд при yaw=0 смотрит в −Z, значит «вперёд» — это −Z, а не +Z.
        let s = self.yaw.sin();
        let c = self.yaw.cos();
        let (wx, wz) = (wish[0], wish[1]);
        let mvx = wx * c + wz * s;
        let mvz = wx * s - wz * c;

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

        // Перемещение по осям с проверкой коллизий
        let step_x = self.vel.x * dt;
        if step_x != 0.0 && !Self::collides(world, self.pos.x + step_x, self.pos.y, self.pos.z) {
            self.pos.x += step_x;
        } else {
            self.vel.x = 0.0;
        }
        let step_z = self.vel.z * dt;
        if step_z != 0.0 && !Self::collides(world, self.pos.x, self.pos.y, self.pos.z + step_z) {
            self.pos.z += step_z;
        } else {
            self.vel.z = 0.0;
        }

        let step_y = self.vel.y * dt;
        if step_y != 0.0 && !Self::collides(world, self.pos.x, self.pos.y + step_y, self.pos.z) {
            self.pos.y += step_y;
            if self.vel.y < 0.0 {
                self.on_ground = false;
            }
        } else {
            if self.vel.y < 0.0 {
                self.on_ground = true;
                // Прилипание к полу, чтобы не проваливаться
                self.pos.y = (self.pos.y - 0.0001).round().max(1.0);
                if Self::collides(world, self.pos.x, self.pos.y, self.pos.z) {
                    self.pos.y += 0.02;
                }
            }
            self.vel.y = 0.0;
        }

        // Прыжок
        if jump && !self.in_water {
            if self.on_ground {
                self.vel.y = JUMP_V;
                self.on_ground = false;
            }
        }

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
        let y = y.max(SEA_LEVEL) + 2;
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

