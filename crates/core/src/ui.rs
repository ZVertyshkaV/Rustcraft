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
    /// Играть в уже сохранённый мир.
    Play,
    /// Новый мир с лесом (холмы, деревья, вода).
    NewForest,
    /// Новый мир с городом (кварталы, дома, улицы).
    NewCity,
    /// Настройки (дальность, угол обзора, яркость дня).
    Settings,
    /// Управление (список клавиш) — кнопка над «Выход».
    Controls,
    Quit,
}

pub const MENU_COUNT: usize = 6;

pub fn menu_buttons(w: f32, h: f32) -> [Rect; MENU_COUNT] {
    let bw = (w * 0.40).clamp(260.0, 520.0);
    let bh = (bw * 0.16).clamp(44.0, 78.0);
    let gap = bh * 0.26;
    let total = MENU_COUNT as f32 * bh + (MENU_COUNT as f32 - 1.0) * gap;
    let x = (w - bw) * 0.5;
    // Чуть ниже центра: над кнопками теперь живёт поле «Сид мира».
    let y0 = (h - total) * 0.5 + bh * 1.35;
    let mut out = [Rect::new(x, y0, bw, bh); MENU_COUNT];
    for (i, b) in out.iter_mut().enumerate() {
        *b = Rect::new(x, y0 + i as f32 * (bh + gap), bw, bh);
    }
    out
}

/// Поле ввода сида мира — прямоугольник над кнопками «Новый мир».
pub fn seed_field(w: f32, h: f32) -> Rect {
    let b = menu_buttons(w, h);
    Rect::new(b[0].x, b[0].y - b[0].h * 0.62, b[0].w, b[0].h * 0.50)
}

pub fn hit_menu(w: f32, h: f32, x: f32, y: f32) -> Option<MenuButton> {
    let buttons = menu_buttons(w, h);
    for (i, b) in buttons.iter().enumerate() {
        if b.contains(x, y) {
            return Some(match i {
                0 => MenuButton::Play,
                1 => MenuButton::NewForest,
                2 => MenuButton::NewCity,
                3 => MenuButton::Settings,
                4 => MenuButton::Controls,
                _ => MenuButton::Quit,
            });
        }
    }
    None
}

// ---------- Настройки ----------

/// Пункт меню настроек.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsItem {
    /// Дальность прорисовки: шаг по `VIEW_STEPS`.
    ViewDistance,
    /// Угол обзора: шаг по 5 градусов.
    Fov,
    /// Время суток: день (цикл) или фиксированная ночь.
    Night,
    /// Множитель скорости бега и банихопа.
    Speed,
    /// Назад.
    Back,
}

pub const SETTINGS_COUNT: usize = 5;

/// Кнопки экрана настроек: пять строк — минус/значение/плюс для трёх
/// параметров и «Назад», плюс одна кнопка-переключатель на параметр.
pub fn settings_buttons(w: f32, h: f32) -> [Rect; SETTINGS_COUNT] {
    let bw = (w * 0.30).clamp(220.0, 400.0);
    let bh = (bw * 0.14).clamp(36.0, 58.0);
    let gap = bh * 0.30;
    let total = SETTINGS_COUNT as f32 * bh + (SETTINGS_COUNT as f32 - 1.0) * gap;
    let x = (w - bw) * 0.5;
    let y0 = (h - total) * 0.5 + bh * 0.9;
    let mut out = [Rect::new(x, y0, bw, bh); SETTINGS_COUNT];
    for (i, b) in out.iter_mut().enumerate() {
        *b = Rect::new(x, y0 + i as f32 * (bh + gap), bw, bh);
    }
    out
}

/// Кнопки-стрелки слева/справа от строки `i` параметров настроек.
pub fn settings_arrows(w: f32, h: f32, i: usize) -> (Rect, Rect) {
    let b = settings_buttons(w, h)[i.min(SETTINGS_COUNT - 1)];
    let aw = (b.h * 0.9).max(28.0);
    let l = Rect::new(b.x - aw - 10.0, b.y, aw, b.h);
    let r = Rect::new(b.x + b.w + 10.0, b.y, aw, b.h);
    (l, r)
}

pub fn hit_settings(w: f32, h: f32, x: f32, y: f32) -> Option<(SettingsItem, i32)> {
    let items = [
        SettingsItem::ViewDistance,
        SettingsItem::Fov,
        SettingsItem::Night,
        SettingsItem::Speed,
        SettingsItem::Back,
    ];
    for (i, item) in items.iter().enumerate() {
        let b = settings_buttons(w, h)[i];
        if b.contains_pad(x, y, 4.0) {
            return Some((*item, 0));
        }
        if *item != SettingsItem::Back {
            let (l, r) = settings_arrows(w, h, i);
            if l.contains_pad(x, y, 4.0) {
                return Some((*item, -1));
            }
            if r.contains_pad(x, y, 4.0) {
                return Some((*item, 1));
            }
        }
    }
    None
}

/// Отрисовать экран настроек. `night` — включена ли фиксированная ночь.
pub fn draw_settings(ui: &mut Ui, night: bool) {
    let w = ui.w;
    let h = ui.h;
    let s = ui.scale;
    ui.rect(0.0, 0.0, w, h, [0.03, 0.05, 0.09, 0.82]);

    let title = "НАСТРОЙКИ";
    let size = (h * 0.075).min(w * 0.05).max(26.0);
    let tw = Ui::text_width(size, title);
    ui.text((w - tw) * 0.5, h * 0.10, size, title, [0.90, 0.95, 1.0, 0.97]);

    let view = crate::fog_near();
    let fov = crate::fov_deg();
    let speed = crate::speed_mult();
    let labels = [
        "ДАЛЬНОСТЬ".to_string(),
        "УГОЛ ОБЗОРА".to_string(),
        format!("НОЧЬ: {}", if night { "ВКЛ" } else { "ВЫКЛ" }),
        "СКОРОСТЬ".to_string(),
        "НАЗАД".to_string(),
    ];
    let buttons = settings_buttons(w, h);
    for (i, b) in buttons.iter().enumerate() {
        let hot = i == SETTINGS_COUNT - 1;
        ui.rect(b.x, b.y, b.w, b.h, if hot { [0.13, 0.20, 0.16, 0.96] } else { [0.10, 0.12, 0.16, 0.96] });
        ui.frame(
            b.x,
            b.y,
            b.w,
            b.h,
            2.0 * s,
            if hot { [0.40, 0.85, 0.50, 1.0] } else { [0.45, 0.48, 0.54, 1.0] },
        );
        let label = if i == 0 {
            format!("{}{} блоков", labels[i], view as i32)
        } else if i == 1 {
            format!("{}{}°", labels[i], fov.round() as i32)
        } else if i == 3 {
            format!("{} x{:.1}", labels[i], speed)
        } else {
            labels[i].clone()
        };
        let lsize = b.h * 0.38;
        let lw = Ui::text_width(lsize, &label);
        ui.text(b.x + (b.w - lw) * 0.5, b.y + (b.h - lsize) * 0.5, lsize, &label, [0.95, 0.97, 1.0, 1.0]);

        // Стрелки для всех параметров, кроме «Назад».
        if i < SETTINGS_COUNT - 1 {
            let (l, r) = settings_arrows(w, h, i);
            for (rect, sign) in [(l, "-"), (r, "+")] {
                ui.rect(rect.x, rect.y, rect.w, rect.h, [0.10, 0.12, 0.16, 0.96]);
                ui.frame(rect.x, rect.y, rect.w, rect.h, 2.0 * s, [0.45, 0.48, 0.54, 1.0]);
                let asize = rect.h * 0.5;
                let aw = Ui::text_width(asize, sign);
                ui.text(rect.x + (rect.w - aw) * 0.5, rect.y + (rect.h - asize) * 0.5, asize, sign, [0.95, 0.97, 1.0, 1.0]);
            }
        }
    }

    let hint = "СКОРОСТЬ — МНОЖИТЕЛЬ БЕГА И БАНИХОПА · ESC - ЗАКРЫТЬ";
    let hs = (12.0 * s).max(10.0);
    let hw = Ui::text_width(hs, hint);
    if hw < w * 0.95 {
        ui.text((w - hw) * 0.5, h - hs * 2.2, hs, hint, [0.75, 0.82, 0.90, 0.55]);
    }
}

// ---------- Управление ----------

/// Кнопка «Назад» на странице управления.
pub fn controls_back_button(w: f32, h: f32) -> Rect {
    let bw = (w * 0.30).clamp(180.0, 360.0);
    let bh = (bw * 0.16).clamp(36.0, 60.0);
    Rect::new((w - bw) * 0.5, h - bh * 1.8, bw, bh)
}

/// Попадает ли курсор в кнопку «Назад» страницы управления.
pub fn hit_controls_back(w: f32, h: f32, x: f32, y: f32) -> bool {
    controls_back_button(w, h).contains(x, y)
}

/// Страница «Управление»: список клавиш и мыши.
pub fn draw_controls(ui: &mut Ui) {
    let w = ui.w;
    let h = ui.h;
    let s = ui.scale;
    ui.rect(0.0, 0.0, w, h, [0.03, 0.05, 0.09, 0.88]);

    let title = "УПРАВЛЕНИЕ";
    let size = (h * 0.07).min(w * 0.05).max(24.0);
    let tw = Ui::text_width(size, title);
    ui.text((w - tw) * 0.5, h * 0.07, size, title, [0.90, 0.95, 1.0, 0.97]);

    let rows: [(&str, &str); 13] = [
        ("W A S D", "движение"),
        ("МЫШЬ", "обзор"),
        ("ПРОБЕЛ", "прыжок, дважды — вкл/выкл креатив"),
        ("SHIFT", "бег"),
        ("CTRL", "присесть / лететь вниз"),
        ("F", "полёт (креатив)"),
        ("G", "сменить мир: лес / город"),
        ("E", "инвентарь (перетаскивание предметов)"),
        ("ЛКМ", "сломать блок (удержание)"),
        ("ЛКМ ПКМ", "поставить блок (удержание)"),
        ("КОЛЕСО МЫШИ", "выбрать слот"),
        ("F3", "отладка (FPS, позиция)"),
        ("F6", "консоль формул мира"),
    ];
    let row_h = ((h * 0.62) / rows.len() as f32).min(h * 0.055);
    let fs = (row_h * 0.62).max(11.0);
    let left = w * 0.14;
    let col2 = w * 0.40;
    let y0 = h * 0.18;
    for (i, (key, what)) in rows.iter().enumerate() {
        let y = y0 + i as f32 * row_h;
        if i % 2 == 0 {
            ui.rect(left - 8.0 * s, y, w * 0.72 + 16.0 * s, row_h, [1.0, 1.0, 1.0, 0.035]);
        }
        ui.text(left, y + (row_h - fs) * 0.5, fs, key, [0.98, 0.92, 0.70, 1.0]);
        ui.text(col2, y + (row_h - fs) * 0.5, fs, what, [0.90, 0.95, 1.0, 0.94]);
    }

    let back = controls_back_button(w, h);
    ui.rect(back.x, back.y, back.w, back.h, [0.10, 0.12, 0.16, 0.96]);
    ui.frame(back.x, back.y, back.w, back.h, 2.0 * s, [0.45, 0.48, 0.54, 1.0]);
    let bsize = back.h * 0.42;
    let btext = "НАЗАД";
    let bw2 = Ui::text_width(bsize, btext);
    ui.text(back.x + (back.w - bw2) * 0.5, back.y + (back.h - bsize) * 0.5, bsize, btext, [0.95, 0.97, 1.0, 1.0]);

    let hint = "ESC - ЗАКРЫТЬ";
    let hs = (12.0 * s).max(10.0);
    let hw = Ui::text_width(hs, hint);
    ui.text((w - hw) * 0.5, h - hs * 2.2, hs, hint, [0.75, 0.82, 0.90, 0.55]);
}

// ---------- Пауза ----------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PauseButton {
    Resume,
    NewWorld,
    ToggleCreative,
    Settings,
    Controls,
    MainMenu,
    Exit,
}

pub fn pause_buttons(w: f32, h: f32) -> [Rect; 7] {
    let bw = (w * 0.42).clamp(240.0, 460.0);
    let bh = (bw * 0.145).clamp(38.0, 62.0);
    let gap = bh * 0.26;
    let total = 7.0 * bh + 6.0 * gap;
    let x = (w - bw) * 0.5;
    let y0 = (h - total) * 0.5 + bh * 1.55;
    let mut out = [Rect::new(x, y0, bw, bh); 7];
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
                    3 => PauseButton::Settings,
                    4 => PauseButton::Controls,
                    5 => PauseButton::MainMenu,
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

pub fn draw_menu(
    ui: &mut Ui,
    touches: u32,
    version: &str,
    seed: &str,
    seed_editing: bool,
) {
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
    // Подписи кнопок и их назначение идут в одном порядке — это
    // позволяет добавить кнопку, не расставляя магические индексы
    // по всему экрану.
    let labels = [
        "ИГРАТЬ",
        "НОВЫЙ МИР: ЛЕС",
        "НОВЫЙ МИР: ГОРОД",
        "НАСТРОЙКИ",
        "УПРАВЛЕНИЕ",
        "ВЫХОД",
    ];
    debug_assert_eq!(labels.len(), MENU_COUNT);
    for (i, b) in buttons.iter().enumerate() {
        // Кнопки создания мира подсвечиваем зелёным: это основной
        // путь для новичка, а «Выход» намеренно не выделен.
        let accent = match i {
            1 | 2 => [0.40, 0.85, 0.50, 1.0],
            _ => [0.45, 0.48, 0.54, 1.0],
        };
        let fill = match i {
            1 | 2 => [0.11, 0.17, 0.14, 0.94],
            _ => [0.10, 0.12, 0.16, 0.94],
        };
        ui.rect(b.x, b.y, b.w, b.h, fill);
        ui.frame(b.x, b.y, b.w, b.h, 2.0 * s, accent);
        let label = labels[i];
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

    // Поле «Сид мира»: пустое поле — случайный сид, введённое число —
    // детерминированный мир (одинаковый у всех, кто введёт то же число).
    let sf = seed_field(w, h);
    ui.rect(sf.x, sf.y, sf.w, sf.h, [0.08, 0.10, 0.14, 0.96]);
    ui.frame(sf.x, sf.y, sf.w, sf.h, 2.0 * s, [0.45, 0.48, 0.54, 1.0]);
    let seed_text = if seed.is_empty() {
        "СИД МИРА: СЛУЧАЙНЫЙ".to_string()
    } else {
        format!("СИД МИРА: {seed}{}", if seed_editing { "|" } else { "" })
    };
    let ssize = sf.h * 0.42;
    let sw = Ui::text_width(ssize, &seed_text);
    ui.text(
        sf.x + (sf.w - sw) * 0.5,
        sf.y + (sf.h - ssize) * 0.5,
        ssize,
        &seed_text,
        [0.95, 0.97, 1.0, 1.0],
    );

    let footer = format!("ВЕРСИЯ {version}   НАЖАТИЙ {touches}");
    let fs = (13.0 * s).max(11.0);
    ui.text(14.0 * s, h - fs - 12.0 * s, fs, &footer, [0.80, 0.86, 0.92, 0.60]);
    // Подсказка о новых возможностях: иначе про консоль никто не узнает.
    // Пишем обычным регистром — шрифт давно знает строчные буквы, а
    // заглавные в длинной строке читаются хуже и выглядят как крик.
    let hint = "F6 — консоль формул · G — сменить мир: лес / город · E — инвентарь";
    ui.text(
        14.0 * s,
        h - fs * 2.4 - 12.0 * s,
        fs,
        hint,
        [0.62, 0.82, 0.95, 0.75],
    );
}

// ---------- Отрисовка: пауза ----------

/// Надпись поверх кадра, пока мир собирается после входа в игру.
///
/// Без неё первые секунды игрок видит пустоту и решает, что игра сломалась.
/// Показываем, сколько чанков готово, — тогда видно, что работа идёт.
pub fn draw_warmup(ui: &mut Ui, ready: usize, total: usize) {
    let w = ui.w;
    let h = ui.h;
    let s = ui.scale;
    ui.rect(0.0, 0.0, w, h, [0.02, 0.03, 0.06, 0.55]);

    let title = "СОБИРАЕМ МИР";
    let size = (h * 0.06).min(w * 0.045).max(20.0);
    let tw = Ui::text_width(size, title);
    ui.text((w - tw) * 0.5, h * 0.44, size, title, [0.90, 0.95, 1.0, 0.97]);

    // Полоса готовности: видно, что процесс идёт, а не завис.
    let frac = if total > 0 { (ready as f32 / total as f32).clamp(0.0, 1.0) } else { 0.0 };
    let bw = w * 0.36;
    let bh = (10.0 * s).max(6.0);
    let bx = (w - bw) * 0.5;
    let by = h * 0.52;
    ui.rect(bx, by, bw, bh, [0.10, 0.12, 0.16, 0.92]);
    ui.rect(bx, by, bw * frac, bh, [0.40, 0.85, 0.50, 1.0]);

    let hint = format!("чанков готово {ready} из {total}");
    let hs = (13.0 * s).max(10.0);
    let hw = Ui::text_width(hs, &hint);
    ui.text((w - hw) * 0.5, by + bh * 2.2, hs, &hint, [0.75, 0.80, 0.88, 0.95]);
}

pub fn draw_pause(ui: &mut Ui, game: &Game) {
    let w = ui.w;
    let h = ui.h;
    let s = ui.scale;

    ui.rect(0.0, 0.0, w, h, [0.03, 0.05, 0.09, 0.72]);

    let title = "ПАУЗА";
    let size = (h * 0.075).min(w * 0.05).max(26.0);
    let tw = Ui::text_width(size, title);
    ui.text((w - tw) * 0.5, h * 0.12, size, title, [0.90, 0.95, 1.0, 0.97]);

    let labels = [
        "ПРОДОЛЖИТЬ".to_string(),
        "НОВЫЙ МИР".to_string(),
        if game.creative { "КРЕАТИВ: ВКЛ".to_string() } else { "КРЕАТИВ: ВЫКЛ".to_string() },
        "НАСТРОЙКИ".to_string(),
        "УПРАВЛЕНИЕ".to_string(),
        "ГЛАВНОЕ МЕНЮ".to_string(),
        "ВЫЙТИ ИЗ ИГРЫ".to_string(),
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

    let hint = "F3 - ОТЛАДКА   F - ПОЛЁТ   C - КРЕАТИВ   ПРОБЕЛ ДВАЖДЫ - КРЕАТИВ";
    let hs = (12.0 * s).max(10.0);
    let hw = Ui::text_width(hs, hint);
    if hw < w * 0.95 {
        ui.text((w - hw) * 0.5, h - hs * 2.2, hs, hint, [0.75, 0.82, 0.90, 0.55]);
    }
}

// ---------- Отрисовка: HUD ----------

/// Рисует HUD.
///
/// `touch_ui` — рисовать ли экранные органы управления (джойстик и кнопки
/// действий). Они нужны только на сенсорных экранах: на ПК всё это
/// управляется клавишами и мышью, а кружки только закрывают обзор.
pub fn draw_hud(
    ui: &mut Ui,
    game: &Game,
    joy_center: (f32, f32),
    joy_active: bool,
    debug: bool,
    touch_ui: bool,
) {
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
        let slot = game.hotbar.get(i);
        let block = slot.block;
        let tile = blocks::face_tile(block, blocks::FACE_PY);
        let uv = texgen::tile_uv(tile);
        ui.rect_uv(x + sw * 0.16, y0 + bh * 0.13, sw * 0.68, sw * 0.68, uv, [1.0, 1.0, 1.0, 1.0]);
        if sel {
            ui.frame(x + 2.0, y0, sw - 4.0, bh, 3.0 * s, [1.0, 0.85, 0.2, 1.0]);
        }
        if !game.creative && slot.count <= 0 {
            ui.rect(x + 2.0, y0, sw - 4.0, bh, [0.0, 0.0, 0.0, 0.55]);
        }
    }

    // Кнопки действий и джойстик — только для сенсорного экрана.
    if touch_ui {
        draw_action_buttons(ui, game, s);
        draw_joystick(ui, game, joy_center, joy_active);
    }

    // Отладочная строка: включается тройным тапом по левому верхнему углу.
    if debug {
        let fs = (12.0 * s).max(10.0);
        let lines = [
            format!("FPS {:.0}", game.fps),
            format!("X {:.1}  Y {:.1}  Z {:.1}", game.player.pos.x, game.player.pos.y, game.player.pos.z),
            format!("чанков {}", game.world.chunks.len()),
            format!("режим {}", if game.creative { "творческий" } else { "выживание" }),
            format!("мир {}", game.world.gen.name()),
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

/// Круглые кнопки действий по правому краю (сенсорное управление).
fn draw_action_buttons(ui: &mut Ui, game: &Game, s: f32) {
    let (w, h) = (ui.w, ui.h);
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
}

/// Экранный джойстик (сенсорное управление).
fn draw_joystick(ui: &mut Ui, game: &Game, joy_center: (f32, f32), joy_active: bool) {
    let (w, h) = (ui.w, ui.h);
    let s = ui.scale;
    let (def_center, jr) = joystick_geom(w, h);
    let jc = if joy_active { joy_center } else { def_center };
    ui.circle(jc.0, jc.1, jr, [1.0, 1.0, 1.0, 0.10], 26);
    ui.ring(jc.0, jc.1, jr, 3.0 * s, [1.0, 1.0, 1.0, 0.32], 26);
    let knob = (jc.0 + game.joy[0] * jr * 0.55, jc.1 + game.joy[1] * jr * 0.55);
    ui.circle(knob.0, knob.1, jr * 0.26, [1.0, 1.0, 1.0, 0.55], 18);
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

/// Геометрия консоли: (левая граница, верх панели, высота панели).
///
/// По этим числам рисуется панель и считается попадание мыши в рецепт.
/// Держим их в одном месте, чтобы список и клики не разъезжались.
pub fn console_geom(w: f32, h: f32) -> (f32, f32, f32) {
    let _ = w;
    let panel_h = (h * 0.56).min(h - 40.0);
    let panel_y = h - panel_h;
    (18.0, panel_y, panel_h)
}

/// Сколько рецептов видно в списке и сколько колонок.
pub const RECIPE_COLS: usize = 4;

/// Прямоугольник рецепта i в списке.
pub fn recipe_rect(w: f32, h: f32, i: usize) -> (f32, f32, f32, f32) {
    let (left, panel_y, _) = console_geom(w, h);
    let s = hud::scale_for(h);
    let fs = (16.0 * s).max(12.0);
    let row_h = fs * 3.1;
    let gap = 8.0 * s;
    let list_w = w - left * 2.0;
    let col_w = (list_w - gap * (RECIPE_COLS as f32 - 1.0)) / RECIPE_COLS as f32;
    // Список начинается ниже поля ввода: заголовок, режим, поле, сообщение.
    let list_y = panel_y + fs * 9.6;
    let col = i % RECIPE_COLS;
    let row = i / RECIPE_COLS;
    (
        left + col as f32 * (col_w + gap),
        list_y + row as f32 * (row_h + gap),
        col_w,
        row_h,
    )
}

/// Рецепт под точкой экрана.
pub fn hit_recipe(w: f32, h: f32, x: f32, y: f32) -> Option<usize> {
    for i in 0..crate::formula::RECIPES.len() {
        let (rx, ry, rw, rh) = recipe_rect(w, h, i);
        if x >= rx && x <= rx + rw && y >= ry && y <= ry + rh {
            return Some(i);
        }
    }
    None
}

/// Консоль формул.
///
/// Рисуется поверх игры, когда `game.console` включена: строка ввода,
/// режим применения, список готовых рецептов и подсказка. Пока консоль
/// открыта, клавиатура занята ею — буквы уходят в строку, а не в движение.
///
/// Текст намеренно не пишется капсом: раньше вся подсказка шла заглавными
/// буквами и читалась как крик, к тому же шрифт тогда не знал строчных.
pub fn draw_console(ui: &mut Ui, game: &Game) {
    let w = ui.w;
    let h = ui.h;
    let s = ui.scale;

    let (left, panel_y, panel_h) = console_geom(w, h);
    ui.rect(0.0, panel_y, w, panel_h, [0.02, 0.03, 0.05, 0.92]);
    ui.rect(0.0, panel_y, w, 2.0 * s, [0.35, 0.85, 1.0, 0.9]);

    let fs = (16.0 * s).max(12.0);
    let small = (12.0 * s).max(9.0);
    let lh = fs * 1.6;
    let mut y = panel_y + 14.0 * s;

    let state = if game.world.formula.is_some() {
        "формула действует"
    } else {
        "обычный мир"
    };
    ui.text(left, y, fs, "Консоль формул", [0.60, 0.92, 1.0, 1.0]);
    // Кнопка закрытия справа от заголовка — крупным текстом, чтобы
    // её было видно без чтения мелких подсказок.
    let close = "F6 — закрыть";
    let cw = Ui::text_width(small, close);
    ui.text(w - left - cw, y + (fs - small) * 0.4, small, close, [0.55, 0.70, 0.85, 0.95]);
    y += lh;

    let mode_txt = format!("Режим: {}  (F7 — сменить)  ·  {}", game.mode.name(), state);
    ui.text(left, y, small, &mode_txt, [0.78, 0.88, 0.78, 0.95]);
    y += lh * 0.9;

    // Поле ввода с рамкой и мигающим курсором.
    let field_h = fs * 1.9;
    let field_w = w - left * 2.0;
    ui.rect(left, y, field_w, field_h, [0.0, 0.0, 0.0, 0.75]);
    ui.frame(left, y, field_w, field_h, 2.0 * s, [0.45, 0.75, 1.0, 0.95]);
    let mut tx = left + 10.0 * s;
    let ty = y + (field_h - fs) * 0.5;
    let shown = if game.input.is_empty() {
        "введите выражение, например sin(x*0.1)*8".to_string()
    } else {
        game.input.clone()
    };
    let col = if game.input.is_empty() {
        [0.55, 0.60, 0.65, 0.9]
    } else {
        [1.0, 1.0, 1.0, 1.0]
    };
    ui.text(tx, ty, fs, &shown, col);
    // Курсор — сплошной прямоугольник в конце строки.
    if game.input.is_empty() || (game.input.chars().count() % 2 == 0) {
        tx += Ui::text_width(fs, &shown);
        ui.rect(tx + 2.0 * s, ty, 2.0 * s, fs, [0.6, 0.95, 1.0, 0.9]);
    }
    y += field_h + lh * 0.45;

    // Сообщение о результате: ошибка или «готово».
    if game.note_t > 0.0 && !game.note.is_empty() {
        let bad = game.note.starts_with("ОШИБКА");
        let c = if bad {
            [1.0, 0.45, 0.40, 1.0]
        } else {
            [0.50, 1.0, 0.55, 1.0]
        };
        ui.text(left, y, small, &game.note, c);
    } else {
        ui.text(
            left,
            y,
            small,
            "Enter — применить · Backspace — стереть · пустая строка — вернуть обычный мир",
            [0.60, 0.68, 0.76, 0.9],
        );
    }
    y += lh * 0.95;

    // Заголовок списка рецептов.
    ui.text(
        left,
        y,
        small,
        "Готовые рецепты — нажмите, чтобы применить:",
        [0.85, 0.90, 0.98, 0.95],
    );

    for (i, r) in crate::formula::RECIPES.iter().enumerate() {
        let (rx, ry, rw, rh) = recipe_rect(w, h, i);
        if ry + rh > h - 2.0 {
            break;
        }
        // Активный рецепт подсвечиваем: иначе непонятно, какая формула
        // сейчас строит мир.
        let active = game.input.trim() == r.src;
        let bg = if active {
            [0.12, 0.24, 0.18, 0.98]
        } else {
            [0.09, 0.11, 0.15, 0.96]
        };
        let edge = if active {
            [0.40, 0.95, 0.55, 1.0]
        } else {
            [0.34, 0.38, 0.45, 1.0]
        };
        ui.rect(rx, ry, rw, rh, bg);
        ui.frame(rx, ry, rw, rh, 1.5 * s, edge);
        // Крупно, потому что на 1080p прежние 10 и 8 пикселей не читались:
        // пользователь не мог разобрать, что за рецепт перед ним.
        let name_fs = (fs * 0.86).max(12.0);
        ui.text(rx + 8.0 * s, ry + 7.0 * s, name_fs, r.name, [0.96, 0.98, 1.0, 1.0]);
        let about_fs = (small * 0.95).max(10.0);
        ui.text(
            rx + 8.0 * s,
            ry + 7.0 * s + name_fs * 1.35,
            about_fs,
            r.about,
            [0.62, 0.72, 0.80, 0.95],
        );
        let mode_fs = (small * 0.88).max(9.0);
        let mw = Ui::text_width(mode_fs, r.mode.name());
        ui.text(
            rx + rw - mw - 6.0 * s,
            ry + rh - mode_fs - 4.0 * s,
            mode_fs,
            r.mode.name(),
            [0.55, 0.75, 0.95, 0.9],
        );
    }
}

// ---------- Экран инвентаря ----------

/// Сколько ячеек в сетке инвентаря по горизонтали.
pub const INV_COLS: usize = 8;

/// Рамка сетки инвентаря: (x, y, размер ячейки, число строк).
///
/// Вынесено отдельной функцией, потому что по ней же считается попадание
/// мыши: если рисование и попадание посчитают геометрию каждый по-своему,
/// они рано или поздно разойдутся и клики начнут уходить в соседнюю ячейку.
pub fn inv_geom(w: f32, h: f32, cells: usize) -> (f32, f32, f32, usize) {
    let rows = ((cells + INV_COLS - 1) / INV_COLS).max(1);
    let cell = (w * 0.80 / INV_COLS as f32).min(h * 0.085).clamp(28.0, 74.0);
    let grid_w = cell * INV_COLS as f32;
    let grid_h = cell * rows as f32;
    let x = (w - grid_w) * 0.5;
    // Сетку прижимаем к верхней части экрана, чтобы хотбар внизу
    // оставался на своём месте и был виден вместе с инвентарём.
    let y = (h * 0.34 - grid_h * 0.5).max(56.0);
    (x, y, cell, rows)
}

/// Ячейка инвентаря под точкой экрана.
pub fn hit_inventory(w: f32, h: f32, cells: usize, x: f32, y: f32) -> Option<usize> {
    let (gx, gy, cell, rows) = inv_geom(w, h, cells);
    if x < gx || y < gy {
        return None;
    }
    let col = ((x - gx) / cell).floor() as isize;
    let row = ((y - gy) / cell).floor() as isize;
    if col < 0 || col >= INV_COLS as isize || row < 0 || row >= rows as isize {
        return None;
    }
    let i = row as usize * INV_COLS + col as usize;
    if i >= cells {
        return None;
    }
    Some(i)
}

/// Нарисовать ячейку со значком блока и счётчиком.
fn draw_slot(ui: &mut Ui, x: f32, y: f32, cell: f32, slot: crate::inventory::Slot, hot: bool) {
    let s = ui.scale;
    let bg = if hot {
        [0.20, 0.22, 0.26, 0.96]
    } else {
        [0.09, 0.10, 0.13, 0.92]
    };
    ui.rect(x, y, cell, cell, bg);
    let edge = if hot {
        [1.0, 0.85, 0.2, 1.0]
    } else {
        [0.38, 0.41, 0.46, 1.0]
    };
    ui.frame(x, y, cell, cell, 2.0 * s, edge);
    if slot.is_empty() {
        return;
    }
    let tile = blocks::face_tile(slot.block, blocks::FACE_PY);
    let uv = texgen::tile_uv(tile);
    let pad = cell * 0.16;
    ui.rect_uv(x + pad, y + pad, cell - pad * 2.0, cell - pad * 2.0, uv, [1.0, 1.0, 1.0, 1.0]);
    // Счётчик в правом нижнем углу: размер подбираем от ячейки, чтобы
    // цифры не вылезали за рамку на маленьких экранах.
    let fs = (cell * 0.26).clamp(8.0, 20.0);
    let txt = slot.count.to_string();
    let tw = Ui::text_width(fs, &txt);
    ui.text(
        x + cell - tw - 3.0 * s,
        y + cell - fs - 2.0 * s,
        fs,
        &txt,
        [1.0, 1.0, 1.0, 1.0],
    );
}

/// Экран инвентаря: сетка ячеек сверху, хотбар снизу, подсказки.
pub fn draw_inventory(ui: &mut Ui, game: &Game) {
    let w = ui.w;
    let h = ui.h;
    let s = ui.scale;

    // Затемнение: инвентарь открывается поверх мира, и без подложки
    // сетка сливается с текстурой блоков за спиной.
    ui.rect(0.0, 0.0, w, h, [0.02, 0.03, 0.06, 0.82]);

    let cells = game.bag.len();
    let (gx, gy, cell, rows) = inv_geom(w, h, cells);
    let title_fs = (18.0 * s).max(13.0);
    ui.text(gx, gy - title_fs * 1.7, title_fs, "ИНВЕНТАРЬ", [0.92, 0.96, 1.0, 1.0]);

    // Творческий режим: слева — палитра всех блоков.
    if game.creative {
        let hover = game.palette_hover;
        draw_palette(ui, hover);
    }

    for i in 0..cells {
        let col = i % INV_COLS;
        let row = i / INV_COLS;
        let x = gx + col as f32 * cell;
        let y = gy + row as f32 * cell;
        let hot = game.inv_pick == Some(i);
        draw_slot(ui, x, y, cell, game.bag.get(i), hot);
    }

    // Хотбар — отдельной полосой под сеткой: он всегда под рукой,
    // и в инвентаре его видно, чтобы перетаскивать было понятно куда.
    let hb_y = gy + rows as f32 * cell + cell * 0.55;
    let hb_cell = cell * 0.92;
    let hb_w = hb_cell * SLOTS as f32;
    let hb_x = (w - hb_w) * 0.5;
    for i in 0..SLOTS {
        let x = hb_x + i as f32 * hb_cell;
        let sel = i == game.selected;
        draw_slot(ui, x, hb_y, hb_cell, game.hotbar.get(i), sel);
    }

    let small = (13.0 * s).max(10.0);
    let hint_y = (hb_y + hb_cell + small * 1.2).min(h - small * 1.6);
    let hint = "ЛКМ - ВЗЯТЬ/ПОЛОЖИТЬ   E - ЗАКРЫТЬ   ЦИФРЫ - СЛОТ В РУКЕ";
    let hw = Ui::text_width(small, hint);
    if hw < w * 0.96 {
        ui.text((w - hw) * 0.5, hint_y, small, hint, [0.72, 0.80, 0.88, 0.9]);
    }
    // Имя предмета, который держим в «руке».
    if let Some(i) = game.inv_pick {
        let slot = game.bag.get(i);
        if !slot.is_empty() {
            let name = blocks::BLOCK_NAMES.get(slot.block as usize).copied().unwrap_or("БЛОК");
            let txt = format!("{} x{}", name, slot.count);
            let fs = (15.0 * s).max(11.0);
            let tw = Ui::text_width(fs, &txt);
            ui.text((w - tw) * 0.5, gy - title_fs * 1.7, fs, &txt, [1.0, 0.88, 0.45, 1.0]);
        }
    }
}

/// Попадание в хотбар на экране инвентаря.
///
/// Геометрия повторяет `draw_inventory` — если менять одну, надо менять
/// и другую, иначе клики начнут уходить мимо.
pub fn hit_hotbar_inv(w: f32, h: f32, cells: usize, x: f32, y: f32) -> Option<usize> {
    // Размер сетки — настоящий, а не константа: сумка растёт при подборе
    // предметов, и при жёстких 24 клики по нижним рядам уходили бы мимо.
    let (_, gy, cell, rows) = inv_geom(w, h, cells);
    let hb_cell = cell * 0.92;
    let hb_w = hb_cell * SLOTS as f32;
    let hb_x = (w - hb_w) * 0.5;
    let hb_y = gy + rows as f32 * cell + cell * 0.55;
    if y < hb_y || y > hb_y + hb_cell || x < hb_x || x > hb_x + hb_w {
        return None;
    }
    let i = ((x - hb_x) / hb_cell).floor() as isize;
    Some(i.clamp(0, SLOTS as isize - 1) as usize)
}

// ---------- Творческий режим: палитра всех блоков ----------
//
// В творческом режиме игроку не нужно копать ради блоков — он берёт их
// из палитры. Палитра — отдельная колонка слева от сетки сумки:
// 3 колонки по NUM_BLOCKS ячеек. Геометрия вынесена в две функции
// (рисование и попадание), чтобы клики не разъехались с картинкой.

/// Число колонок палитры.
pub fn palette_cols() -> usize {
    3
}

/// Геометрия палитры: (x, y, размер ячейки, число колонок, число строк).
pub fn palette_geom(w: f32, h: f32) -> (f32, f32, f32, usize, usize) {
    let n = blocks::NUM_BLOCKS;
    let cols = palette_cols();
    let rows = (n + cols - 1) / cols;
    // Ячейка — не больше ячейки инвентаря и не больше, чем позволяет
    // высота экрана (палитра должна влезть целиком).
    let cell = (h * 0.085).clamp(26.0, 60.0);
    let grid_h = cell * rows as f32;
    let grid_w = cell * cols as f32;
    let x = 12.0;
    let y = (h * 0.5 - grid_h * 0.5).max(56.0);
    let _ = grid_w;
    (x, y, cell, cols, rows)
}

/// Какой блок палитры под точкой экрана (номер блока, а не ячейки).
pub fn hit_palette(w: f32, h: f32, x: f32, y: f32) -> Option<blocks::BlockId> {
    let (gx, gy, cell, cols, rows) = palette_geom(w, h);
    if x < gx || y < gy || x > gx + cell * cols as f32 || y > gy + cell * rows as f32 {
        return None;
    }
    let col = ((x - gx) / cell).floor() as usize;
    let row = ((y - gy) / cell).floor() as usize;
    let i = col + row * cols;
    if i < blocks::NUM_BLOCKS {
        Some(i as blocks::BlockId)
    } else {
        None
    }
}

/// Нарисовать палитру творческого режима.
pub fn draw_palette(ui: &mut Ui, hover: Option<blocks::BlockId>) {
    let (gx, gy, cell, cols, rows) = palette_geom(ui.w, ui.h);
    let s = ui.scale;
    let title_fs = (14.0 * s).max(11.0);
    ui.text(gx, gy - title_fs * 1.5, title_fs, "ВСЕ БЛОКИ", [1.0, 0.88, 0.45, 1.0]);
    for i in 0..blocks::NUM_BLOCKS {
        let col = i % cols;
        let row = i / cols;
        let x = gx + col as f32 * cell;
        let y = gy + row as f32 * cell;
        let hot = hover == Some(i as blocks::BlockId);
        let slot = crate::inventory::Slot::new(i as blocks::BlockId, 1);
        draw_slot(ui, x, y, cell, slot, hot);
    }
    // Подпись блока под палитрой — чтобы не гадать по иконке.
    if let Some(b) = hover {
        let name = blocks::BLOCK_NAMES.get(b as usize).copied().unwrap_or("БЛОК");
        let fs = (15.0 * s).max(11.0);
        let y = gy + rows as f32 * cell + fs * 0.4;
        ui.text(gx, y, fs, name, [1.0, 1.0, 1.0, 1.0]);
    }
}

/// Взять стак блока из палитры в сумку. Возвращает true, если положили.
pub fn palette_take(game: &mut Game, b: blocks::BlockId) -> bool {
    let rest = game.bag.add(b, crate::inventory::STACK_MAX);
    if rest < crate::inventory::STACK_MAX {
        let name = blocks::BLOCK_NAMES.get(b as usize).copied().unwrap_or("БЛОК");
        game.flash(&format!("+{} {}", crate::inventory::STACK_MAX - rest, name));
        true
    } else {
        game.flash("Сумка заполнена");
        false
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    /// Попадание в ячейку обязано совпадать с её рисованием: берём центр
    /// каждой ячейки из той же формулы и проверяем, что `hit_inventory`
    /// вернёт именно её номер. Если эти два расчёта разойдутся, клики
    /// начнут уходить в соседнюю ячейку — это худший вид бага в инвентаре.
    #[test]
    fn hit_matches_drawn_cells() {
        let (w, h) = (1280.0, 720.0);
        let cells = 24usize;
        let (gx, gy, cell, rows) = inv_geom(w, h, cells);
        for i in 0..cells {
            let col = i % INV_COLS;
            let row = i / INV_COLS;
            let cx = gx + col as f32 * cell + cell * 0.5;
            let cy = gy + row as f32 * cell + cell * 0.5;
            assert_eq!(hit_inventory(w, h, cells, cx, cy), Some(i), "ячейка {i}");
        }
        assert!(rows * INV_COLS >= cells);
    }

    /// Клик мимо сетки не должен попадать ни в одну ячейку.
    #[test]
    fn click_outside_grid_misses() {
        let (w, h) = (1280.0, 720.0);
        assert_eq!(hit_inventory(w, h, 24, 2.0, 2.0), None);
        assert_eq!(hit_inventory(w, h, 24, w - 2.0, h - 2.0), None);
    }

    /// Экран маленький: ячейки не должны вырождаться в ноль.
    #[test]
    fn small_screen_keeps_min_cell() {
        let (_, _, cell, _) = inv_geom(320.0, 240.0, 24);
        assert!(cell >= 28.0, "ячейка слишком мала: {cell}");
    }
}
