//! Софтверный рендер: растеризация треугольников с текстурой, светом и туманом.
//! Нужен, чтобы проверять картинку без телефона/OpenGL.

use crate::math::V3;
use crate::texgen::ATLAS;

pub const NEAR: f32 = 0.05;

pub struct Raster {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u8>, // RGB8
    pub z: Vec<f32>,
    /// Проход прозрачных блоков: не пишем глубину и смешиваем цвет
    pub alpha_pass: bool,
    pub sky: V3,
    pub fog_near: f32,
    pub fog_far: f32,
}

impl Raster {
    pub fn new(w: usize, h: usize) -> Raster {
        Raster {
            w,
            h,
            px: vec![0; w * h * 3],
            z: vec![f32::INFINITY; w * h],
            alpha_pass: false,
            sky: V3::new(0.53, 0.79, 0.92),
            fog_near: 44.0,
            fog_far: 104.0,
        }
    }

    pub fn clear(&mut self) {
        let s = self.sky;
        let (r, g, b) = ((s.x * 255.0) as u8, (s.y * 255.0) as u8, (s.z * 255.0) as u8);
        // Заливаем одну строку за раз: раньше на каждый пиксель приходилось
        // три отдельные записи в кучу (rgb), это заметно било по FPS.
        let mut row = vec![0u8; self.w * 3];
        for px in row.chunks_exact_mut(3) {
            px[0] = r;
            px[1] = g;
            px[2] = b;
        }
        for y in 0..self.h {
            let o = y * self.w * 3;
            self.px[o..o + row.len()].copy_from_slice(&row);
        }
        self.z.fill(f32::INFINITY);
    }

    pub fn write_ppm(&self, path: &std::path::Path) -> std::io::Result<()> {
        let mut out = format!("P6\n{} {}\n255\n", self.w, self.h).into_bytes();
        out.extend_from_slice(&self.px);
        std::fs::write(path, out)
    }

    /// Нарисовать прямоугольник-«спрайт» из экранных координат.
    ///
    /// Нужен для сущностей: человечек, машина или танк — это не воксельная
    /// геометрия, а плоская картинка, повёрнутая к камере (билборд). Так
    /// делают все воксельные игры, и это в десятки раз дешевле, чем собирать
    /// настоящую модель из кубов.
    ///
    /// `depth` — расстояние до спрайта: по нему спрайт перекрывается стенами
    /// и растворяется в тумане.
    #[allow(clippy::too_many_arguments)]
    pub fn sprite(
        &mut self,
        sx: f32,
        sy: f32,
        hw: f32,
        hh: f32,
        color: V3,
        depth: f32,
        outline: Option<V3>,
    ) {
        self.sprite_uv(sx, sy, hw, hh, color, depth, outline, None);
    }

    /// То же, что `sprite`, но с картинкой из атласа (тайл `tile`).
    ///
    /// Раньше человечек и машина были просто цветными прямоугольниками,
    /// и «текстура» ходячих людей выглядела как цветной блок. Теперь
    /// каждый спрайт выбирает тайл атласа по пикселям; фон тайла —
    /// альфа 0, он пропускается.
    #[allow(clippy::too_many_arguments)]
    pub fn sprite_uv(
        &mut self,
        sx: f32,
        sy: f32,
        hw: f32,
        hh: f32,
        color: V3,
        depth: f32,
        outline: Option<V3>,
        tile: Option<u8>,
    ) {
        if depth <= 0.05 {
            return;
        }
        let x0 = (sx - hw).floor().max(0.0) as usize;
        let x1 = ((sx + hw).ceil() as i64).clamp(0, self.w as i64) as usize;
        let y0 = (sy - hh).floor().max(0.0) as usize;
        let y1 = ((sy + hh).ceil() as i64).clamp(0, self.h as i64) as usize;
        // Туман: дальше fog_far спрайт полностью растворяется в небе.
        let fog = ((depth - self.fog_near) / (self.fog_far - self.fog_near)).clamp(0.0, 1.0);
        let mix = |c: f32, s: f32| c * (1.0 - fog) + s * fog;
        let mut col = [
            mix(color.x, self.sky.x),
            mix(color.y, self.sky.y),
            mix(color.z, self.sky.z),
        ];
        // Контур: тёмная рамка в один пиксель делает спрайт читаемым на фоне
        // такого же по цвету блока.
        let edge = if let Some(o) = outline {
            [
                mix(o.x, self.sky.x),
                mix(o.y, self.sky.y),
                mix(o.z, self.sky.z),
            ]
        } else {
            col
        };
        let atlas = tile.map(|t| (crate::texgen::build_atlas(), t));
        let tex = atlas.as_ref().map(|(buf, t)| (buf, crate::texgen::tile_uv(*t)));
        for y in y0..y1 {
            for x in x0..x1 {
                let i = y * self.w + x;
                if self.z[i] <= depth {
                    continue;
                }
                let border = x == x0 || y == y0 || x + 1 == x1 || y + 1 == y1;
                if !border {
                    if let Some((buf, uv)) = &tex {
                        let u = (x - x0) as f32 / (x1 - x0).max(1) as f32;
                        let v = (y - y0) as f32 / (y1 - y0).max(1) as f32;
                        let tu = uv[0] + (uv[2] - uv[0]) * u;
                        let tv = uv[1] + (uv[3] - uv[1]) * v;
                        let tx = (tu * crate::texgen::ATLAS as f32)
                            .clamp(0.0, crate::texgen::ATLAS as f32 - 1.0) as usize;
                        let ty = (tv * crate::texgen::ATLAS as f32)
                            .clamp(0.0, crate::texgen::ATLAS as f32 - 1.0) as usize;
                        let ti = (ty * crate::texgen::ATLAS + tx) * 4;
                        if buf[ti + 3] < 8 {
                            continue;
                        }
                        let fog = ((depth - self.fog_near) / (self.fog_far - self.fog_near))
                            .clamp(0.0, 1.0);
                        let p = i * 3;
                        self.px[p] = (buf[ti] as f32 * (1.0 - fog)
                            + self.sky.x * 255.0 * fog)
                            .clamp(0.0, 255.0) as u8;
                        self.px[p + 1] = (buf[ti + 1] as f32 * (1.0 - fog)
                            + self.sky.y * 255.0 * fog)
                            .clamp(0.0, 255.0) as u8;
                        self.px[p + 2] = (buf[ti + 2] as f32 * (1.0 - fog)
                            + self.sky.z * 255.0 * fog)
                            .clamp(0.0, 255.0) as u8;
                        continue;
                    }
                }
                let c = if border { &edge } else { &mut col };
                let p = i * 3;
                self.px[p] = (c[0].clamp(0.0, 1.0) * 255.0) as u8;
                self.px[p + 1] = (c[1].clamp(0.0, 1.0) * 255.0) as u8;
                self.px[p + 2] = (c[2].clamp(0.0, 1.0) * 255.0) as u8;
            }
        }
    }

    /// Нарисовать треугольник: v — clip-space (x, y, w), uv, свет (shade, sky, emit)
    pub fn tri(
        &mut self,
        v: [[f32; 3]; 3],
        uv: [[f32; 2]; 3],
        light: [[f32; 3]; 3],
        tex: &[u8],
        tint: V3,
    ) {
        // Клиппинг по ближней плоскости в clip-пространстве (w > NEAR).
        // Фиксированный буфер: раньше на каждый треугольник выделялся Vec,
        // а их сотни тысяч за кадр.
        let mut poly = [([0f32; 3], [0f32; 2], [0f32; 3]); 4];
        let mut pn = 0usize;
        for i in 0..3 {
            let a = (v[i], uv[i], light[i]);
            let b = (v[(i + 1) % 3], uv[(i + 1) % 3], light[(i + 1) % 3]);
            let ina = a.0[2] > NEAR;
            let inb = b.0[2] > NEAR;
            if ina && pn < 4 {
                poly[pn] = a;
                pn += 1;
            }
            if ina != inb && pn < 4 {
                let t = (NEAR - a.0[2]) / (b.0[2] - a.0[2]);
                let p = [
                    a.0[0] + (b.0[0] - a.0[0]) * t,
                    a.0[1] + (b.0[1] - a.0[1]) * t,
                    NEAR,
                ];
                let u = [a.1[0] + (b.1[0] - a.1[0]) * t, a.1[1] + (b.1[1] - a.1[1]) * t];
                let l = [
                    a.2[0] + (b.2[0] - a.2[0]) * t,
                    a.2[1] + (b.2[1] - a.2[1]) * t,
                    a.2[2] + (b.2[2] - a.2[2]) * t,
                ];
                poly[pn] = (p, u, l);
                pn += 1;
            }
        }
        if pn < 3 {
            return;
        }

        let (sw, sh) = (self.w as f32, self.h as f32);
        let to_screen = move |p: &[f32; 3]| -> (f32, f32, f32) {
            let inv = 1.0 / p[2];
            let sx = (p[0] * inv * 0.5 + 0.5) * sw;
            let sy = (1.0 - (p[1] * inv * 0.5 + 0.5)) * sh;
            (sx, sy, p[2])
        };

        for k in 1..(pn - 1) {
            let a = poly[0];
            let b = poly[k];
            let c = poly[k + 1];
            let (ax, ay, aw) = to_screen(&a.0);
            let (bx, by, bw) = to_screen(&b.0);
            let (cx, cy, cw) = to_screen(&c.0);
            self.raster(
                (ax, ay, aw, a.1, a.2),
                (bx, by, bw, b.1, b.2),
                (cx, cy, cw, c.1, c.2),
                tex,
                tint,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn raster(
        &mut self,
        a: (f32, f32, f32, [f32; 2], [f32; 3]),
        b: (f32, f32, f32, [f32; 2], [f32; 3]),
        c: (f32, f32, f32, [f32; 2], [f32; 3]),
        tex: &[u8],
        tint: V3,
    ) {
        let minx = a.0.min(b.0).min(c.0).floor().max(0.0) as usize;
        let maxx = (a.0.max(b.0).max(c.0).ceil() as i64).clamp(0, self.w as i64 - 1) as usize;
        let miny = a.1.min(b.1).min(c.1).floor().max(0.0) as usize;
        let maxy = (a.1.max(b.1).max(c.1).ceil() as i64).clamp(0, self.h as i64 - 1) as usize;
        if minx > maxx || miny > maxy {
            return;
        }

        let denom = (b.1 - c.1) * (a.0 - c.0) + (c.0 - b.0) * (a.1 - c.1);
        if denom.abs() < 1e-8 {
            return;
        }
        let inv_den = 1.0 / denom;

        // Обратные w для перспективно-корректной интерполяции
        let ia = 1.0 / a.2;
        let ib = 1.0 / b.2;
        let ic = 1.0 / c.2;

        let mut any = false;
        for y in miny..=maxy {
            let py = y as f32 + 0.5;
            for x in minx..=maxx {
                let px = x as f32 + 0.5;
                let w0 = ((b.1 - c.1) * (px - c.0) + (c.0 - b.0) * (py - c.1)) * inv_den;
                let w1 = ((c.1 - a.1) * (px - c.0) + (a.0 - c.0) * (py - c.1)) * inv_den;
                let w2 = 1.0 - w0 - w1;
                if w0 < -0.0001 || w1 < -0.0001 || w2 < -0.0001 {
                    continue;
                }
                let iw = w0 * ia + w1 * ib + w2 * ic;
                if iw <= 0.0 {
                    continue;
                }
                let depth = 1.0 / iw;
                // Глубина проверяется раньше выборки текстуры: закрытые
                // пиксели не тратят на себя ни UV, ни чтение атласа.
                let idx = y * self.w + x;
                if !self.alpha_pass && depth >= self.z[idx] {
                    continue;
                }
                let u = (w0 * a.3[0] * ia + w1 * b.3[0] * ib + w2 * c.3[0] * ic) * depth;
                let vv = (w0 * a.3[1] * ia + w1 * b.3[1] * ib + w2 * c.3[1] * ic) * depth;
                let sh = (w0 * a.4[0] * ia + w1 * b.4[0] * ib + w2 * c.4[0] * ic) * depth;
                let sk = (w0 * a.4[1] * ia + w1 * b.4[1] * ib + w2 * c.4[1] * ic) * depth;
                let em = (w0 * a.4[2] * ia + w1 * b.4[2] * ib + w2 * c.4[2] * ic) * depth;

                let tx = ((u * ATLAS as f32) as usize).min(ATLAS - 1);
                let ty = ((vv * ATLAS as f32) as usize).min(ATLAS - 1);
                let ti = (ty * ATLAS + tx) * 4;
                let alpha = tex[ti + 3] as f32 / 255.0;
                if alpha < 0.04 {
                    continue;
                }

                let light_k = sh * sk;
                let src_a = if self.alpha_pass { alpha * 0.75 } else { 1.0 };
                let mut r = tex[ti] as f32 / 255.0 * tint.x * light_k + em;
                let mut g = tex[ti + 1] as f32 / 255.0 * tint.y * light_k + em;
                let mut bl = tex[ti + 2] as f32 / 255.0 * tint.z * light_k + em;

                let fog = ((depth - self.fog_near) / (self.fog_far - self.fog_near)).clamp(0.0, 1.0);
                r += (self.sky.x - r) * fog;
                g += (self.sky.y - g) * fog;
                bl += (self.sky.z - bl) * fog;

                if !self.alpha_pass {
                    self.z[idx] = depth;
                }
                let o = idx * 3;
                let (cr, cg, cb) = (self.px[o] as f32 / 255.0, self.px[o + 1] as f32 / 255.0, self.px[o + 2] as f32 / 255.0);
                self.px[o] = ((cr + (r.clamp(0.0, 1.0) - cr) * src_a) * 255.0) as u8;
                self.px[o + 1] = ((cg + (g.clamp(0.0, 1.0) - cg) * src_a) * 255.0) as u8;
                self.px[o + 2] = ((cb + (bl.clamp(0.0, 1.0) - cb) * src_a) * 255.0) as u8;
                any = true;
            }
        }
        let _ = any;
    }
}
