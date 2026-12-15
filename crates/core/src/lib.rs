//! RustCraft — воксельная игра в духе Minecraft на чистом Rust.

pub mod blocks;
pub mod city;
pub mod entities;
pub mod formula;
pub mod hud;
pub mod inventory;
pub mod math;
pub mod mesh;
pub mod player;
pub mod pool;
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
/// Дальность прорисовки: туман начинает съедать картинку с этого расстояния.
/// Раньше было 44 блока — мир обрывался в двух шагах и выглядел тесным.
///
/// Теперь это ПЕРЕМЕННАЯ, а не константа: дальность меняется клавишами
/// `[` и `]` в игре. 10 000 блоков держать нельзя (это 313 чанков в
/// каждую сторону — 200 тысяч чанков, игра умрёт мгновенно), поэтому
/// предусмотрены ступени до разумного максимума, а не «пока не упадёт».
pub static mut FOG_NEAR: f32 = 110.0;
/// Шейдер считает дальность как near + near * 1.4, поэтому FOG_FAR = near * 2.4.
pub static mut FOG_FAR: f32 = 264.0;

/// Допустимые ступени дальности прорисовки, в блоках.
pub const VIEW_STEPS: [f32; 6] = [110.0, 160.0, 220.0, 300.0, 400.0, 520.0];

/// Текущая ступень дальности (индекс в `VIEW_STEPS`).
pub static mut VIEW_STEP: usize = 0;

/// Угол обзора игрока в градусах (настройка, меняется из меню настроек).
pub static mut FOV_DEG: f32 = 70.0;

/// Безопасное чтение угла обзора.
pub fn fov_deg() -> f32 {
    unsafe { FOV_DEG }
}

/// Задать угол обзора в допустимых пределах 35..=110 градусов.
pub fn set_fov_deg(deg: f32) {
    unsafe { FOV_DEG = deg.clamp(35.0, 110.0); }
}

/// Множитель скорости бега и банихопа (настройка из меню).
pub static mut SPEED_MULT: f32 = 1.0;

/// Текущий множитель скорости (безопасное чтение).
pub fn speed_mult() -> f32 {
    unsafe { SPEED_MULT }
}

/// Задать множитель скорости: 0.5..=3.0, шаг 0.25.
pub fn set_speed_mult(m: f32) {
    unsafe { SPEED_MULT = m.clamp(0.5, 3.0); }
}

/// Радиус прогрузки чанков, соответствующий текущей дальности.
///
/// Считается от `FOG_NEAR`: чанк = 32 блока, и туман должен съедать край
/// мира РАНЬШЕ, чем закончатся загруженные чанки.
pub fn view_chunks() -> i32 {
    let fog = unsafe { FOG_NEAR };
    // +2, а не +1: чанк на самой кромке успевает построиться ДО того, как
    // игрок дойдёт до тумана. Иначе на краю экрана на секунду появлялась
    // полоса пустоты — мир «догонял» игрока рывками.
    ((fog / 32.0).ceil() as i32 + 2).clamp(4, 20)
}

/// Радиус, дальше которого чанки выгружаются.
///
/// Держим на два чанка больше радиуса прогрузки: если выгружать ровно на
/// границе, мир будет мерцать — чанк на краю то появится, то исчезнет
/// при каждом шаге туда-обратно.
pub fn unload_chunks() -> i32 {
    view_chunks() + 2
}

/// Сменить дальность прорисовки на `delta` ступеней.
///
/// Возвращает новое значение в блоках.
pub fn cycle_view(delta: i32) -> f32 {
    unsafe {
        let n = VIEW_STEPS.len() as i32;
        let i = ((VIEW_STEP as i32 + delta).rem_euclid(n)) as usize;
        VIEW_STEP = i;
        FOG_NEAR = VIEW_STEPS[i];
        FOG_FAR = FOG_NEAR * 2.4;
        FOG_NEAR
    }
}

/// Текущая дальность тумана (безопасный доступ к изменяемой статике).
pub fn fog_near() -> f32 {
    unsafe { FOG_NEAR }
}

/// Текущая дальняя граница тумана.
pub fn fog_far() -> f32 {
    unsafe { FOG_FAR }
}

/// Радиус прогрузки чанков по умолчанию (7 чанков = 224 блока).
/// Живое значение — `view_chunks()`, оно следует за дальностью прорисовки.
pub const VIEW_CHUNKS: i32 = 7;

pub struct Game {
    pub world: World,
    pub player: Player,
    pub selected: usize,
    pub creative: bool,
    pub flying: bool,
    pub time: f32,
    /// Фиксированная ночь (из меню настроек): часы не идут, сутки = ночь.
    pub fixed_night: bool,
    pub hit: Option<RayHit>,
    /// Быстрый доступ: 12 ячеек под рукой.
    pub hotbar: inventory::Inventory,
    /// Основной инвентарь: то, что не влезло в хотбар.
    pub bag: inventory::Inventory,
    /// Открыт ли экран инвентаря.
    pub inv_open: bool,
    /// Выбранная ячейка инвентаря (для перемещения предметов).
    pub inv_pick: Option<usize>,
    /// Блок под курсором в творческой палитре (для подсветки и подписи).
    pub palette_hover: Option<u8>,
    /// Позиции TNT, которые взорвутся в этом кадре.
    /// Каждая — (точка, вид взрыва): обычный ТНТ или мега.
    pub pending_tnt: Vec<(V3, entities::BombKind)>,
    pub ui: Ui,
    pub atlas: Vec<u8>,
    pub paused: bool,
    pub jump_held: bool,
    pub sprint_held: bool,
    pub dig_held: f32,
    pub place_held: f32,
    pub joy: [f32; 2],
    pub fps: f32,
    /// Сколько событий ввода пришло (для отладки на экране)
    pub touch_events: u32,
    pub message: String,
    pub message_t: f32,
    /// Все сущности мира: человечки, взрывчатка, транспорт.
    pub entities: entities::Entities,
    /// Таймер подселения человечков.
    pub npc_timer: f32,
    /// Тряска камеры после взрыва, 0..1.
    pub shake: f32,
    pub spawn: [f32; 3],
    pub screen_w: f32,
    pub screen_h: f32,
    /// Открыта ли консоль математических функций.
    pub console: bool,
    /// То, что набрано в консоли.
    pub input: String,
    /// Последнее сообщение консоли (ошибка разбора или «готово»).
    pub note: String,
    pub note_t: f32,
    /// Что делает последнее введённое выражение.
    pub mode: formula::Mode,
    /// Показывать ли предпросмотр: мир перестраивается после каждого Enter,
    /// поэтому «живой» пересчёт включён отдельной кнопкой.
    pub live: bool,
    /// Чанки, которые ещё надо перестроить по новой формуле.
    ///
    /// Перестройка размазана по кадрам: строить 225 чанков за один вызов
    /// — это несколько секунд заморозки. Очередь обходится по несколько
    /// чанков за кадр, начиная с ближних к игроку.
    formula_queue: std::collections::VecDeque<(i32, i32)>,
    /// Запасное измерение: второе из двух миров (лес и город).
    ///
    /// Когда игрок переключается клавишей G, текущий мир складывается
    /// сюда (вместе со временем суток и позицией игрока), а из этого
    /// слота поднимается другое измерение. Так между переключениями не
    /// теряется прогресс (правки блоков, точка входа), а старый мир
    /// остаётся полностью отдельным: у него своя карта чанков, свои
    /// правки, свой спавн.
    ///
    /// В слоте лежит кортеж: мир, время суток в нём и позиция игрока
    /// (если он там уже был). В начале игры слот пуст — второе измерение
    /// создаётся при первом заходе.
    pub stash: Option<(world::World, f32, Option<(math::V3, f32, f32)>)>,
    /// Какой рецепт сейчас подсвечен в списке консоли.
    pub recipe_sel: usize,
}

const MAX_REACH: f32 = 6.0;

impl Game {
    pub fn new(seed: u32) -> Game {
        Game::new_world(seed, world::GenKind::Terrain)
    }

    /// Новая игра в мире заданного вида.
    pub fn new_world(seed: u32, kind: world::GenKind) -> Game {
        let mut world = World::with_kind(seed, kind);
        // Генерация чанков идёт в фоне: игра не должна замирать на
        // десятки миллисекунд каждый раз, когда игрок делает шаг.
        //
        // Берём ПОЧТИ ВСЕ ядра. Раньше оставляли одно в запасе, но на
        // 6-ядерном i5 это давало 5 потоков, и при прогрузке мира пул
        // отставал — под ногами зияла дыра. Главный поток всё равно
        // простаивает, ожидая видеокарту, так что запас не нужен.
        let workers = pool::core_count().saturating_sub(1).max(1);
        world.enable_pool(workers);
        let spawn = Player::spawn_for(&world);
        let player = Player::new(spawn);
        let atlas = texgen::build_atlas();
        let hotbar = inventory::Inventory::default_hotbar();
        let bag = inventory::Inventory::new(24);
        let mut g = Game {
            world,
            player,
            selected: 0,
            creative: false,
            flying: false,
            time: 0.28,
            fixed_night: false,
            hit: None,
            hotbar,
            bag,
            inv_open: false,
            inv_pick: None,
            palette_hover: None,
            pending_tnt: Vec::new(),
            ui: Ui::new(1280.0, 720.0),
            atlas,
            paused: false,
            jump_held: false,
            sprint_held: false,
            dig_held: 0.0,
            place_held: 0.0,
            joy: [0.0, 0.0],
            fps: 60.0,
            touch_events: 0,
            message: String::new(),
            message_t: 0.0,
            entities: entities::Entities::new(),
            npc_timer: 0.0,
            shake: 0.0,
            spawn,
            screen_w: 1280.0,
            screen_h: 720.0,
            console: false,
            input: String::new(),
            note: String::new(),
            note_t: 0.0,
            mode: formula::Mode::Height,
            live: false,
            formula_queue: std::collections::VecDeque::new(),
            stash: None,
            recipe_sel: 0,
        };
        // Сначала грузим чанки, потом ищем поверхность для спавна
        g.world.ensure_around(g.spawn[0], g.spawn[2], 2);
        // Стартовый квадрат нужен целиком: ждём, пока пул его соберёт.
        g.wait_chunks();
        let spawn = Player::spawn_for(&g.world);
        g.player.pos = V3::new(spawn[0], spawn[1], spawn[2]);
        g.world.ensure_around(g.player.pos.x, g.player.pos.z, view_chunks());
        g
    }

    /// Дождаться, пока пул отдаст все заказанные чанки.
    ///
    /// Нужно только в моменты, когда мир обязан быть готов целиком:
    /// поиск точки спавна, смена мира, загрузка сохранения. В игровом
    /// цикле это НЕ вызывается — там чанки подбираются по мере готовности.
    fn wait_chunks(&mut self) {
        // Предел в 4 секунды: если пул почему-то встал, лучше начать игру
        // с недогруженным миром, чем зависнуть навсегда.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(4);
        while self.world.in_flight() > 0 {
            // Бюджет с запасом, но не `usize::MAX`: `drain` выделяет
            // вектор под запрошенное число, и огромное значение валит
            // программу с capacity overflow.
            self.world.collect_ready(4096);
            if std::time::Instant::now() > deadline {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }

    pub fn from_save(data: &[u8], seed: u32) -> Game {
        let mut g = Game::new(seed);
        if data.is_empty() {
            return g;
        }
        let loaded = save::load(data, seed);
        g.world = loaded.world;
        // Загруженный мир пришёл без пула — включаем заново, иначе новые
        // чанки начнут строиться прямо в главном потоке.
        let workers = pool::core_count().saturating_sub(1).max(1);
        g.world.enable_pool(workers);
        // Позиция в файле уже полная: не добавляем смещение, иначе игрок уезжает при каждом перезапуске.
        g.player.pos = V3::new(loaded.player_pos[0], loaded.player_pos[1], loaded.player_pos[2]);
        g.player.yaw = loaded.yaw;
        g.player.pitch = loaded.pitch;
        g.spawn = loaded.player_pos;
        // Время суток и содержимое сумки тоже восстанавливаем: без этого
        // после перезапуска игра начиналась с утра, а собранные предметы
        // исчезали — выглядело как обнуление прогресса.
        g.time = loaded.time;
        if !loaded.hotbar.is_empty() {
            g.hotbar.restore(&loaded.hotbar);
        }
        if !loaded.bag.is_empty() {
            g.bag.restore(&loaded.bag);
        }
        // Второе измерение из файла: если его сохранили, оно снова лежит
        // в слоте и его можно поднять клавишей G — с постройками и временем.
        if let Some(st) = loaded.stash {
            let mut sw = st.world;
            sw.enable_pool(workers);
            g.stash = Some((
                sw,
                st.time,
                Some((V3::new(st.pos[0], st.pos[1], st.pos[2]), st.yaw, st.pitch)),
            ));
        }
        g.world.ensure_around(g.player.pos.x, g.player.pos.z, view_chunks());
        g.wait_chunks();
        g
    }

    pub fn save_data(&self) -> Vec<u8> {
        let hotbar = self.hotbar.snapshot();
        let bag = self.bag.snapshot();
        // Запасное измерение пишем вместе с основным: иначе после
        // перезапуска второе измерение (лес или город) оказалось бы
        // потерянным, а его постройки — стёртыми.
        let stash_world = self.stash.as_ref().map(|s| &s.0);
        let stash_pos = self
            .stash
            .as_ref()
            .and_then(|s| s.2)
            .map(|(p, _, _)| [p.x, p.y, p.z])
            .unwrap_or([0.0, 0.0, 0.0]);
        let stash_pos_full = self
            .stash
            .as_ref()
            .and_then(|s| s.2)
            .map(|(p, yaw, pitch)| (p, yaw, pitch));
        let stash_hotbar: Vec<(u8, u32)> = Vec::new();
        let stash_bag: Vec<(u8, u32)> = Vec::new();
        let stash_extra = match (stash_world, stash_pos_full) {
            (Some(w), _) => Some(save::StashExtra {
                world: w,
                pos: stash_pos,
                yaw: stash_pos_full.map(|v| v.1).unwrap_or(0.0),
                pitch: stash_pos_full.map(|v| v.2).unwrap_or(0.0),
                time: self.stash.as_ref().map(|s| s.1).unwrap_or(0.28),
                hotbar: &stash_hotbar,
                bag: &stash_bag,
            }),
            _ => None,
        };
        let extras = save::Extras {
            time: self.time,
            hotbar: &hotbar,
            bag: &bag,
            stash: stash_extra.as_ref(),
        };
        save::save(&self.world, &self.player, &extras)
    }

    // ---------- Консоль формул ----------

    /// Открыть консоль. Захват мыши выключает вызывающий код.
    ///
    /// Если поле ввода пустое, в него подставляется рецепт по типу мира:
    /// пустая строка с подсказкой «введите выражение» ставила в тупик —
    /// непонятно, что вообще можно написать.
    pub fn open_console(&mut self) {
        self.console = true;
        self.note.clear();
        self.note_t = 0.0;
        if self.input.trim().is_empty() {
            let r = self.default_recipe();
            self.input = r.src.to_string();
            self.mode = r.mode;
            self.recipe_sel = self.default_recipe_index();
        }
        // Инвентарь и консоль одновременно не нужны: курсор уходит в консоль.
        self.inv_open = false;
        self.inv_pick = None;
    }

    /// Выбрать рецепт по номеру (стрелками или цифрой).
    ///
    /// Не применяет его: пользователь сначала смотрит, что подсвечено,
    /// и только потом жмёт Enter. Применение по одному нажатию стрелки
    /// перестраивало бы весь мир при каждом движении по списку.
    pub fn console_select_recipe(&mut self, i: usize) {
        let n = formula::RECIPES.len();
        if n == 0 {
            return;
        }
        self.recipe_sel = i % n;
        let r = &formula::RECIPES[self.recipe_sel];
        // Подсвеченный рецепт сразу попадает в поле ввода, но в мир
        // не применяется — это и есть предпросмотр.
        self.input = r.src.to_string();
        self.mode = r.mode;
        self.note = format!("{}: {}", r.name, r.about);
        self.note_t = 2.0;
    }

    /// Сдвинуть выбор по списку рецептов.
    pub fn console_step_recipe(&mut self, delta: i32) {
        let n = formula::RECIPES.len() as i32;
        if n == 0 {
            return;
        }
        let cur = self.recipe_sel as i32;
        let next = ((cur + delta) % n + n) % n;
        self.console_select_recipe(next as usize);
    }

    /// Номер рецепта, подходящего текущему миру.
    pub fn default_recipe_index(&self) -> usize {
        match self.world.gen {
            world::GenKind::City => 2, // ПЛАТО
            _ => 0,                    // ВОЛНЫ
        }
    }

    pub fn close_console(&mut self) {
        self.console = false;
        self.note_t = 0.0;
    }

    /// Ввод символа в консоль.
    pub fn console_char(&mut self, c: char) {
        if self.input.chars().count() < 72 {
            self.input.push(c);
        }
    }

    /// Удалить последний символ.
    pub fn console_backspace(&mut self) {
        self.input.pop();
    }

    /// Применить набранное выражение ко всем прогруженным чанкам.
    ///
    /// Возвращает true, если выражение разобралось и мир перестроен.
    pub fn console_apply(&mut self) -> bool {
        let src = self.input.trim().to_string();
        self.console_apply_src(&src)
    }

    /// Применить готовое выражение (не из поля ввода).
    ///
    /// Отдельный вход нужен для меню рецептов: там формулу выбирают
    /// из списка, и она не должна проходить через строку ввода —
    /// иначе набранное вручную затиралось бы при каждом клике по списку.
    pub fn console_apply_src(&mut self, src: &str) -> bool {
        let src = src.trim().to_string();
        if src.is_empty() {
            // Пустая строка — вернуть обычную генерацию мира.
            self.world.formula = None;
            self.formula_queue.clear();
            // Мало убрать формулу: уже построенные чанки оставались в том
            // виде, в каком их нарисовало выражение, и мир не менялся —
            // выглядело так, будто снятие формулы не работает.
            let n = self.world.rebuild_plain_all();
            self.note = format!("Формула снята — обычный мир ({n} чанков)");
            self.note_t = 3.0;
            self.world
                .ensure_around(self.player.pos.x, self.player.pos.z, view_chunks());
            return true;
        }
        match formula::parse(&src) {
            Ok(expr) => {
                self.world.formula = Some((expr.clone(), self.mode));
                // Перестройка идёт порциями в `formula_step`, а не разом:
                // мгновенная перестройка всех чанков подвешивала игру на
                // несколько секунд, и FPS проваливался к 30.
                self.formula_queue = self
                    .world
                    .chunk_keys_by_distance(self.player.pos.x, self.player.pos.z)
                    .into();
                self.note = format!(
                    "Применяю: {} чанков, режим {}",
                    self.formula_queue.len(),
                    self.mode.name()
                );
                self.note_t = 3.0;
                true
            }
            Err(e) => {
                self.note = format!("Ошибка: {}", e);
                self.note_t = 5.0;
                false
            }
        }
    }

    /// Взять рецепт из списка: применить его выражение в его же режиме.
    ///
    /// Режим меняем до применения, потому что рецепт «горы» имеет смысл
    /// только как высота, а «пещеры» — только как плотность.
    pub fn console_use_recipe(&mut self, i: usize) -> bool {
        let Some(r) = formula::RECIPES.get(i) else {
            return false;
        };
        self.mode = r.mode;
        self.input = r.src.to_string();
        self.console_apply_src(r.src)
    }

    /// Сменить режим применения формулы по кругу.
    pub fn console_cycle_mode(&mut self) {
        self.mode = self.mode.next();
        // Если формула уже действует — сразу пересчитываем в новом режиме.
        if let Some((expr, _)) = self.world.formula.clone() {
            self.world.formula = Some((expr.clone(), self.mode));
            formula::rebuild_all(&mut self.world, &expr, self.mode, self.time);
            self.note = format!("РЕЖИМ: {}", self.mode.name());
            self.note_t = 2.0;
        }
    }

    /// Переключить мир: лес ↔ город.
    ///
    /// Раньше мир просто пересоздавался целиком, и всё, что игрок построил
    /// или изменил, пропадало — как будто «другое измерение» всегда новое.
    /// Теперь их ровно два, и текущий мир при переходе складывается в
    /// `stash`, а из `stash` поднимается второе измерение со своим
    /// накопленным состоянием. Правки блоков, позиция входа и время суток
    /// переживают переключение туда-обратно.
    ///
    /// «Кэш» прежнего мира — чанки, заказы на видеокарту, очередь готовых
    /// рельефов — при переходе не течёт в новое измерение: новый мир
    /// создаётся с чистыми структурами, а старый вместе со своими
    /// очередями остаётся в `stash` до возвращения. Никакие чанки старого
    /// измерения не попадают в новое.
    pub fn switch_world(&mut self, kind: world::GenKind, seed: u32) {
        // Состояние, которое не привязано к блочной карте, переживает
        // переход: сумка, хотбар, выбранная ячейка, творческий режим.
        //
        // Складываем уходящий мир в запасной слот. Его очередь готовых
        // чанков и заказы на видеокарту просто лежат в мире и подберутся
        // при возвращении; новый мир их не видит.
        let was_kind = self.world.gen;
        if was_kind == kind {
            // Тот же мир — нечего переключать. Это бывает после загрузки
            // сохранения: world уже нужного вида, но игрок должен встать
            // на спавн этого измерения. Старое измерение из слота
            // отбрасываем: его чанки больше не нужны.
            self.stash = None;
        } else {
            let old_time = self.time;
            let old_pos = self.player.pos;
            let yaw = self.player.yaw;
            let pitch = self.player.pitch;
            // Забираем из запаса то измерение, в которое входим. Если его
            // там ещё не было (первый вход) — создаём с чистого листа.
            let (mut next_world, saved_time, saved_prev) = match self.stash.take() {
                Some((w, t, p)) if w.gen == kind => (w, t, p),
                _ => {
                    let mut w = World::with_kind(seed, kind);
                    w.enable_pool(pool::core_count().saturating_sub(1).max(1));
                    (w, 0.28f32, None)
                }
            };
            // Убедиться, что у мира есть пулы рабочих потоков: он мог
            // полежать в стеше с живыми пулами, но на всякий случай.
            next_world.enable_pool(pool::core_count().saturating_sub(1).max(1));

            // Кладём уходящий мир в stash до замены поля, чтобы ничего не
            // потерять. Его чанки, очередь готовых и заказы на видеокарту
            // едут вместе с ним — это «кэш» именно того измерения.
            let old_world = std::mem::replace(&mut self.world, next_world);
            self.stash = Some((old_world, old_time, Some((old_pos, yaw, pitch))));

            // Время суток у нового измерения своё: утро для свежего,
            // сохранённое — для уже обжитого.
            self.time = saved_time;
            if let Some((pos, yaw, pitch)) = saved_prev {
                // Возвращение в уже обжитое измерение: ставим игрока туда,
                // где он был, но сначала даём миру догрузиться под ногами.
                self.world.ensure_around(pos.x, pos.z, view_chunks());
                self.wait_chunks();
                self.player.pos = pos;
                self.player.yaw = yaw;
                self.player.pitch = pitch;
            } else {
                // Первый вход в это измерение.
                //
                // ПОРЯДОК ВАЖЕН. Сначала грузим чанки, потом ищем
                // поверхность: `spawn_for` на пустом мире не находил опору
                // и ставил игрока в воздух — это было «мир переворачивается»
                // при нажатии G.
                self.world.ensure_around(self.world.spawn[0], self.world.spawn[2], view_chunks());
                self.wait_chunks();
                let mut sp = Player::spawn_for(&self.world);
                if self.world.gen == world::GenKind::City {
                    // В городе гарантируем опору: ставим над самой высокой
                    // непрозрачной точкой колонки, чтобы игрок не оказался
                    // внутри крыши или стены.
                    let ground = self.world.column_top(sp[0] as i32, sp[2] as i32);
                    sp[1] = (ground + 2) as f32;
                }
                self.player.pos = math::V3::new(sp[0], sp[1], sp[2]);
                self.player.yaw = 0.0;
                self.player.pitch = 0.0;
                self.spawn = sp;
            }
            self.player.vel = math::V3::new(0.0, 0.0, 0.0);
        }

        // Что бы ни случилось выше — игрок стоит в новом измерении, а мир
        // под ногами должен быть прогружен.
        self.world
            .ensure_around(self.player.pos.x, self.player.pos.z, view_chunks());
        self.wait_chunks();

        // Сбрасываем всё, что привязано к прошлому месту: прицел, тряску,
        // сущности (человечки и заряды принадлежали старому измерению),
        // таймер NPC и очередь формулы. Это и есть «чистый кэш» нового
        // измерения: ни один объект старого не остаётся вживых.
        self.hit = None;
        self.shake = 0.0;
        self.entities.clear();
        self.npc_timer = 0.0;
        self.formula_queue.clear();
        self.pending_tnt.clear();
        // Формула принадлежит старому измерению: в новом она не действует.
        self.world.formula = None;
        self.console = false;
        self.note.clear();
        self.note_t = 0.0;
        self.message = format!("ИЗМЕРЕНИЕ: {}", self.world.gen.name());
        self.message_t = 3.0;
    }

    // ---------- Время суток ----------

    /// 0 = полночь, 0.25 = утро, 0.5 = полдень, 0.75 = вечер
    pub fn day_factor(&self) -> f32 {
        if self.fixed_night {
            return 0.0;
        }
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
        self.hotbar.get(self.selected.min(11)).block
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
        // Ударили ТНТ — оно взрывается. Мега-ТНТ — вдвое сильнее.
        if b == TNT || b == TNT_BIG {
            let kind = if b == TNT_BIG {
                entities::BombKind::Nuke
            } else {
                entities::BombKind::Tnt
            };
            let _ = kind;
            self.pending_tnt
                .push((V3::new(h.x as f32 + 0.5, h.y as f32 + 0.5, h.z as f32 + 0.5), kind));
            self.world.set(h.x, h.y, h.z, AIR);
            self.world.rebuild_around(h.x, h.y, h.z);
            self.flash("ТНТ подожжено!");
            return;
        }
        self.world.set(h.x, h.y, h.z, AIR);
        self.world.rebuild_around(h.x, h.y, h.z);
        if !self.creative {
            self.give(b);
        }
    }

    fn give(&mut self, b: BlockId) {
        // Сначала хотбар — он на виду и им пользуются чаще. Что не влезло,
        // отправляем в мешок. Раньше мешок не заполнялся вообще: при полном
        // хотбаре добытый блок просто исчезал, хотя место в мешке было.
        let rest = self.hotbar.add(b, 1);
        if rest == 0 {
            return;
        }
        let left = self.bag.add(b, rest);
        if left > 0 {
            self.flash("Инвентарь полон");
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
        if !self.creative && self.hotbar.get(self.selected.min(11)).count <= 0 {
            return;
        }
        self.world.set(x, y, z, b);
        self.world.rebuild_around(x, y, z);
        if !self.creative {
            self.hotbar.take(self.selected.min(11), 1);
        }
    }

    pub fn flash(&mut self, msg: &str) {
        self.message.clear();
        self.message.push_str(msg);
        self.message_t = 1.8;
    }

    /// Открыть или закрыть консоль формул.
    ///
    /// Оставлено для удобства: и открытие, и закрытие идут через
    /// `open_console`/`close_console`, чтобы подстановка рецепта
    /// жила в одном месте.
    pub fn toggle_console(&mut self) {
        if self.console {
            self.close_console();
        } else {
            self.open_console();
        }
    }

    /// Какой рецепт подставить для текущего мира.
    fn default_recipe(&self) -> &'static formula::Recipe {
        // Город лучше держать ровным, иначе дома повисают над ямами,
        // а лес — с рельефом, ради которого он и существует.
        // Номер выбранного рецепта живёт в `default_recipe_index`,
        // чтобы список и поле ввода не разъезжались.
        let i = self.default_recipe_index().min(formula::RECIPES.len() - 1);
        &formula::RECIPES[i]
    }

    pub fn update(&mut self, dt: f32) {
        if self.message_t > 0.0 {
            self.message_t -= dt;
        }
        if self.paused {
            return;
        }
        // Полный цикл суток — 10 минут
        if !self.fixed_night {
            self.time += dt / 600.0;
            if self.time > 1.0 {
                self.time -= 1.0;
            }
        }

        let wish = [self.joy[0], self.joy[1]];
        let sprint = self.sprint_held;
        let jump = self.jump_held;
        if self.flying {
            let speed = 11.0;
            let s = self.player.yaw.sin();
            let c = self.player.yaw.cos();
            // «Вперёд» — в сторону взгляда, то есть в −Z при yaw = 0.
            let mvx = (wish[0] * c - wish[1] * s) * speed;
            let mvz = (-wish[0] * s - wish[1] * c) * speed;
            self.player.pos.x += mvx * dt;
            self.player.pos.z += mvz * dt;
            if self.jump_held {
                self.player.pos.y += speed * 0.8 * dt;
            }
            self.player.vel = V3::new(0.0, 0.0, 0.0);
            self.player.on_ground = false;
        } else {
            // Множитель скорости из настроек применяем прямо перед движением,
            // чтобы ползунок в меню действовал сразу, без перезапуска.
            self.player.speed_mult = speed_mult();
            self.player.update(&self.world, dt, wish, jump, sprint);
        }

        self.hit = raycast(&self.world, self.player.eye(), self.player.dir(), MAX_REACH);

        // Автоповтор копания и установки по удержанию.
        //
        // Флаги `dig_held`/`place_held` выставляет вызывающий код по
        // фактическому состоянию кнопок мыши. Раньше отсчёт шёл внутри
        // `press_dig`, и таймер перезапускал сам себя — блоки ломались
        // и ставились даже при отпущенной кнопке.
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

        self.world.ensure_around(self.player.pos.x, self.player.pos.z, view_chunks());
        // Подбираем готовые чанки из пула. Бюджет — чтобы не было рывка:
        // за кадр вставляем не больше горстки чанков.
        //
        // Раньше стояло 6, а при ходьбе игрок пересекает границу чанка
        // несколько раз в секунду, и каждый раз заказывается полоса новых.
        // Очередь готовых росла быстрее, чем разбиралась, и чанки «доезжали»
        // с задержкой в полсекунды — позади игрока появлялись дыры.
        self.world.collect_ready(24);
        // Готовые рельефы с видеокарты — туда же. Шейдер считает их быстро,
        // поэтому вставляем сразу: слой должен появляться без задержки.
        self.world.collect_gpu_ready(16);
        self.world
            .unload_far(self.player.pos.x, self.player.pos.z, unload_chunks());

        // ---------- Сущности ----------
        // Взрывы считаются здесь: `Entities::update` не имеет права трогать
        // `World` (заимствование), поэтому она возвращает список сработавших
        // зарядов, а блоки выбиваем уже тут.
        let booms = self.entities.update(&self.world, self.player.pos, dt);
        for (at, kind) in booms {
            let removed = entities::explode(&mut self.world, at, kind);
            // Тряска камеры — по силе заряда: ядерка должна чувствоваться.
            let power = kind.radius() / 16.0;
            self.shake = self.shake.max(power.clamp(0.15, 1.0) * 0.9);
            self.message = format!("Взрыв: {} ({} блоков)", kind.name(), removed);
            self.message_t = 2.0;
        }

        // ---------- Блоки-взрывчатка ----------
        // TNT, поставленный игроком, взрывается, если его ударить (сломать).
        // Проверяем: в мире появилась вспышка от `break_block` — там
        // вызывается `ignite_tnt`, и в этой очереди лежат взрывы.
        let block_booms: Vec<(V3, entities::BombKind)> = self.pending_tnt.drain(..).collect();
        for (at, kind) in block_booms {
            let removed = entities::explode(&mut self.world, at, kind);
            self.shake = self.shake.max(0.5);
            self.message = format!("БУМ! ({} блоков)", removed);
            self.message_t = 2.0;
        }
        if self.shake > 0.0 {
            self.shake = (self.shake - dt * 1.8).max(0.0);
        }
        // Далёкие сущности не нужны: они жрут память и кадр.
        self.entities.cull(self.player.pos, view_chunks() as f32 * 32.0 + 64.0);
        // Человечки сами подселяются в город: без этого пустой город так и
        // оставался бы пустым.
        self.maybe_spawn_npcs();
    }

    /// Подселить человечков, если их мало.
    ///
    /// Спавним не каждый кадр, а порциями: толпа из сотни NPC, появившаяся
    /// разом, за один кадр выест память. Только в городе — в лесу они ни к
    /// чему.
    fn maybe_spawn_npcs(&mut self) {
        if self.world.gen != world::GenKind::City {
            return;
        }
        const MAX_NPC: usize = 24;
        if self.entities.count_npc() >= MAX_NPC {
            return;
        }
        // Один человечек за кадр, но не чаще, чем раз в 0.7 секунды.
        if self.npc_timer > 0.0 {
            self.npc_timer -= 0.05;
            return;
        }
        self.npc_timer = 0.7;
        // Точка вокруг игрока на расстоянии 12..40 блоков.
        let a = self.time * 97.0 + self.player.pos.x * 0.31;
        let r = 12.0 + (a.sin().abs() * 28.0);
        let x = self.player.pos.x + a.cos() * r;
        let z = self.player.pos.z + a.sin() * r;
        let ground = self.world.column_top(x as i32, z as i32);
        self.entities
            .spawn_npc(V3::new(x, (ground + 1) as f32, z));
    }

    pub fn press_dig(&mut self) {
        self.dig();
        // Удержание: после первого удара таймер запускает повторное
        // копание каждые 0.18 c, пока кнопка мыши действительно зажата.
        // Раньше таймер перезапускался самим `update` и копал вечно —
        // теперь его сбрасывает приложение в момент отпускания кнопки.
        if self.dig_held <= 0.0 {
            self.dig_held = 0.30;
        }
    }

    /// Переключить вид взрывчатки. Возвращает имя нового вида.
    pub fn cycle_bomb(&mut self) -> &'static str {
        self.entities.cycle_bomb()
    }

    /// Переключить вид транспорта. Возвращает имя.
    pub fn cycle_vehicle(&mut self) -> &'static str {
        self.entities.cycle_vehicle()
    }

    /// Бросить выбранную взрывчатку вперёд по взгляду.
    ///
    /// Заряд рождается чуть впереди глаз, иначе он сразу попадает внутрь
    /// блока, на котором стоит игрок, и гасит скорость о стену.
    pub fn throw_bomb(&mut self) -> String {
        let dir = self.player.dir();
        let eye = self.player.eye();
        let from = V3::new(
            eye.x + dir.x * 0.8,
            eye.y + dir.y * 0.8,
            eye.z + dir.z * 0.8,
        );
        let kind = self.entities.bomb_kind();
        self.entities.throw_bomb(from, dir, kind);
        format!("Брошено: {}", kind.name())
    }

    /// Поставить выбранный транспорт перед игроком.
    pub fn place_vehicle(&mut self) -> String {
        let dir = self.player.dir();
        let p = self.player.pos;
        let at = V3::new(p.x + dir.x * 3.0, p.y + 0.5, p.z + dir.z * 3.0);
        let kind = self.entities.vehicle_kind();
        self.entities.spawn_vehicle(at, kind);
        format!("Поставлено: {}", kind.name())
    }

    /// Позвать человечка рядом с игроком.
    pub fn spawn_npc_near(&mut self) {
        let p = self.player.pos;
        let ground = self.world.column_top((p.x + 2.0) as i32, p.z as i32);
        self.entities
            .spawn_npc(V3::new(p.x + 2.0, (ground + 1) as f32, p.z));
        self.message = "Человечек пришёл".into();
        self.message_t = 1.5;
    }

    /// Задать сид мира в рантайме: генерирует новые чанки под этим сидом,
    /// прежние чанки забываются, правки сбрасываются. Нужно для поля
    /// «Сид мира» в главном меню.
    pub fn set_world_seed(&mut self, seed: u32) {
        self.world.seed = seed.max(1);
        self.world.chunks.clear();
        self.world.saved_edits.clear();
        self.world.in_flight.clear();
        self.world.gpu_in_flight.clear();
        self.entities.clear();
        self.world.ensure_around(self.player.pos.x, self.player.pos.z, view_chunks());
        self.wait_chunks();
        let sp = Player::spawn_for(&self.world);
        self.player.pos = V3::new(sp[0], sp[1], sp[2]);
        self.player.vel = V3::new(0.0, 0.0, 0.0);
        self.spawn = sp;
    }

    pub fn press_place(&mut self) {
        self.place();
        // То же удержание для ПКМ: блоки ставятся, пока кнопка зажата.
        if self.place_held <= 0.0 {
            self.place_held = 0.30;
        }
    }

    pub fn touch_look(&mut self, dx: f32, dy: f32) {
        let k = 0.0050;
        self.player.yaw -= dx * k;
        self.player.pitch = clamp(self.player.pitch - dy * k, -1.54, 1.54);
    }

    pub fn set_size(&mut self, w: f32, h: f32) {
        if self.screen_w == w && self.screen_h == h {
            return;
        }
        self.screen_w = w;
        self.screen_h = h;
        self.ui = Ui::new(w, h);
    }

    pub fn view_proj(&self) -> M4 {
        let aspect = (self.screen_w / self.screen_h.max(1.0)).max(0.1);
        let proj = perspective(fov_deg().to_radians(), aspect, 0.08, 260.0);
        let v = view(self.player.eye(), self.player.yaw, self.player.pitch);
        mul(&proj, &v)
    }

    pub fn rebuild_dirty(&mut self) {
        // Перестройка по формуле идёт первой: пока она не дошла до чанка,
        // тот помечен `dirty`, и без очереди меши строились бы по старым
        // блокам — мир показывал прошлую формулу.
        self.formula_step(2);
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
                c.mesh_ver = c.mesh_ver.wrapping_add(1);
            }
        }
    }

    /// Продвинуть перестройку мира по формуле на `budget` чанков.
    ///
    /// Вызывается каждый кадр. Когда очередь опустеет, игрока ставим на
    /// новую поверхность: иначе он окажется замурован в горе или повиснет
    /// в воздухе после смены рельефа.
    pub fn formula_step(&mut self, budget: usize) {
        if self.formula_queue.is_empty() {
            return;
        }
        let Some((expr, mode)) = self.world.formula.clone() else {
            // Формулу сняли, пока очередь не дошла до конца.
            self.formula_queue.clear();
            return;
        };
        let n = budget.min(self.formula_queue.len());
        // Очередь — `VecDeque`, а не `Vec`: раньше здесь стоял
        // `self.formula_queue.remove(0)`, который сдвигает ВСЕ оставшиеся
        // элементы на каждом шаге. При нескольких сотнях чанков это давало
        // заметные рывки в кадре.
        for _ in 0..n {
            let Some((cx, cz)) = self.formula_queue.pop_front() else {
                break;
            };
            formula::rebuild_chunk(&mut self.world, &expr, mode, cx, cz, self.time);
        }
        if self.formula_queue.is_empty() {
            // Игрока НЕ телепортируем к спавну: раньше после каждой формулы
            // он оказывался в точке старта мира, даже если стоял за тысячу
            // блоков. Ставим его на новую поверхность прямо под текущей
            // позицией, сохраняя X и Z.
            let (px, pz) = (self.player.pos.x, self.player.pos.z);
            let ground = self.world.column_top(px.floor() as i32, pz.floor() as i32);
            let y = (ground as f32 + 2.2).clamp(1.0, (CY - 2) as f32);
            self.player.pos = math::V3::new(px, y, pz);
            self.player.vel = math::V3::new(0.0, 0.0, 0.0);
            // Правки из старого мира под формулой бессмысленны: игрок мог
            // выкопать яму в обычном рельефе, а теперь здесь другая форма.
            // Если их оставить, при следующей загрузке чанк вернётся с
            // дырами в произвольных местах — снова «рваный» мир.
            self.world.saved_edits.clear();
            self.note = format!("Готово, режим: {}", mode.name());
            self.note_t = 3.0;
        }
    }

    /// Сколько чанков ещё ждёт перестройки.
    pub fn formula_pending(&self) -> usize {
        self.formula_queue.len()
    }

    /// Есть ли что перестраивать прямо сейчас.
    ///
    /// Нужен главному циклу: без этой проверки `rebuild_dirty` вызывался
    /// в цикле все 6 мс подряд, даже когда очередь была пуста, и кадр
    /// тратился впустую.
    pub fn has_dirty(&self) -> bool {
        !self.formula_queue.is_empty() || self.world.chunks.values().any(|c| c.dirty)
    }
}

// ---------- Софтверный рендер (ПК и проверка кадра без GL) ----------

/// Нарисовать мир в уже готовый буфер (без перевыделения памяти).
pub fn render_world_into(game: &mut Game, r: &mut raster::Raster) {
    let vp = game.view_proj();
    r.sky = game.sky_color();
    // Дальность читаем через безопасные функции: `FOG_NEAR`/`FOG_FAR` —
    // изменяемые статические переменные (их крутит игрок клавишами).
    r.fog_near = fog_near();
    r.fog_far = fog_far();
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

/// Нарисовать сущности поверх мира (софтверный путь).
///
/// Сущности рисуются билбордами: плоский прямоугольник, всегда
/// повёрнутый к камере. Это стандартный приём в воксельных играх — модель
/// из кубов стоила бы десятки тысяч треугольников на кадр, а спрайт
/// несколько сотен пикселей.
pub fn render_entities_into(game: &Game, r: &mut raster::Raster) {
    let vp = game.view_proj();
    let (sw, sh) = (r.w as f32, r.h as f32);

    // Проекция точки мира в экран. Возвращает (x, y, глубина) или None,
    // если точка за камерой.
    let project = |p: V3| -> Option<(f32, f32, f32)> {
        let x = vp[0] * p.x + vp[4] * p.y + vp[8] * p.z + vp[12];
        let y = vp[1] * p.x + vp[5] * p.y + vp[9] * p.z + vp[13];
        let w = vp[3] * p.x + vp[7] * p.y + vp[11] * p.z + vp[15];
        if w <= 0.08 {
            return None;
        }
        let inv = 1.0 / w;
        Some(((x * inv * 0.5 + 0.5) * sw, (1.0 - (y * inv * 0.5 + 0.5)) * sh, w))
    };

    // Размер спрайта в пикселях зависит от расстояния: 1 блок мира —
    // это `sh / (2 * w * tan(fov/2))` пикселей.
    let px_per_block = |depth: f32| sh / (2.0 * depth * (35f32.to_radians()).tan());

    for e in &game.entities.list {
        match e {
            entities::Entity::Npc(n) => {
                // Человечек: голова отдельно от тела, чтобы фигурка читалась.
                let feet = V3::new(n.pos.x, n.pos.y, n.pos.z);
                let Some((sx, sy, d)) = project(feet) else {
                    continue;
                };
                let s = px_per_block(d);
                let body = V3::new(0.22, 0.42, 0.78);
                let head = V3::new(0.95, 0.78, 0.60);
                let dark = V3::new(0.05, 0.05, 0.08);
                // Тело и голова — картинки из атласа, а не плоские цвета:
                // у человечка теперь есть лицо, волосы и одежда.
                r.sprite_uv(
                    sx,
                    sy - s * 0.55,
                    s * 0.26,
                    s * 0.55,
                    body,
                    d,
                    Some(dark),
                    Some(blocks::T_NPC_BODY),
                );
                r.sprite_uv(
                    sx,
                    sy - s * 1.35,
                    s * 0.20,
                    s * 0.20,
                    head,
                    d,
                    Some(dark),
                    Some(blocks::T_NPC_TOP),
                );
            }
            entities::Entity::Bomb(b) => {
                let Some((sx, sy, d)) = project(b.pos) else {
                    continue;
                };
                let s = px_per_block(d);
                // Цвет по виду заряда — игрок сразу видит, что рванёт.
                let col = match b.kind {
                    entities::BombKind::Tnt => V3::new(0.75, 0.18, 0.12),
                    entities::BombKind::Barrel => V3::new(0.55, 0.35, 0.15),
                    entities::BombKind::Cluster => V3::new(0.85, 0.65, 0.10),
                    entities::BombKind::Thermite => V3::new(0.95, 0.95, 0.98),
                    entities::BombKind::Nuke => V3::new(0.30, 0.90, 0.30),
                };
                // Мигание перед взрывом: чем ближе, тем быстрее.
                let blink = ((b.fuse * 8.0).sin() > 0.0) as u8;
                let c = if blink == 1 && b.fuse < 1.0 {
                    V3::new(1.0, 0.95, 0.4)
                } else {
                    col
                };
                let tile = match b.kind {
                    entities::BombKind::Tnt => Some(blocks::T_BOMB_TNT),
                    entities::BombKind::Thermite => Some(blocks::T_BOMB_THERM),
                    entities::BombKind::Nuke => Some(blocks::T_BOMB_NUKE),
                    _ => None,
                };
                r.sprite_uv(
                    sx,
                    sy - s * 0.2,
                    s * 0.18,
                    s * 0.18,
                    c,
                    d,
                    Some(V3::new(0.05, 0.05, 0.05)),
                    tile,
                );
            }
            entities::Entity::Vehicle(v) => {
                let Some((sx, sy, d)) = project(v.pos) else {
                    continue;
                };
                let s = px_per_block(d);
                let (hw, hh) = v.kind.size();
                let col = match v.kind {
                    entities::VehicleKind::Car => V3::new(0.80, 0.20, 0.20),
                    entities::VehicleKind::Truck => V3::new(0.25, 0.45, 0.85),
                    entities::VehicleKind::Tank => V3::new(0.30, 0.42, 0.22),
                };
                let dark = V3::new(0.06, 0.06, 0.06);
                let tile = match v.kind {
                    entities::VehicleKind::Car => Some(blocks::T_CAR),
                    entities::VehicleKind::Truck => Some(blocks::T_TRUCK),
                    entities::VehicleKind::Tank => Some(blocks::T_TANK),
                };
                r.sprite_uv(
                    sx,
                    sy - s * hh * 0.5,
                    s * hw,
                    s * hh * 0.5,
                    col,
                    d,
                    Some(dark),
                    tile,
                );
                // У танка — ствол: короткая линия в сторону взгляда.
                if v.kind == entities::VehicleKind::Tank {
                    let barrel = V3::new(
                        v.pos.x + v.yaw.cos() * 1.6,
                        v.pos.y + hh * 0.7,
                        v.pos.z + v.yaw.sin() * 1.6,
                    );
                    if let Some((bx, by, bd)) = project(barrel) {
                        let bs = px_per_block(bd);
                        r.sprite(bx, by, bs * 0.08, bs * 0.08, dark, bd, None);
                    }
                }
            }
        }
    }
}

pub fn render_soft(game: &mut Game, w: usize, h: usize) -> raster::Raster {
    let mut r = raster::Raster::new(w, h);
    render_world_into(game, &mut r);
    render_entities_into(game, &mut r);
    r
}

/// Собрать вершины сущностей для видеокарты.
///
/// Формат вершины тот же, что у интерфейса: `x, y, u, v, r, g, b, a` —
/// восемь чисел на вершину. Позиции в пикселях экрана, поэтому сущности
/// рисуются тем же конвейером, что и надписи, но ДО них: мир → сущности →
/// интерфейс.
///
/// Раньше сущности существовали только в софтверном рендере, и на Vulkan
/// человечки и машины были невидимы — их просто не было в кадре.
pub fn entity_verts_into(game: &Game, out: &mut Vec<f32>, sw: f32, sh: f32) {
    if sw <= 0.0 || sh <= 0.0 {
        return;
    }
    let vp = game.view_proj();
    let project = |p: V3| -> Option<(f32, f32, f32)> {
        let x = vp[0] * p.x + vp[4] * p.y + vp[8] * p.z + vp[12];
        let y = vp[1] * p.x + vp[5] * p.y + vp[9] * p.z + vp[13];
        let w = vp[3] * p.x + vp[7] * p.y + vp[11] * p.z + vp[15];
        if w <= 0.08 {
            return None;
        }
        let inv = 1.0 / w;
        Some(((x * inv * 0.5 + 0.5) * sw, (1.0 - (y * inv * 0.5 + 0.5)) * sh, w))
    };
    let px_per_block = |depth: f32| sh / (2.0 * depth * (35f32.to_radians()).tan());
    let near = fog_near();
    let far = fog_far();

    // Прямоугольник: два треугольника, шесть вершин по 8 чисел. Одна функция
    // на два режима — обычный цвет и картинка тайла айтласа (для сущностей).
    #[allow(clippy::too_many_arguments)]
    let emit = |out: &mut Vec<f32>,
                        sx: f32,
                        sy: f32,
                        hw: f32,
                        hh: f32,
                        c: V3,
                        depth: f32,
                        tile: Option<u8>| {
        let f = ((depth - near) / (far - near).max(0.001)).clamp(0.0, 1.0);
        let sky = game.sky_color();
        let r = c.x * (1.0 - f) + sky.x * f;
        let g = c.y * (1.0 - f) + sky.y * f;
        let b = c.z * (1.0 - f) + sky.z * f;
        let (x0, x1) = (sx - hw, sx + hw);
        let (y0, y1) = (sy - hh, sy + hh);
        let uv = tile.map(texgen::tile_uv);
        let (u0, v0, u1, v1) = match uv {
            Some(t) => (t[0], t[3], t[2], t[1]),
            None => (0.0, 1.0, 1.0, 0.0),
        };
        let corners = [
            (x0, y0, u0, v0),
            (x1, y0, u1, v0),
            (x1, y1, u1, v1),
            (x0, y0, u0, v0),
            (x1, y1, u1, v1),
            (x0, y1, u0, v1),
        ];
        for (px, py, u, v) in corners {
            out.extend_from_slice(&[px, py, u, v, r, g, b, 1.0]);
        }
    };

    for e in &game.entities.list {
        match e {
            entities::Entity::Npc(n) => {
                let Some((sx, sy, d)) = project(V3::new(n.pos.x, n.pos.y, n.pos.z)) else {
                    continue;
                };
                let s = px_per_block(d);
                // Тело и голова берут картинку из атласа (тайлы NPC), иначе
                // на Vulkan они рисовались сплошными прямоугольниками.
                emit(
                    out,
                    sx,
                    sy - s * 0.55,
                    s * 0.26,
                    s * 0.55,
                    V3::new(0.22, 0.42, 0.78),
                    d,
                    Some(blocks::T_NPC_BODY),
                );
                emit(
                    out,
                    sx,
                    sy - s * 1.35,
                    s * 0.20,
                    s * 0.20,
                    V3::new(0.95, 0.78, 0.60),
                    d,
                    Some(blocks::T_NPC_TOP),
                );
            }
            entities::Entity::Bomb(b) => {
                let Some((sx, sy, d)) = project(b.pos) else {
                    continue;
                };
                let s = px_per_block(d);
                let col = match b.kind {
                    entities::BombKind::Tnt => V3::new(0.75, 0.18, 0.12),
                    entities::BombKind::Barrel => V3::new(0.55, 0.35, 0.15),
                    entities::BombKind::Cluster => V3::new(0.85, 0.65, 0.10),
                    entities::BombKind::Thermite => V3::new(0.95, 0.95, 0.98),
                    entities::BombKind::Nuke => V3::new(0.30, 0.90, 0.30),
                };
                let c = if b.fuse < 1.0 && (b.fuse * 8.0).sin() > 0.0 {
                    V3::new(1.0, 0.95, 0.4)
                } else {
                    col
                };
                let tile = match b.kind {
                    entities::BombKind::Tnt => Some(blocks::T_BOMB_TNT),
                    entities::BombKind::Thermite => Some(blocks::T_BOMB_THERM),
                    entities::BombKind::Nuke => Some(blocks::T_BOMB_NUKE),
                    _ => None,
                };
                let size = if tile.is_some() { s * 0.18 } else { s * 0.16 };
                emit(out, sx, sy - s * 0.2, size, size, c, d, tile);
            }
            entities::Entity::Vehicle(v) => {
                let Some((sx, sy, d)) = project(v.pos) else {
                    continue;
                };
                let s = px_per_block(d);
                let (hw, hh) = v.kind.size();
                let col = match v.kind {
                    entities::VehicleKind::Car => V3::new(0.80, 0.20, 0.20),
                    entities::VehicleKind::Truck => V3::new(0.25, 0.45, 0.85),
                    entities::VehicleKind::Tank => V3::new(0.30, 0.42, 0.22),
                };
                let tile = match v.kind {
                    entities::VehicleKind::Car => blocks::T_CAR,
                    entities::VehicleKind::Truck => blocks::T_TRUCK,
                    entities::VehicleKind::Tank => blocks::T_TANK,
                };
                emit(out, sx, sy - s * hh * 0.5, s * hw, s * hh * 0.5, col, d, Some(tile));
            }
        }
    }
}
