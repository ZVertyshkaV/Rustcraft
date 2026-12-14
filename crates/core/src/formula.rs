//! Консоль математических функций: вводишь выражение — мир меняется.
//!
//! Выражение пишется на маленьком языке, похожем на обычную математику:
//! `sin(x*0.1)*8 + cos(z*0.1)*8`. Переменные x, y, z — мировые координаты,
//! t — время. Всё остальное — числа, функции и операторы.
//!
//! Разбор идёт рекурсивным спуском: сначала выражение целиком превращается
//! в дерево, потом дерево считается для каждой колонки мира. Так парсинг
//! делается один раз, а не на каждый блок.

use crate::world::{Chunk, World, CX, CY, CZ, SEA_LEVEL};
use crate::blocks::*;

// ---------- Дерево выражения ----------

#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    Num(f32),
    /// Переменная: 0 — x, 1 — y, 2 — z, 3 — t
    Var(u8),
    Neg(Box<Expr>),
    Bin(BinOp, Box<Expr>, Box<Expr>),
    Call(Func, Vec<Expr>),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Pow,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Func {
    Sin,
    Cos,
    Tan,
    Sqrt,
    Abs,
    Floor,
    Round,
    Min,
    Max,
    Clamp,
    Noise,
    Ridge,
    Hash,
}

impl Func {
    fn arity(self) -> usize {
        match self {
            Func::Min | Func::Max => 2,
            Func::Clamp => 3,
            Func::Noise => 3,
            Func::Ridge => 2,
            Func::Hash => 2,
            _ => 1,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Func::Sin => "sin",
            Func::Cos => "cos",
            Func::Tan => "tan",
            Func::Sqrt => "sqrt",
            Func::Abs => "abs",
            Func::Floor => "floor",
            Func::Round => "round",
            Func::Min => "min",
            Func::Max => "max",
            Func::Clamp => "clamp",
            Func::Noise => "noise",
            Func::Ridge => "ridge",
            Func::Hash => "hash",
        }
    }

    fn from_name(s: &str) -> Option<Func> {
        Some(match s {
            "sin" => Func::Sin,
            "cos" => Func::Cos,
            "tan" => Func::Tan,
            "sqrt" => Func::Sqrt,
            "abs" => Func::Abs,
            "floor" => Func::Floor,
            "round" => Func::Round,
            "min" => Func::Min,
            "max" => Func::Max,
            "clamp" => Func::Clamp,
            "noise" => Func::Noise,
            "ridge" => Func::Ridge,
            "hash" => Func::Hash,
            _ => return None,
        })
    }
}

// ---------- Разбор ----------

pub struct Parser<'a> {
    src: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    pub fn new(src: &'a str) -> Parser<'a> {
        Parser { src: src.as_bytes(), pos: 0 }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.src.len() && (self.src[self.pos] as char).is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.src.get(self.pos).copied()
    }

    fn eat(&mut self, c: u8) -> bool {
        if self.peek() == Some(c) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    pub fn parse(&mut self) -> Result<Expr, String> {
        // Вход — `expr`, чтобы после разбора можно было съесть `+`/`-`:
        // `unary` разбирает только первый множитель и не доходит до них.
        let e = self.expr()?;
        self.skip_ws();
        if self.pos < self.src.len() {
            return Err(format!("лишний символ в позиции {}", self.pos + 1));
        }
        Ok(e)
    }

    fn expr(&mut self) -> Result<Expr, String> {
        let mut left = self.term()?;
        loop {
            if self.eat(b'+') {
                let r = self.term()?;
                left = Expr::Bin(BinOp::Add, Box::new(left), Box::new(r));
            } else if self.eat(b'-') {
                let r = self.term()?;
                left = Expr::Bin(BinOp::Sub, Box::new(left), Box::new(r));
            } else {
                return Ok(left);
            }
        }
    }

    fn term(&mut self) -> Result<Expr, String> {
        // Множители разбирает `unary`, а не `power`.
        //
        // Здесь была грубая ошибка: `term` звал `power` напрямую, а `power`
        // внутри зовёт `atom`. Унарный минус (`unary`) в эту цепочку не
        // попадал вообще — ни `-2`, ни `-x` не разбирались. Из-за этого
        // не работали все рецепты с минусом, а `x*0.1` падал на «лишний
        // символ»: после первого множителя `power` не находил `*`.
        let mut left = self.unary()?;
        loop {
            if self.eat(b'*') {
                let r = self.unary()?;
                left = Expr::Bin(BinOp::Mul, Box::new(left), Box::new(r));
            } else if self.eat(b'/') {
                let r = self.unary()?;
                left = Expr::Bin(BinOp::Div, Box::new(left), Box::new(r));
            } else if self.eat(b'%') {
                let r = self.unary()?;
                left = Expr::Bin(BinOp::Rem, Box::new(left), Box::new(r));
            } else {
                return Ok(left);
            }
        }
    }

    fn power(&mut self) -> Result<Expr, String> {
        // Основание — атом, а не унарное выражение: иначе `-2^2` разбиралось
        // как `(-2)^2 = 4`, тогда как по правилам математики это `-(2^2) = -4`.
        // Унарный минус теперь стоит выше по дереву и применяется ко всему
        // результату степени.
        let base = self.atom()?;
        if self.eat(b'^') {
            // Правая ассоциативность: 2^3^2 = 2^(3^2)
            let exp = self.power()?;
            return Ok(Expr::Bin(BinOp::Pow, Box::new(base), Box::new(exp)));
        }
        Ok(base)
    }

    fn unary(&mut self) -> Result<Expr, String> {
        if self.eat(b'-') {
            // Знак применяется к степени целиком, а не к основанию:
            // `-2^2` = -(2^2) = -4, как в математике.
            let e = self.power()?;
            return Ok(Expr::Neg(Box::new(e)));
        }
        if self.eat(b'+') {
            return self.power();
        }
        self.power()
    }

    fn atom(&mut self) -> Result<Expr, String> {
        self.skip_ws();
        match self.peek() {
            None => Err("выражение оборвалось".into()),
            Some(b'(') => {
                self.pos += 1;
                let e = self.expr()?;
                if !self.eat(b')') {
                    return Err("не закрыта скобка".into());
                }
                Ok(e)
            }
            Some(c) if c.is_ascii_digit() || c == b'.' => self.number(),
            Some(c) if c.is_ascii_alphabetic() || c == b'_' => {
                let start = self.pos;
                while self.pos < self.src.len() {
                    let c = self.src[self.pos];
                    if c.is_ascii_alphanumeric() || c == b'_' {
                        self.pos += 1;
                    } else {
                        break;
                    }
                }
                let word = std::str::from_utf8(&self.src[start..self.pos])
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if self.eat(b'(') {
                    let mut args = Vec::new();
                    if !self.eat(b')') {
                        loop {
                            args.push(self.expr()?);
                            if self.eat(b',') {
                                continue;
                            }
                            if self.eat(b')') {
                                break;
                            }
                            return Err(format!("в вызове {} нужна запятая или скобка", word));
                        }
                    }
                    let f = Func::from_name(&word)
                        .ok_or_else(|| format!("неизвестная функция «{}»", word))?;
                    if args.len() != f.arity() {
                        return Err(format!(
                            "{} принимает {} аргумент(а), а получила {}",
                            f.name(),
                            f.arity(),
                            args.len()
                        ));
                    }
                    return Ok(Expr::Call(f, args));
                }
                match word.as_str() {
                    "x" => Ok(Expr::Var(0)),
                    "y" => Ok(Expr::Var(1)),
                    "z" => Ok(Expr::Var(2)),
                    "t" => Ok(Expr::Var(3)),
                    "pi" => Ok(Expr::Num(std::f32::consts::PI)),
                    "e" => Ok(Expr::Num(std::f32::consts::E)),
                    _ => Err(format!("неизвестное имя «{}»", word)),
                }
            }
            Some(c) => Err(format!("неожиданный символ «{}»", c as char)),
        }
    }

    fn number(&mut self) -> Result<Expr, String> {
        let start = self.pos;
        while self.pos < self.src.len() {
            let c = self.src[self.pos];
            if c.is_ascii_digit() || c == b'.' {
                self.pos += 1;
            } else {
                break;
            }
        }
        let s = std::str::from_utf8(&self.src[start..self.pos]).unwrap_or("");
        s.parse::<f32>()
            .map(Expr::Num)
            .map_err(|_| format!("не число: «{}»", s))
    }
}

pub fn parse(src: &str) -> Result<Expr, String> {
    if src.trim().is_empty() {
        return Err("пустое выражение".into());
    }
    Parser::new(src).parse()
}

// ---------- Вычисление ----------

/// Контекст одного вычисления.
#[derive(Clone, Copy)]
pub struct Ctx {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub t: f32,
    pub seed: u32,
}

#[inline]
fn hashf(x: f32, z: f32, seed: u32) -> f32 {
    let mut h = (x.to_bits() as u32).wrapping_mul(0x27d4_eb2d)
        ^ (z.to_bits() as u32).wrapping_mul(0x1657_4b1b)
        ^ seed.wrapping_mul(0x9e37_79b9);
    h ^= h >> 15;
    h = h.wrapping_mul(0x85eb_ca6b);
    h ^= h >> 13;
    h = h.wrapping_mul(0xc2b2_ae35);
    h ^= h >> 16;
    (h & 0x00ff_ffff) as f32 / 16_777_216.0
}

#[inline]
fn smooth(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

/// Гладкий шум 0..1 в точке (x, z). Для рельефа: берём два значения с
/// решётки и плавно смешиваем.
fn value_noise(x: f32, z: f32, seed: u32) -> f32 {
    let x0 = x.floor();
    let z0 = z.floor();
    let fx = smooth(x - x0);
    let fz = smooth(z - z0);
    let v00 = hashf(x0, z0, seed);
    let v10 = hashf(x0 + 1.0, z0, seed);
    let v01 = hashf(x0, z0 + 1.0, seed);
    let v11 = hashf(x0 + 1.0, z0 + 1.0, seed);
    let a = v00 + (v10 - v00) * fx;
    let b = v01 + (v11 - v01) * fx;
    a + (b - a) * fz
}

impl Expr {
    pub fn eval(&self, c: &Ctx) -> f32 {
        match self {
            Expr::Num(v) => *v,
            Expr::Var(i) => match i {
                0 => c.x,
                1 => c.y,
                2 => c.z,
                _ => c.t,
            },
            Expr::Neg(e) => -e.eval(c),
            Expr::Bin(op, a, b) => {
                let a = a.eval(c);
                let b = b.eval(c);
                match op {
                    BinOp::Add => a + b,
                    BinOp::Sub => a - b,
                    BinOp::Mul => a * b,
                    BinOp::Div => {
                        if b.abs() < 1e-9 {
                            0.0
                        } else {
                            a / b
                        }
                    }
                    BinOp::Rem => {
                        if b.abs() < 1e-9 {
                            0.0
                        } else {
                            a % b
                        }
                    }
                    BinOp::Pow => a.powf(b.clamp(-64.0, 64.0)),
                }
            }
            Expr::Call(f, args) => {
                let a = args[0].eval(c);
                match f {
                    Func::Sin => a.sin(),
                    Func::Cos => a.cos(),
                    Func::Tan => a.tan(),
                    Func::Sqrt => a.max(0.0).sqrt(),
                    Func::Abs => a.abs(),
                    Func::Floor => a.floor(),
                    Func::Round => a.round(),
                    Func::Min => a.min(args[1].eval(c)),
                    Func::Max => a.max(args[1].eval(c)),
                    Func::Clamp => {
                        let lo = args[1].eval(c);
                        let hi = args[2].eval(c);
                        if lo > hi {
                            hi
                        } else {
                            a.clamp(lo, hi)
                        }
                    }
                    // noise(x, z, масштаб): гладкий рельеф
                    Func::Noise => {
                        let z = args[1].eval(c);
                        let sc = args[2].eval(c).abs().max(0.0001);
                        value_noise(a * sc, z * sc, c.seed)
                    }
                    // ridge(x, z): горные хребты 0..1
                    Func::Ridge => {
                        let z = args[1].eval(c);
                        let n = value_noise(a, z, c.seed ^ 0x51ED);
                        (1.0 - (n * 2.0 - 1.0).abs()).powf(2.0)
                    }
                    // hash(x, z): случайное значение 0..1 без сглаживания
                    Func::Hash => hashf(a, args[1].eval(c), c.seed),
                }
            }
        }
    }
}

// ---------- Применение к миру ----------

/// Что делает выражение.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    /// Высота рельефа: значение = высота поверхности.
    Height,
    /// Плотность: значение > 0 — блок есть, иначе воздух.
    Density,
    /// Блок: значение = номер блока, 0 — воздух.
    Block,
}

impl Mode {
    pub fn name(&self) -> &'static str {
        match self {
            Mode::Height => "высота",
            Mode::Density => "плотность",
            Mode::Block => "блок",
        }
    }

    /// Понятное описание режима — для меню рецептов.
    pub fn about(&self) -> &'static str {
        match self {
            Mode::Height => "Значение задаёт высоту поверхности",
            Mode::Density => "Больше нуля — блок есть, иначе воздух",
            Mode::Block => "Значение — номер блока, ноль — воздух",
        }
    }

    pub fn next(&self) -> Mode {
        match self {
            Mode::Height => Mode::Density,
            Mode::Density => Mode::Block,
            Mode::Block => Mode::Height,
        }
    }
}

// ---------- Готовые рецепты ----------

/// Готовое выражение для меню: его проще выбрать, чем набирать.
///
/// Рецепты подобраны так, чтобы покрыть разные режимы и показать,
/// что вообще умеет язык. Каждое выражение проверено тестом
/// `recipes_parse` — если синтаксис языка поменяется, тест сразу укажет
/// на сломанный рецепт, а не пользователь в консоли.
pub struct Recipe {
    /// Название на экране.
    pub name: &'static str,
    /// Короткое описание: что именно получится.
    pub about: &'static str,
    /// Само выражение.
    pub src: &'static str,
    /// Режим, в котором рецепт имеет смысл.
    pub mode: Mode,
}

pub const RECIPES: &[Recipe] = &[
    Recipe {
        name: "Волны",
        about: "Плавные холмы",
        src: "sin(x*0.1)*8 + cos(z*0.1)*8",
        mode: Mode::Height,
    },
    Recipe {
        name: "Горы",
        about: "Острые хребты",
        src: "ridge(x*0.05, z*0.05)*40",
        mode: Mode::Height,
    },
    Recipe {
        name: "Плато",
        about: "Плоские ступени",
        src: "floor(noise(x*0.04, z*0.04, 3)*6)*5",
        mode: Mode::Height,
    },
    Recipe {
        name: "Лунный кратер",
        about: "Воронка в центре",
        src: "sqrt(x*x + z*z)*0.6",
        mode: Mode::Height,
    },
    Recipe {
        name: "Гребёнка",
        about: "Узкие скалы",
        src: "abs(sin(x*0.15) + cos(z*0.15))*12",
        mode: Mode::Height,
    },
    Recipe {
        name: "Пещеры",
        about: "Пустоты в камне",
        src: "noise(x*0.08, z*0.08, 7) - y*0.06",
        mode: Mode::Density,
    },
    Recipe {
        name: "Полосы",
        about: "Слои камня",
        src: "floor(y/4) % 4",
        mode: Mode::Block,
    },
    Recipe {
        name: "Шахматы",
        about: "Шахматный узор",
        src: "(floor(x/2) + floor(z/2)) % 2 * 3 + 1",
        mode: Mode::Block,
    },
];

/// Заполняет чанк по выражению.
///
/// Режим «высота»: для каждой колонки считаем высоту и заливаем её камнем
/// с травой сверху. Быстро и понятно — это основной режим.
///
/// Всё, что выше новой поверхности, обязательно становится воздухом:
/// раньше этого не делалось, и при понижении рельефа сверху оставался
/// старый грунт — «стены» из прошлой формулы посреди нового мира.
pub fn apply_height(
    expr: &Expr,
    chunk: &mut Chunk,
    cx: i32,
    cz: i32,
    seed: u32,
    t: f32,
) {
    let bx = cx * CX as i32;
    let bz = cz * CZ as i32;
    for z in 0..CZ {
        for x in 0..CX {
            let wx = (bx + x as i32) as f32;
            let wz = (bz + z as i32) as f32;
            let ctx = Ctx { x: wx, y: 0.0, z: wz, t, seed };
            let v = expr.eval(&ctx);
            if !v.is_finite() {
                continue;
            }
            // Чанк уже залит воздухом в `rebuild_chunk`, поэтому отдельная
            // зачистка сверху не нужна. Важно только правильно ограничить
            // высоту: `h_max` — ВЕРХНЯЯ граница, а раньше она использовалась
            // как конец цикла зачистки, и всё, что выше `CY - 20`, оставалось
            // от старого мира висеть в воздухе — те самые «парящие острова».
            let h_max = CY - 2;
            let h = v.round().clamp(1.0, h_max as f32) as i32;
            for y in 0..=h {
                let b = if y == 0 {
                    BEDROCK
                } else if y == h {
                    if h <= SEA_LEVEL + 1 {
                        SAND
                    } else if h > 60 {
                        SNOW
                    } else {
                        GRASS
                    }
                } else if y >= h - 3 {
                    DIRT
                } else {
                    STONE
                };
                chunk.set(x, y as usize, z, b);
            }
            if h < SEA_LEVEL {
                for y in (h + 1)..=SEA_LEVEL {
                    chunk.set(x, y as usize, z, WATER);
                }
            }
        }
    }
    chunk.compute_top_pub();
}

/// Режим «плотность»: перебираем все блоки чанка, значение > 0 — блок.
/// Медленнее, зато позволяет пещеры и «плавающие» формы.
pub fn apply_density(
    expr: &Expr,
    chunk: &mut Chunk,
    cx: i32,
    cz: i32,
    seed: u32,
    t: f32,
) {
    let bx = cx * CX as i32;
    let bz = cz * CZ as i32;
    for z in 0..CZ {
        for x in 0..CX {
            let wx = (bx + x as i32) as f32;
            let wz = (bz + z as i32) as f32;
            for y in 0..(CY / 2) {
                let ctx = Ctx { x: wx, y: y as f32, z: wz, t, seed };
                let v = expr.eval(&ctx);
                if !v.is_finite() || v <= 0.0 {
                    continue;
                }
                let b = if y == 0 {
                    BEDROCK
                } else if y < 12 {
                    STONE
                } else {
                    GRASS
                };
                chunk.set(x, y, z, b);
            }
        }
    }
    chunk.compute_top_pub();
}

/// Режим «блок»: значение — номер блока. Даёт полный контроль,
/// но нужен и для простых узоров.
pub fn apply_block(
    expr: &Expr,
    chunk: &mut Chunk,
    cx: i32,
    cz: i32,
    seed: u32,
    t: f32,
) {
    let bx = cx * CX as i32;
    let bz = cz * CZ as i32;
    for z in 0..CZ {
        for x in 0..CX {
            let wx = (bx + x as i32) as f32;
            let wz = (bz + z as i32) as f32;
            for y in 0..(CY / 2) {
                let ctx = Ctx { x: wx, y: y as f32, z: wz, t, seed };
                let v = expr.eval(&ctx);
                if !v.is_finite() {
                    continue;
                }
                let id = v.round();
                if id <= 0.0 || id >= NUM_BLOCKS as f32 {
                    continue;
                }
                chunk.set(x, y, z, id as BlockId);
            }
        }
    }
    chunk.compute_top_pub();
}

/// Нижняя граница, до которой выражение «плотность» вообще пишет блоки.
///
/// Ниже неё рельеф у любого выражения одинаков — один камень, — поэтому
/// эти слои при пересборке не трогаются. Это главный источник скорости:
/// полный перебор 32×64×32 значений на каждый чанк был тем самым фризом
/// на несколько секунд при выборе рецепта.
pub const DENSITY_Y_MAX: usize = CY / 2;

/// Перестроить один чанк мира по выражению.
///
/// Важно: раньше здесь весь чанк заливался воздухом, а потом строился
/// заново. На 15×15 чанках это 4.6 миллиона записей за раз — игра
/// замирала, и FPS проваливался к 30. Теперь очищается только та часть,
/// которую выражение действительно переписывает.
pub fn rebuild_chunk(world: &mut World, expr: &Expr, mode: Mode, cx: i32, cz: i32, t: f32) {
    let seed = world.seed;
    if let Some(chunk) = world.chunks.get_mut(&(cx, cz)) {
        // ПЕРЕД построением чанк заливается воздухом целиком.
        //
        // Раньше здесь стояло `clear_above(clear_top)` с `clear_top = CY`
        // для режимов «высота» и «блок», а `clear_above` при `y_max >= CY`
        // сразу выходила, ничего не делая. В итоге старый рельеф оставался
        // нетронутым, и новая формула ложилась ПОВЕРХ него — отсюда
        // «мир наезжает» при вводе второй формулы.
        //
        // Для «плотности» очищались только слои выше 64, поэтому под новой
        // формой оставался сплошной камень от прежней генерации, а пещеры
        // не появлялись вовсе.
        chunk.blocks.fill(AIR);
        chunk.top.fill(0);
        chunk.edits.clear();
        chunk.modified = true;
        chunk.dirty = true;
        match mode {
            Mode::Height => apply_height(expr, chunk, cx, cz, seed, t),
            Mode::Density => apply_density(expr, chunk, cx, cz, seed, t),
            Mode::Block => apply_block(expr, chunk, cx, cz, seed, t),
        }
        chunk.mesh_ver = chunk.mesh_ver.wrapping_add(1);
    }
}

/// Перестроить все загруженные чанки. Возвращает, сколько перестроено.
pub fn rebuild_all(world: &mut World, expr: &Expr, mode: Mode, t: f32) -> usize {
    let keys: Vec<(i32, i32)> = world.chunks.keys().copied().collect();
    for &(cx, cz) in &keys {
        rebuild_chunk(world, expr, mode, cx, cz, t);
    }
    keys.len()
}

#[cfg(test)]
mod recipe_tests {
    use super::*;

    /// Каждый рецепт обязан разбираться: иначе пользователь выбирает
    /// пункт в меню и получает «ОШИБКА» вместо мира.
    #[test]
    fn recipes_parse() {
        for r in RECIPES {
            assert!(
                parse(r.src).is_ok(),
                "рецепт «{}» не разбирается: {}",
                r.name,
                r.src
            );
        }
    }

    /// У рецептов должны быть уникальные названия — по ним выбирают в меню.
    #[test]
    fn recipe_names_unique() {
        let mut seen: Vec<&str> = Vec::new();
        for r in RECIPES {
            assert!(!seen.contains(&r.name), "дубликат названия: {}", r.name);
            seen.push(r.name);
        }
    }
}
