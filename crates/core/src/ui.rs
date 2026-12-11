//! Общий интерфейс игры: главное меню, HUD, пауза.
//!
//! Один и тот же код рисует интерфейс и считает области нажатий на Android
//! и на ПК. Раньше раскладка кнопок была продублирована в двух местах —
//! отсюда расхождения «кнопка нарисована тут, а нажимается там».

use crate::blocks::{self, BlockId};
use crate::hud::{self, Ui};
use crate::texgen;
use crate::Game;

pub use hud::SLOTS;

/// Прямоугольник в пикселях экрана (левый верхний угол + размеры).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x <= self.x + self.w && y >= self.y && y <= self.y + self.h
    }

    /// Нажатие с запасом (палец толще курсора).
    pub fn contains_pad(&self, x: f32, y: f32, pad: f32) -> bool {
        x >= self.x - pad
            && x <= self.x + self.w + pad
            && y >= self.y - pad
            && y <= self.y + self.h + pad
    }
}

// ---------- Главное меню ----------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuButton {
    Play,
    NewWorld,
    Quit,
}

pub fn menu_buttons(w: f32, h: f32) -> [Rect; 3] {
    let bw = (w * 0.40).clamp(260.0, 520.0);
    let bh = (bw * 0.19).clamp(48.0, 92.0);
    let gap = bh * 0.30;
    let total = 3.0 * bh + 2.0 * gap;
    let x = (w - bw) * 0.5;
    let y0 = (h - total) * 0.5 + bh * 0.75;
    [
        Rect::new(x, y0, bw, bh),
        Rect::new(x, y0 + bh + gap, bw, bh),
        Rect::new(x, y0 + 2.0 * (bh + gap), bw, bh),
    ]
}

pub fn hit_menu(w: f32, h: f32, x: f32, y: f32) -> Option<MenuButton> {
    let buttons = menu_buttons(w, h);
    for (i, b) in buttons.iter().enumerate() {
        if b.contains(x, y) {
            return Some(match i {
                0 => MenuButton::Play,
                1 => MenuButton::NewWorld,
                _ => MenuButton::Quit,
            });
        }
    }
    None
}

// ---------- Пауза ----------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PauseButton {
    Resume,
    NewWorld,
    ToggleCreative,
    MainMenu,
    Exit,
}

pub fn pause_buttons(w: f32, h: f32) -> [Rect; 5] {
    let bw = (w * 0.42).clamp(240.0, 460.0);
    let bh = (bw * 0.145).clamp(38.0, 62.0);
    let gap = bh * 0.26;
    let total = 5.0 * bh + 4.0 * gap;
    let x = (w - bw) * 0.5;
    let y0 = (h - total) * 0.5 + bh * 1.55;
    let mut out = [Rect::new(x, y0, bw, bh); 5];
    for (i, b) in out.iter_mut().enumerate() {
        *b = Rect::new(x, y0 + i as f32 * (bh + gap), bw, bh);
    }
    out
}

pub fn hit_pause(w: f32, h: f32, x: f32, y: f32) -> Option<PauseButton> {
    for (i, b) in pause_buttons(w, h).iter().enumerate() {
        if b.contains_pad(x, y, 4.0) {
            return Some(match i {
                0 => PauseButton::Resume,
                1 => PauseButton::NewWorld,
                2 => PauseButton::ToggleCreative,
                3 => PauseButton::MainMenu,
                _ => PauseButton::Exit,
            });
        }
    }
    None
}

// ---------- Кнопки HUD ----------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Dig,
    Place,
    Jump,
    Fly,
    Pause,
}

pub const ACTION_COUNT: usize = 5;

/// Кнопки действий столбиком справа.
pub fn action_buttons(w: f32, h: f32) -> [Rect; ACTION_COUNT] {
    let s = hud::scale_for(h);
    let bs = (72.0 * s).min(h * 0.125).max(42.0);
    let gap = (bs * 0.18).max(7.0);
    let total = 5.0 * bs + 4.0 * gap;
    let (_, hb_y0, _) = hud::hotbar_geom(w, h);
    // Столбик кнопок стоит по центру свободной зоны между верхом экрана
    // и хотбаром — так в альбомной ориентации он не срезается снизу.
    let free = (hb_y0 - 8.0).max(total + 12.0);
    let x = w - bs - 14.0 * s;
    let y0 = ((free - total) * 0.5).max(6.0);
    let mut out = [Rect::new(x, y0, bs, bs); ACTION_COUNT];
    for (i, b) in out.iter_mut().enumerate() {
        *b = Rect::new(x, y0 + i as f32 * (bs + gap), bs, bs);
    }
    out
}

pub fn hit_action(w: f32, h: f32, x: f32, y: f32) -> Option<Action> {
    for (i, b) in action_buttons(w, h).iter().enumerate() {
        if b.contains_pad(x, y, 6.0) {
            return Some(match i {
                0 => Action::Dig,
                1 => Action::Place,
                2 => Action::Jump,
                3 => Action::Fly,
                _ => Action::Pause,
            });
        }
    }
    None
}

// ---------- Хотбар ----------

pub fn hit_hotbar(w: f32, h: f32, x: f32, y: f32) -> Option<usize> {
    let (x0, y0, sw) = hud::hotbar_geom(w, h);
    let total = sw * SLOTS as f32;
    if y >= y0 - 10.0 && y <= y0 + sw * 0.95 && x >= x0 && x <= x0 + total {
        let i = ((x - x0) / sw).floor() as isize;
        return Some(i.clamp(0, SLOTS as isize - 1) as usize);
    }
    None
}

// ---------- Джойстик ----------

pub fn joystick_geom(w: f32, h: f32) -> ((f32, f32), f32) {
    // Ставим над хотбаром: раньше центр был на 72% высоты, и в альбомной
    // ориентации джойстик налезал на слоты и на кнопки действий.
    let (_, hb_y0, _) = hud::hotbar_geom(w, h);
    let r = (h * 0.14).clamp(52.0, (hb_y0 * 0.30).max(52.0));
    let cy = (hb_y0 - r - 10.0).max(r + 6.0);
    ((w * 0.16, cy), r)
}

/// Вектор джойстика из точки касания с мёртвой зоной в центре.
pub fn joy_vec(x: f32, y: f32, center: (f32, f32), radius: f32) -> [f32; 2] {
    let dx = (x - center.0) / radius;
    let dy = (y - center.1) / radius;
    let l = (dx * dx + dy * dy).sqrt();
    let dead = 0.16;
    if l <= dead {
        return [0.0, 0.0];
    }
    let k = ((l - dead) / (1.0 - dead)).min(1.0) / l;
    [dx * k, dy * k]
}

/// Начинать движение джойстика: левая часть экрана ниже верхней трети,
/// но выше хотбара — иначе палец на слотах ещё и ведёт персонажа.
pub fn is_joystick_zone(w: f32, h: f32, x: f32, y: f32) -> bool {
    let (_, hb_y0, _) = hud::hotbar_geom(w, h);
    x < w * 0.60 && y > h * 0.32 && y < hb_y0 - 6.0
}

// ---------- Отрисовка: главное меню ----------

pub fn draw_menu(ui: &mut Ui, touches: u32, version: &str) {
    ui.clear();
    let w = ui.w;
    let h = ui.h;
    let s = ui.scale;

    ui.rect(0.0, 0.0, w, h, [0.04, 0.07, 0.12, 0.70]);

    let title = "RUSTCRAFT";
    let size = (h * 0.15).min(w * 0.085).max(40.0);
    let tw = Ui::text_width(size, title);
    let tx = (w - tw) * 0.5;
    let ty = h * 0.07;
    ui.text(tx + 3.0 * s, ty + 3.0 * s, size, title, [0.0, 0.0, 0.0, 0.45]);
    ui.text(tx, ty, size, title, [0.98, 0.92, 0.70, 1.0]);

    // Полоска блоков под заголовком
    let tiles: [BlockId; 6] = [
        blocks::GRASS,
        blocks::DIRT,
        blocks::STONE,
        blocks::LOG,
        blocks::LEAVES,
        blocks::SAND,
    ];
    let ts = (h * 0.085).min(w * 0.06);
    let gap = ts * 0.22;
    let row_w = 6.0 * ts + 5.0 * gap;
    let mut x = (w - row_w) * 0.5;
    let y = ty + size + h * 0.035;
    for b in tiles {
        let uv = texgen::tile_uv(blocks::face_tile(b, blocks::FACE_PY));
        ui.rect(x - 2.0 * s, y - 2.0 * s, ts + 4.0 * s, ts + 4.0 * s, [0.0, 0.0, 0.0, 0.55]);
        ui.rect_uv(x, y, ts, ts, uv, [1.0, 1.0, 1.0, 1.0]);
        x += ts + gap;
    }

    let buttons = menu_buttons(w, h);
    let labels = ["PLAY", "NEW WORLD", "EXIT"];
    for (i, b) in buttons.iter().enumerate() {
        ui.rect(b.x, b.y, b.w, b.h, [0.10, 0.12, 0.16, 0.94]);
        ui.frame(b.x, b.y, b.w, b.h, 2.0 * s, [0.45, 0.48, 0.54, 1.0]);
        let label = labels[i];
        let lsize = b.h * 0.42;
        let lw = Ui::text_width(lsize, label);
        ui.text(
            b.x + (b.w - lw) * 0.5,
            b.y + (b.h - lsize) * 0.5,
            lsize,
            label,
            [0.95, 0.97, 1.0, 1.0],
        );
    }

    let footer = format!("V{version}   TOUCH {touches}");
    let fs = (13.0 * s).max(11.0);
    ui.text(14.0 * s, h - fs - 12.0 * s, fs, &footer, [0.80, 0.86, 0.92, 0.60]);
}

// ---------- Отрисовка: пауза ----------

pub fn draw_pause(ui: &mut Ui, game: &Game) {
    let w = ui.w;
    let h = ui.h;
    let s = ui.scale;

    ui.rect(0.0, 0.0, w, h, [0.03, 0.05, 0.09, 0.72]);

    let title = "PAUSED";
    let size = (h * 0.075).min(w * 0.05).max(26.0);
    let tw = Ui::text_width(size, title);
    ui.text((w - tw) * 0.5, h * 0.12, size, title, [0.90, 0.95, 1.0, 0.97]);

    let labels = [
        "RESUME".to_string(),
        "NEW WORLD".to_string(),
        if game.creative { "CREATIVE: ON".to_string() } else { "CREATIVE: OFF".to_string() },
        "MAIN MENU".to_string(),
        "EXIT GAME".to_string(),
    ];
    for (i, b) in pause_buttons(w, h).iter().enumerate() {
        let hot = i == 0;
        ui.rect(b.x, b.y, b.w, b.h, if hot { [0.13, 0.20, 0.16, 0.96] } else { [0.10, 0.12, 0.16, 0.96] });
        ui.frame(
            b.x,
            b.y,
            b.w,
            b.h,
            2.0 * s,
            if hot { [0.40, 0.85, 0.50, 1.0] } else { [0.45, 0.48, 0.54, 1.0] },
        );
        let label = &labels[i];
        let lsize = b.h * 0.40;
        let lw = Ui::text_width(lsize, label);
        ui.text(
            b.x + (b.w - lw) * 0.5,
            b.y + (b.h - lsize) * 0.5,
            lsize,
            label,
            [0.95, 0.97, 1.0, 1.0],
        );
    }

    let hint = "F3 - DEBUG   F - FLY   C - CREATIVE";
    let hs = (12.0 * s).max(10.0);
    let hw = Ui::text_width(hs, hint);
    if hw < w * 0.95 {
        ui.text((w - hw) * 0.5, h - hs * 2.2, hs, hint, [0.75, 0.82, 0.90, 0.55]);
    }
}

// ---------- Отрисовка: HUD ----------

pub fn draw_hud(ui: &mut Ui, game: &Game, joy_center: (f32, f32), joy_active: bool, debug: bool) {
    ui.clear();
    let w = ui.w;
    let h = ui.h;
    let s = ui.scale;

    // Прицел
    let cx = w * 0.5;
    let cy = h * 0.5;
    let t = 2.0 * s;
    let col = [1.0, 1.0, 1.0, 0.85];
    ui.rect(cx - 11.0 * s, cy - t * 0.5, 22.0 * s, t, col);
    ui.rect(cx - t * 0.5, cy - 11.0 * s, t, 22.0 * s, col);

    // Хотбар
    let (x0, y0, sw) = hud::hotbar_geom(w, h);
    let bh = sw * 0.95;
    for i in 0..SLOTS {
        let x = x0 + i as f32 * sw;
        let sel = i == game.selected;
        let bg = if sel { [0.16, 0.17, 0.20, 0.95] } else { [0.06, 0.07, 0.09, 0.70] };
        ui.rect(x + 2.0, y0, sw - 4.0, bh, bg);
        let block = game.hotbar[i].block;
        let tile = blocks::face_tile(block, blocks::FACE_PY);
        let uv = texgen::tile_uv(tile);
        ui.rect_uv(x + sw * 0.16, y0 + bh * 0.13, sw * 0.68, sw * 0.68, uv, [1.0, 1.0, 1.0, 1.0]);
        if sel {
            ui.frame(x + 2.0, y0, sw - 4.0, bh, 3.0 * s, [1.0, 0.85, 0.2, 1.0]);
        }
        if !game.creative && game.hotbar[i].count <= 0 {
            ui.rect(x + 2.0, y0, sw - 4.0, bh, [0.0, 0.0, 0.0, 0.55]);
        }
    }

    // Кнопки действий
    let ink = [1.0, 1.0, 1.0, 0.95];
    for (i, b) in action_buttons(w, h).iter().enumerate() {
        let (bx, by, bs) = (b.x, b.y, b.w);
        let active = match i {
            3 => game.flying,
            _ => false,
        };
        ui.circle(bx + bs * 0.5, by + bs * 0.5, bs * 0.5, [0.0, 0.0, 0.0, 0.40], 20);
        ui.ring(
            bx + bs * 0.5,
            by + bs * 0.5,
            bs * 0.5,
            2.0 * s,
            if active { [0.45, 0.95, 0.55, 0.95] } else { [1.0, 1.0, 1.0, 0.55] },
            20,
        );
        match i {
            0 => {
                // кирка
                ui.rect(bx + bs * 0.46, by + bs * 0.30, 5.0 * s, bs * 0.46, ink);
                ui.rect(bx + bs * 0.26, by + bs * 0.26, bs * 0.48, 5.0 * s, ink);
                ui.rect(bx + bs * 0.24, by + bs * 0.30, 6.0 * s, bs * 0.16, ink);
            }
            1 => {
                // блок
                let uv2 = texgen::tile_uv(blocks::face_tile(blocks::STONE, blocks::FACE_PY));
                ui.rect_uv(bx + bs * 0.26, by + bs * 0.26, bs * 0.48, bs * 0.48, uv2, [1.0, 1.0, 1.0, 1.0]);
            }
            2 => {
                // прыжок: стрелка вверх
                let ax = bx + bs * 0.5;
                ui.tri(
                    (ax, by + bs * 0.24),
                    (ax - bs * 0.22, by + bs * 0.50),
                    (ax + bs * 0.22, by + bs * 0.50),
                    ink,
                );
                ui.rect(ax - 4.0 * s, by + bs * 0.46, 8.0 * s, bs * 0.24, ink);
            }
            3 => {
                // полёт: крылья
                let ax = bx + bs * 0.5;
                let ay = by + bs * 0.52;
                ui.tri((ax, ay - bs * 0.20), (ax - bs * 0.28, ay + bs * 0.18), (ax - bs * 0.04, ay + bs * 0.10), ink);
                ui.tri((ax, ay - bs * 0.20), (ax + bs * 0.28, ay + bs * 0.18), (ax + bs * 0.04, ay + bs * 0.10), ink);
            }
            _ => {
                // пауза: две палочки
                ui.rect(bx + bs * 0.30, by + bs * 0.26, 7.0 * s, bs * 0.48, ink);
                ui.rect(bx + bs * 0.54, by + bs * 0.26, 7.0 * s, bs * 0.48, ink);
            }
        }
    }

    // Джойстик
    let (def_center, jr) = joystick_geom(w, h);
    let jc = if joy_active { joy_center } else { def_center };
    ui.circle(jc.0, jc.1, jr, [1.0, 1.0, 1.0, 0.10], 26);
    ui.ring(jc.0, jc.1, jr, 3.0 * s, [1.0, 1.0, 1.0, 0.32], 26);
    let knob = (jc.0 + game.joy[0] * jr * 0.55, jc.1 + game.joy[1] * jr * 0.55);
    ui.circle(knob.0, knob.1, jr * 0.26, [1.0, 1.0, 1.0, 0.55], 18);

    // Отладочная строка: включается тройным тапом по левому верхнему углу.
    if debug {
        let fs = (12.0 * s).max(10.0);
        let lines = [
            format!("FPS {:.0}", game.fps),
            format!("X {:.1}  Y {:.1}  Z {:.1}", game.player.pos.x, game.player.pos.y, game.player.pos.z),
            format!("чанков {}", game.world.chunks.len()),
            format!("режим {}", if game.creative { "творческий" } else { "выживание" }),
        ];
        let lh = fs * 1.35;
        let bw = lines
            .iter()
            .map(|l| Ui::text_width(fs, l))
            .fold(0.0f32, f32::max)
            + 12.0 * s;
        ui.rect(6.0 * s, 6.0 * s, bw, lh * lines.len() as f32 + 8.0 * s, [0.0, 0.0, 0.0, 0.55]);
        for (i, l) in lines.iter().enumerate() {
            ui.text(
                12.0 * s,
                10.0 * s + i as f32 * lh,
                fs,
                l,
                [0.85, 1.0, 0.85, 0.95],
            );
        }
    }
}

// ---------- Вывод UI поверх картинки (для ПК) ----------

/// Наложить интерфейс на RGB-буфер (как альфа-блендинг в OpenGL).
pub fn blit(ui: &Ui, buf: &mut [u8], w: usize, h: usize) {
    let atlas = atlas_cached();
    for b in &ui.batches {
        let n = b.count.max(0) as usize;
        let start = b.start.max(0) as usize;
        let verts = &ui.verts[start * hud::FLOATS..((start + n) * hud::FLOATS).min(ui.verts.len())];
        let mut i = 0;
        while i + 3 * hud::FLOATS <= verts.len() {
            let v = [
                vert(i, verts),
                vert(i + hud::FLOATS, verts),
                vert(i + 2 * hud::FLOATS, verts),
            ];
            i += 3 * hud::FLOATS;
            tri2d(v, b.col, b.tex, atlas, buf, w, h);
        }
    }
}

/// Провайдер атласа: строим один раз на процесс.
fn atlas_cached() -> &'static Vec<u8> {
    static ATLAS: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    ATLAS.get_or_init(texgen::build_atlas)
}

#[inline]
fn vert(i: usize, v: &[f32]) -> [f32; 4] {
    [v[i], v[i + 1], v[i + 2], v[i + 3]]
}

fn tri2d(v: [[f32; 4]; 3], col: [f32; 4], tex: bool, atlas: &[u8], buf: &mut [u8], w: usize, h: usize) {
    let (x0, y0) = (v[0][0], v[0][1]);
    let (x1, y1) = (v[1][0], v[1][1]);
    let (x2, y2) = (v[2][0], v[2][1]);
    let area = (x1 - x0) * (y2 - y0) - (x2 - x0) * (y1 - y0);
    if !area.is_finite() || area.abs() < 1e-6 {
        return;
    }
    let inv = 1.0 / area;

    let minx = x0.min(x1).min(x2).floor().max(0.0) as usize;
    let miny = y0.min(y1).min(y2).floor().max(0.0) as usize;
    let maxx = (x0.max(x1).max(x2).ceil() as i64).clamp(0, w as i64 - 1) as usize;
    let maxy = (y0.max(y1).max(y2).ceil() as i64).clamp(0, h as i64 - 1) as usize;
    if minx > maxx || miny > maxy {
        return;
    }

    for y in miny..=maxy {
        let py = y as f32 + 0.5;
        for x in minx..=maxx {
            let px = x as f32 + 0.5;
            let w0 = ((x1 - px) * (y2 - py) - (x2 - px) * (y1 - py)) * inv;
            let w1 = ((x2 - px) * (y0 - py) - (x0 - px) * (y2 - py)) * inv;
            let w2 = 1.0 - w0 - w1;
            if w0 < -0.0001 || w1 < -0.0001 || w2 < -0.0001 {
                continue;
            }
            let mut c = col;
            if tex {
                let u = v[0][2] * w0 + v[1][2] * w1 + v[2][2] * w2;
                let vv = v[0][3] * w0 + v[1][3] * w1 + v[2][3] * w2;
                let tx = ((u * texgen::ATLAS as f32) as isize).clamp(0, texgen::ATLAS as isize - 1) as usize;
                let ty = ((vv * texgen::ATLAS as f32) as isize).clamp(0, texgen::ATLAS as isize - 1) as usize;
                let ti = (ty * texgen::ATLAS + tx) * 4;
                let a = atlas[ti + 3] as f32 / 255.0;
                if a < 0.02 {
                    continue;
                }
                c[0] *= atlas[ti] as f32 / 255.0;
                c[1] *= atlas[ti + 1] as f32 / 255.0;
                c[2] *= atlas[ti + 2] as f32 / 255.0;
                c[3] *= a;
            }
            let a = c[3].clamp(0.0, 1.0);
            if a <= 0.003 {
                continue;
            }
            let o = (y * w + x) * 3;
            for k in 0..3 {
                let dst = buf[o + k] as f32 / 255.0;
                buf[o + k] = ((dst + (c[k].clamp(0.0, 1.0) - dst) * a) * 255.0) as u8;
            }
        }
    }
}
