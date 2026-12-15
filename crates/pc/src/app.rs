//! RustCraft для ПК: настоящее окно Win32, мышь и клавиатура.
//! Картинку рисует видеокарта через Vulkan; если Vulkan недоступен,
//! игра честно об этом скажет и запустит программный рендер.

use crate::gpu::Renderer;
use crate::win32;
use rustcraft_core::hud::Ui;
use rustcraft_core::raster::Raster;
use rustcraft_core::ui::{self, MenuButton, PauseButton};
use rustcraft_core::world::GenKind;
use rustcraft_core::{Game, fog_far, fog_near};
use std::path::PathBuf;
use std::time::Instant;
use win32::{Window, VK};

const VERSION: &str = "2.2";

/// Новый сид мира, не совпадающий с предыдущим.
///
/// Время в наносекундах плюс счётчик: двух одинаковых миров подряд быть не
/// должно, даже если дважды нажать «новый мир» в одну секунду.
fn fresh_seed() -> u32 {
    use std::sync::atomic::{AtomicU32, Ordering};
    static LAST: AtomicU32 = AtomicU32::new(0);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let mut seed = (now ^ (now >> 32)) as u32 | 1;
    loop {
        let prev = LAST.load(Ordering::Relaxed);
        if seed == prev {
            seed = seed.wrapping_add(2) | 1;
        }
        if LAST
            .compare_exchange(prev, seed, Ordering::Relaxed, Ordering::Relaxed)
            .is_ok()
        {
            return seed;
        }
    }
}

fn save_path() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA")
        .ok()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("RustCraft");
    let _ = std::fs::create_dir_all(&dir);
    dir.join("world.rcw")
}

pub fn run() {
    let path = save_path();
    // Если основной файл битый или пустой — пробуем резервную копию.
    // Раньше при пустом основном файле игра молча начинала с фиксированного
    // сида 2026, и «ИГРАТЬ» открывало чужой мир вместо сохранённого.
    let saved = {
        let main = std::fs::read(&path).unwrap_or_default();
        if main.len() > 64 {
            main
        } else {
            let bak = std::fs::read(path.with_extension("rcw.bak")).unwrap_or_default();
            if bak.len() > 64 {
                eprintln!("основной мир пуст — беру резервную копию");
                bak
            } else {
                main
            }
        }
    };
    let seed = 2026u32;
    let mut game = if saved.is_empty() {
        Game::new(seed)
    } else {
        Game::from_save(&saved, seed)
    };

    let mut win = match Window::create("RustCraft", 1600, 900) {
        Some(w) => w,
        None => {
            win32::message_box("Не удалось создать окно", "RustCraft");
            return;
        }
    };

    let (cw, ch) = win.client_size();

    // ---------- Видеокарта через Vulkan ----------
    let mut gpu = match Renderer::new(win.hwnd, cw as u32, ch as u32) {
        Ok(mut r) => {
            // Атлас текстур загружаем один раз.
            let size = rustcraft_core::texgen::ATLAS as u32;
            let mut atlas = game.atlas.clone();
            // Отладка: сплошной красный атлас. Если интерфейс покраснеет —
            // дело в UV/текстуре; если нет — в геометрии или пайплайне.
            if std::env::var_os("RUSTCRAFT_RED_ATLAS").is_some() {
                for c in atlas.chunks_exact_mut(4) {
                    c[0] = 255;
                    c[1] = 0;
                    c[2] = 0;
                    c[3] = 255;
                }
            }
            if let Err(e) = unsafe { r.upload_atlas(&atlas, size) } {
                eprintln!("атлас не загрузился: {e}");
            }
            Some(r)
        }
        Err(e) => {
            eprintln!("Vulkan недоступен, будет программный рендер: {e}");
            None
        }
    };

    let mut app = App {
        game,
        screen: Screen::Menu,
        paused: false,
        settings_open: false,
        controls_open: false,
        seed_text: String::new(),
        seed_editing: false,
        left_was_down: false,
        right_was_down: false,
        fixed_night: false,
        debug: false,
        save_path: path,
        raster: Raster::new(16, 9),
        gpu: gpu.take(),
        terrain: None,
        gpu_terrain: false,
        render_h: 540,
        last: Instant::now(),
        fps: 60.0,
        frame_ms: 16.0,
        frame_count: 0,
        fps_t: Instant::now(),
        capture: false,
        last_click: Instant::now(),
        startup: Instant::now(),
        last_save: Instant::now(),
        quit: false,
        mesh_ms: 0.0,
        last_mesh_ms: 0.0,
        last_draw_ms: 0.0,
        gpu_ms: 0.0,
        warmup: None,
        last_space_up: None,
        space_was_held: false,
        wheel_acc: 0,
    };
    let _ = app.ensure_target(cw, ch);
    app.enable_gpu_terrain();
    let title = match &app.gpu {
        Some(g) => format!("RustCraft v{VERSION} — меню — Vulkan: {}", g.info.name),
        None => format!("RustCraft v{VERSION} — меню — программный рендер"),
    };
    win.set_title(&title);

    while !app.quit {
        // Текстовый ввод нужен консоли формул и полю сида в главном меню:
        // иначе каждая нажатая буква уходила бы в строку ввода во время
        // движения.
        let ev = win32::pump_with_text(
            &mut win,
            app.capture,
            app.game.console || app.seed_editing,
        );
        if ev.quit {
            break;
        }
        if ev.focus_lost && app.capture {
            app.set_capture(&mut win, false);
            // Потеря фокуса — честная пауза. Раньше `capture` выключался,
            // а `paused` оставался false: игра продолжала считать физику,
            // но клавиши не доходили, и персонаж «замирал» без всякой
            // видимой причины. Теперь меню паузы появляется явно.
            if app.screen == Screen::Game && !app.paused {
                app.paused = true;
                app.save();
            }
        }
        // Вернули фокус и меню паузы закрыто — снова захватываем мышь,
        // иначе управление остаётся мёртвым до клика по окну.
        if win.focused
            && app.screen == Screen::Game
            && !app.paused
            && !app.game.console
            && !app.capture
        {
            app.set_capture(&mut win, true);
        }
        let (cw, ch) = win.client_size();
        // Клик мышью: в меню/паузе координаты окна, в игре — прицел.
        let click = if ev.left_down {
            // Инвентарь и консоль держат курсор на экране, поэтому в них
            // клик берётся из окна, а не из центра прицела. Раньше консоль
            // здесь не учитывалась: клик приходил в центр экрана, где
            // рецептов нет, и выбрать формулу мышью было невозможно.
            if app.screen == Screen::Menu
                || app.paused
                || app.game.inv_open
                || app.game.console
            {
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
        // Символы для консоли формул.
        if app.game.console {
            for &c in &ev.chars {
                app.game.console_char(c);
            }
        }
        // Символы для поля «Сид мира» в главном меню: только цифры и
        // латинские буквы (сид — u32, поэтому 0-9a-fA-F хватает, а
        // произвольные буквы превращаются в хеш в parse_seed).
        if app.seed_editing {
            for &c in &ev.chars {
                if (c.is_ascii_alphanumeric() || c == '-' || c == '_')
                    && app.seed_text.len() < 32
                {
                    app.seed_text.push(c);
                }
            }
        }
        // Колесо: копим «сырую» дельту и переключаем слот на каждые 120.
        // Раньше делили каждое сообщение на 120 нацело, и тачпады с мелкими
        // шагами (30–60) вообще не двигали выбор.
        app.wheel_acc += ev.wheel_raw;
        if app.wheel_acc.abs() >= 120 {
            let d = app.wheel_acc / 120;
            app.wheel_acc -= d * 120;
            if app.screen == Screen::Game && !app.paused {
                let n = ui::SLOTS as i32;
                let cur = app.game.selected as i32;
                app.game.selected = (((cur + d) % n + n) % n) as usize;
            }
        }

        app.tick(&mut win, cw, ch, click, &ev);

        // Не жжём CPU в меню, где картинка почти статична.
        if app.gpu.is_none() {
            std::thread::sleep(std::time::Duration::from_millis(1));
        } else if app.screen == Screen::Menu {
            // При Vulkan кадр в меню рисуется, но ждать его некому: без сна
            // цикл крутился вхолостую и съедал больше половины ядра на
            // статичной картинке. Спим столько, чтобы выходило около 60
            // кадров в секунду — больше в меню и не нужно.
            std::thread::sleep(std::time::Duration::from_millis(12));
        }
    }

    app.save();
    std::process::exit(0);
}

/// Сколько секунд максимум длится разгон после входа в игру.
///
/// Мир обычно собирается быстрее, и разгон кончается по готовности чанков.
/// Предел нужен на случай медленной машины: стоять в ожидании бесконечно
/// хуже, чем начать в недогруженном мире.
const WARMUP_SECS: f32 = 2.5;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Screen {
    Menu,
    Game,
}

struct App {
    game: Game,
    screen: Screen,
    paused: bool,
    /// Открыт ли экран настроек (поверх меню или паузы).
    settings_open: bool,
    /// Открыта ли страница «Управление».
    controls_open: bool,
    /// Сид мира, введённый в главном меню (пусто — случайный).
    seed_text: String,
    /// В поле сида сейчас печатаем.
    seed_editing: bool,
    /// Кнопка мыши была зажата в прошлом кадре (края нажатия).
    left_was_down: bool,
    right_was_down: bool,
    /// Фиксированная ночь из настроек.
    fixed_night: bool,
    debug: bool,
    save_path: PathBuf,
    /// Видеокарта. `None` — Vulkan не поднялся, рисуем программно.
    gpu: Option<Renderer>,
    /// Генерация рельефа на видеокарте. `None` — считаем на процессоре.
    terrain: Option<crate::terrain_gpu::TerrainGpu>,
    /// Откуда брать новые чанки: рельеф — на видеокарте, остальное — в пуле.
    gpu_terrain: bool,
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
    last_save: Instant,
    quit: bool,
    /// Сколько миллисекунд ушло на построение мешей в последнем кадре.
    mesh_ms: f32,
    /// Сколько миллисекунд заняла отрисовка кадра целиком.
    last_mesh_ms: f32,
    last_draw_ms: f32,
    /// Сколько за последний кадр заняла генерация рельефа на видеокарте.
    gpu_ms: f32,
    /// Разгон после входа в игру: (когда начался, сколько секунд длится).
    warmup: Option<(Instant, f32)>,
    /// Когда в прошлый раз отпустили пробел: по нему ловим двойной прыжок.
    last_space_up: Option<Instant>,
    /// Пробел был зажат в прошлом кадре — нужно, чтобы отличать удержание
    /// от нового нажатия.
    space_was_held: bool,
    /// Накопленная дельта колеса мыши. Тачпады присылают меньше 120 за шаг,
    /// поэтому целое число «щелчков» собираем постепенно.
    wheel_acc: i32,
}
impl App {
    fn save(&self) {
        let data = self.game.save_data();
        // Атомарная запись: сначала во временный файл, потом подмена.
        // Раньше стоял прямой `fs::write`, который обрезает файл до нуля перед
        // записью — вылет или отключение питания в этот момент стирали мир.
        let tmp = self.save_path.with_extension("rcw.tmp");
        if let Err(e) = std::fs::write(&tmp, &data) {
            eprintln!("не удалось сохранить мир: {e}");
            return;
        }
        // rename атомарен на NTFS: либо старый файл, либо новый, но не пустой.
        if let Err(e) = std::fs::rename(&tmp, &self.save_path) {
            eprintln!("не удалось заменить файл мира: {e}");
            let _ = std::fs::remove_file(&tmp);
        }
    }

    /// Заголовок окна: версия и чем рисуем.
    fn window_title(&self, screen: &str) -> String {
        match &self.gpu {
            Some(g) => format!("RustCraft v{VERSION} — {screen} — Vulkan: {}", g.info.name),
            None => format!("RustCraft v{VERSION} — {screen} — программный рендер"),
        }
    }

    /// Размер кадра в пикселях: при Vulkan — размер swapchain,
    /// иначе — размер программного растра.
    fn target(&self, cw: i32, ch: i32) -> (usize, usize) {
        match &self.gpu {
            Some(g) => (g.width as usize, g.height as usize),
            None => {
                let _ = (cw, ch);
                (self.raster.w, self.raster.h)
            }
        }
    }

    fn ensure_target(&mut self, cw: i32, ch: i32) -> bool {
        // При Vulkan размером управляет swapchain, программный растр не нужен.
        if self.gpu.is_some() {
            return false;
        }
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
        self.settings_open = false;
        self.controls_open = false;
        self.seed_editing = false;
        self.set_capture(win, true);
        self.last = Instant::now();
        // Разгон мира после входа в игру.
        //
        // Сразу после нажатия «играть» вокруг игрока ещё нет чанков: они
        // только заказаны. Если пустить игрока сразу, первые секунды он
        // стоит над пустотой, а FPS скачет — картинка только начинает
        // собираться. Даём миру пару секунд собраться, показывая надпись,
        // и только потом начинаем считать время кадра.
        self.warmup = Some((Instant::now(), WARMUP_SECS));
        let t = self.window_title("игра");
        win.set_title(&t);
    }

    fn to_menu(&mut self, win: &mut Window) {
        self.save();
        self.screen = Screen::Menu;
        self.paused = false;
        self.settings_open = false;
        self.controls_open = false;
        self.seed_editing = false;
        self.set_capture(win, false);
        let t = self.window_title("меню");
        win.set_title(&t);
    }

    fn new_world(&mut self, win: &mut Window) {
        self.new_world_kind(win, GenKind::Terrain);
    }

    /// Новый мир выбранного вида: лес (ландшафт) или город.
    fn new_world_kind(&mut self, win: &mut Window, kind: GenKind) {
        self.new_world_kind_seed(win, kind, None);
    }

    /// Новый мир с учётом поля «Сид мира»: пустое поле — случайный сид,
    /// непустое — детерминированный (число или слово, хеш в `parse_seed`).
    fn start_new_world_with_seed(&mut self, win: &mut Window, kind: GenKind) {
        let seed = rustcraft_core::blocks::parse_seed(&self.seed_text);
        self.new_world_kind_seed(win, kind, Some(seed));
    }

    /// Новый мир выбранного вида и, если задан, с конкретным сидом
    /// (из поля «Сид мира» в главном меню).
    fn new_world_kind_seed(&mut self, win: &mut Window, kind: GenKind, seed_override: Option<u32>) {
        // Новый сид каждый раз, иначе «новый мир» оказывался тем же самым:
        // раньше здесь брался только `SystemTime`, а два запуска в одну
        // секунду давали одинаковый мир.
        let seed = seed_override.unwrap_or_else(fresh_seed);
        self.game = Game::new_world(seed, kind);
        self.game.fixed_night = self.fixed_night;
        // Совсем новый мир: буферы чанков от прежнего не должны
        // показаться на тех же координатах.
        if let Some(g) = self.gpu.as_mut() {
            unsafe { g.clear_chunk_cache() };
        }
        let (cw, ch) = win.client_size();
        self.ensure_target(cw, ch);
        // Старый мир сохраняем в .bak, чтобы случайный «NEW WORLD» не стирал
        // его насовсем. Копируем только если старый файл непустой: иначе
        // свежий пустой мир затирал единственную копию настоящего.
        if std::fs::metadata(&self.save_path).map(|m| m.len() > 64).unwrap_or(false) {
            let _ = std::fs::copy(&self.save_path, self.save_path.with_extension("rcw.bak"));
        }
        // Мир новый — сохраняем сразу, чтобы не потерять при вылете.
        self.save();
        if self.screen == Screen::Menu {
            self.start_game(win);
        } else {
            self.paused = false;
            self.set_capture(win, true);
        }
    }

    /// Клик по экрану инвентаря.
    ///
    /// Правило простое, как в оригинале: первый клик «поднимает» предмет,
    /// второй — кладёт его в выбранную ячейку. Пока предмет поднят,
    /// он рисуется у курсора (это делает `draw_inventory`).
    fn click_inventory(&mut self, w: f32, h: f32, x: f32, y: f32) {
        // Творческий режим: сначала проверяем палитру. Клик по ней кладёт
        // блок в сумку и не трогает обычную логику перетаскивания.
        if self.game.creative {
            if let Some(b) = ui::hit_palette(w, h, x, y) {
                rustcraft_core::ui::palette_take(&mut self.game, b);
                return;
            }
        }
        let cells = self.game.bag.len();
        let target = ui::hit_inventory(w, h, cells, x, y);
        // Ниже сетки — хотбар. Проверяем отдельно, чтобы можно было
        // перекладывать из мешка в руку одним движением.
        let hb = if target.is_none() {
            ui::hit_hotbar_inv(w, h, cells, x, y)
        } else {
            None
        };

        match (self.game.inv_pick, target, hb) {
            // Взяли из мешка.
            (None, Some(i), _) => {
                if !self.game.bag.get(i).is_empty() {
                    self.game.inv_pick = Some(i);
                }
            }
            // Положили в мешок.
            (Some(from), Some(to), _) => {
                if from == to {
                    // Клик по той же ячейке — передумали, кладём обратно.
                    self.game.inv_pick = None;
                } else {
                    let slot = self.game.bag.get(from);
                    let there = self.game.bag.get(to);
                    if there.is_empty() || there.block == slot.block {
                        let rest = self.game.bag.add(slot.block, slot.count);
                        self.game.bag.set(from, rustcraft_core::inventory::Slot::EMPTY);
                        if rest > 0 {
                            // Часть не влезла — оставляем её в исходной ячейке,
                            // чтобы блоки не исчезали.
                            self.game.bag.set(from, rustcraft_core::inventory::Slot::new(slot.block, rest));
                            self.game.flash("В ячейке нет места");
                        }
                    } else {
                        // Разные блоки — меняем местами.
                        self.game.bag.set(from, there);
                        self.game.bag.set(to, slot);
                    }
                    self.game.inv_pick = None;
                }
            }
            // Положили в хотбар.
            (Some(from), None, Some(to)) => {
                let slot = self.game.bag.get(from);
                let there = self.game.hotbar.get(to);
                if there.is_empty() || there.block == slot.block {
                    let rest = self.game.hotbar.add(slot.block, slot.count);
                    self.game.bag.set(from, rustcraft_core::inventory::Slot::EMPTY);
                    if rest > 0 {
                        self.game.bag.set(from, rustcraft_core::inventory::Slot::new(slot.block, rest));
                        self.game.flash("В слоте нет места");
                    }
                } else {
                    self.game.hotbar.set(to, slot);
                    self.game.bag.set(from, there);
                }
                self.game.inv_pick = None;
            }
            // Взяли из хотбара в «руку»: дальше клик по мешку его положит.
            (None, None, Some(from)) => {
                let slot = self.game.hotbar.get(from);
                if !slot.is_empty() {
                    self.game.hotbar.take(from, slot.count);
                    self.game.bag.add(slot.block, slot.count);
                    self.game.selected = from;
                }
            }
            _ => {}
        }
    }

    fn on_key_down(&mut self, win: &mut Window, key: usize) {
        // ---------- Консоль формул ----------
        // Пока она открыта, клавиатура принадлежит ей: Esc и F6 закрывают,
        // Enter применяет выражение, Backspace стирает символ.
        if self.game.console {
            match key {
                VK::ESCAPE | VK::F6 => {
                    self.game.close_console();
                    self.set_capture(win, true);
                    self.last = Instant::now();
                }
                VK::ENTER => {
                    self.game.console_apply();
                }
                VK::BACK => {
                    self.game.console_backspace();
                }
                VK::F7 => {
                    self.game.console_cycle_mode();
                }
                _ => {}
            }
            return;
        }
        // Пока печатаем сид в главном меню, клавиатура принадлежит полю:
        // Backspace стирает символ, Enter и Esc выходят. Остальные клавиши
        // не должны прыгать и уж тем более переключать мир.
        if self.seed_editing {
            match key {
                VK::BACK => {
                    self.seed_text.pop();
                }
                VK::ESCAPE | VK::ENTER => {
                    self.seed_editing = false;
                }
                _ => {}
            }
            return;
        }
        match key {
            VK::ESCAPE => {
                if self.seed_editing {
                    self.seed_editing = false;
                } else if self.controls_open {
                    self.controls_open = false;
                } else if self.settings_open {
                    self.settings_open = false;
                } else if self.screen == Screen::Menu {
                    self.quit = true;
                } else if self.game.inv_open {
                    // Esc закрывает инвентарь, а не ставит игру на паузу:
                    // иначе пришлось бы закрывать два экрана подряд.
                    self.game.inv_open = false;
                    self.game.inv_pick = None;
                    self.set_capture(win, true);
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
            VK::F11 => {
                // Полноэкранный режим. Захват мыши при этом не трогаем:
                // иначе после Alt+Tab курсор остался бы спрятанным.
                let on = !win.fullscreen;
                win.set_fullscreen(on);
                self.game.message = if on { "Полный экран (F11)" } else { "Окно (F11)" }.to_string();
                self.game.message_t = 2.0;
            }
            VK::F6 => {
                // Консоль формул открывается и в игре, и в меню: раньше
                // в меню F6 молча ничего не делал, и подсказка на экране
                // выглядела ложью.
                self.game.open_console();
                self.set_capture(win, false);
            }
            VK::SLASH | VK::TILDE => {
                // Дублирующий вход в консоль: F6 на ноутбуках часто занята
                // регулировкой яркости и до игры не доходит.
                if self.screen == Screen::Game && !self.paused {
                    self.game.open_console();
                    self.set_capture(win, false);
                }
            }
            VK::G => {
                // Переключение мира: лес ↔ город.
                if self.screen == Screen::Game && !self.paused {
                    let kind = match self.game.world.gen {
                        GenKind::Terrain => GenKind::City,
                        GenKind::City => GenKind::Terrain,
                    };
                    let seed = self.game.world.seed;
                    self.game.switch_world(kind, seed);
                    // Кэш чанков на видеокарте не знает о «двух мирах»:
                    // его ключи — просто координаты. Сбрасываем, чтобы
                    // мешы старого измерения не утекли в новое.
                    if let Some(g) = self.gpu.as_mut() {
                        unsafe { g.clear_chunk_cache() };
                    }
                }
            }
            VK::LBRACKET => {
                // Дальность прорисовки меньше.
                if self.screen == Screen::Game {
                    let f = rustcraft_core::cycle_view(-1);
                    self.game.message = format!("Дальность: {} блоков", f as i32);
                    self.game.message_t = 2.0;
                }
            }
            VK::RBRACKET => {
                // Дальность прорисовки больше.
                if self.screen == Screen::Game {
                    let f = rustcraft_core::cycle_view(1);
                    self.game.message = format!("Дальность: {} блоков", f as i32);
                    self.game.message_t = 2.0;
                }
            }
            VK::B => {
                if self.screen == Screen::Game && !self.paused {
                    let name = self.game.cycle_bomb();
                    self.game.message = format!("Взрывчатка: {}", name);
                    self.game.message_t = 2.0;
                }
            }
            VK::V => {
                if self.screen == Screen::Game && !self.paused {
                    let name = self.game.cycle_vehicle();
                    self.game.message = format!("Транспорт: {}", name);
                    self.game.message_t = 2.0;
                }
            }
            VK::P => {
                if self.screen == Screen::Game && !self.paused {
                    let msg = self.game.throw_bomb();
                    self.game.message = msg;
                    self.game.message_t = 2.0;
                }
            }
            VK::H => {
                if self.screen == Screen::Game && !self.paused {
                    self.game.spawn_npc_near();
                }
            }
            VK::T => {
                // Поставить транспорт перед игроком. P — бросить взрывчатку,
                // V — выбрать вид транспорта.
                if self.screen == Screen::Game && !self.paused {
                    let msg = self.game.place_vehicle();
                    self.game.message = msg;
                    self.game.message_t = 2.0;
                }
            }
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
            VK::E => {
                // E — инвентарь, как в Minecraft. Раньше E выбирала десятый
                // слот, и это ломало привычку: рука тянулась к E, а открывался
                // не тот экран. Слоты 10–12 остались на Q и R.
                if self.screen == Screen::Game && !self.paused {
                    self.game.inv_open = !self.game.inv_open;
                    self.game.inv_pick = None;
                    self.set_capture(win, !self.game.inv_open);
                }
            }
            VK::Q | VK::R => {
                if self.screen == Screen::Game {
                    self.game.selected = if key == VK::Q { 9 } else { 11 };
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

    /// Обработка клика по экрану настроек.
    fn apply_settings_click(&mut self, w: f32, h: f32, sx: f32, sy: f32) {
        let Some((item, dir)) = ui::hit_settings(w, h, sx, sy) else {
            return;
        };
        match item {
            ui::SettingsItem::ViewDistance => {
                // dir=0 — клик по строке (циклический шаг), ±1 — стрелки.
                let d = if dir == 0 { 1 } else { dir };
                let v = rustcraft_core::cycle_view(d);
                self.game.message = format!("Дальность: {:.0} блоков", v);
                self.game.message_t = 2.0;
            }
            ui::SettingsItem::Fov => {
                let d = if dir == 0 { 5.0 } else { dir as f32 * 5.0 };
                rustcraft_core::set_fov_deg(rustcraft_core::fov_deg() + d);
                self.game.message = format!("Угол обзора: {:.0}°", rustcraft_core::fov_deg());
                self.game.message_t = 2.0;
            }
            ui::SettingsItem::Night => {
                self.fixed_night = !self.fixed_night;
                self.game.fixed_night = self.fixed_night;
                self.game.message = if self.fixed_night {
                    "Ночь включена"
                } else {
                    "День (цикл времени)"
                }
                .to_string();
                self.game.message_t = 2.0;
            }
            ui::SettingsItem::Speed => {
                // Шаг 0.25×, пределы 0.5..=3.0 (их же держит set_speed_mult).
                let step = if dir == 0 { 0.25 } else { dir as f32 * 0.25 };
                rustcraft_core::set_speed_mult(rustcraft_core::speed_mult() + step);
                self.game.message = format!("Скорость: x{:.2}", rustcraft_core::speed_mult());
                self.game.message_t = 2.0;
            }
            ui::SettingsItem::Back => {
                self.settings_open = false;
            }
        }
    }

    fn tick(&mut self, win: &mut Window, cw: i32, ch: i32, click: Option<(f32, f32)>, ev: &win32::Events) {
        let now = Instant::now();
        let dt = (now - self.last).as_secs_f32().min(0.05);
        self.last = now;

        let (w, h) = self.target(cw, ch);

        // ---------- Меню ----------
        if self.screen == Screen::Menu {
            if let Some((x, y)) = click {
                let sx = x * w as f32 / cw.max(1) as f32;
                let sy = y * h as f32 / ch.max(1) as f32;
                if self.settings_open {
                    self.apply_settings_click(w as f32, h as f32, sx, sy);
                } else if self.controls_open {
                    if ui::hit_controls_back(w as f32, h as f32, sx, sy) {
                        self.controls_open = false;
                    }
                } else if self.seed_editing && ui::seed_field(w as f32, h as f32).contains(sx, sy) {
                    // Клик по полю, пока печатаем, — просто продолжаем печатать.
                } else {
                    // Клик по полю сида включает печать; клик по любой
                    // кнопке сначала выключает печать, иначе кнопки не нажимались бы.
                    self.seed_editing = ui::seed_field(w as f32, h as f32).contains(sx, sy);
                    if self.seed_editing {
                        // Больше ничего: пользователь собирается ввести сид.
                    } else {
                        match ui::hit_menu(w as f32, h as f32, sx, sy) {
                        Some(MenuButton::Play) => self.start_game(win),
                        Some(MenuButton::NewForest) => {
                            self.start_new_world_with_seed(win, GenKind::Terrain)
                        }
                        Some(MenuButton::NewCity) => {
                            self.start_new_world_with_seed(win, GenKind::City)
                        }
                        Some(MenuButton::Settings) => self.settings_open = true,
                        Some(MenuButton::Controls) => self.controls_open = true,
                        Some(MenuButton::Quit) => self.quit = true,
                        None => {}
                    }
                    }
                }
            }
            self.update_world(dt, false);
            self.draw(w, h, true, cw, ch);
            self.present(win);
            return;
        }

        // ---------- Разгон после входа в игру ----------
        //
        // Мир вокруг игрока ещё собирается: чанки заказаны, но не пришли,
        // меши не построены. Пускаем игрока только когда вокруг стало
        // достаточно твёрдой земли, либо когда время вышло — иначе при
        // медленной видеокарте он бы стоял в ожидании бесконечно.
        if self.warmup.is_some() {
            self.update_world(0.0, false);
            let (started, limit) = self.warmup.unwrap_or((now, 0.0));
            let enough = self.game.world.ready_around(
                2,
                self.game.player.pos.x,
                self.game.player.pos.z,
            ) >= 21;
            if enough || started.elapsed().as_secs_f32() >= limit {
                self.warmup = None;
                self.last = Instant::now();
                self.fps_t = Instant::now();
                self.frame_count = 0;
            }
            self.draw(w, h, false, cw, ch);
            self.present(win);
            return;
        }

        // ---------- Пауза ----------
        if self.paused {
            if let Some((x, y)) = click {
                let sx = x * w as f32 / cw.max(1) as f32;
                let sy = y * h as f32 / ch.max(1) as f32;
                if self.settings_open {
                    self.apply_settings_click(w as f32, h as f32, sx, sy);
                } else {
                    match ui::hit_pause(w as f32, h as f32, sx, sy) {
                        Some(PauseButton::Resume) => {
                            self.paused = false;
                            self.set_capture(win, true);
                            self.last = Instant::now();
                        }
                        Some(PauseButton::NewWorld) => self.new_world(win),
                        Some(PauseButton::ToggleCreative) => self.game.creative = !self.game.creative,
                        Some(PauseButton::Settings) => self.settings_open = true,
                        Some(PauseButton::Controls) => {
                            self.controls_open = true;
                            self.settings_open = false;
                        }
                        Some(PauseButton::MainMenu) => self.to_menu(win),
                        Some(PauseButton::Exit) => self.quit = true,
                        None => {}
                    }
                }
            }
            self.draw(w, h, false, cw, ch);
            self.present(win);
            return;
        }

        // ---------- Консоль формул ----------
        // Пока она открыта, курсор на экране и клики идут в список
        // рецептов. Раньше консоль не перехватывала мышь вовсе, и выбрать
        // готовое выражение было нечем — приходилось всё набирать руками.
        if self.game.console {
            if let Some((x, y)) = click {
                let sx = x * w as f32 / cw.max(1) as f32;
                let sy = y * h as f32 / ch.max(1) as f32;
                if let Some(i) = ui::hit_recipe(w as f32, h as f32, sx, sy) {
                    self.game.console_use_recipe(i);
                }
            }
            self.update_world(dt, false);
            self.draw(w, h, self.screen == Screen::Menu, cw, ch);
            self.present(win);
            return;
        }

        // ---------- Инвентарь ----------
        // Открытый инвентарь замирает мир: пока тащат блоки, персонаж
        // не должен ни идти, ни падать.
        if self.game.inv_open {
            // Подсветка палитры под курсором (творческий режим): пересчитываем
            // каждый кадр, даже без клика, чтобы подпись блока была живой.
            if self.game.creative {
                let (mx, my) = win.cursor_client();
                {
                    let sx = mx * w as f32 / cw.max(1) as f32;
                    let sy = my * h as f32 / ch.max(1) as f32;
                    self.game.palette_hover = ui::hit_palette(w as f32, h as f32, sx, sy);
                }
            }
            if let Some((x, y)) = click {
                let sx = x * w as f32 / cw.max(1) as f32;
                let sy = y * h as f32 / ch.max(1) as f32;
                self.click_inventory(w as f32, h as f32, sx, sy);
            }
            self.update_world(dt, false);
            self.draw(w, h, false, cw, ch);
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
        // Зажатые клавиши берём ТОЛЬКО из сообщений окна (`ev.held`).
        //
        // Раньше здесь был запасной вариант `|| win32::key_pressed(k)` —
        // глобальный опрос через `GetAsyncKeyState`. Из-за него персонаж шёл
        // сам, если зажать W в другом приложении и вернуться в игру.
        // Shift проверяем по обоим кодам: Windows присылает для него
        // `VK_LSHIFT`/`VK_RSHIFT`, а не общий `VK_SHIFT`.
        let held = |k: usize| {
            ev.held.contains(&k)
                || (k == VK::SHIFT
                    && (ev.held.contains(&VK::LSHIFT) || ev.held.contains(&VK::RSHIFT)))
        };
        if held(VK::W) {
            wish[1] += 1.0;
        }
        if held(VK::S) {
            wish[1] -= 1.0;
        }
        if held(VK::D) {
            wish[0] += 1.0;
        }
        if held(VK::A) {
            wish[0] -= 1.0;
        }
        let l = (wish[0] * wish[0] + wish[1] * wish[1]).sqrt();
        if l > 0.0 {
            wish[0] /= l;
            wish[1] /= l;
        }
        self.game.joy = wish;
        self.game.jump_held = held(VK::SPACE);

        // ---------- Двойной пробел: полёт ----------
        // Ловим именно ОТПУСКАНИЕ, а не удержание: иначе, зажав пробел,
        // игрок улетал бы в небо, не успев отпустить клавишу. Окно между
        // нажатиями — 350 мс, как в оригинале.
        //
        // В игре пробел занят банихопом (зажал — прыгаешь непрерывно),
        // поэтому двойное нажатие там не проверяем: иначе частые прыжки
        // случайно включали бы полёт. Полёт в игре — клавиша F.
        let space = self.game.jump_held;
        if !space && self.space_was_held && self.screen != Screen::Game {
            let now = Instant::now();
            if let Some(t) = self.last_space_up {
                if now.duration_since(t).as_millis() <= 350 {
                    self.game.flying = !self.game.flying;
                    // Включаем полёт — гасим прыжок, иначе первый же кадр
                    // подбрасывает игрока вверх.
                    self.game.jump_held = false;
                    self.last_space_up = None;
                    self.space_was_held = false;
                    let msg = if self.game.flying {
                        "Полёт включён"
                    } else {
                        "Полёт выключен"
                    };
                    self.game.flash(msg);
                } else {
                    self.last_space_up = Some(now);
                }
            } else {
                self.last_space_up = Some(now);
            }
        } else if space {
            // Нажатие сбрасывает «ожидание второго» — иначе через минуту
            // одиночный пробел случайно включал бы полёт.
            self.last_space_up = None;
        }
        self.space_was_held = self.game.jump_held;
        self.game.sprint_held = held(VK::SHIFT);

        // Удержание кнопки мыши: копаем и ставим, пока кнопка нажата.
        //
        // Вызов `press_dig` только в момент нажатия, а не каждый кадр:
        // иначе таймер сбрасывался бы в 0.30 на каждом кадре и никогда не
        // доходил бы до нуля — автоповтор не срабатывал бы вовсе.
        // Флаг «кнопка была нажата в прошлом кадре» помнит `pressed`.
        if ev.left_down && !self.left_was_down {
            self.game.press_dig();
        }
        self.left_was_down = ev.left_down;
        if ev.left_down {
            // Удерживаем: таймер сам истечёт и запустит повтор.
        } else {
            self.game.dig_held = 0.0;
        }
        if ev.right_down && !self.right_was_down {
            self.game.press_place();
        }
        self.right_was_down = ev.right_down;
        if ev.right_down {
            // Удерживаем: таймер сам истечёт и запустит повтор.
        } else {
            self.game.place_held = 0.0;
        }

        self.update_world(dt, true);
        if self.last_save.elapsed().as_secs() >= 60 {
            self.save();
            self.last_save = Instant::now();
        }
        // Замер: сколько кадр тратит на построение мешей и сколько на всё
        // остальное. Без этих цифр непонятно, упёрлась ли игра в процессор
        // или в видеокарту, и любые «ускорения» делаются вслепую.
        let t_draw = Instant::now();
        self.draw(w, h, false, cw, ch);
        let draw_ms = t_draw.elapsed().as_secs_f32() * 1000.0;
        self.present(win);
        if self.frame_count % 120 == 0 {
            self.last_mesh_ms = self.mesh_ms;
            self.last_draw_ms = draw_ms;
        }
    }

    /// Включить генерацию рельефа на видеокарте.
    ///
    /// Вызывается один раз при запуске игры, если Vulkan поднялся. Рельеф
    /// после этого считается шейдером, а обычный пул потоков остаётся для
    /// города, формулы и всего, что шейдер не умеет.
    fn enable_gpu_terrain(&mut self) {
        if self.gpu.is_none() {
            return;
        }
        self.game.world.enable_gpu_terrain();
        self.gpu_terrain = self.game.world.gpu_terrain();
        if self.gpu_terrain {
            eprintln!("рельеф считается на видеокарте");
        }
    }

    /// Считать до `budget` чанков рельефа на видеокарте за кадр.
    ///
    /// Порядок важен: сначала забираем заказы из очереди мира, считаем их
    /// шейдером, и только потом отдаём готовое обратно в мир. Такой обмен
    /// идёт через пулы в ядре, поэтому шейдер не работает в фоновом потоке:
    /// устройство Vulkan принадлежит главному потоку, и отдавать его
    /// другому потоку нельзя.
    ///
    /// Если шейдер вернул `None`, заказ отменяется, и чанк сгенерирует
    /// обычный пул процессора — игра не должна оставаться с дырой.
    fn pump_gpu_terrain(&mut self, budget: usize) {
        let Some(gpu) = self.gpu.as_ref() else {
            return;
        };
        let (device, physical, queue) = (gpu.device(), gpu.physical(), gpu.queue());
        let pool = gpu.command_pool();
        if self.terrain.is_none() {
            // Конвейер собираем один раз: компиляция модуля дорогая.
            // Байткод строим тут же, в рантайме, — заранее его не храним:
            // готовый файл весит 4 МБ и лежит прямо в exe.
            let shader = crate::terrain_shader::build_blocks();
            self.terrain = unsafe {
                crate::terrain_gpu::TerrainGpu::new(
                    device,
                    physical,
                    queue,
                    pool,
                    &shader.bytes,
                )
            };
            if self.terrain.is_none() {
                eprintln!("рельеф на видеокарте недоступен — считаем на процессоре");
                self.gpu_terrain = false;
                return;
            }
        }
        let Some(terrain) = self.terrain.as_mut() else {
            return;
        };
        let t_gpu = Instant::now();
        let mut done = 0;
        while done < budget {
            let Some(((cx, cz), seed)) = self.game.world.take_gpu_job() else {
                break;
            };
            // Чанк мог появиться, пока заказ лежал в очереди: формула,
            // правка блока или обычный пул уже успели его построить.
            if self.game.world.is_loaded(cx, cz) {
                self.game.world.gpu_in_flight.remove(&(cx, cz));
                continue;
            }
            match unsafe { terrain.chunk_blocks(device, seed, cx, cz) } {
                Some(chunk) => self.game.world.finish_gpu_chunk(chunk, seed, cx, cz),
                None => {
                    // Видеокарта не справилась — заказ снимаем, и мир
                    // построит этот чанк обычным путём при следующем кадре.
                    self.game.world.gpu_in_flight.remove(&(cx, cz));
                }
            }
            done += 1;
        }
        self.gpu_ms = t_gpu.elapsed().as_secs_f32() * 1000.0;
    }

    fn update_world(&mut self, dt: f32, simulate: bool) {
        if simulate {
            self.game.update(dt);
        }
        // Рельеф с видеокарты: забрать заказы, посчитать, отдать в мир.
        // Делаем это после `update`, потому что именно там `ensure_around`
        // ставит новые чанки в очередь.
        if self.gpu_terrain {
            // Берём столько, сколько накопилось в очереди, но не больше
            // `MAX_GPU_PER_FRAME`. Раньше стояло жёстких 8 за кадр — при
            // 50 кадрах это 400 чанков в секунду, а заказать их можно
            // сотнями сразу; очередь не успевала разгребаться и под
            // ногами зияла дыра.
            const MAX_GPU_PER_FRAME: usize = 32;
            let want = self.game.world.gpu_pending().min(MAX_GPU_PER_FRAME);
            if want > 0 {
                self.pump_gpu_terrain(want);
            }
        }
        // Меши строим порциями по времени, а не по числу чанков.
        //
        // Раньше стоял жёсткий счётчик `0..6`: каждый `rebuild_dirty`
        // строит до трёх мешей, то есть до 18 чанков за кадр. На кадре
        // 60 FPS это бюджет 16 мс, а один меш стоит около 2 мс — получалось
        // 30–40 мс на кадр, и игра проседала до 30 FPS. Теперь за кадр
        // строится столько, сколько влезает в 6 мс.
        let budget = Instant::now();
        let t0 = Instant::now();
        // Не меньше одного прохода: иначе при заполненном кадре мир вообще
        // перестал бы перестраиваться и застыл бы на старой картинке.
        loop {
            self.game.rebuild_dirty();
            // Выходим не только по времени, но и когда перестраивать нечего:
            // раньше цикл крутился все 6 мс вхолостую даже на пустой очереди
            // и сжигал кадр впустую.
            if budget.elapsed().as_micros() >= 6000 || !self.game.has_dirty() {
                break;
            }
        }
        self.mesh_ms = t0.elapsed().as_secs_f32() * 1000.0;
    }

    /// Рисует кадр. При Vulkan — силами видеокарты, иначе — программно.
    fn draw(&mut self, w: usize, h: usize, menu: bool, cw: i32, ch: i32) {
        // UI собираем в вершины — их одинаково понимают оба пути.
        let mut ui = Ui::new(w as f32, h as f32);
        if menu {
            ui::draw_menu(
                &mut ui,
                self.frame_count as u32,
                VERSION,
                &self.seed_text,
                self.seed_editing,
            );
            if self.settings_open {
                ui::draw_settings(&mut ui, self.fixed_night);
            }
            if self.controls_open {
                ui::draw_controls(&mut ui);
            }
            // Консоль формул можно открыть и из меню: она живёт поверх
            // любого экрана, чтобы не требовалось сначала входить в мир.
            if self.game.console {
                ui::draw_console(&mut ui, &self.game);
            }
        } else {
            // ПК: мышь и клавиатура. Экранный джойстик и круглые кнопки
            // действий рисуются только на сенсорных экранах — здесь они
            // лишь закрывают обзор.
            ui::draw_hud(&mut ui, &self.game, (0.0, 0.0), false, self.debug, false);
            // Пока мир собирается, поверх HUD — надпись с готовностью:
            // иначе первые секунды видна только пустота.
            if self.warmup.is_some() {
                let ready = self.game.world.ready_around(
                    2,
                    self.game.player.pos.x,
                    self.game.player.pos.z,
                );
                ui::draw_warmup(&mut ui, ready, 25);
            }
            if self.paused {
                ui::draw_pause(&mut ui, &self.game);
                if self.settings_open {
                    ui::draw_settings(&mut ui, self.fixed_night);
                }
                if self.controls_open {
                    ui::draw_controls(&mut ui);
                }
            }
            // Инвентарь рисуется поверх HUD: он и так перекрывает экран,
            // но хотбар и подсказки остаются видны снизу.
            if self.game.inv_open {
                ui::draw_inventory(&mut ui, &self.game);
            }
            if self.game.console {
                ui::draw_console(&mut ui, &self.game);
            }
        }

        // Размер окна нужен камере: без этого пропорции фиксированы на 16:9.
        self.game.set_size(cw.max(1) as f32, ch.max(1) as f32);

        // Сущности рисуются тем же конвейером, что и интерфейс, но ДО него:
        // порядок в буфере вершин — «сначала сущности, потом HUD». Иначе
        // надписи перекрывались бы человечками и машинами.
        //
        // Раньше сущности жили только в софтверном рендере, и на Vulkan их
        // не было видно вообще.
        if !menu {
            let mut ev: Vec<f32> = Vec::with_capacity(256 * 8);
            rustcraft_core::entity_verts_into(
                &self.game,
                &mut ev,
                w as f32,
                h as f32,
            );
            if !ev.is_empty() {
                let mut all = ev;
                all.extend_from_slice(&ui.verts);
                ui.verts = all;
            }
        }

        if let Some(g) = self.gpu.as_mut() {
            // Строка вида (наклон неба и прочее) уже учтена в рендерере.
            let s = self.game.sky_color();
            let sky = [s.x, s.y, s.z];
            let ambient = self.game.ambient();
            // Дальность берём через функции: она меняется в игре клавишами
            // `[` и `]`, поэтому константой её держать нельзя.
            let ok = g.draw_frame(
                &mut self.game,
                &ui.verts,
                sky,
                ambient,
                fog_near(),
                fog_far(),
            );
            if !ok {
                // Поверхность устарела (окно свернули/растянули) — пересоздаём.
                let (nw, nh) = (cw.max(16) as u32, ch.max(16) as u32);
                g.resize(nw, nh);
            }
            return;
        }

        // ---------- Программный запасной путь ----------
        rustcraft_core::render_world_into(&mut self.game, &mut self.raster);
        ui::blit(&ui, &mut self.raster.px, w, h);
    }

    fn present(&mut self, win: &mut Window) {
        // При Vulkan кадр уже на экране — вывод делает draw_frame.
        if self.gpu.is_none() {
            win.blit(&self.raster.px, self.raster.w, self.raster.h);
        }
        self.frame_count += 1;
        let el = self.fps_t.elapsed().as_secs_f32();
        if el >= 1.0 {
            self.fps = self.frame_count as f32 / el;
            self.frame_count = 0;
            self.fps_t = Instant::now();
            self.frame_ms = 1000.0 / self.fps.max(1.0);
            self.game.fps = self.fps;
            // Отчёт в консоль раз в секунду: по нему видно, где именно
            // теряется время — в построении мешей или в отрисовке.
            if self.debug {
                eprintln!(
                    "[кадр] {:.1} FPS, меши {:.1} мс, отрисовка {:.1} мс, рельеф GPU {:.1} мс",
                    self.fps, self.last_mesh_ms, self.last_draw_ms, self.gpu_ms
                );
            }
            // Автозамер при старте: если задана переменная `RUSTCRAFT_LOG_FPS`,
            // цифры пишутся в консоль всегда. Иначе о частоте кадров снаружи
            // узнать нечего — счётчик рисуется только на экране.
            if std::env::var_os("RUSTCRAFT_LOG_FPS").is_some() {
                println!(
                    "[кадр] {:.1} FPS, меши {:.1} мс, отрисовка {:.1} мс, рельеф GPU {:.1} мс",
                    self.fps, self.last_mesh_ms, self.last_draw_ms, self.gpu_ms
                );
                let _ = std::io::Write::flush(&mut std::io::stdout());
            }
            // Адаптивное разрешение нужно только программному рендеру.
            if self.gpu.is_none() {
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
}
