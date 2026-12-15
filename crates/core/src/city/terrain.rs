//! Рельеф города: высота земли, вода, берега, склоны.
//!
//! Высота считается от шума (несколько октав value-noise на f64), затем
//! сглаживается ограничением уклона. Ограничение — это «оползание»: если
//! соседняя колонка выше больше чем на `slope_max`, высота подрезается.
//! Проводится несколько проходов, поэтому перепад между соседними
//! колонками нигде не превышает `slope_max` (по умолчанию 1 блок на 2
//! блока по горизонтали).
//!
//! Вода: всё, что ниже `sea_level`, заливается WATER до уровня моря,
//! береговая полоса — SAND. Крутые склоны (перепад выше `slope_rock`)
//! получают камень вместо земли.

use super::config::CityConfig;
use super::grid;
use crate::blocks::*;

/// Шум в диапазоне 0..1 на f64. Побитовый хеш, зависящий только от целых
/// координат и сида — детерминирован и не зависит от порядка вызовов.
pub fn hash2f(x: i32, z: i32, seed: u32) -> f64 {
    let mut h = (x as i64 as u64)
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add((z as i64 as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F))
        .wrapping_add((seed as u64).wrapping_mul(0x1656_67B1_9E37_79F9));
    h ^= h >> 29;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 32;
    h = h.wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^= h >> 29;
    (h >> 11) as f64 / ((1u64 << 53) as f64)
}

/// Гладкий value-noise на f64.
pub fn value_noise(x: f64, z: f64, seed: u32) -> f64 {
    let x0 = x.floor();
    let z0 = z.floor();
    let fx = x - x0;
    let fz = z - z0;
    let sx = fx * fx * (3.0 - 2.0 * fx);
    let sz = fz * fz * (3.0 - 2.0 * fz);
    let ix = x0 as i64 as i32;
    let iz = z0 as i64 as i32;
    let a = hash2f(ix, iz, seed);
    let b = hash2f(ix.wrapping_add(1), iz, seed);
    let c = hash2f(ix, iz.wrapping_add(1), seed);
    let d = hash2f(ix.wrapping_add(1), iz.wrapping_add(1), seed);
    let ab = a + (b - a) * sx;
    let cd = c + (d - c) * sx;
    ab + (cd - ab) * sz
}

/// Фрактальный шум 0..1.
pub fn fbm(mut x: f64, mut z: f64, seed: u32, octaves: u32) -> f64 {
    let mut sum = 0.0;
    let mut amp = 0.5;
    let mut norm = 0.0;
    for i in 0..octaves {
        sum += value_noise(x, z, seed.wrapping_add(i.wrapping_mul(7919))) * amp;
        norm += amp;
        amp *= 0.5;
        x *= 2.0;
        z *= 2.0;
    }
    sum / norm
}

/// «Сырая» высота рельефа без ограничения уклона и океанской поправки.
#[inline]
fn raw_height(wx: i32, wz: i32, seed: u32, cfg: &CityConfig) -> f64 {
    let scale = cfg.height_scale.max(4.0) as f64;
    let base = fbm(wx as f64 / scale, wz as f64 / scale, seed, 4);
    let hills = fbm(wx as f64 / (scale * 0.25), wz as f64 / (scale * 0.25), seed ^ 0xBEEF_u32, 3);
    let control = fbm(wx as f64 / (scale * 1.7), wz as f64 / (scale * 1.7), seed ^ 0x1357_u32, 2);
    let span = (cfg.height_max - cfg.height_min).max(1) as f64;
    let n = (0.72 * base + 0.28 * hills).clamp(0.0, 1.0);
    let v = cfg.height_min as f64 + n * span;
    // Океан: там, где контрольный шум ниже порога, дно опускается под
    // уровень моря. Порог тем выше, чем больше `water_fraction`.
    let wf = cfg.water_fraction.clamp(0.0, 1.0) as f64;
    let threshold = 1.0 - wf * 0.45;
    let sea = cfg.sea_level as f64;
    if control < threshold {
        let k = ((threshold - control) / 0.28).clamp(0.0, 1.0);
        let floor = cfg.height_min as f64 - 6.0;
        let sunk = sea + (floor - sea) * k;
        v.min(sunk)
    } else {
        v
    }
}

/// Высота земли в точке (wx, wz) с учётом ограничения уклона.
///
/// Возвращает высоту верхнего твёрдого блока (не воды). Если точка под
/// водой, вода стоит до `cfg.sea_level`.
pub fn ground_height(wx: i32, wz: i32, seed: u32, cfg: &CityConfig) -> i32 {
    let smax = cfg.slope_max.max(1);
    let mut h = raw_height(wx, wz, seed, cfg).round() as i32;
    // Ограничение уклона: несколько проходов «оползания» по окрестности.
    // Без этого соседние колонки могли бы отличаться на 10+ блоков.
    for _ in 0..4 {
        let mut changed = false;
        let c = raw_height(wx, wz, seed, cfg).round() as i32;
        let mut candidate = c;
        for (dx, dz) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
            let n = raw_height(wx + dx, wz + dz, seed, cfg).round() as i32;
            let lim = n + smax;
            if candidate > lim {
                candidate = lim;
                changed = true;
            }
            let lim2 = n - smax;
            if candidate < lim2 {
                candidate = lim2;
                changed = true;
            }
        }
        if candidate != h {
            h = candidate;
            changed = true;
        }
        if !changed {
            break;
        }
    }
    h.clamp(cfg.height_min - 8, cfg.height_max + 2)
}

/// Класс земли на колонке: что лежит на поверхности.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SurfaceKind {
    /// Трава (обычная земля).
    Grass,
    /// Песок (берег или дно у воды).
    Sand,
    /// Камень (крутой склон, гора).
    Stone,
}

/// Какая поверхность должна быть на колонке высотой `h`.
pub fn surface_kind(h: i32, cfg: &CityConfig) -> SurfaceKind {
    if h <= cfg.sea_level + 1 {
        SurfaceKind::Sand
    } else if !cfg.ground_material_dirt {
        SurfaceKind::Stone
    } else {
        SurfaceKind::Grass
    }
}

/// Крутой ли здесь склон (по перепаду с соседями).
pub fn is_rock_slope(wx: i32, wz: i32, h: i32, seed: u32, cfg: &CityConfig) -> bool {
    let mut max_diff = 0;
    for (dx, dz) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
        let n = ground_height(wx + dx, wz + dz, seed, cfg);
        max_diff = max_diff.max((h - n).abs());
    }
    max_diff > cfg.slope_rock
}

/// Наибольшая высота в окрестности квартала — для проверки «можно ли
/// строить на этой земле».
pub fn quarter_height(qx: i32, qz: i32, seed: u32, cfg: &CityConfig) -> i32 {
    ground_height(grid::quarter_center(qx, cfg), grid::quarter_center(qz, cfg), seed, cfg)
}
