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

/// Видовая матрица: обратное вращение камеры и перенос на -eye
pub fn view(eye: V3, yaw: f32, pitch: f32) -> M4 {
    // Поворот камеры — сначала вокруг Y (yaw), затем вокруг X (pitch).
    // В column-major это mul(&rot_y(yaw), &rot_x(pitch)): rot_x применяется
    // к вектору первым. Обратный порядок давал наклон камеры на 45°.
    let rot = mul(&rot_y(yaw), &rot_x(pitch));
    // rot^T для ортонормированной матрицы
    let mut rt = [0.0f32; 16];
    for c in 0..4 {
        for r in 0..4 {
            rt[c * 4 + r] = rot[r * 4 + c];
        }
    }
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
