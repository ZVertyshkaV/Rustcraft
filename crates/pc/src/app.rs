//! RustCraft для ПК: настоящее окно, мышь и клавиатура.
//! Рендер программный (тот же, что на Android), поэтому игре не нужны
//! OpenGL-драйверы, ассеты и внешние крейты.

use crate::win32;
use rustcraft_core::hud::Ui;
use rustcraft_core::raster::Raster;
use rustcraft_core::ui::{self, MenuButton, PauseButton};
use rustcraft_core::Game;
use std::path::PathBuf;
use std::time::Instant;
use win32::{Window, VK};

const VERSION: &str = "2.1";

fn save_path() -> PathBuf {
    // %LOCALAPPDATA%\RustCraft\world.rcw, а если папки нет — рядом с игрой.
    let base = std::env::var("LOCALAPPDATA")
        .ok()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("RustCraft");
    let _ = std::fs::create_dir_all(&dir);
    dir.join("world.rcw")
}

pub fn run() {
    let path = save_path();    let saved = std::fs::read(&path).unwrap_or_default();
    let seed = 2026u32;
    let game = if saved.is_empty() {
        Game::new(seed)
    } else {
        Game::from_save(&saved, seed)
    };

    let mut win = match Window::create("RustCraft", 1100, 620) {
        Some(w) => w,
        None => {
            win32::message_box("Не удалось создать окно", "RustCraft");
            return;
        }
    };

    let mut app = App {
        game,
        screen: Screen::Menu,
        paused: false,
        debug: false,
        save_path: path,
        raster: Raster::new(16, 9),
        render_h: 540,
        last: Instant::now(),
        fps: 60.0,
        frame_ms: 16.0,
        frame_count: 0,
        fps_t: Instant::now(),
        capture: false,
        last_click: Instant::now(),
        startup: Instant::now(),
        quit: false,
    };    let _ = app.ensure_target(1100, 620);
    win.set_title(&format!("RustCraft v{VERSION} — меню"));

    let mut last_wheel = 0;
    while !app.quit {
        let ev = win32::pump(&mut win, app.capture);
        if ev.quit {
            break;
        }
        if ev.focus_lost && app.capture {
            app.set_capture(&mut win, false);
        }
        let (cw, ch) = win.client_size();
        // Клик мышью: в меню/паузе координаты окна, в игре — прицел.
        let click = if ev.left_down {
            if app.screen == Screen::Menu || app.paused {
                Some(win.cursor_client())
            } else {
                Some((cw as f32 * 0.5, ch as f32 * 0.5))
            }
        } else {
            None
        };

        for &k in &ev.keys_down {
            app.on_key_down(&mut win, k);
        }
        if ev.wheel != last_wheel {
            let d = ev.wheel - last_wheel;
            last_wheel = ev.wheel;
            if app.screen == Screen::Game && !app.paused {
                let n = ui::SLOTS as i32;
                let cur = app.game.selected as i32;
                app.game.selected = (((cur + d) % n + n) % n) as usize;
            }
        }

        app.tick(&mut win, cw, ch, click, &ev);

        // Не жжём CPU в меню, где картинка почти статична.
        std::thread::sleep(std::time::Duration::from_millis(1));
    }

    app.save();
    std::process::exit(0);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Screen {
    Menu,
    Game,
}

struct App {
    game: Game,
    screen: Screen,
    paused: bool,
    debug: bool,
    save_path: PathBuf,
    raster: Raster,
    render_h: usize,
    last: Instant,
    fps: f32,
    frame_ms: f32,
    frame_count: u64,
    fps_t: Instant,
    capture: bool,
    last_click: Instant,
    startup: Instant,
    quit: bool,
}
impl App {
    fn save(&self) {
        if let Err(e) = std::fs::write(&self.save_path, self.game.save_data()) {
            eprintln!("не удалось сохранить мир: {e}");
        }
    }

    fn ensure_target(&mut self, cw: i32, ch: i32) -> bool {
        let aspect = (cw.max(1) as f32) / (ch.max(1) as f32);
        let h = self.render_h.clamp(270, 1080);
        let w = ((h as f32 * aspect) as usize).clamp(320, 1920);
        if self.raster.w != w || self.raster.h != h {
            self.raster = Raster::new(w, h);
            self.game.set_size(w as f32, h as f32);
            return true;
        }
        false
    }

    fn set_capture(&mut self, win: &mut Window, on: bool) {
        if self.capture == on {
            return;
        }
        self.capture = on;
        win.capture_mouse(on);
    }

    fn start_game(&mut self, win: &mut Window) {
        self.screen = Screen::Game;
        self.paused = false;
        self.set_capture(win, true);
        self.last = Instant::now();
        win.set_title(&format!("RustCraft v{VERSION}"));
    }

    fn to_menu(&mut self, win: &mut Window) {
        self.save();
        self.screen = Screen::Menu;
        self.paused = false;
        self.set_capture(win, false);
        win.set_title(&format!("RustCraft v{VERSION} — меню"));
    }

    fn new_world(&mut self, win: &mut Window) {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| (d.subsec_nanos() ^ d.as_secs() as u32) | 1)
            .unwrap_or(20260101);
        self.game = Game::new(seed);
        let (cw, ch) = win.client_size();
        self.ensure_target(cw, ch);
        // Мир новый — сохраняем сразу, чтобы не потерять при вылете.
        self.save();
        if self.screen == Screen::Menu {
            self.start_game(win);
        } else {
            self.paused = false;
            self.set_capture(win, true);
        }
    }

    fn on_key_down(&mut self, win: &mut Window, key: usize) {
        match key {
            VK::ESCAPE => {
                if self.screen == Screen::Menu {
                    self.quit = true;
                } else {
                    self.paused = !self.paused;
                    if self.paused {
                        self.set_capture(win, false);
                        self.save();
                    } else {
                        self.set_capture(win, true);
                        self.last = Instant::now();
                    }
                }
            }
            VK::F3 => self.debug = !self.debug,
            VK::F5 => {
                // Быстрое сохранение
                self.save();
            }
            VK::F => {
                if self.screen == Screen::Game && !self.paused {
                    self.game.flying = !self.game.flying;
                    self.game.jump_held = false;
                }
            }
            VK::C => {
                if self.screen == Screen::Game && !self.paused {
                    self.game.creative = !self.game.creative;
                }
            }
            VK::ENTER => {
                if self.screen == Screen::Menu {
                    self.start_game(win);
                } else if self.paused {
                    self.paused = false;
                    self.set_capture(win, true);
                }
            }
            VK::D1..=VK::D9 => {
                if self.screen == Screen::Game {
                    self.game.selected = key - VK::D1;
                }
            }
            VK::D0 => {
                if self.screen == Screen::Game {
                    self.game.selected = 9;
                }
            }
            _ => {}
        }
    }

    fn tick(&mut self, win: &mut Window, cw: i32, ch: i32, click: Option<(f32, f32)>, ev: &win32::Events) {
        let now = Instant::now();
        let dt = (now - self.last).as_secs_f32().min(0.05);
        self.last = now;

        let (w, h) = (self.raster.w, self.raster.h);

        // ---------- Меню ----------
        if self.screen == Screen::Menu {
            if let Some((x, y)) = click {
                let sx = x * w as f32 / cw.max(1) as f32;
                let sy = y * h as f32 / ch.max(1) as f32;
                match ui::hit_menu(w as f32, h as f32, sx, sy) {
                    Some(MenuButton::Play) => self.start_game(win),
                    Some(MenuButton::NewWorld) => self.new_world(win),
                    Some(MenuButton::Quit) => self.quit = true,
                    None => {}
                }
            }
            self.update_world(dt, false);
            self.draw(w, h, true);
            self.present(win);
            return;
        }

        // ---------- Пауза ----------
        if self.paused {
            if let Some((x, y)) = click {
                let sx = x * w as f32 / cw.max(1) as f32;
                let sy = y * h as f32 / ch.max(1) as f32;
                match ui::hit_pause(w as f32, h as f32, sx, sy) {
                    Some(PauseButton::Resume) => {
                        self.paused = false;
                        self.set_capture(win, true);
                        self.last = Instant::now();
                    }
                    Some(PauseButton::NewWorld) => self.new_world(win),
                    Some(PauseButton::ToggleCreative) => self.game.creative = !self.game.creative,
                    Some(PauseButton::MainMenu) => self.to_menu(win),
                    Some(PauseButton::Exit) => self.quit = true,
                    None => {}
                }
            }
            self.draw(w, h, false);
            self.present(win);
            return;
        }

        // ---------- Игра ----------
        if !self.capture {
            self.set_capture(win, true);
        }
        // Обзор мышью
        self.game.touch_look(ev.mouse_dx * 0.55, ev.mouse_dy * 0.55);

        // Движение
        let mut wish = [0.0f32, 0.0];
        if win32::key_pressed(VK::W) {
            wish[1] += 1.0;
        }
        if win32::key_pressed(VK::S) {
            wish[1] -= 1.0;
        }
        if win32::key_pressed(VK::D) {
            wish[0] += 1.0;
        }
        if win32::key_pressed(VK::A) {
            wish[0] -= 1.0;
        }
        let l = (wish[0] * wish[0] + wish[1] * wish[1]).sqrt();
        if l > 0.0 {
            wish[0] /= l;
            wish[1] /= l;
        }
        self.game.joy = wish;
        self.game.jump_held = win32::key_pressed(VK::SPACE);

        if click.is_some() {
            self.game.press_dig();
        }
        if ev.right_down {
            self.game.press_place();
        }

        self.update_world(dt, true);
        self.draw(w, h, false);
        self.present(win);
    }

    fn update_world(&mut self, dt: f32, simulate: bool) {
        if simulate {
            self.game.update(dt);
        }
        // Меши строим порциями, чтобы не было длинных фризов.
        for _ in 0..6 {
            self.game.rebuild_dirty();
        }
    }

    fn draw(&mut self, w: usize, h: usize, menu: bool) {
        rustcraft_core::render_world_into(&mut self.game, &mut self.raster);
        let mut ui = Ui::new(w as f32, h as f32);
        if menu {
            ui::draw_menu(&mut ui, self.frame_count as u32, VERSION);
        } else {
            ui::draw_hud(&mut ui, &self.game, (0.0, 0.0), false, self.debug);
            if self.paused {
                ui::draw_pause(&mut ui, &self.game);
            }
        }
        ui::blit(&ui, &mut self.raster.px, w, h);
    }

    fn present(&mut self, win: &mut Window) {
        win.blit(&self.raster.px, self.raster.w, self.raster.h);
        self.frame_count += 1;
        let el = self.fps_t.elapsed().as_secs_f32();
        if el >= 1.0 {
            self.fps = self.frame_count as f32 / el;
            self.frame_count = 0;
            self.fps_t = Instant::now();
            self.frame_ms = 1000.0 / self.fps.max(1.0);
            self.game.fps = self.fps;
            // Адаптивное разрешение: держим ~50-60 fps.
            if self.frame_ms > 26.0 && self.render_h > 320 {
                self.render_h -= 90;
                let (cw, ch) = win.client_size();
                self.ensure_target(cw, ch);
            } else if self.frame_ms < 9.0 && self.render_h < 900 && self.startup.elapsed().as_secs() > 3 {
                self.render_h += 60;
                let (cw, ch) = win.client_size();
                self.ensure_target(cw, ch);
            }
        }
    }
}
