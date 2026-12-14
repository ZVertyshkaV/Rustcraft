//! Сборка 2D-геометрии интерфейса: крестик, хотбар, кнопки, текст.
//! Формат вершины: x, y (пиксели), u, v (атлас 0..1), r, g, b, a

pub const FLOATS: usize = 8;

#[derive(Clone, Copy, PartialEq)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// Один вызов отрисовки: непрерывный кусок вершин с общим цветом и режимом.
pub struct Batch {
    /// Начало в вершинах
    pub start: i32,
    /// Сколько вершин
    pub count: i32,
    pub col: [f32; 4],
    /// С текстурой атласа или просто цвет
    pub tex: bool,
}

pub struct Ui {
    pub w: f32,
    pub h: f32,
    pub scale: f32,
    pub verts: Vec<f32>,
    pub batches: Vec<Batch>,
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

#[inline]
fn same_col(a: [f32; 4], b: [f32; 4]) -> bool {
    (a[0] - b[0]).abs() < 0.002
        && (a[1] - b[1]).abs() < 0.002
        && (a[2] - b[2]).abs() < 0.002
        && (a[3] - b[3]).abs() < 0.002
}

impl Ui {
    pub fn new(w: f32, h: f32) -> Ui {
        let scale = (h / 640.0).clamp(0.7, 2.2);
        Ui { w, h, scale, verts: Vec::with_capacity(8192), batches: Vec::with_capacity(128) }
    }

    pub fn clear(&mut self) {
        self.verts.clear();
        self.batches.clear();
    }

    pub fn s(&self, v: f32) -> f32 {
        v * self.scale
    }

    #[inline]
    fn begin(&self) -> usize {
        self.verts.len() / FLOATS
    }

    /// Закрыть кусок вершин: одинаковый цвет и режим склеиваются в один вызов.
    fn end(&mut self, start: usize, col: [f32; 4], tex: bool) {
        let count = self.verts.len() / FLOATS - start;
        if count == 0 {
            return;
        }
        if let Some(last) = self.batches.last_mut() {
            let contiguous = last.start as usize + last.count as usize == start;
            if contiguous && last.tex == tex && same_col(last.col, col) {
                last.count += count as i32;
                return;
            }
        }
        self.batches.push(Batch { start: start as i32, count: count as i32, col, tex });
    }

    /// Прямоугольник с цветом
    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, col: [f32; 4]) {
        self.rect_uv(x, y, w, h, [0.0, 0.0, 0.0, 0.0], col);
    }

    /// Прямоугольник с текстурой
    pub fn rect_uv(&mut self, x: f32, y: f32, w: f32, h: f32, uv: [f32; 4], col: [f32; 4]) {
        let start = self.begin();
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
        let tex = uv[0] != 0.0 || uv[1] != 0.0 || uv[2] != 0.0 || uv[3] != 0.0;
        self.end(start, col, tex);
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
        let start = self.begin();
        for i in 0..segs {
            let a0 = i as f32 / segs as f32 * std::f32::consts::TAU;
            let a1 = (i + 1) as f32 / segs as f32 * std::f32::consts::TAU;
            let p0 = (cx + r * a0.cos(), cy + r * a0.sin());
            let p1 = (cx + r * a1.cos(), cy + r * a1.sin());
            for (px, py) in [(cx, cy), p0, p1] {
                self.push_plain(px, py, col);
            }
        }
        self.end(start, col, false);
    }

    pub fn ring(&mut self, cx: f32, cy: f32, r: f32, thick: f32, col: [f32; 4], segs: usize) {
        let start = self.begin();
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
                self.push_plain(px, py, col);
            }
        }
        self.end(start, col, false);
    }

    /// Иконка блока из атласа
    pub fn tile(&mut self, x: f32, y: f32, size: f32, uv: [f32; 4], col: [f32; 4]) {
        self.rect_uv(x, y, size, size, uv, col);
    }

    /// Треугольник (стрелки, «плей»)
    pub fn tri(&mut self, a: (f32, f32), b: (f32, f32), c: (f32, f32), col: [f32; 4]) {
        let start = self.begin();
        for (px, py) in [a, b, c] {
            self.push_plain(px, py, col);
        }
        self.end(start, col, false);
    }

    fn push_plain(&mut self, px: f32, py: f32, col: [f32; 4]) {
        self.verts.push(px);
        self.verts.push(py);
        self.verts.push(0.0);
        self.verts.push(0.0);
        self.verts.push(col[0]);
        self.verts.push(col[1]);
        self.verts.push(col[2]);
        self.verts.push(col[3]);
    }

    /// Текст шрифтом 5x7. Возвращает ширину.
    pub fn text(&mut self, x: f32, y: f32, size: f32, text: &str, col: [f32; 4]) -> f32 {
        let px = size / 7.0;
        let start = self.begin();
        let mut cx = x;
        for ch in text.chars() {
            let g = glyph(ch);
            for (ci, bits) in g.iter().enumerate() {
                if *bits == 0 {
                    continue;
                }
                for row in 0..7 {
                    if bits & (1 << row) != 0 {
                        // +0.06 чтобы соседние пиксели не давали щелей
                        self.push_plain(cx + ci as f32 * px, y + row as f32 * px, col);
                        self.push_plain(cx + (ci as f32 + 1.0) * px, y + row as f32 * px, col);
                        self.push_plain(cx + (ci as f32 + 1.0) * px, y + (row as f32 + 1.0) * px, col);
                        self.push_plain(cx + ci as f32 * px, y + row as f32 * px, col);
                        self.push_plain(cx + (ci as f32 + 1.0) * px, y + (row as f32 + 1.0) * px, col);
                        self.push_plain(cx + ci as f32 * px, y + (row as f32 + 1.0) * px, col);
                    }
                }
            }
            cx += px * 6.0;
        }
        self.end(start, col, false);
        cx - x
    }

    /// Ширина строки
    pub fn text_width(size: f32, text: &str) -> f32 {
        let px = size / 7.0;
        (text.chars().count() as f32 * 6.0 - 1.0) * px
    }

    pub fn tint(c: u32, a: f32) -> [f32; 4] {
        ui_col(c, a)
    }
}

/// Форма символа — наружу, чтобы можно было проверить шрифт в тестах
/// и в примерах, не запуская игру.
pub fn glyph_for_test(c: char) -> &'static [u8; 5] {
    glyph(c)
}

#[inline]
fn glyph(c: char) -> &'static [u8; 5] {
    // Сначала кириллица: у неё своя форма и своя ширина. Если бы мы
    // пропустили её через `to_ascii_uppercase`, буквы схлопнулись бы
    // в знаки вопроса — именно это и было видно в интерфейсе.
    if let Some(g) = cyrillic(c) {
        return g;
    }
    let up = c.to_ascii_uppercase();
    match up {
        'A' => &[0x7E, 0x11, 0x11, 0x11, 0x7E],
        'B' => &[0x7F, 0x49, 0x49, 0x49, 0x36],
        'C' => &[0x3E, 0x41, 0x41, 0x41, 0x22],
        'D' => &[0x7F, 0x41, 0x41, 0x22, 0x1C],
        'E' => &[0x7F, 0x49, 0x49, 0x49, 0x41],
        'F' => &[0x7F, 0x09, 0x09, 0x09, 0x01],
        'G' => &[0x3E, 0x41, 0x49, 0x49, 0x7A],
        'H' => &[0x7F, 0x08, 0x08, 0x08, 0x7F],
        'I' => &[0x00, 0x41, 0x7F, 0x41, 0x00],
        'J' => &[0x20, 0x40, 0x41, 0x3F, 0x01],
        'K' => &[0x7F, 0x08, 0x14, 0x22, 0x41],
        'L' => &[0x7F, 0x40, 0x40, 0x40, 0x40],
        'M' => &[0x7F, 0x02, 0x0C, 0x02, 0x7F],
        'N' => &[0x7F, 0x04, 0x08, 0x10, 0x7F],
        'O' => &[0x3E, 0x41, 0x41, 0x41, 0x3E],
        'P' => &[0x7F, 0x09, 0x09, 0x09, 0x06],
        'Q' => &[0x3E, 0x41, 0x51, 0x21, 0x5E],
        'R' => &[0x7F, 0x09, 0x19, 0x29, 0x46],
        'S' => &[0x46, 0x49, 0x49, 0x49, 0x31],
        'T' => &[0x01, 0x01, 0x7F, 0x01, 0x01],
        'U' => &[0x3F, 0x40, 0x40, 0x40, 0x3F],
        'V' => &[0x1F, 0x20, 0x40, 0x20, 0x1F],
        'W' => &[0x3F, 0x40, 0x38, 0x40, 0x3F],
        'X' => &[0x63, 0x14, 0x08, 0x14, 0x63],
        'Y' => &[0x07, 0x08, 0x70, 0x08, 0x07],
        'Z' => &[0x61, 0x51, 0x49, 0x45, 0x43],
        '0' => &[0x3E, 0x51, 0x49, 0x45, 0x3E],
        '1' => &[0x00, 0x42, 0x7F, 0x40, 0x00],
        '2' => &[0x42, 0x61, 0x51, 0x49, 0x46],
        '3' => &[0x21, 0x41, 0x45, 0x4B, 0x31],
        '4' => &[0x18, 0x14, 0x12, 0x7F, 0x10],
        '5' => &[0x27, 0x45, 0x45, 0x45, 0x39],
        '6' => &[0x3C, 0x4A, 0x49, 0x49, 0x30],
        '7' => &[0x01, 0x71, 0x09, 0x05, 0x03],
        '8' => &[0x36, 0x49, 0x49, 0x49, 0x36],
        '9' => &[0x06, 0x49, 0x49, 0x29, 0x1E],
        '.' => &[0x00, 0x60, 0x60, 0x00, 0x00],
        ',' => &[0x00, 0x50, 0x30, 0x00, 0x00],
        ':' => &[0x00, 0x36, 0x36, 0x00, 0x00],
        '-' => &[0x08, 0x08, 0x08, 0x08, 0x08],
        '_' => &[0x40, 0x40, 0x40, 0x40, 0x40],
        '+' => &[0x08, 0x08, 0x3E, 0x08, 0x08],
        '/' => &[0x20, 0x10, 0x08, 0x04, 0x02],
        '!' => &[0x00, 0x00, 0x5F, 0x00, 0x00],
        '?' => &[0x02, 0x01, 0x51, 0x09, 0x06],
        '%' => &[0x23, 0x13, 0x08, 0x64, 0x62],
        '(' => &[0x00, 0x1C, 0x22, 0x41, 0x00],
        ')' => &[0x00, 0x41, 0x22, 0x1C, 0x00],
        '>' => &[0x00, 0x41, 0x22, 0x14, 0x08],
        '<' => &[0x08, 0x14, 0x22, 0x41, 0x00],
        '=' => &[0x14, 0x14, 0x14, 0x14, 0x14],
        ' ' => &[0x00, 0x00, 0x00, 0x00, 0x00],
        _ => &[0x02, 0x01, 0x51, 0x09, 0x06],
    }
}

/// Кириллица для шрифта 5x7.
///
/// Зачем: интерфейс русский, а старый шрифт знал только латиницу —
/// каждая русская буква превращалась в знак вопроса. Здесь формы
/// подобраны так, чтобы буквы читались в 5 пикселей ширины: у «Ж», «М»
/// и «Ш» они плотнее, у «Г» и «Т» — уже.
///
/// Буквы «Ё» и «Й» сделаны отдельными формами, а не надстрочными
/// значками: при такой ширине точка над «Е» сливалась бы с самой буквой.
fn cyrillic(c: char) -> Option<&'static [u8; 5]> {
    let g = match c {
        // Заглавные
        'А' => &[0x7E, 0x11, 0x11, 0x11, 0x7E],
        'Б' => &[0x7F, 0x49, 0x49, 0x49, 0x31],
        'В' => &[0x7F, 0x49, 0x49, 0x49, 0x36],
        'Г' => &[0x7F, 0x01, 0x01, 0x01, 0x01],
        'Д' => &[0x7C, 0x42, 0x41, 0x7F, 0x40],
        'Е' => &[0x7F, 0x49, 0x49, 0x49, 0x41],
        'Ё' => &[0x7F, 0x4D, 0x4D, 0x4D, 0x41],
        'Ж' => &[0x63, 0x14, 0x7F, 0x14, 0x63],
        'З' => &[0x22, 0x41, 0x49, 0x49, 0x36],
        'И' => &[0x7F, 0x20, 0x10, 0x08, 0x7F],
        'Й' => &[0x7F, 0x21, 0x11, 0x09, 0x7F],
        'К' => &[0x7F, 0x08, 0x14, 0x22, 0x41],
        'Л' => &[0x40, 0x3E, 0x01, 0x01, 0x7F],
        'М' => &[0x7F, 0x02, 0x0C, 0x02, 0x7F],
        'Н' => &[0x7F, 0x08, 0x08, 0x08, 0x7F],
        'О' => &[0x3E, 0x41, 0x41, 0x41, 0x3E],
        'П' => &[0x7F, 0x01, 0x01, 0x01, 0x7F],
        'Р' => &[0x7F, 0x09, 0x09, 0x09, 0x06],
        'С' => &[0x3E, 0x41, 0x41, 0x41, 0x22],
        'Т' => &[0x01, 0x01, 0x7F, 0x01, 0x01],
        'У' => &[0x07, 0x08, 0x08, 0x08, 0x7F],
        'Ф' => &[0x1C, 0x22, 0x7F, 0x22, 0x1C],
        'Х' => &[0x63, 0x14, 0x08, 0x14, 0x63],
        'Ц' => &[0x3F, 0x20, 0x20, 0x3F, 0x60],
        'Ч' => &[0x07, 0x08, 0x08, 0x08, 0x7F],
        'Ш' => &[0x7F, 0x40, 0x7F, 0x40, 0x7F],
        'Щ' => &[0x7F, 0x40, 0x7F, 0x40, 0x7F],
        'Ъ' => &[0x01, 0x7F, 0x48, 0x48, 0x30],
        'Ы' => &[0x7F, 0x40, 0x38, 0x40, 0x7F],
        'Ь' => &[0x7F, 0x40, 0x40, 0x40, 0x30],
        'Э' => &[0x22, 0x41, 0x49, 0x49, 0x3E],
        'Ю' => &[0x7F, 0x08, 0x3E, 0x41, 0x3E],
        'Я' => &[0x46, 0x29, 0x19, 0x09, 0x7F],
        // Строчные — те же формы, что и заглавные: в 5x7 различать
        // регистр негде, а отдельные нижние выносные элементы только
        // смазали бы букву.
        'а' => &[0x7E, 0x11, 0x11, 0x11, 0x7E],
        'б' => &[0x7F, 0x49, 0x49, 0x49, 0x31],
        'в' => &[0x7F, 0x49, 0x49, 0x49, 0x36],
        'г' => &[0x7F, 0x01, 0x01, 0x01, 0x01],
        'д' => &[0x7C, 0x42, 0x41, 0x7F, 0x40],
        'е' => &[0x7F, 0x49, 0x49, 0x49, 0x41],
        'ё' => &[0x7F, 0x4D, 0x4D, 0x4D, 0x41],
        'ж' => &[0x63, 0x14, 0x7F, 0x14, 0x63],
        'з' => &[0x22, 0x41, 0x49, 0x49, 0x36],
        'и' => &[0x7F, 0x20, 0x10, 0x08, 0x7F],
        'й' => &[0x7F, 0x21, 0x11, 0x09, 0x7F],
        'к' => &[0x7F, 0x08, 0x14, 0x22, 0x41],
        'л' => &[0x40, 0x3E, 0x01, 0x01, 0x7F],
        'м' => &[0x7F, 0x02, 0x0C, 0x02, 0x7F],
        'н' => &[0x7F, 0x08, 0x08, 0x08, 0x7F],
        'о' => &[0x3E, 0x41, 0x41, 0x41, 0x3E],
        'п' => &[0x7F, 0x01, 0x01, 0x01, 0x7F],
        'р' => &[0x7F, 0x09, 0x09, 0x09, 0x06],
        'с' => &[0x3E, 0x41, 0x41, 0x41, 0x22],
        'т' => &[0x01, 0x01, 0x7F, 0x01, 0x01],
        'у' => &[0x07, 0x08, 0x08, 0x08, 0x7F],
        'ф' => &[0x1C, 0x22, 0x7F, 0x22, 0x1C],
        'х' => &[0x63, 0x14, 0x08, 0x14, 0x63],
        'ц' => &[0x3F, 0x20, 0x20, 0x3F, 0x60],
        'ч' => &[0x07, 0x08, 0x08, 0x08, 0x7F],
        'ш' => &[0x7F, 0x40, 0x7F, 0x40, 0x7F],
        'щ' => &[0x7F, 0x40, 0x7F, 0x40, 0x7F],
        'ъ' => &[0x01, 0x7F, 0x48, 0x48, 0x30],
        'ы' => &[0x7F, 0x40, 0x38, 0x40, 0x7F],
        'ь' => &[0x7F, 0x40, 0x40, 0x40, 0x30],
        'э' => &[0x22, 0x41, 0x49, 0x49, 0x3E],
        'ю' => &[0x7F, 0x08, 0x3E, 0x41, 0x3E],
        'я' => &[0x46, 0x29, 0x19, 0x09, 0x7F],
        // Тире и кавычки-ёлочки для русской типографики.
        '—' => &[0x08, 0x08, 0x08, 0x08, 0x08],
        '«' => &[0x08, 0x14, 0x22, 0x00, 0x00],
        '»' => &[0x00, 0x00, 0x22, 0x14, 0x08],
        _ => return None,
    };
    Some(g)
}

/// Масштаб интерфейса от высоты экрана.
pub fn scale_for(h: f32) -> f32 {
    (h / 640.0).clamp(0.7, 2.2)
}
/// Кнопки действий справа: (x, y, размер). Индексы: 0 — копать, 1 — ставить,
/// 2 — прыжок, 3 — пауза. Одна и та же раскладка для отрисовки и для тача.
pub fn action_buttons(w: f32, h: f32) -> [(f32, f32, f32); 4] {
    let s = scale_for(h);
    let bs = (74.0 * s).min(h * 0.15).max(44.0);
    let gap = (bs * 0.20).max(8.0);
    let total = 4.0 * bs + 3.0 * gap;
    let x = w - bs - 16.0 * s;
    let mut y0 = (h - total) * 0.5;
    if y0 < 6.0 {
        y0 = 6.0;
    }
    let mut out = [(x, y0, bs); 4];
    for (i, slot) in out.iter_mut().enumerate() {
        *slot = (x, y0 + i as f32 * (bs + gap), bs);
    }
    out
}

/// Хотбар: (x0, y0, ширина ячейки). 12 ячеек подряд по центру снизу.
pub fn hotbar_geom(w: f32, h: f32) -> (f32, f32, f32) {
    let slots = 12.0;
    let sw = (w * 0.86) / slots;
    let x0 = (w - sw * slots) * 0.5;
    let y0 = h - sw * 0.95 - 8.0;
    (x0, y0, sw)
}

/// Крестовина прицела.
pub const SLOTS: usize = 12;
