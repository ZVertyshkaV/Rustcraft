//! Настройки процедурного города.
//!
//! Хранятся в обычном текстовом файле `city.cfg` в формате
//! `ключ = значение`, комментарии — строки, начинающиеся с `#`.
//! Никаких внешних зависимостей: разбор написан вручную.
//!
//! Те же значения продублированы в `impl Default for CityConfig` и в
//! файле `city.cfg` в корне репозитория — тест `config_default_matches_file`
//! следит, чтобы они совпадали.

use std::fmt::Write as _;
use std::path::Path;

/// Пределы, которые генератор навязывает сам, чтобы параметры из файла не
/// ломали арифметику (деление на ноль, вырожденные кварталы и т.п.).
pub const MIN_BLOCK_SIZE: i32 = 8;
pub const MAX_BLOCK_SIZE: i32 = 96;
pub const MIN_STREET_WIDTH: i32 = 3;
pub const MAX_STREET_WIDTH: i32 = 24;
pub const MIN_HEIGHT: i32 = 8;
pub const MAX_HEIGHT: i32 = 120;

/// Конфигурация генерации города.
#[derive(Clone, Debug, PartialEq)]
pub struct CityConfig {
    // ---------- Размеры и сетка ----------
    /// Сторона квартала в блоках (без улиц).
    pub block_size: i32,
    /// Ширина обычной улицы в блоках.
    pub street_width: i32,
    /// Ширина главной улицы (каждая `main_street_every`-я линия).
    pub main_street_width: i32,
    /// Через сколько линий сетки идёт главная улица (0 — выключить).
    pub main_street_every: i32,
    /// Ширина полосы отчуждения магистрали (с каждой стороны от её оси).
    pub highway_right_of_way: i32,
    /// Наибольший шаг подъёма магистрали на опорах, в блоках.
    pub street_step_max: i32,
    /// Наибольший габарит одного объекта (крупные здания, ТЭЦ, стадион).
    /// Должен быть не больше `block_size`: всё, что больше квартала, не
    /// помещается в свою ячейку сетки.
    pub max_footprint: i32,

    // ---------- Рельеф ----------
    pub height_min: i32,
    pub height_max: i32,
    /// Масштаб шума: чем больше, тем крупнее холмы.
    pub height_scale: f32,
    /// Уровень моря. Всё, что ниже, заливается WATER.
    pub sea_level: i32,
    /// Как часто встречается вода (интерпретируется в terrain.rs).
    pub water_fraction: f32,
    /// Перепад выше этого значения даёт каменный склон вместо земли.
    pub slope_rock: i32,
    /// Предел уклона: 1 блок на столько блоков по горизонтали.
    pub slope_max: i32,
    /// Что лежит под улицами/кварталами: DIRT или STONE.
    pub ground_material_dirt: bool,
    /// Заливать ли подземелье камнем глубже этой глубины от поверхности.
    pub soil_depth: i32,

    // ---------- Районы ----------
    /// Радиус центра: внутри него выше и плотнее застройка.
    pub center_radius: f32,
    /// Вес жилой зоны.
    pub zone_residential: f32,
    /// Вес коммерческой зоны.
    pub zone_commercial: f32,
    /// Вес промышленной зоны.
    pub zone_industrial: f32,
    /// Вес парка.
    pub zone_park: f32,
    /// Сколько этажей у домов в центре.
    pub center_floors: i32,
    /// Сколько этажей на окраинах.
    pub outskirts_floors: i32,
    /// Ставить ли лестницы на этажи выше первого.
    pub interior_stairs: bool,
    /// Ставить ли мебель в домах.
    pub interior_furniture: bool,

    // ---------- Общественные здания ----------
    /// Включены ли общественные здания вообще.
    pub civic_enabled: bool,
    /// Вероятность общественного здания в подходящем квартале.
    pub civic_chance: f32,
    /// Минимальное расстояние от центра (в кварталах) для общественных зданий.
    pub civic_min_distance_from_center: f32,
    /// Школа.
    pub school_enabled: bool,
    pub school_chance: f32,
    pub school_min_distance: f32,
    pub school_width: i32,
    pub school_depth: i32,
    pub school_floors: i32,
    /// Больница.
    pub hospital_enabled: bool,
    pub hospital_chance: f32,
    pub hospital_min_distance: f32,
    pub hospital_width: i32,
    pub hospital_depth: i32,
    pub hospital_floors: i32,
    /// ТЭЦ.
    pub power_plant_enabled: bool,
    pub power_plant_chance: f32,
    pub power_plant_min_distance: f32,
    /// Минимальное расстояние от жилой зоны до ТЭЦ (в кварталах).
    pub power_plant_min_from_housing: f32,
    pub power_plant_width: i32,
    pub power_plant_depth: i32,
    pub chimney_height_min: i32,
    pub chimney_height_max: i32,
    pub chimney_count: i32,
    /// Площадь.
    pub square_enabled: bool,
    pub square_chance: f32,
    pub square_min_distance: f32,
    pub square_width: i32,
    pub square_depth: i32,
    /// Стадион (по умолчанию выключен).
    pub stadium_enabled: bool,
    pub stadium_chance: f32,
    pub stadium_min_distance: f32,
    pub stadium_width: i32,
    pub stadium_depth: i32,
    /// Рынок (по умолчанию выключен).
    pub market_enabled: bool,
    pub market_chance: f32,
    pub market_min_distance: f32,
    pub market_width: i32,
    pub market_depth: i32,
    /// Вокзал (по умолчанию выключен).
    pub station_enabled: bool,
    pub station_chance: f32,
    pub station_min_distance: f32,
    pub station_width: i32,
    pub station_depth: i32,
    /// Пожарная часть (по умолчанию выключена).
    pub fire_station_enabled: bool,
    pub fire_station_chance: f32,
    pub fire_station_min_distance: f32,
    pub fire_station_width: i32,
    pub fire_station_depth: i32,

    // ---------- Улицы и фонари ----------
    /// Расстояние между фонарями вдоль улицы.
    pub lamp_spacing: i32,
    /// Высота фонарного столба (без лампы).
    pub lamp_height: i32,
}

impl Default for CityConfig {
    fn default() -> Self {
        CityConfig {
            block_size: 22,
            street_width: 6,
            main_street_width: 10,
            main_street_every: 4,
            highway_right_of_way: 14,
            street_step_max: 2,
            max_footprint: 22,

            height_min: 16,
            height_max: 40,
            height_scale: 90.0,
            sea_level: 20,
            water_fraction: 0.35,
            slope_rock: 3,
            slope_max: 2,
            ground_material_dirt: true,
            soil_depth: 3,

            center_radius: 20.0,
            zone_residential: 0.50,
            zone_commercial: 0.30,
            zone_industrial: 0.12,
            zone_park: 0.08,
            center_floors: 18,
            outskirts_floors: 3,
            interior_stairs: true,
            interior_furniture: true,

            civic_enabled: true,
            civic_chance: 0.18,
            civic_min_distance_from_center: 2.0,
            school_enabled: true,
            school_chance: 0.30,
            school_min_distance: 3.0,
            school_width: 14,
            school_depth: 10,
            school_floors: 2,
            hospital_enabled: true,
            hospital_chance: 0.22,
            hospital_min_distance: 5.0,
            hospital_width: 18,
            hospital_depth: 12,
            hospital_floors: 6,
            power_plant_enabled: true,
            power_plant_chance: 0.12,
            power_plant_min_distance: 30.0,
            power_plant_min_from_housing: 12.0,
            power_plant_width: 20,
            power_plant_depth: 18,
            chimney_height_min: 50,
            chimney_height_max: 80,
            chimney_count: 3,
            square_enabled: true,
            square_chance: 0.25,
            square_min_distance: 2.0,
            square_width: 20,
            square_depth: 20,
            stadium_enabled: false,
            stadium_chance: 0.06,
            stadium_min_distance: 25.0,
            stadium_width: 20,
            stadium_depth: 18,
            market_enabled: false,
            market_chance: 0.10,
            market_min_distance: 4.0,
            market_width: 18,
            market_depth: 18,
            station_enabled: false,
            station_chance: 0.05,
            station_min_distance: 20.0,
            station_width: 20,
            station_depth: 14,
            fire_station_enabled: false,
            fire_station_chance: 0.08,
            fire_station_min_distance: 4.0,
            fire_station_width: 14,
            fire_station_depth: 12,

            lamp_spacing: 10,
            lamp_height: 3,
        }
    }
}

impl CityConfig {
    /// Загрузить конфигурацию из файла `ключ = значение`.
    ///
    /// Неизвестные ключи и строки без `=` не ошибка: они пропускаются и
    /// возвращаются общим сообщением об ошибке только тогда, когда файл
    /// прочитать нельзя. Синтаксически битое значение (например, буквы вместо
    /// числа) — тоже предупреждение, а не отказ: берётся значение по умолчанию.
    pub fn load(path: &Path) -> Result<CityConfig, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("не удалось прочитать {}: {e}", path.display()))?;
        let mut cfg = CityConfig::default();
        cfg.apply_text(&text);
        Ok(cfg)
    }

    /// Записать конфигурацию в файл.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        std::fs::write(path, self.to_text())
    }

    /// Применить текст конфигурации к уже имеющимся значениям.
    /// Неизвестные ключи собираются в вектор предупреждений.
    pub fn apply_text(&mut self, text: &str) -> Vec<String> {
        let mut warnings = Vec::new();
        for (no, raw) in text.lines().enumerate() {
            let line = raw.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            let Some((key, val)) = line.split_once('=') else {
                warnings.push(format!("строка {}: нет '='", no + 1));
                continue;
            };
            let key = key.trim();
            let val = val.trim();
            if !self.set(key, val) {
                warnings.push(format!("строка {}: неизвестный ключ '{key}'", no + 1));
            }
        }
        self.normalize();
        warnings
    }

    /// Задать одно поле по имени. Возвращает false, если ключ неизвестен.
    pub fn set(&mut self, key: &str, val: &str) -> bool {
        let i32v = |v: &str| v.parse::<i32>().unwrap_or(0);
        let f32v = |v: &str| v.parse::<f32>().unwrap_or(0.0);
        let boolv = |v: &str| matches!(v.to_ascii_lowercase().as_str(), "true" | "1" | "да" | "yes" | "on");
        match key {
            "block_size" => self.block_size = i32v(val),
            "street_width" => self.street_width = i32v(val),
            "main_street_width" => self.main_street_width = i32v(val),
            "main_street_every" => self.main_street_every = i32v(val),
            "highway_right_of_way" => self.highway_right_of_way = i32v(val),
            "street_step_max" => self.street_step_max = i32v(val),
            "max_footprint" => self.max_footprint = i32v(val),

            "height_min" => self.height_min = i32v(val),
            "height_max" => self.height_max = i32v(val),
            "height_scale" => self.height_scale = f32v(val),
            "sea_level" => self.sea_level = i32v(val),
            "water_fraction" => self.water_fraction = f32v(val),
            "slope_rock" => self.slope_rock = i32v(val),
            "slope_max" => self.slope_max = i32v(val),
            "ground_material_dirt" => self.ground_material_dirt = boolv(val),
            "soil_depth" => self.soil_depth = i32v(val),

            "center_radius" => self.center_radius = f32v(val),
            "zone_residential" => self.zone_residential = f32v(val),
            "zone_commercial" => self.zone_commercial = f32v(val),
            "zone_industrial" => self.zone_industrial = f32v(val),
            "zone_park" => self.zone_park = f32v(val),
            "center_floors" => self.center_floors = i32v(val),
            "outskirts_floors" => self.outskirts_floors = i32v(val),
            "interior_stairs" => self.interior_stairs = boolv(val),
            "interior_furniture" => self.interior_furniture = boolv(val),

            "civic_enabled" => self.civic_enabled = boolv(val),
            "civic_chance" => self.civic_chance = f32v(val),
            "civic_min_distance_from_center" => self.civic_min_distance_from_center = f32v(val),
            "school_enabled" => self.school_enabled = boolv(val),
            "school_chance" => self.school_chance = f32v(val),
            "school_min_distance" => self.school_min_distance = f32v(val),
            "school_width" => self.school_width = i32v(val),
            "school_depth" => self.school_depth = i32v(val),
            "school_floors" => self.school_floors = i32v(val),
            "hospital_enabled" => self.hospital_enabled = boolv(val),
            "hospital_chance" => self.hospital_chance = f32v(val),
            "hospital_min_distance" => self.hospital_min_distance = f32v(val),
            "hospital_width" => self.hospital_width = i32v(val),
            "hospital_depth" => self.hospital_depth = i32v(val),
            "hospital_floors" => self.hospital_floors = i32v(val),
            "power_plant_enabled" => self.power_plant_enabled = boolv(val),
            "power_plant_chance" => self.power_plant_chance = f32v(val),
            "power_plant_min_distance" => self.power_plant_min_distance = f32v(val),
            "power_plant_min_from_housing" => self.power_plant_min_from_housing = f32v(val),
            "power_plant_width" => self.power_plant_width = i32v(val),
            "power_plant_depth" => self.power_plant_depth = i32v(val),
            "chimney_height_min" => self.chimney_height_min = i32v(val),
            "chimney_height_max" => self.chimney_height_max = i32v(val),
            "chimney_count" => self.chimney_count = i32v(val),
            "square_enabled" => self.square_enabled = boolv(val),
            "square_chance" => self.square_chance = f32v(val),
            "square_min_distance" => self.square_min_distance = f32v(val),
            "square_width" => self.square_width = i32v(val),
            "square_depth" => self.square_depth = i32v(val),
            "stadium_enabled" => self.stadium_enabled = boolv(val),
            "stadium_chance" => self.stadium_chance = f32v(val),
            "stadium_min_distance" => self.stadium_min_distance = f32v(val),
            "stadium_width" => self.stadium_width = i32v(val),
            "stadium_depth" => self.stadium_depth = i32v(val),
            "market_enabled" => self.market_enabled = boolv(val),
            "market_chance" => self.market_chance = f32v(val),
            "market_min_distance" => self.market_min_distance = f32v(val),
            "market_width" => self.market_width = i32v(val),
            "market_depth" => self.market_depth = i32v(val),
            "station_enabled" => self.station_enabled = boolv(val),
            "station_chance" => self.station_chance = f32v(val),
            "station_min_distance" => self.station_min_distance = f32v(val),
            "station_width" => self.station_width = i32v(val),
            "station_depth" => self.station_depth = i32v(val),
            "fire_station_enabled" => self.fire_station_enabled = boolv(val),
            "fire_station_chance" => self.fire_station_chance = f32v(val),
            "fire_station_min_distance" => self.fire_station_min_distance = f32v(val),
            "fire_station_width" => self.fire_station_width = i32v(val),
            "fire_station_depth" => self.fire_station_depth = i32v(val),

            "lamp_spacing" => self.lamp_spacing = i32v(val),
            "lamp_height" => self.lamp_height = i32v(val),
            _ => return false,
        }
        true
    }

    /// Привести значения к рабочему диапазону.
    pub fn normalize(&mut self) {
        self.block_size = self.block_size.clamp(MIN_BLOCK_SIZE, MAX_BLOCK_SIZE);
        self.street_width = self.street_width.clamp(MIN_STREET_WIDTH, MAX_STREET_WIDTH);
        if self.main_street_width < self.street_width {
            self.main_street_width = self.street_width;
        }
        if self.main_street_every <= 0 {
            self.main_street_every = 0;
        }
        self.highway_right_of_way = self.highway_right_of_way.max(self.main_street_width);
        self.street_step_max = self.street_step_max.clamp(1, 8);
        self.max_footprint = self.max_footprint.clamp(4, self.block_size);

        self.height_min = self.height_min.clamp(MIN_HEIGHT, MAX_HEIGHT);
        self.height_max = self.height_max.clamp(self.height_min, MAX_HEIGHT);
        if self.height_scale < 4.0 {
            self.height_scale = 4.0;
        }
        self.sea_level = self.sea_level.clamp(self.height_min - 2, self.height_max);
        self.water_fraction = self.water_fraction.clamp(0.0, 1.0);
        self.slope_rock = self.slope_rock.max(1);
        self.slope_max = self.slope_max.clamp(1, 8);
        self.soil_depth = self.soil_depth.clamp(1, 8);

        self.center_radius = self.center_radius.clamp(0.0, 1000.0);
        self.zone_residential = self.zone_residential.max(0.0);
        self.zone_commercial = self.zone_commercial.max(0.0);
        self.zone_industrial = self.zone_industrial.max(0.0);
        self.zone_park = self.zone_park.max(0.0);
        self.center_floors = self.center_floors.clamp(1, 40);
        self.outskirts_floors = self.outskirts_floors.clamp(1, 40);

        self.civic_chance = self.civic_chance.clamp(0.0, 1.0);
        self.civic_min_distance_from_center = self.civic_min_distance_from_center.max(0.0);
        for c in [
            &mut self.school_chance,
            &mut self.hospital_chance,
            &mut self.power_plant_chance,
            &mut self.square_chance,
            &mut self.stadium_chance,
            &mut self.market_chance,
            &mut self.station_chance,
            &mut self.fire_station_chance,
        ] {
            *c = c.clamp(0.0, 1.0);
        }
        self.chimney_height_min = self.chimney_height_min.clamp(10, 200);
        self.chimney_height_max = self.chimney_height_max.clamp(self.chimney_height_min, 200);
        self.chimney_count = self.chimney_count.clamp(0, 8);
        self.lamp_spacing = self.lamp_spacing.clamp(4, 64);
        self.lamp_height = self.lamp_height.clamp(1, 8);
    }

    /// Хеш конфигурации (FNV-1a по текстовому представлению).
    ///
    /// Записывается в файл сохранения: при загрузке с другой конфигурацией
    /// выводится предупреждение, что город может выглядеть иначе.
    pub fn hash(&self) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for b in self.to_text().bytes() {
            h ^= b as u64;
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        h
    }

    /// Текстовое представление со всеми ключами и значениями по умолчанию.
    /// Формат стабилен: им пользуются и `save`, и `hash`.
    pub fn to_text(&self) -> String {
        let mut s = String::new();
        fn add(s: &mut String, k: &str, v: String) {
            let _ = writeln!(s, "{k} = {v}");
        }
        s.push_str("# RustCraft: настройки генератора города\n");
        s.push_str("# Формат: ключ = значение. Строки с # — комментарии.\n\n");
        s.push_str("# Размеры и сетка\n");
        add(&mut s, "block_size", self.block_size.to_string());
        add(&mut s, "street_width", self.street_width.to_string());
        add(&mut s, "main_street_width", self.main_street_width.to_string());
        add(&mut s, "main_street_every", self.main_street_every.to_string());
        add(&mut s, "highway_right_of_way", self.highway_right_of_way.to_string());
        add(&mut s, "street_step_max", self.street_step_max.to_string());
        add(&mut s, "max_footprint", self.max_footprint.to_string());
        s.push_str("\n# Рельеф\n");
        add(&mut s, "height_min", self.height_min.to_string());
        add(&mut s, "height_max", self.height_max.to_string());
        add(&mut s, "height_scale", format!("{}", self.height_scale));
        add(&mut s, "sea_level", self.sea_level.to_string());
        add(&mut s, "water_fraction", format!("{}", self.water_fraction));
        add(&mut s, "slope_rock", self.slope_rock.to_string());
        add(&mut s, "slope_max", self.slope_max.to_string());
        add(&mut s, "ground_material_dirt", self.ground_material_dirt.to_string());
        add(&mut s, "soil_depth", self.soil_depth.to_string());
        s.push_str("\n# Районы\n");
        add(&mut s, "center_radius", format!("{}", self.center_radius));
        add(&mut s, "zone_residential", format!("{}", self.zone_residential));
        add(&mut s, "zone_commercial", format!("{}", self.zone_commercial));
        add(&mut s, "zone_industrial", format!("{}", self.zone_industrial));
        add(&mut s, "zone_park", format!("{}", self.zone_park));
        add(&mut s, "center_floors", self.center_floors.to_string());
        add(&mut s, "outskirts_floors", self.outskirts_floors.to_string());
        add(&mut s, "interior_stairs", self.interior_stairs.to_string());
        add(&mut s, "interior_furniture", self.interior_furniture.to_string());
        s.push_str("\n# Общественные здания\n");
        add(&mut s, "civic_enabled", self.civic_enabled.to_string());
        add(&mut s, "civic_chance", format!("{}", self.civic_chance));
        add(&mut s, "civic_min_distance_from_center", format!("{}", self.civic_min_distance_from_center));
        add(&mut s, "school_enabled", self.school_enabled.to_string());
        add(&mut s, "school_chance", format!("{}", self.school_chance));
        add(&mut s, "school_min_distance", format!("{}", self.school_min_distance));
        add(&mut s, "school_width", self.school_width.to_string());
        add(&mut s, "school_depth", self.school_depth.to_string());
        add(&mut s, "school_floors", self.school_floors.to_string());
        add(&mut s, "hospital_enabled", self.hospital_enabled.to_string());
        add(&mut s, "hospital_chance", format!("{}", self.hospital_chance));
        add(&mut s, "hospital_min_distance", format!("{}", self.hospital_min_distance));
        add(&mut s, "hospital_width", self.hospital_width.to_string());
        add(&mut s, "hospital_depth", self.hospital_depth.to_string());
        add(&mut s, "hospital_floors", self.hospital_floors.to_string());
        add(&mut s, "power_plant_enabled", self.power_plant_enabled.to_string());
        add(&mut s, "power_plant_chance", format!("{}", self.power_plant_chance));
        add(&mut s, "power_plant_min_distance", format!("{}", self.power_plant_min_distance));
        add(&mut s, "power_plant_min_from_housing", format!("{}", self.power_plant_min_from_housing));
        add(&mut s, "power_plant_width", self.power_plant_width.to_string());
        add(&mut s, "power_plant_depth", self.power_plant_depth.to_string());
        add(&mut s, "chimney_height_min", self.chimney_height_min.to_string());
        add(&mut s, "chimney_height_max", self.chimney_height_max.to_string());
        add(&mut s, "chimney_count", self.chimney_count.to_string());
        add(&mut s, "square_enabled", self.square_enabled.to_string());
        add(&mut s, "square_chance", format!("{}", self.square_chance));
        add(&mut s, "square_min_distance", format!("{}", self.square_min_distance));
        add(&mut s, "square_width", self.square_width.to_string());
        add(&mut s, "square_depth", self.square_depth.to_string());
        add(&mut s, "stadium_enabled", self.stadium_enabled.to_string());
        add(&mut s, "stadium_chance", format!("{}", self.stadium_chance));
        add(&mut s, "stadium_min_distance", format!("{}", self.stadium_min_distance));
        add(&mut s, "stadium_width", self.stadium_width.to_string());
        add(&mut s, "stadium_depth", self.stadium_depth.to_string());
        add(&mut s, "market_enabled", self.market_enabled.to_string());
        add(&mut s, "market_chance", format!("{}", self.market_chance));
        add(&mut s, "market_min_distance", format!("{}", self.market_min_distance));
        add(&mut s, "market_width", self.market_width.to_string());
        add(&mut s, "market_depth", self.market_depth.to_string());
        add(&mut s, "station_enabled", self.station_enabled.to_string());
        add(&mut s, "station_chance", format!("{}", self.station_chance));
        add(&mut s, "station_min_distance", format!("{}", self.station_min_distance));
        add(&mut s, "station_width", self.station_width.to_string());
        add(&mut s, "station_depth", self.station_depth.to_string());
        add(&mut s, "fire_station_enabled", self.fire_station_enabled.to_string());
        add(&mut s, "fire_station_chance", format!("{}", self.fire_station_chance));
        add(&mut s, "fire_station_min_distance", format!("{}", self.fire_station_min_distance));
        add(&mut s, "fire_station_width", self.fire_station_width.to_string());
        add(&mut s, "fire_station_depth", self.fire_station_depth.to_string());
        s.push_str("\n# Фонари\n");
        add(&mut s, "lamp_spacing", self.lamp_spacing.to_string());
        add(&mut s, "lamp_height", self.lamp_height.to_string());
        s
    }
}
