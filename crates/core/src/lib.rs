//! RustCraft — воксельная игра в духе Minecraft на чистом Rust.

pub mod blocks;
pub mod hud;
pub mod math;
pub mod mesh;
pub mod player;
pub mod raster;
pub mod save;
pub mod texgen;
pub mod ui;
pub mod world;

use blocks::*;
use hud::Ui;
use math::*;
use player::{raycast, Player, RayHit};
use world::{World, CY};

pub const SKY_DAY: V3 = V3::new(0.53, 0.79, 0.92);
pub const SKY_NIGHT: V3 = V3::new(0.03, 0.04, 0.09);
pub const FOG_NEAR: f32 = 44.0;
pub const FOG_FAR: f32 = 104.0;

#[derive(Clone, Copy)]
pub struct HotbarSlot {
    pub block: BlockId,
    pub count: i32,
}

pub struct Game {
    pub world: World,
    pub player: Player,
    pub selected: usize,
    pub creative: bool,
    pub flying: bool,
    pub time: f32,
    pub hit: Option<RayHit>,
    pub hotbar: [HotbarSlot; 12],
    pub ui: Ui,
    pub atlas: Vec<u8>,
    pub paused: bool,
    pub jump_held: bool,
    pub dig_held: f32,
    pub place_held: f32,
    pub joy: [f32; 2],
    pub fps: f32,
    /// Сколько событий ввода пришло (для отладки на экране)
    pub touch_events: u32,
    pub message: String,
    pub message_t: f32,
    pub spawn: [f32; 3],
    pub screen_w: f32,
    pub screen_h: f32,
}

const MAX_REACH: f32 = 6.0;

impl Game {
    pub fn new(seed: u32) -> Game {
        let world = World::new(seed);
        let spawn = Player::spawn_for(&world);
        let player = Player::new(spawn);
        let atlas = texgen::build_atlas();
        let mut hotbar = [HotbarSlot { block: GRASS, count: 0 }; 12];
        for (i, b) in HOTBAR.iter().enumerate() {
            hotbar[i] = HotbarSlot { block: *b, count: 64 };
        }
        let mut g = Game {
            world,
            player,
            selected: 0,
            creative: false,
            flying: false,
            time: 0.28,
            hit: None,
            hotbar,
            ui: Ui::new(1280.0, 720.0),
            atlas,
            paused: false,
            jump_held: false,
            dig_held: 0.0,
            place_held: 0.0,
            joy: [0.0, 0.0],
            fps: 60.0,
            touch_events: 0,
            message: String::new(),
            message_t: 0.0,
            spawn,
            screen_w: 1280.0,
            screen_h: 720.0,
        };
        // Сначала грузим чанки, потом ищем поверхность для спавна
        g.world.ensure_around(g.spawn[0], g.spawn[2], 2);
        let spawn = Player::spawn_for(&g.world);
        g.player.pos = V3::new(spawn[0], spawn[1], spawn[2]);
        g.world.ensure_around(g.player.pos.x, g.player.pos.z, 4);
        g
    }

    pub fn from_save(data: &[u8], seed: u32) -> Game {
        let mut g = Game::new(seed);
        if data.is_empty() {
            return g;
        }
        let loaded = save::load(data, seed);
        g.world = loaded.world;
        g.player.pos = V3::new(loaded.player_pos[0] + 0.5, loaded.player_pos[1] + 0.2, loaded.player_pos[2] + 0.5);
        g.player.yaw = loaded.yaw;
        g.player.pitch = loaded.pitch;
        g.spawn = loaded.player_pos;
        g.world.ensure_around(g.player.pos.x, g.player.pos.z, 4);
        g
    }

    pub fn save_data(&self) -> Vec<u8> {
        save::save(&self.world, &self.player)
    }

    // ---------- Время суток ----------

    /// 0 = полночь, 0.25 = утро, 0.5 = полдень, 0.75 = вечер
    pub fn day_factor(&self) -> f32 {
        let c = ((self.time - 0.5) * std::f32::consts::TAU).cos();
        ((c + 0.30) / 1.30).clamp(0.0, 1.0)
    }

    pub fn sky_color(&self) -> V3 {
        let d = self.day_factor();
        let base = lerp3(SKY_NIGHT, SKY_DAY, d);
        let sunset = (1.0 - (d - 0.32).abs() * 7.0).max(0.0);
        lerp3(base, V3::new(0.92, 0.52, 0.30), sunset * 0.40)
    }

    pub fn ambient(&self) -> f32 {
        0.16 + self.day_factor() * 0.84
    }

    // ---------- Действия ----------

    pub fn selected_block(&self) -> BlockId {
        self.hotbar[self.selected.min(11)].block
    }

    pub fn dig(&mut self) {
        if self.paused {
            return;
        }
        let Some(h) = self.hit else { return };
        let b = self.world.get(h.x, h.y, h.z);
        if b == BEDROCK {
            return;
        }
        self.world.set(h.x, h.y, h.z, AIR);
        self.world.rebuild_around(h.x, h.y, h.z);
        if !self.creative {
            self.give(b);
        }
    }

    fn give(&mut self, b: BlockId) {
        for slot in self.hotbar.iter_mut() {
            if slot.block == b && slot.count > 0 {
                slot.count += 1;
                return;
            }
        }
        for slot in self.hotbar.iter_mut() {
            if slot.count == 0 {
                slot.block = b;
                slot.count = 1;
                return;
            }
        }
    }

    pub fn place(&mut self) {
        if self.paused {
            return;
        }
        let Some(h) = self.hit else { return };
        let (x, y, z) = (h.x + h.nx, h.y + h.ny, h.z + h.nz);
        if y < 0 || y >= CY as i32 {
            return;
        }
        if self.world.get(x, y, z) != AIR {
            return;
        }
        if !self.player.can_place(x, y, z) {
            return;
        }
        let b = self.selected_block();
        if !self.creative && self.hotbar[self.selected.min(11)].count <= 0 {
            return;
        }
        self.world.set(x, y, z, b);
        self.world.rebuild_around(x, y, z);
        if !self.creative {
            self.hotbar[self.selected.min(11)].count -= 1;
        }
    }

    pub fn flash(&mut self, msg: &str) {
        self.message.clear();
        self.message.push_str(msg);
        self.message_t = 1.8;
    }

    pub fn update(&mut self, dt: f32) {
        if self.message_t > 0.0 {
            self.message_t -= dt;
        }
        if self.paused {
            return;
        }
        // Полный цикл суток — 10 минут
        self.time += dt / 600.0;
        if self.time > 1.0 {
            self.time -= 1.0;
        }

        let wish = [self.joy[0], self.joy[1]];
        let sprint = wish[0] * wish[0] + wish[1] * wish[1] > 0.85;
        let jump = self.jump_held;
        if self.flying {
            let speed = 11.0;
            let s = self.player.yaw.sin();
            let c = self.player.yaw.cos();
            // «Вперёд» — в сторону взгляда, то есть в −Z при yaw = 0.
            let mvx = (wish[0] * c + wish[1] * s) * speed;
            let mvz = (wish[0] * s - wish[1] * c) * speed;
            self.player.pos.x += mvx * dt;
            self.player.pos.z += mvz * dt;
            if self.jump_held {
                self.player.pos.y += speed * 0.8 * dt;
            }
            self.player.vel = V3::new(0.0, 0.0, 0.0);
            self.player.on_ground = false;
        } else {
            self.player.update(&self.world, dt, wish, jump, sprint);
        }

        self.hit = raycast(&self.world, self.player.eye(), self.player.dir(), MAX_REACH);

        if self.dig_held > 0.0 {
            self.dig_held -= dt;
            if self.dig_held <= 0.0 {
                self.dig();
                self.dig_held = 0.18;
            }
        }
        if self.place_held > 0.0 {
            self.place_held -= dt;
            if self.place_held <= 0.0 {
                self.place();
                self.place_held = 0.18;
            }
        }

        if self.world.chunks.len() < 260 {
            self.world.ensure_around(self.player.pos.x, self.player.pos.z, 4);
        }
    }

    pub fn press_dig(&mut self) {
        self.dig();
        self.dig_held = 0.30;
    }

    pub fn press_place(&mut self) {
        self.place();
        self.place_held = 0.30;
    }

    pub fn touch_look(&mut self, dx: f32, dy: f32) {
        let k = 0.0050;
        self.player.yaw -= dx * k;
        self.player.pitch = clamp(self.player.pitch - dy * k, -1.54, 1.54);
    }

    pub fn set_size(&mut self, w: f32, h: f32) {
        self.screen_w = w;
        self.screen_h = h;
        self.ui = Ui::new(w, h);
    }

    pub fn view_proj(&self) -> M4 {
        let aspect = (self.screen_w / self.screen_h.max(1.0)).max(0.1);
        let proj = perspective(70f32.to_radians(), aspect, 0.08, 260.0);
        let v = view(self.player.eye(), self.player.yaw, self.player.pitch);
        mul(&proj, &v)
    }

    pub fn rebuild_dirty(&mut self) {
        let keys: Vec<(i32, i32)> = self
            .world
            .chunks
            .iter()
            .filter(|(_, c)| c.dirty)
            .map(|(k, _)| *k)
            .take(3)
            .collect();
        for k in keys {
            let (op, al) = mesh::build_mesh(&self.world, k.0, k.1);
            if let Some(c) = self.world.chunk_mut(k.0, k.1) {
                c.opaque_mesh = Some(op);
                c.alpha_mesh = Some(al);
                c.dirty = false;
            }
        }
    }
}

// ---------- Софтверный рендер (ПК и проверка кадра без GL) ----------

/// Нарисовать мир в уже готовый буфер (без перевыделения памяти).
pub fn render_world_into(game: &mut Game, r: &mut raster::Raster) {
    let vp = game.view_proj();
    r.sky = game.sky_color();
    r.fog_near = FOG_NEAR;
    r.fog_far = FOG_FAR;
    r.clear();

    let amb = game.ambient();
    let tint = V3::new(amb, amb, amb);

    let tx = |p: [f32; 3]| -> [f32; 4] {
        [
            vp[0] * p[0] + vp[4] * p[1] + vp[8] * p[2] + vp[12],
            vp[1] * p[0] + vp[5] * p[1] + vp[9] * p[2] + vp[13],
            vp[2] * p[0] + vp[6] * p[1] + vp[10] * p[2] + vp[14],
            vp[3] * p[0] + vp[7] * p[1] + vp[11] * p[2] + vp[15],
        ]
    };

    // Сначала непрозрачные, затем вода/стекло — иначе прозрачность
    // перекрывает то, что должно быть за ней.
    for pass in 0..2 {
        r.alpha_pass = pass == 1;
        for c in game.world.chunks.values() {
            let mesh = if pass == 0 { &c.opaque_mesh } else { &c.alpha_mesh };
            let Some(m) = mesh else { continue };
            let mut i = 0;
            while i + 8 * 3 <= m.len() {
                let mut v = [[0f32; 3]; 3];
                let mut uv = [[0f32; 2]; 3];
                let mut li = [[0f32; 3]; 3];
                for k in 0..3 {
                    let b = i + k * 8;
                    let p = [m[b], m[b + 1], m[b + 2]];
                    let c = tx(p);
                    // Неподелённые clip-координаты: клиппинг и деление — в растеризаторе
                    v[k] = [c[0], c[1], c[3]];
                    uv[k] = [m[b + 3], m[b + 4]];
                    li[k] = [m[b + 5], m[b + 6], m[b + 7]];
                }
                r.tri(v, uv, li, &game.atlas, tint);
                i += 24;
            }
        }
    }
    r.alpha_pass = false;
}

pub fn render_soft(game: &mut Game, w: usize, h: usize) -> raster::Raster {
    let mut r = raster::Raster::new(w, h);
    render_world_into(game, &mut r);
    r
}






