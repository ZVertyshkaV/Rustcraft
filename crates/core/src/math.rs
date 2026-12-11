//! Векторы и матрицы (столбцовый порядок, как в OpenGL).

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct V3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl V3 {
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        V3 { x, y, z }
    }
    pub fn add(self, o: V3) -> V3 {
        V3::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }
    pub fn sub(self, o: V3) -> V3 {
        V3::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }
    pub fn mul(self, s: f32) -> V3 {
        V3::new(self.x * s, self.y * s, self.z * s)
    }
    pub fn dot(self, o: V3) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }
    pub fn len(self) -> f32 {
        self.dot(self).sqrt()
    }
    pub fn norm(self) -> V3 {
        let l = self.len();
        if l > 1e-6 {
            self.mul(1.0 / l)
        } else {
            V3::new(0.0, 0.0, 0.0)
        }
    }
}

pub type M4 = [f32; 16];

pub fn identity() -> M4 {
    [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0]
}

/// Умножение матриц: результат = a * b
pub fn mul(a: &M4, b: &M4) -> M4 {
    let mut o = [0.0f32; 16];
    let mut c = 0;
    while c < 4 {
        let mut r = 0;
        while r < 4 {
            let mut s = 0.0;
            let mut k = 0;
            while k < 4 {
                s += a[k * 4 + r] * b[c * 4 + k];
                k += 1;
            }
            o[c * 4 + r] = s;
            r += 1;
        }
        c += 1;
    }
    o
}

pub fn translate(x: f32, y: f32, z: f32) -> M4 {
    let mut m = identity();
    m[12] = x;
    m[13] = y;
    m[14] = z;
    m
}

pub fn rot_x(a: f32) -> M4 {
    let (s, c) = a.sin_cos();
    let mut m = identity();
    m[5] = c;
    m[6] = s;
    m[9] = -s;
    m[10] = c;
    m
}

pub fn rot_y(a: f32) -> M4 {
    let (s, c) = a.sin_cos();
    let mut m = identity();
    m[0] = c;
    m[2] = -s;
    m[8] = s;
    m[10] = c;
    m
}

/// Матрица перспективы (fovy в радианах)
pub fn perspective(fovy: f32, aspect: f32, near: f32, far: f32) -> M4 {
    let f = 1.0 / (fovy * 0.5).tan();
    let mut m = [0.0f32; 16];
    m[0] = f / aspect;
    m[5] = f;
    m[10] = (far + near) / (near - far);
    m[11] = -1.0;
    m[14] = (2.0 * far * near) / (near - far);
    m
}

/// Видовая матрица камеры.
///
/// Строится из направления взгляда, а не из отдельных поворотов: тогда камера
/// и `Player::dir()` (по нему бьёт рейкаст) физически не могут разъехаться.
/// Базис: f — вперёд (куда смотрим), r — вправо, u — вверх.
/// В column-major поворот вида = (r, u, -f).
pub fn view(eye: V3, yaw: f32, pitch: f32) -> M4 {
    let (sy, cy) = yaw.sin_cos();
    let (sp, cp) = pitch.sin_cos();
    // Ровно та же формула, что в Player::dir()
    let f = V3::new(-sy * cp, sp, -cy * cp);
    let r = V3::new(cy, 0.0, -sy);
    let u = V3::new(sy * sp, cp, cy * sp);

    // R^T: строки — базисные векторы камеры
    let mut rt = [0.0f32; 16];
    rt[0] = r.x;
    rt[4] = r.y;
    rt[8] = r.z;
    rt[1] = u.x;
    rt[5] = u.y;
    rt[9] = u.z;
    rt[2] = -f.x;
    rt[6] = -f.y;
    rt[10] = -f.z;
    rt[15] = 1.0;
    mul(&rt, &translate(-eye.x, -eye.y, -eye.z))
}

pub fn clamp(v: f32, a: f32, b: f32) -> f32 {
    if v < a {
        a
    } else if v > b {
        b
    } else {
        v
    }
}

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Плавное сопоставление компонентов цвета
pub fn lerp3(a: V3, b: V3, t: f32) -> V3 {
    V3::new(lerp(a.x, b.x, t), lerp(a.y, b.y, t), lerp(a.z, b.z, t))
}
