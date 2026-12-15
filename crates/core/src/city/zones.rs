//! Выбор зоны квартала.
//!
//! Зона — это жилая, коммерческая, промышленная или парк. Выбор
//! детерминирован от (qx, qz, seed) и расстояния до центра города.
//! Центр — квартал (0, 0).

use super::config::CityConfig;
use super::terrain::hash2f;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    Residential,
    Commercial,
    Industrial,
    Park,
}

impl Zone {
    pub fn name(self) -> &'static str {
        match self {
            Zone::Residential => "жилая",
            Zone::Commercial => "коммерческая",
            Zone::Industrial => "промышленная",
            Zone::Park => "парк",
        }
    }
}

/// Расстояние от квартала до центра, в кварталах. Все вычисления в f64 —
/// никаких `i32 * i32`, иначе на дальних координатах переполнение.
pub fn distance_to_center(qx: i32, qz: i32) -> f64 {
    let x = qx as f64;
    let z = qz as f64;
    (x * x + z * z).sqrt()
}

/// Выбрать зону квартала.
pub fn zone_at(qx: i32, qz: i32, seed: u32, cfg: &CityConfig) -> Zone {
    let d = distance_to_center(qx, qz);
    let r = hash2f(qx, qz, seed ^ 0x20E5_u32);
    let mut w_res = cfg.zone_residential;
    let mut w_com = cfg.zone_commercial;
    let mut w_ind = cfg.zone_industrial;
    let mut w_park = cfg.zone_park;
    // В центре больше коммерции, на окраинах — промышленности и парков.
    let c = (cfg.center_radius.max(1.0)) as f64;
    if d < c {
        w_com *= 2.0f32;
        w_ind *= 0.4f32;
    } else if d > c * 2.0 {
        w_ind *= 2.0f32;
        w_park *= 1.5f32;
        w_com *= 0.6f32;
    }
    let total = w_res + w_com + w_ind + w_park;
    if total <= 0.0 {
        return Zone::Residential;
    }
    let t = (r as f32) * total;
    if t < w_res {
        Zone::Residential
    } else if t < w_res + w_com {
        Zone::Commercial
    } else if t < w_res + w_com + w_ind {
        Zone::Industrial
    } else {
        Zone::Park
    }
}

/// Жилая ли зона — нужно для правила «ТЭЦ не ближе к жилью».
pub fn is_housing_zone(z: Zone) -> bool {
    matches!(z, Zone::Residential)
}

/// Проверка: есть ли жилая зона среди соседних кварталов (радиус `r`
/// кварталов). Нужна ТЭЦ.
pub fn housing_nearby(qx: i32, qz: i32, radius: i32, seed: u32, cfg: &CityConfig) -> bool {
    let r = radius.max(1);
    for dz in -r..=r {
        for dx in -r..=r {
            if is_housing_zone(zone_at(qx + dx, qz + dz, seed, cfg)) {
                return true;
            }
        }
    }
    false
}
