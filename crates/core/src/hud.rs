//! Сборка 2D-геометрии интерфейса: крестик, хотбар, кнопки.
//! Формат вершины: x, y (пиксели), u, v (атлас 0..1), r, g, b, a

pub const FLOATS: usize = 8;

#[derive(Clone, Copy, PartialEq)]
pub enum Align {
    Left,
    Center,
    Right,
}

pub struct Ui {
    pub w: f32,
    pub h: f32,
    pub scale: f32,
    pub verts: Vec<f32>,

}

#[inline]
fn ui_col(c: u32, a: f32) -> [f32; 4] {
    [
        ((c >> 16) & 0xFF) as f32 / 255.0,
        ((c >> 8) & 0xFF) as f32 / 255.0,
        (c & 0xFF) as f32 / 255.0,
        a,
    ]
}

impl Ui {
    pub fn new(w: f32, h: f32) -> Ui {
        let scale = (h / 640.0).clamp(0.7, 2.2);
        Ui { w, h, scale, verts: Vec::with_capacity(4096) }
    }

    pub fn clear(&mut self) {
        self.verts.clear();
    }

    pub fn s(&self, v: f32) -> f32 {
        v * self.scale
    }

    /// Прямоугольник с цветом
    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, col: [f32; 4]) {
        self.rect_uv(x, y, w, h, [0.0, 0.0, 0.0, 0.0], col);
    }

    /// Прямоугольник с текстурой
    pub fn rect_uv(&mut self, x: f32, y: f32, w: f32, h: f32, uv: [f32; 4], col: [f32; 4]) {
        let (x0, y0, x1, y1) = (x, y, x + w, y + h);
        let quad = [
            (x0, y0, uv[0], uv[1]),
            (x1, y0, uv[2], uv[1]),
            (x1, y1, uv[2], uv[3]),
            (x0, y0, uv[0], uv[1]),
            (x1, y1, uv[2], uv[3]),
            (x0, y1, uv[0], uv[3]),
        ];
        for (px, py, u, v) in quad {
            self.verts.push(px);
            self.verts.push(py);
            self.verts.push(u);
            self.verts.push(v);
            self.verts.push(col[0]);
            self.verts.push(col[1]);
            self.verts.push(col[2]);
            self.verts.push(col[3]);
        }
    }

    /// Рамка
    pub fn frame(&mut self, x: f32, y: f32, w: f32, h: f32, t: f32, col: [f32; 4]) {
        self.rect(x, y, w, t, col);
        self.rect(x, y + h - t, w, t, col);
        self.rect(x, y, t, h, col);
        self.rect(x + w - t, y, t, h, col);
    }

    /// Круг (приближённый многоугольник)
    pub fn circle(&mut self, cx: f32, cy: f32, r: f32, col: [f32; 4], segs: usize) {
        for i in 0..segs {
            let a0 = i as f32 / segs as f32 * std::f32::consts::TAU;
            let a1 = (i + 1) as f32 / segs as f32 * std::f32::consts::TAU;
            let p0 = (cx + r * a0.cos(), cy + r * a0.sin());
            let p1 = (cx + r * a1.cos(), cy + r * a1.sin());
            for (px, py) in [(cx, cy), p0, p1] {
                self.verts.push(px);
                self.verts.push(py);
                self.verts.push(0.0);
                self.verts.push(0.0);
                self.verts.push(col[0]);
                self.verts.push(col[1]);
                self.verts.push(col[2]);
                self.verts.push(col[3]);
            }
        }
    }

    pub fn ring(&mut self, cx: f32, cy: f32, r: f32, thick: f32, col: [f32; 4], segs: usize) {
        for i in 0..segs {
            let a0 = i as f32 / segs as f32 * std::f32::consts::TAU;
            let a1 = (i + 1) as f32 / segs as f32 * std::f32::consts::TAU;
            let (c0, s0) = a0.sin_cos();
            let (c1, s1) = a1.sin_cos();
            let inner = r - thick;
            let quad = [
                (cx + c0 * inner, cy + s0 * inner),
                (cx + c0 * r, cy + s0 * r),
                (cx + c1 * r, cy + s1 * r),
                (cx + c0 * inner, cy + s0 * inner),
                (cx + c1 * r, cy + s1 * r),
                (cx + c1 * inner, cy + s1 * inner),
            ];
            for (px, py) in quad {
                self.verts.push(px);
                self.verts.push(py);
                self.verts.push(0.0);
                self.verts.push(0.0);
                self.verts.push(col[0]);
                self.verts.push(col[1]);
                self.verts.push(col[2]);
                self.verts.push(col[3]);
            }
        }
    }

    /// Иконка блока из атласа
    pub fn tile(&mut self, x: f32, y: f32, size: f32, uv: [f32; 4], col: [f32; 4]) {
        self.rect_uv(x, y, size, size, uv, col);
    }

    pub fn tint(c: u32, a: f32) -> [f32; 4] {
        ui_col(c, a)
    }
}

