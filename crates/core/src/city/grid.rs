//! Сетка города: кварталы, улицы, главные улицы, магистрали.
//!
//! Всё здесь — чистые функции от координат и `CityConfig`. Обращения к
//! конкретным кварталам нет: колонка сама знает, улица это или квартал,
//! и какой у улицы класс. Это ключ к бесшовным стыкам чанков.
//!
//! Линия улицы по оси идёт ПОСЛЕ квартала: в пределах шага `STEP` блоки
//! `0..block_size` — квартал, `block_size..STEP` — улица. Номер линии
//! для оси X — `wx.div_euclid(STEP)`, для оси Z — `wz.div_euclid(STEP)`.

use super::config::CityConfig;
use crate::blocks::*;

/// Шаг сетки: квартал + улица.
#[inline]
pub fn step(cfg: &CityConfig) -> i32 {
    cfg.block_size + cfg.street_width
}

/// Номер квартала и локальная координата по мировой координате.
///
/// Используется `div_euclid`/`rem_euclid`, поэтому отрицательные значения
/// обрабатываются так же, как положительные.
#[inline]
pub fn quarter_at(w: i32, cfg: &CityConfig) -> (i32, i32) {
    let st = step(cfg).max(1);
    (w.div_euclid(st), w.rem_euclid(st))
}

/// Центр квартала `q` по одной оси.
#[inline]
pub fn quarter_center(q: i32, cfg: &CityConfig) -> i32 {
    q * step(cfg) + cfg.block_size / 2
}

/// Является ли колонка улицей (включая главные и магистрали).
#[inline]
pub fn is_street(wx: i32, wz: i32, cfg: &CityConfig) -> bool {
    let st = step(cfg).max(1);
    let mx = wx.rem_euclid(st);
    let mz = wz.rem_euclid(st);
    mx >= cfg.block_size || mz >= cfg.block_size
}

/// Является ли линия с номером `line` (по одной оси) главной улицей.
pub fn is_main_line(line: i32, cfg: &CityConfig) -> bool {
    cfg.main_street_every > 0 && line.rem_euclid(cfg.main_street_every) == 0
}

/// Является ли линия с номером `line` (по одной оси) магистралью.
pub fn is_highway_line(line: i32, cfg: &CityConfig) -> bool {
    line.rem_euclid(HIGHWAY_EVERY) == 0
}

/// Через сколько линий сетки идёт магистраль.
pub const HIGHWAY_EVERY: i32 = 12;

/// Класс улицы, проходящей по оси `axis` (0 — X, 1 — Z) на линии `line`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StreetClass {
    Local,
    Main,
    Highway,
}

pub fn line_class(line: i32, cfg: &CityConfig) -> StreetClass {
    if is_highway_line(line, cfg) {
        StreetClass::Highway
    } else if is_main_line(line, cfg) {
        StreetClass::Main
    } else {
        StreetClass::Local
    }
}

/// Ширина проезжей части улицы данной линии.
pub fn line_width(line: i32, cfg: &CityConfig) -> i32 {
    match line_class(line, cfg) {
        StreetClass::Highway => cfg.highway_right_of_way.max(cfg.main_street_width),
        StreetClass::Main => cfg.main_street_width,
        StreetClass::Local => cfg.street_width,
    }
}

/// Ширина проезжей части линии по оси: улица центрирована в полосе
/// `block_size..STEP`.
pub fn road_span(line: i32, cfg: &CityConfig) -> (i32, i32) {
    let st = step(cfg);
    let w = cfg.block_size;
    let stw = line_width(line, cfg).min(st - w).max(1);
    let center = w + (st - w) / 2;
    (center - stw / 2, center + stw / 2)
}

/// Тип покрытия колонки (для основания и разметки).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Surface {
    /// Проезжая часть обычной улицы.
    Road,
    /// Тротуар у края проезжей части.
    Sidewalk,
    /// Проезжая часть главной улицы или магистрали.
    MainRoad,
    /// Внутри квартала.
    Quarter,
}

/// Классифицировать колонку.
pub fn surface_at(wx: i32, wz: i32, cfg: &CityConfig) -> Surface {
    let st = step(cfg).max(1);
    let mx = wx.rem_euclid(st);
    let mz = wz.rem_euclid(st);
    let in_x_street = mx >= cfg.block_size;
    let in_z_street = mz >= cfg.block_size;
    if !in_x_street && !in_z_street {
        return Surface::Quarter;
    }
    let lx = wx.div_euclid(st);
    let lz = wz.div_euclid(st);
    // На перекрёстке класс определяется более важной из двух линий.
    let class_x = line_class(lx, cfg);
    let class_z = line_class(lz, cfg);
    let both = in_x_street && in_z_street;
    if both {
        if class_x == StreetClass::Highway || class_z == StreetClass::Highway {
            return Surface::MainRoad;
        }
        if class_x == StreetClass::Main || class_z == StreetClass::Main {
            return Surface::MainRoad;
        }
        return Surface::Road;
    }
    let (line, along) = if in_x_street { (lx, mx) } else { (lz, mz) };
    let class = line_class(line, cfg);
    let (a, b) = road_span(line, cfg);
    let local = along;
    if local >= a && local <= b {
        match class {
            StreetClass::Local => Surface::Road,
            _ => Surface::MainRoad,
        }
    } else {
        Surface::Sidewalk
    }
}

/// Блок покрытия земли для класса улицы.
pub fn surface_block(s: Surface) -> BlockId {
    match s {
        Surface::Road | Surface::MainRoad => COBBLE,
        Surface::Sidewalk | Surface::Quarter => STONE,
    }
}
