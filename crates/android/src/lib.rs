//! Android NativeActivity: ANativeActivity_onCreate + EGL/GLES2 + игровой цикл.

mod ffi;

use ffi::*;
use rustcraft_core::blocks;
use rustcraft_core::hud::{self, Ui};
use rustcraft_core::texgen;
use rustcraft_core::Game;
use std::os::raw::{c_char, c_int, c_void};
use std::sync::Mutex;
use std::time::Instant;

const SAVE_NAME: &str = "world.rcw";
const LOG_NAME: &str = "rustcraft.log";
/// Версия сборки — должна совпадать с VERSION_NAME в android/pack.py
const VERSION: &str = "2.0";
/// Сколько ждать событий ввода или следующего кадра, мс (≈60 fps).
const FRAME_WAIT_MS: i32 = 12;
/// Идентификатор очереди ввода в looper (как LOOPER_ID_INPUT в app_glue)
const LOOPER_ID_INPUT: c_int = 1;

struct App {
    game: Game,
    save_path: String,
    window: ANativeWindowPtr,
    window_held: bool,
    /// Окно, которое надо отпустить в потоке рендера (после освобождения EGL)
    pending_release: ANativeWindowPtr,
    display: EGLDisplay,
    surface: EGLSurface,
    context: EGLContext,
    prog_world: u32,
    prog_ui: u32,
    tex: u32,
    ui_vbo: u32,
    u_mvp: i32,
    u_skycol: i32,
    u_daylight: i32,
    u_ui_ortho: i32,
    u_ui_tex: i32,
    u_ui_col: i32,
    u_ui_use_tex: i32,
    a_pos: i32,
    a_uv: i32,
    a_light: i32,
    ua_pos: i32,
    ua_uv: i32,
    ready: bool,
    tried_init: bool,
    /// Главное меню: мир не обновляется, рисуется меню
    in_menu: bool,
    /// Сколько событий ввода пришло (для диагностики и меню)
    touches: u32,
    /// Просьба освободить GL — выполняет поток рендера
    teardown_request: bool,
    /// Просьба закрыть приложение
    quit_request: bool,
    last: Instant,
    // ввод
    look: Option<(i32, f32, f32)>,
    joy: Option<i32>,
    joy_center: (f32, f32),
    joy_radius: f32,
    // статистика
    frames: u64,
    fps_t: Instant,
}

unsafe impl Send for App {}

static APP: Mutex<Option<Box<App>>> = Mutex::new(None);
/// Указатель на ANativeActivity — нужен, чтобы закрыть приложение из меню
static ACTIVITY: Mutex<usize> = Mutex::new(0);

// ---------- Логи (в logcat и в файл рядом с приложением) ----------

static LOG_PATH: Mutex<Option<String>> = Mutex::new(None);

fn log_init(paths: Vec<String>) {
    for path in paths {
        if path.is_empty() {
            continue;
        }
        if std::fs::write(&path, b"RustCraft log\n").is_ok() {
            if let Ok(mut g) = LOG_PATH.lock() {
                *g = Some(path);
            }
            return;
        }
        // папки может не быть — пробуем создать
        if let Some(dir) = std::path::Path::new(&path).parent() {
            let _ = std::fs::create_dir_all(dir);
            if std::fs::write(&path, b"RustCraft log\n").is_ok() {
                if let Ok(mut g) = LOG_PATH.lock() {
                    *g = Some(path);
                }
                return;
            }
        }
    }
}

fn logf(msg: &str) {
    log_msg(LOG_INFO, msg);
    let path = match LOG_PATH.lock() {
        Ok(g) => g.clone(),
        Err(_) => None,
    };
    let Some(path) = path else { return };
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let _ = writeln!(f, "[{t}] {msg}");
    }
}

fn cstr(p: *const c_char) -> String {
    if p.is_null() {
        return String::new();
    }
    unsafe { std::ffi::CStr::from_ptr(p).to_string_lossy().to_string() }
}

fn gl_msg(prefix: &str, buf: &[c_char]) {
    let s = unsafe { std::ffi::CStr::from_ptr(buf.as_ptr()) }.to_string_lossy();
    logf(&format!("{prefix}: {s}"));
}

fn compile(ty: u32, src: &str) -> u32 {
    unsafe {
        let s = glCreateShader(ty);
        let cs = std::ffi::CString::new(src).unwrap();
        let p = cs.as_ptr();
        let len = src.len() as i32;
        glShaderSource(s, 1, &p, &len);
        glCompileShader(s);
        let mut ok = 0;
        glGetShaderiv(s, GL_COMPILE_STATUS, &mut ok);
        if ok == 0 {
            let mut buf = [0 as c_char; 1024];
            let mut n = 0;
            glGetShaderInfoLog(s, 1024, &mut n, buf.as_mut_ptr());
            gl_msg("shader", &buf);
        }
        s
    }
}

fn link(vs: &str, fs: &str) -> u32 {
    unsafe {
        let v = compile(GL_VERTEX_SHADER, vs);
        let f = compile(GL_FRAGMENT_SHADER, fs);
        let p = glCreateProgram();
        glAttachShader(p, v);
        glAttachShader(p, f);
        glLinkProgram(p);
        let mut ok = 0;
        glGetProgramiv(p, GL_LINK_STATUS, &mut ok);
        if ok == 0 {
            let mut buf = [0 as c_char; 1024];
            let mut n = 0;
            glGetProgramInfoLog(p, 1024, &mut n, buf.as_mut_ptr());
            gl_msg("program", &buf);
        }
        p
    }
}

const WORLD_VS: &str = r#"
attribute vec3 aPos;
attribute vec2 aUV;
attribute vec3 aLight;
uniform mat4 uMVP;
varying vec2 vUV;
varying vec3 vLight;
varying float vFog;
void main() {
    vec4 p = uMVP * vec4(aPos, 1.0);
    gl_Position = p;
    vUV = aUV;
    vLight = aLight;
    vFog = clamp((p.w - 42.0) / 58.0, 0.0, 1.0);
}
"#;

const WORLD_FS: &str = r#"
precision mediump float;
varying vec2 vUV;
varying vec3 vLight;
varying float vFog;
uniform sampler2D uTex;
uniform vec3 uSkyCol;
uniform float uDaylight;
void main() {
    vec4 tex = texture2D(uTex, vUV);
    if (tex.a < 0.05) discard;
    float shade = vLight.x * mix(0.32, 1.0, uDaylight) * vLight.y;
    vec3 col = tex.rgb * shade + vec3(vLight.z * 0.6);
    gl_FragColor = vec4(mix(col, uSkyCol, vFog), tex.a);
}
"#;

const UI_VS: &str = r#"
attribute vec2 aPos;
attribute vec2 aUV;
uniform mat4 uOrtho;
varying vec2 vUV;
void main() {
    gl_Position = uOrtho * vec4(aPos, 0.0, 1.0);
    vUV = aUV;
}
"#;

const UI_FS: &str = r#"
precision mediump float;
varying vec2 vUV;
uniform sampler2D uTex;
uniform vec4 uColor;
uniform float uUseTex;
void main() {
    vec4 c = uColor;
    if (uUseTex > 0.5) {
        c = texture2D(uTex, vUV) * uColor;
        if (c.a < 0.02) discard;
    }
    gl_FragColor = c;
}
"#;

impl App {
    /// Полная инициализация EGL/GL. Вызывается из потока рендера.
    fn init_gl(&mut self) {
        self.tried_init = true;
        logf("init_gl: старт");
        unsafe {
            let dpy = eglGetDisplay(std::ptr::null_mut());
            if dpy.is_null() {
                logf("init_gl: eglGetDisplay вернул null");
                return;
            }
            let mut ma = 0;
            let mut mi = 0;
            if eglInitialize(dpy, &mut ma, &mut mi) == 0 {
                logf(&format!("init_gl: eglInitialize failed 0x{:x}", eglGetError()));
                return;
            }
            logf(&format!("init_gl: EGL {ma}.{mi}"));

            let mut attrs = vec![
                EGL_RED_SIZE, 8, EGL_GREEN_SIZE, 8, EGL_BLUE_SIZE, 8, EGL_ALPHA_SIZE, 8,
                EGL_DEPTH_SIZE, 16, EGL_RENDERABLE_TYPE, EGL_OPENGL_ES2_BIT,
                EGL_SURFACE_TYPE, EGL_WINDOW_BIT, EGL_NONE,
            ];
            let mut cfg: EGLConfig = std::ptr::null_mut();
            let mut n = 0;
            eglChooseConfig(dpy, attrs.as_ptr(), &mut cfg, 1, &mut n);
            if n == 0 {
                // Второй заход без альфы и без глубины 16 — на всякий случай
                attrs = vec![
                    EGL_RED_SIZE, 8, EGL_GREEN_SIZE, 8, EGL_BLUE_SIZE, 8,
                    EGL_RENDERABLE_TYPE, EGL_OPENGL_ES2_BIT,
                    EGL_SURFACE_TYPE, EGL_WINDOW_BIT, EGL_NONE,
                ];
                eglChooseConfig(dpy, attrs.as_ptr(), &mut cfg, 1, &mut n);
            }
            if n == 0 {
                logf(&format!("init_gl: eglChooseConfig failed 0x{:x}", eglGetError()));
                return;
            }

            let surf = eglCreateWindowSurface(dpy, cfg, self.window, std::ptr::null());
            if surf.is_null() {
                logf(&format!("init_gl: eglCreateWindowSurface failed 0x{:x}", eglGetError()));
                return;
            }
            let ctx_attrs = [EGL_CONTEXT_CLIENT_VERSION, 2, EGL_NONE];
            let ctx = eglCreateContext(dpy, cfg, std::ptr::null_mut(), ctx_attrs.as_ptr());
            if ctx.is_null() {
                logf(&format!("init_gl: eglCreateContext failed 0x{:x}", eglGetError()));
                return;
            }
            if eglMakeCurrent(dpy, surf, surf, ctx) == 0 {
                logf(&format!("init_gl: eglMakeCurrent failed 0x{:x}", eglGetError()));
                return;
            }
            eglSwapInterval(dpy, 1);
            self.display = dpy;
            self.surface = surf;
            self.context = ctx;

            self.prog_world = link(WORLD_VS, WORLD_FS);
            self.prog_ui = link(UI_VS, UI_FS);

            let mut tex = 0;
            glGenTextures(1, &mut tex);
            glBindTexture(GL_TEXTURE_2D, tex);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_NEAREST as i32);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_NEAREST as i32);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE as i32);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE as i32);
            glTexImage2D(
                GL_TEXTURE_2D,
                0,
                GL_RGBA as i32,
                texgen::ATLAS as i32,
                texgen::ATLAS as i32,
                0,
                GL_RGBA,
                GL_UNSIGNED_BYTE,
                self.game.atlas.as_ptr() as *const c_void,
            );
            self.tex = tex;

            let mut vbo = 0;
            glGenBuffers(1, &mut vbo);
            self.ui_vbo = vbo;

            let loc = |prog: u32, name: &str| -> i32 {
                let c = std::ffi::CString::new(name).unwrap();
                glGetUniformLocation(prog, c.as_ptr())
            };
            let attr = |prog: u32, name: &str| -> i32 {
                let c = std::ffi::CString::new(name).unwrap();
                glGetAttribLocation(prog, c.as_ptr())
            };
            self.u_mvp = loc(self.prog_world, "uMVP");
            self.u_skycol = loc(self.prog_world, "uSkyCol");
            self.u_daylight = loc(self.prog_world, "uDaylight");
            self.u_ui_ortho = loc(self.prog_ui, "uOrtho");
            self.u_ui_tex = loc(self.prog_ui, "uTex");
            self.u_ui_col = loc(self.prog_ui, "uColor");
            self.u_ui_use_tex = loc(self.prog_ui, "uUseTex");
            self.a_pos = attr(self.prog_world, "aPos");
            self.a_uv = attr(self.prog_world, "aUV");
            self.a_light = attr(self.prog_world, "aLight");
            self.ua_pos = attr(self.prog_ui, "aPos");
            self.ua_uv = attr(self.prog_ui, "aUV");
            if self.prog_world == 0 || self.prog_ui == 0 {
                logf("init_gl: программа не собралась");
                return;
            }
            if self.a_pos < 0 || self.a_uv < 0 || self.a_light < 0 {
                logf("init_gl: атрибуты мира не найдены");
            }
            self.ready = true;
            logf(&format!(
                "GL готов: текстур {}x{}, glError 0x{:x}",
                texgen::ATLAS,
                texgen::ATLAS,
                glGetError()
            ));
        }
    }

    /// Освободить EGL (при уничтожении окна). VBO становятся невалидными.
    fn teardown_gl(&mut self) {
        self.ready = false;
        unsafe {
            if !self.display.is_null() {
                eglMakeCurrent(
                    self.display,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                );
                if !self.surface.is_null() {
                    eglDestroySurface(self.display, self.surface);
                }
                if !self.context.is_null() {
                    eglDestroyContext(self.display, self.context);
                }
                eglTerminate(self.display);
            }
        }
        self.display = std::ptr::null_mut();
        self.surface = std::ptr::null_mut();
        self.context = std::ptr::null_mut();
        self.prog_world = 0;
        self.prog_ui = 0;
        self.tex = 0;
        self.ui_vbo = 0;
        // Меши надо будет залить заново
        for (_, c) in self.game.world.chunks.iter_mut() {
            c.opaque_vbo = 0;
            c.opaque_count = 0;
            c.alpha_vbo = 0;
            c.alpha_count = 0;
            c.dirty = true;
        }
    }

    fn upload_dirty(&mut self) {
        let keys: Vec<(i32, i32)> = self
            .game
            .world
            .chunks
            .iter()
            .filter(|(_, c)| c.opaque_mesh.is_some() || c.alpha_mesh.is_some())
            .map(|(k, _)| *k)
            .collect();
        for k in keys {
            let Some(chunk) = self.game.world.chunk_mut(k.0, k.1) else { continue };
            unsafe {
                if chunk.opaque_vbo == 0 {
                    glGenBuffers(1, &mut chunk.opaque_vbo);
                }
                if chunk.alpha_vbo == 0 {
                    glGenBuffers(1, &mut chunk.alpha_vbo);
                }
                if let Some(mesh) = chunk.opaque_mesh.take() {
                    glBindBuffer(GL_ARRAY_BUFFER, chunk.opaque_vbo);
                    glBufferData(
                        GL_ARRAY_BUFFER,
                        (mesh.len() * 4) as isize,
                        mesh.as_ptr() as *const c_void,
                        GL_STATIC_DRAW,
                    );
                    chunk.opaque_count = (mesh.len() / 8) as i32;
                }
                if let Some(mesh) = chunk.alpha_mesh.take() {
                    glBindBuffer(GL_ARRAY_BUFFER, chunk.alpha_vbo);
                    glBufferData(
                        GL_ARRAY_BUFFER,
                        (mesh.len() * 4) as isize,
                        mesh.as_ptr() as *const c_void,
                        GL_STATIC_DRAW,
                    );
                    chunk.alpha_count = (mesh.len() / 8) as i32;
                }
            }
        }
    }

    fn render(&mut self) {
        if self.window.is_null() || !self.ready {
            return;
        }
        unsafe {
            let w = ANativeWindow_getWidth(self.window) as f32;
            let h = ANativeWindow_getHeight(self.window) as f32;
            if w < 2.0 || h < 2.0 {
                return;
            }
            if (w - self.game.screen_w).abs() > 0.5 || (h - self.game.screen_h).abs() > 0.5 {
                self.game.set_size(w, h);
            }

            let sky = self.game.sky_color();
            glViewport(0, 0, w as i32, h as i32);
            glClearColor(sky.x, sky.y, sky.z, 1.0);
            glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);
            glEnable(GL_DEPTH_TEST);
            glEnable(GL_CULL_FACE);
            glCullFace(GL_BACK);
            glDisable(GL_BLEND);

            let vp = self.game.view_proj();
            glUseProgram(self.prog_world);
            glUniformMatrix4fv(self.u_mvp, 1, GL_FALSE, vp.as_ptr());
            glUniform3f(self.u_skycol, sky.x, sky.y, sky.z);
            glUniform1f(self.u_daylight, self.game.ambient());
            glActiveTexture(GL_TEXTURE0);
            glBindTexture(GL_TEXTURE_2D, self.tex);
            let ctex = std::ffi::CString::new("uTex").unwrap();
            glUniform1i(glGetUniformLocation(self.prog_world, ctex.as_ptr()), 0);

            if self.a_pos >= 0 {
                glEnableVertexAttribArray(self.a_pos as u32);
            }
            if self.a_uv >= 0 {
                glEnableVertexAttribArray(self.a_uv as u32);
            }
            if self.a_light >= 0 {
                glEnableVertexAttribArray(self.a_light as u32);
            }
            let stride = (8 * 4) as i32;
            let keys: Vec<(i32, i32)> = self.game.world.chunks.keys().cloned().collect();

            for pass in 0..2 {
                if pass == 1 {
                    glEnable(GL_BLEND);
                    glBlendFunc(GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA);
                    glDepthMask(0);
                }
                for k in &keys {
                    let Some(ch) = self.game.world.chunk(k.0, k.1) else { continue };
                    let (vbo, count) = if pass == 0 {
                        (ch.opaque_vbo, ch.opaque_count)
                    } else {
                        (ch.alpha_vbo, ch.alpha_count)
                    };
                    if vbo == 0 || count == 0 {
                        continue;
                    }
                    glBindBuffer(GL_ARRAY_BUFFER, vbo);
                    glVertexAttribPointer(
                        self.a_pos as u32,
                        3,
                        GL_FLOAT,
                        GL_FALSE,
                        stride,
                        std::ptr::null(),
                    );
                    glVertexAttribPointer(
                        self.a_uv as u32,
                        2,
                        GL_FLOAT,
                        GL_FALSE,
                        stride,
                        (3 * 4) as *const c_void,
                    );
                    glVertexAttribPointer(
                        self.a_light as u32,
                        3,
                        GL_FLOAT,
                        GL_FALSE,
                        stride,
                        (5 * 4) as *const c_void,
                    );
                    glDrawArrays(GL_TRIANGLES, 0, count);
                }
            }
            glDepthMask(1);
            glDisable(GL_BLEND);
            glDisable(GL_DEPTH_TEST);
            glDisable(GL_CULL_FACE);

            // ---------- HUD / меню ----------
            let mut ui = Ui::new(w, h);
            if self.in_menu {
                build_menu(&mut ui, self.touches);
            } else {
                build_ui(&self.game, self.joy_center, self.joy.is_some(), &mut ui);
            }
            if ui.verts.is_empty() {
                eglSwapBuffers(self.display, self.surface);
                return;
            }
            glUseProgram(self.prog_ui);
            let ortho = [
                2.0 / w, 0.0, 0.0, 0.0,
                0.0, -2.0 / h, 0.0, 0.0,
                0.0, 0.0, -1.0, 0.0,
                -1.0, 1.0, 0.0, 1.0,
            ];
            glUniformMatrix4fv(self.u_ui_ortho, 1, GL_FALSE, ortho.as_ptr());
            let cuv = std::ffi::CString::new("uTex").unwrap();
            glUniform1i(glGetUniformLocation(self.prog_ui, cuv.as_ptr()), 0);
            glActiveTexture(GL_TEXTURE0);
            glBindTexture(GL_TEXTURE_2D, self.tex);
            if self.ua_pos >= 0 {
                glEnableVertexAttribArray(self.ua_pos as u32);
            }
            if self.ua_uv >= 0 {
                glEnableVertexAttribArray(self.ua_uv as u32);
            }
            glEnable(GL_BLEND);
            glBlendFunc(GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA);
            glBindBuffer(GL_ARRAY_BUFFER, self.ui_vbo);
            glBufferData(
                GL_ARRAY_BUFFER,
                (ui.verts.len() * 4) as isize,
                ui.verts.as_ptr() as *const c_void,
                GL_DYNAMIC_DRAW,
            );
            let stride = (8 * 4) as i32;
            glVertexAttribPointer(self.ua_pos as u32, 2, GL_FLOAT, GL_FALSE, stride, std::ptr::null());
            glVertexAttribPointer(
                self.ua_uv as u32,
                2,
                GL_FLOAT,
                GL_FALSE,
                stride,
                (2 * 4) as *const c_void,
            );
            // Каждый батч — один вызов: свой цвет и режим текстуры.
            // Раньше вершины резались по 6 штук, и круги/треугольники
            // перемешивались с прямоугольниками — отсюда диагональные артефакты.
            for b in &ui.batches {
                glUniform4f(self.u_ui_col, b.col[0], b.col[1], b.col[2], b.col[3]);
                glUniform1f(self.u_ui_use_tex, if b.tex { 1.0 } else { 0.0 });
                glDrawArrays(GL_TRIANGLES, b.start, b.count);
            }
            glDisable(GL_BLEND);

            if eglSwapBuffers(self.display, self.surface) == 0 {
                logf(&format!("swapBuffers failed 0x{:x}", eglGetError()));
            }
        }
    }

    fn frame(&mut self) {
        if self.window.is_null() || !self.ready {
            return;
        }
        let now = Instant::now();
        let dt = (now - self.last).as_secs_f32().min(0.05);
        self.last = now;
        if !self.in_menu {
            self.game.update(dt);
        }
        for _ in 0..6 {
            self.game.rebuild_dirty();
        }
        self.upload_dirty();
        self.render();
        if self.touches == 0 && self.frames < 3 {
            logf(&format!("кадр {} отрисован", self.frames + 1));
        }

        self.frames += 1;
        let el = self.fps_t.elapsed().as_secs_f32();
        if el >= 5.0 {
            self.game.fps = self.frames as f32 / el;
            logf(&format!(
                "fps {:.1} (кадров {}), чанков {}, поз {:.1},{:.1},{:.1}, джойстик {:.1},{:.1}",
                self.game.fps,
                self.frames,
                self.game.world.chunks.len(),
                self.game.player.pos.x,
                self.game.player.pos.y,
                self.game.player.pos.z,
                self.game.joy[0],
                self.game.joy[1],
            ));
            self.frames = 0;
            self.fps_t = now;
        }
    }

    fn save(&self) {
        match std::fs::write(&self.save_path, self.game.save_data()) {
            Ok(()) => logf("мир сохранён"),
            Err(e) => logf(&format!("ошибка сохранения: {e}")),
        }
    }

    fn on_touch(&mut self, action: i32, pointers: &[(i32, f32, f32)]) {
        let (w, h) = (self.game.screen_w, self.game.screen_h);
        if w < 2.0 || h < 2.0 {
            return;
        }
        self.touches = self.touches.wrapping_add(1);
        self.game.touch_events = self.touches;

        // ---------- Главное меню ----------
        if self.in_menu {
            if action == ACTION_DOWN {
                let Some(&(id, x, y)) = pointers.first() else { return };
                self.look = Some((id, x, y));
                let buttons = menu_buttons(w, h);
                for (i, (bx, by, bw, bh)) in buttons.iter().enumerate() {
                    if x > *bx && x < *bx + bw && y > *by && y < *by + bh {
                        logf(&format!("меню: нажата кнопка {i}"));
                        match i {
                            0 => self.enter_game(),
                            1 => self.new_world(),
                            _ => self.quit(),
                        }
                        return;
                    }
                }
            } else if action == ACTION_UP || action == ACTION_CANCEL {
                self.look = None;
            }
            return;
        }

        let buttons = hud::action_buttons(w, h);
        match action {
            ACTION_DOWN => {
                let Some(&(id, x, y)) = pointers.first() else { return };
                if self.game.paused {
                    // Любой тап по экрану возобновляет игру
                    self.game.paused = false;
                    self.last = Instant::now();
                    self.save();
                    logf("пауза снята тапом");
                    return;
                }
                for (i, (bx, by, bs)) in buttons.iter().enumerate() {
                    if x > *bx - 6.0 && x < *bx + bs + 6.0 && y > *by - 6.0 && y < *by + bs + 6.0 {
                        logf(&format!("кнопка {i} ({x:.0},{y:.0})"));
                        match i {
                            0 => self.game.press_dig(),
                            1 => self.game.press_place(),
                            2 => self.game.jump_held = true,
                            _ => {
                                self.game.paused = true;
                                self.game.joy = [0.0, 0.0];
                                self.joy = None;
                                self.save();
                            }
                        }
                        return;
                    }
                }
                let (x0, y0, sw) = hud::hotbar_geom(w, h);
                let total = sw * hud::SLOTS as f32;
                if y > y0 - 8.0 && y < y0 + sw && x > x0 && x < x0 + total {
                    self.game.selected =
                        (((x - x0) / sw).floor() as usize).min(hud::SLOTS - 1);
                    logf(&format!("слот {}", self.game.selected));
                    return;
                }
                // Джойстик: вся левая половина ниже трети экрана
                if x < w * 0.62 && y > h * 0.30 {
                    logf(&format!("джойстик ({x:.0},{y:.0})"));
                    self.joy = Some(id);
                    let (jc, jr) = joystick_geom(w, h);
                    self.joy_center = jc;
                    self.joy_radius = jr;
                    // сразу считаем вектор — иначе палец «прилипает» к центру
                    self.game.joy = joy_vec(x, y, jc, jr);
                } else {
                    logf(&format!("обзор ({x:.0},{y:.0})"));
                    self.look = Some((id, x, y));
                }
            }
            ACTION_POINTER_DOWN => {
                if let Some(&(id, x, y)) = pointers.last() {
                    if self.joy.is_none() && x < w * 0.62 && y > h * 0.30 {
                        self.joy = Some(id);
                        let (jc, jr) = joystick_geom(w, h);
                        self.joy_center = jc;
                        self.joy_radius = jr;
                        self.game.joy = joy_vec(x, y, jc, jr);
                    } else if self.look.is_none() {
                        self.look = Some((id, x, y));
                    }
                }
            }
            ACTION_MOVE => {
                for &(id, x, y) in pointers {
                    if let Some((lid, lx, ly)) = self.look {
                        if lid == id {
                            self.game.touch_look(x - lx, y - ly);
                            self.look = Some((id, x, y));
                        }
                    }
                    if self.joy == Some(id) {
                        self.game.joy = joy_vec(x, y, self.joy_center, self.joy_radius);
                    }
                }
            }
            ACTION_UP | ACTION_CANCEL | ACTION_POINTER_UP => {
                let idx = action_pointer_index(action);
                let up_id = pointers.get(idx).map(|p| p.0);
                if let Some((lid, _, _)) = self.look {
                    if Some(lid) == up_id {
                        self.look = None;
                    }
                }
                if self.joy.is_some() && (self.joy == up_id || action == ACTION_CANCEL) {
                    self.joy = None;
                    self.game.joy = [0.0, 0.0];
                }
                if action == ACTION_UP || action == ACTION_CANCEL {
                    self.game.jump_held = false;
                }
            }
            _ => {}
        }
    }

    fn on_key(&mut self, ev: *mut AInputEvent) -> bool {
        unsafe {
            let code = AKeyEvent_getKeyCode(ev);
            let act = AKeyEvent_getAction(ev);
            if act == AKEY_EVENT_ACTION_DOWN && (code == AKEYCODE_BACK || code == AKEYCODE_ESCAPE) {
                if self.in_menu {
                    self.quit();
                    return true;
                }
                self.game.paused = !self.game.paused;
                if self.game.paused {
                    self.game.joy = [0.0, 0.0];
                    self.joy = None;
                    self.save();
                } else {
                    self.last = Instant::now();
                }
                return true;
            }
            false
        }
    }

    /// Выйти из меню в игру
    fn enter_game(&mut self) {
        self.in_menu = false;
        self.game.paused = false;
        self.game.joy = [0.0, 0.0];
        self.look = None;
        self.joy = None;
        self.last = Instant::now();
        logf("меню: играть");
    }

    /// Сгенерировать новый мир и начать игру
    fn new_world(&mut self) {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| (d.subsec_nanos() ^ d.as_secs() as u32) | 1)
            .unwrap_or(20260101);
        self.game = Game::new(seed);
        self.save();
        self.enter_game();
        logf(&format!("меню: новый мир, сид {seed}"));
    }

    /// Закрыть приложение
    fn quit(&mut self) {
        logf("меню: выход");
        self.save();
        self.quit_request = true;
        unsafe {
            let a = ACTIVITY.lock().map(|g| *g).unwrap_or(0);
            if a != 0 {
                ANativeActivity_finish(a as *mut ffi::ANativeActivity);
            }
        }
    }
}

/// Вектор джойстика из точки касания с мёртвой зоной в центре
fn joy_vec(x: f32, y: f32, center: (f32, f32), radius: f32) -> [f32; 2] {
    let dx = (x - center.0) / radius;
    let dy = (y - center.1) / radius;
    let l = (dx * dx + dy * dy).sqrt();
    let dead = 0.16;
    if l <= dead {
        return [0.0, 0.0];
    }
    let k = ((l - dead) / (1.0 - dead)).min(1.0) / l;
    [dx * k, dy * k]
}

/// Кнопки главного меню: (x, y, ширина, высота).
/// 0 — играть, 1 — новый мир, 2 — выход.
fn menu_buttons(w: f32, h: f32) -> [(f32, f32, f32, f32); 3] {
    let bw = (w * 0.40).min(520.0).max(260.0);
    let bh = (bw * 0.19).clamp(48.0, 92.0);
    let gap = bh * 0.30;
    let total = 3.0 * bh + 2.0 * gap;
    let x = (w - bw) * 0.5;
    let y0 = (h - total) * 0.5 + bh * 0.75;
    [
        (x, y0, bw, bh),
        (x, y0 + bh + gap, bw, bh),
        (x, y0 + 2.0 * (bh + gap), bw, bh),
    ]
}

fn joystick_geom(w: f32, h: f32) -> ((f32, f32), f32) {
    ((w * 0.16, h * 0.72), (h * 0.16).max(60.0))
}

fn build_ui(game: &Game, joy_center: (f32, f32), joy_active: bool, ui: &mut Ui) {
    ui.clear();
    let w = ui.w;
    let h = ui.h;
    let s = ui.scale;

    // Прицел
    let cx = w * 0.5;
    let cy = h * 0.5;
    let t = 2.0 * s;
    let col = [1.0, 1.0, 1.0, 0.85];
    ui.rect(cx - 11.0 * s, cy - t * 0.5, 22.0 * s, t, col);
    ui.rect(cx - t * 0.5, cy - 11.0 * s, t, 22.0 * s, col);

    // Хотбар
    let (x0, y0, sw) = hud::hotbar_geom(w, h);
    let bh = sw * 0.95;
    for i in 0..hud::SLOTS {
        let x = x0 + i as f32 * sw;
        let sel = i == game.selected;
        let bg = if sel { [0.16, 0.17, 0.20, 0.95] } else { [0.06, 0.07, 0.09, 0.70] };
        ui.rect(x + 2.0, y0, sw - 4.0, bh, bg);
        let block = game.hotbar[i].block;
        let tile = blocks::face_tile(block, blocks::FACE_PY);
        let uv = texgen::tile_uv(tile);
        ui.rect_uv(
            x + sw * 0.16,
            y0 + bh * 0.13,
            sw * 0.68,
            sw * 0.68,
            uv,
            [1.0, 1.0, 1.0, 1.0],
        );
        if sel {
            ui.frame(x + 2.0, y0, sw - 4.0, bh, 3.0 * s, [1.0, 0.85, 0.2, 1.0]);
        }
        if !game.creative && game.hotbar[i].count <= 0 {
            ui.rect(x + 2.0, y0, sw - 4.0, bh, [0.0, 0.0, 0.0, 0.55]);
        }
    }

    // Кнопки действий
    let buttons = hud::action_buttons(w, h);
    let ink = [1.0, 1.0, 1.0, 0.95];
    for (i, (bx, by, bs)) in buttons.iter().enumerate() {
        let (bx, by, bs) = (*bx, *by, *bs);
        ui.circle(bx + bs * 0.5, by + bs * 0.5, bs * 0.5, [0.0, 0.0, 0.0, 0.40], 20);
        ui.ring(bx + bs * 0.5, by + bs * 0.5, bs * 0.5, 2.0 * s, [1.0, 1.0, 1.0, 0.55], 20);
        match i {
            0 => {
                // кирка: ручка + боёк
                ui.rect(bx + bs * 0.46, by + bs * 0.30, 5.0 * s, bs * 0.46, ink);
                ui.rect(bx + bs * 0.26, by + bs * 0.26, bs * 0.48, 5.0 * s, ink);
                ui.rect(bx + bs * 0.24, by + bs * 0.30, 6.0 * s, bs * 0.16, ink);
            }
            1 => {
                let uv2 = texgen::tile_uv(blocks::face_tile(blocks::STONE, blocks::FACE_PY));
                ui.rect_uv(bx + bs * 0.26, by + bs * 0.26, bs * 0.48, bs * 0.48, uv2, [1.0, 1.0, 1.0, 1.0]);
            }
            2 => {
                // прыжок: стрелка вверх
                let ax = bx + bs * 0.5;
                ui.tri(
                    (ax, by + bs * 0.24),
                    (ax - bs * 0.22, by + bs * 0.50),
                    (ax + bs * 0.22, by + bs * 0.50),
                    ink,
                );
                ui.rect(ax - 4.0 * s, by + bs * 0.46, 8.0 * s, bs * 0.24, ink);
            }
            _ => {
                // пауза: две палочки
                ui.rect(bx + bs * 0.30, by + bs * 0.26, 7.0 * s, bs * 0.48, ink);
                ui.rect(bx + bs * 0.54, by + bs * 0.26, 7.0 * s, bs * 0.48, ink);
            }
        }
    }

    // Джойстик
    let (def_center, jr) = joystick_geom(w, h);
    let jc = if joy_active { joy_center } else { def_center };
    ui.circle(jc.0, jc.1, jr, [1.0, 1.0, 1.0, 0.10], 26);
    ui.ring(jc.0, jc.1, jr, 3.0 * s, [1.0, 1.0, 1.0, 0.32], 26);
    let knob = (jc.0 + game.joy[0] * jr * 0.55, jc.1 + game.joy[1] * jr * 0.55);
    ui.circle(knob.0, knob.1, jr * 0.26, [1.0, 1.0, 1.0, 0.55], 18);

    // Пауза
    if game.paused {
        ui.rect(0.0, 0.0, w, h, [0.03, 0.05, 0.09, 0.62]);
        let pw = (w * 0.42).min(460.0 * s);
        let ph = pw * 0.46;
        let px = w * 0.5 - pw * 0.5;
        let py = h * 0.5 - ph * 0.5;
        ui.rect(px, py, pw, ph, [0.09, 0.12, 0.16, 0.96]);
        ui.frame(px, py, pw, ph, 2.0 * s, [0.35, 0.85, 0.45, 1.0]);
        let r = ph * 0.16;
        let mx = w * 0.5 - r * 0.45;
        let my = h * 0.5 + ph * 0.10;
        ui.tri(
            (mx + r * 0.9, my),
            (mx - r * 0.5, my - r * 0.9),
            (mx - r * 0.5, my + r * 0.9),
            [0.75, 0.95, 0.80, 1.0],
        );
        let ts = ph * 0.16;
        let label = "PAUSED - TAP TO CONTINUE";
        let tw = Ui::text_width(ts, label);
        ui.text((w - tw) * 0.5, py + ph * 0.18, ts, label, [0.85, 0.92, 0.98, 0.95]);
    }

    // Отладка: fps, событий ввода, вектор джойстика, фокус окна
    let focus = FOCUS.load(std::sync::atomic::Ordering::Relaxed);
    let dbg = format!(
        "FPS {:.0}  TOUCH {}  JOY {:.1},{:.1}  FOCUS {}",
        game.fps, game.touch_events, game.joy[0], game.joy[1], focus
    );
    let ds = (11.0 * s).max(10.0);
    ui.text(10.0 * s, 8.0 * s, ds, &dbg, [1.0, 1.0, 1.0, 0.55]);
}

/// Главное меню
fn build_menu(ui: &mut Ui, touches: u32) {
    ui.clear();
    let w = ui.w;
    let h = ui.h;
    let s = ui.scale;

    ui.rect(0.0, 0.0, w, h, [0.04, 0.07, 0.12, 0.70]);

    let title = "RUSTCRAFT";
    let size = (h * 0.15).min(w * 0.085).max(40.0);
    let tw = Ui::text_width(size, title);
    let tx = (w - tw) * 0.5;
    let ty = h * 0.07;
    // тень и текст
    ui.text(tx + 3.0 * s, ty + 3.0 * s, size, title, [0.0, 0.0, 0.0, 0.45]);
    ui.text(tx, ty, size, title, [0.98, 0.92, 0.70, 1.0]);

    // Полоска блоков под заголовком
    let tiles: [u8; 6] = [
        blocks::GRASS,
        blocks::DIRT,
        blocks::STONE,
        blocks::LOG,
        blocks::LEAVES,
        blocks::SAND,
    ];
    let ts = (h * 0.085).min(w * 0.06);
    let gap = ts * 0.22;
    let row_w = 6.0 * ts + 5.0 * gap;
    let mut x = (w - row_w) * 0.5;
    let y = ty + size + h * 0.035;
    for b in tiles {
        let uv = texgen::tile_uv(blocks::face_tile(b, blocks::FACE_PY));
        ui.rect(x - 2.0 * s, y - 2.0 * s, ts + 4.0 * s, ts + 4.0 * s, [0.0, 0.0, 0.0, 0.55]);
        ui.rect_uv(x, y, ts, ts, uv, [1.0, 1.0, 1.0, 1.0]);
        x += ts + gap;
    }

    let buttons = menu_buttons(w, h);
    let labels = ["PLAY", "NEW WORLD", "EXIT"];
    for (i, &(bx, by, bw, bh)) in buttons.iter().enumerate() {
        ui.rect(bx, by, bw, bh, [0.10, 0.12, 0.16, 0.94]);
        ui.frame(bx, by, bw, bh, 2.0 * s, [0.45, 0.48, 0.54, 1.0]);
        let label = labels[i];
        let lsize = bh * 0.42;
        let lw = Ui::text_width(lsize, label);
        ui.text(
            bx + (bw - lw) * 0.5,
            by + (bh - lsize) * 0.5,
            lsize,
            label,
            [0.95, 0.97, 1.0, 1.0],
        );
    }

    let footer = format!("V{VERSION}   TOUCH {touches}");
    let fs = (13.0 * s).max(11.0);
    ui.text(14.0 * s, h - fs - 12.0 * s, fs, &footer, [0.80, 0.86, 0.92, 0.60]);
}

// ---------- Точки входа NativeActivity ----------

#[no_mangle]
pub unsafe extern "C" fn ANativeActivity_onCreate(
    activity: *mut ANativeActivity,
    saved_state: *mut c_void,
    saved_state_size: usize,
) {
    let _ = (saved_state, saved_state_size);
    if activity.is_null() {
        return;
    }
    let data = &mut *activity;
    ACTIVITY.lock().map(|mut g| *g = activity as usize).ok();
    let save_dir = cstr(data.internalDataPath);
    let ext_dir = cstr(data.externalDataPath);
    let obb_dir = cstr(data.obbPath);
    // Логи: первым делом obb — эту папку видно снаружи, а Android/data закрыт.
    log_init(vec![
        format!("{obb_dir}/{LOG_NAME}"),
        format!("{ext_dir}/{LOG_NAME}"),
        format!("{save_dir}/{LOG_NAME}"),
    ]);
    std::panic::set_hook(Box::new(|info| {
        logf(&format!("ПАНИКА: {info}"));
    }));
    logf(&format!(
        "onCreate: data='{save_dir}' ext='{ext_dir}' obb='{obb_dir}' sdk={}",
        data.sdkVersion
    ));

    let save_path = format!("{save_dir}/{SAVE_NAME}");
    let saved = std::fs::read(&save_path).unwrap_or_default();
    logf(&format!("сохранение: {} байт", saved.len()));
    let game = Game::from_save(&saved, 1337);
    logf(&format!(
        "мир готов, спавн {:.1},{:.1},{:.1}",
        game.player.pos.x, game.player.pos.y, game.player.pos.z
    ));

    let app = App {
        game,
        save_path,
        window: std::ptr::null_mut(),
        window_held: false,
        pending_release: std::ptr::null_mut(),
        display: std::ptr::null_mut(),
        surface: std::ptr::null_mut(),
        context: std::ptr::null_mut(),
        prog_world: 0,
        prog_ui: 0,
        tex: 0,
        ui_vbo: 0,
        u_mvp: -1,
        u_skycol: -1,
        u_daylight: -1,
        u_ui_ortho: -1,
        u_ui_tex: -1,
        u_ui_col: -1,
        u_ui_use_tex: -1,
        a_pos: -1,
        a_uv: -1,
        a_light: -1,
        ua_pos: -1,
        ua_uv: -1,
        ready: false,
        tried_init: false,
        in_menu: true,
        touches: 0,
        teardown_request: false,
        quit_request: false,
        last: Instant::now(),
        look: None,
        joy: None,
        joy_center: (0.0, 0.0),
        joy_radius: 80.0,
        frames: 0,
        fps_t: Instant::now(),
    };
    *APP.lock().unwrap() = Some(Box::new(app));

    // Подменяем колбэки. Порядок полей — как в native_activity.h.
    let cb = data.callbacks;
    if cb.is_null() {
        logf("onCreate: callbacks = null!");
        return;
    }
    (*cb).onStart = cb_noop;
    (*cb).onResume = cb_resume;
    (*cb).onPause = cb_pause;
    (*cb).onStop = cb_noop;
    (*cb).onInputQueueCreated = cb_input_queue_created;
    (*cb).onInputQueueDestroyed = cb_input_queue_destroyed;
    (*cb).onNativeWindowCreated = cb_window_created;
    (*cb).onNativeWindowResized = cb_window_created;
    (*cb).onNativeWindowDestroyed = cb_window_destroyed;
    (*cb).onNativeWindowRedrawNeeded = cb_window_redraw;
    (*cb).onWindowFocusChanged = cb_focus;
    (*cb).onDestroy = cb_destroy;
    logf("onCreate: колбэки установлены");

    // on_create обязан вернуться, иначе система не доставит колбэки окна.
    // Поэтому весь рендер живёт в фоновом потоке (EGL-контекст привязан к нему).
    std::thread::spawn(move || {
        let looper = unsafe { ALooper_prepare(0) };
        logf(&format!("поток рендера запущен, looper={:?}", looper));
        let mut tick: u64 = 0;
        let mut attached_q: usize = 0;
        loop {
            tick += 1;
            // Очередь ввода привязываем к looper этого потока (без колбэка:
            // готовность приходит как ident из ALooper_pollOnce).
            let q = INPUT_QUEUE.lock().map(|g| *g).unwrap_or(0);
            if q != attached_q {
                unsafe {
                    if attached_q != 0 {
                        AInputQueue_detachLooper(attached_q as *mut AInputQueue);
                    }
                    if q != 0 {
                        attach_input(q as *mut AInputQueue, looper);
                    }
                }
                attached_q = q;
            }
            // Ждём кадр или ввод, затем выгребаем все готовые события.
            // Если окна нет (свёрнуто) — спим долго, чтобы не жечь батарею.
            let active = match APP.lock() {
                Ok(g) => match g.as_ref() {
                    Some(app) => app.ready && !app.window.is_null(),
                    None => false,
                },
                Err(_) => false,
            };
            let first_wait = if active { FRAME_WAIT_MS } else { 120 };
            unsafe {
                // Ждём кадр или готовность ввода (нужен и для темпа 60 fps)
                let ident = ALooper_pollOnce(
                    first_wait,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                );
                // Диагностика: какие ident отдаёт looper (1 = очередь ввода).
                let n_ident = IDENT_LOG.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if n_ident < 25 || ident >= 0 {
                    logf(&format!(
                        "looper ident {ident}, фокус {}",
                        FOCUS.load(std::sync::atomic::Ordering::Relaxed)
                    ));
                }
                // Один заход всегда: hasEvents() на части прошивок врёт,
                // а getEvent при пустой очереди просто вернёт ошибку.
                if poll_input() {
                    // Ещё события — добираем, пока очередь готова
                    for _ in 0..7 {
                        if ALooper_pollOnce(
                            0,
                            std::ptr::null_mut(),
                            std::ptr::null_mut(),
                            std::ptr::null_mut(),
                        ) < 0
                        {
                            break;
                        }
                        if !poll_input() {
                            break;
                        }
                    }
                }
            }

            let mut alive = false;
            let mut need_init = false;
            let mut need_teardown = false;
            let mut quit = false;
            if let Ok(mut guard) = APP.lock() {
                match guard.as_mut() {
                    Some(app) => {
                        alive = true;
                        if app.teardown_request {
                            app.teardown_request = false;
                            need_teardown = true;
                        }
                        if app.quit_request {
                            quit = true;
                        } else if app.ready {
                            app.frame();
                        } else if !app.window.is_null() && !app.tried_init {
                            need_init = true;
                        }
                    }
                    None => alive = false,
                }
            }
            if need_teardown {
                if let Ok(mut guard) = APP.lock() {
                    if let Some(app) = guard.as_mut() {
                        // GL живёт только в этом потоке — рвём его здесь
                        app.teardown_gl();
                        // И только теперь отпускаем окно
                        if !app.pending_release.is_null() {
                            ANativeWindow_release(app.pending_release);
                            app.pending_release = std::ptr::null_mut();
                        }
                        logf("GL освобождён в потоке рендера");
                    }
                }
            }
            if need_init {
                if let Ok(mut guard) = APP.lock() {
                    if let Some(app) = guard.as_mut() {
                        app.init_gl();
                    }
                }
            }
            if quit {
                if let Ok(mut guard) = APP.lock() {
                    if let Some(app) = guard.as_mut() {
                        app.teardown_gl();
                        if !app.pending_release.is_null() {
                            ANativeWindow_release(app.pending_release);
                            app.pending_release = std::ptr::null_mut();
                        }
                        if app.window_held && !app.window.is_null() {
                            ANativeWindow_release(app.window);
                            app.window_held = false;
                        }
                    }
                    *guard = None;
                }
                logf("поток рендера: приложение закрыто");
                break;
            }
            if !alive {
                logf("поток рендера: приложение уничтожено");
                break;
            }
            if active && tick % 300 == 0 {
                let total = INPUT_SEQ.load(std::sync::atomic::Ordering::Relaxed);
                logf(&format!(
                    "кадр {tick}, очередь {attached_q}, событий ввода {total}, фокус {}",
                    FOCUS.load(std::sync::atomic::Ordering::Relaxed)
                ));
            }
        }
    });
}

// Очередь ввода сохраняем — её отдаёт колбэк onInputQueueCreated
static INPUT_QUEUE: Mutex<usize> = Mutex::new(0);
static INPUT_SEQ: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
static IDENT_LOG: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
static GEV_LOG: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

unsafe extern "C" fn cb_noop(_a: *mut ANativeActivity) {}

/// Фокус окна: без него система не отдаёт касания.
static FOCUS: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(-1);

unsafe extern "C" fn cb_focus(_a: *mut ANativeActivity, f: c_int) {
    FOCUS.store(f, std::sync::atomic::Ordering::Relaxed);
    logf(&format!("фокус окна: {f}"));
}

unsafe extern "C" fn cb_resume(_a: *mut ANativeActivity) {
    logf("onResume");
    if let Ok(mut g) = APP.lock() {
        if let Some(app) = g.as_mut() {
            app.last = Instant::now();
        }
    }
}

unsafe extern "C" fn cb_pause(_a: *mut ANativeActivity) {
    logf("onPause");
    if let Ok(mut g) = APP.lock() {
        if let Some(app) = g.as_mut() {
            if !app.game.paused {
                app.game.paused = true;
            }
            app.save();
        }
    }
}

unsafe extern "C" fn cb_input_queue_created(_a: *mut ANativeActivity, q: *mut AInputQueue) {
    if let Ok(mut g) = INPUT_QUEUE.lock() {
        *g = q as usize;
    }
    logf(&format!("очередь ввода создана {:?}", q));
}

unsafe extern "C" fn cb_input_queue_destroyed(_a: *mut ANativeActivity, _q: *mut AInputQueue) {
    if let Ok(mut g) = INPUT_QUEUE.lock() {
        *g = 0;
    }
    logf("очередь ввода уничтожена");
}

unsafe extern "C" fn cb_window_created(_a: *mut ANativeActivity, w: ANativeWindowPtr) {
    // Колбэк приходит из Java-потока: GL здесь нельзя, только запоминаем окно.
    logf(&format!("окно создано {:?}", w));
    if let Ok(mut g) = APP.lock() {
        if let Some(app) = g.as_mut() {
            // Старое окно не отпускаем тут: им ещё может пользоваться EGL
            // в потоке рендера. Отпустит он сам, после teardown_gl.
            if app.window_held && !app.window.is_null() && app.pending_release.is_null() {
                app.pending_release = app.window;
            }
            app.window = w;
            app.window_held = !w.is_null();
            if !w.is_null() {
                ANativeWindow_acquire(w);
            }
            app.ready = false;
            app.tried_init = false;
            app.last = Instant::now();
        }
    }
}

unsafe extern "C" fn cb_window_destroyed(_a: *mut ANativeActivity, _w: ANativeWindowPtr) {
    logf("окно уничтожено");
    // GL трогать нельзя: контекст принадлежит потоку рендера.
    if let Ok(mut g) = APP.lock() {
        if let Some(app) = g.as_mut() {
            app.ready = false;
            app.teardown_request = true;
            // Отпускание окна — тоже в потоке рендера, после teardown_gl
            if app.window_held && !app.window.is_null() {
                if app.pending_release.is_null() {
                    app.pending_release = app.window;
                }
            }
            app.window = std::ptr::null_mut();
            app.window_held = false;
        }
    }
}

unsafe extern "C" fn cb_window_redraw(_a: *mut ANativeActivity, _w: ANativeWindowPtr) {
    // Кадры рисует только поток рендера: вызов GL отсюда роняет приложение.
}

unsafe extern "C" fn cb_destroy(_a: *mut ANativeActivity) {
    logf("onDestroy: сохраняем и выходим");
    if let Ok(mut g) = APP.lock() {
        if let Some(app) = g.as_mut() {
            app.save();
            app.quit_request = true;
        }
    }
}

/// Забрать одно событие ввода из очереди.
/// Вызывать только когда looper сообщил о готовности очереди (ALooper_pollOnce >= 0),
/// иначе AInputQueue_getEvent заблокирует поток рендера.
pub unsafe fn poll_input() -> bool {
    let q = INPUT_QUEUE
        .lock()
        .ok()
        .map(|g| *g as *mut AInputQueue)
        .unwrap_or(std::ptr::null_mut());
    if q.is_null() {
        return false;
    }
    unsafe {
        let mut ev: *mut AInputEvent = std::ptr::null_mut();
        // 0 — успех, отрицательное — нет событий/ошибка
        let r = AInputQueue_getEvent(q, &mut ev);
        if r < 0 || ev.is_null() {
            let f = GEV_LOG.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if f < 12 {
                logf(&format!(
                    "getEvent: r={r} has={}",
                    AInputQueue_hasEvents(q)
                ));
            }
            return false;
        }
        let mut handled = 0;
        // Как в android_native_app_glue: сначала пред-диспетчеризация.
        if AInputQueue_preDispatchEvent(q, ev) == 0 {
            // Ошибка в обработке одного события не должна убивать поток рендера
            match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| handle_event(ev))) {
                Ok(h) => handled = h,
                Err(_) => {
                    logf("паника при обработке ввода (поймана)");
                    handled = 1;
                }
            }
        }
        AInputQueue_finishEvent(q, ev, handled);
        true
    }
}

/// Обработать одно событие. Возвращает 1, если событие поглощено.
unsafe fn handle_event(ev: *mut AInputEvent) -> c_int {
    let ty = AInputEvent_getType(ev);
    if ty == AINPUT_EVENT_TYPE_MOTION {
        let action = AMotionEvent_getAction(ev) & ACTION_MASK;
        let raw_n = AMotionEvent_getPointerCount(ev);
        // Защита: система иногда отдаёт неверное число указателей,
        // а Vec::with_capacity с ним паникует (capacity overflow).
        let n = if raw_n == 0 || raw_n > 32 { 1 } else { raw_n };
        let mut pts = Vec::with_capacity(n);
        for i in 0..n {
            pts.push((
                AMotionEvent_getPointerId(ev, i),
                AMotionEvent_getX(ev, i),
                AMotionEvent_getY(ev, i),
            ));
        }
        // Диагностика: первые события ввода и все «нажатия»
        let seq = INPUT_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if seq < 30 || action != ACTION_MOVE {
            let p = pts.first().map(|p| (p.1, p.2)).unwrap_or((0.0, 0.0));
            logf(&format!(
                "ввод #{seq}: action={action} точек={raw_n} ({:.0},{:.0})",
                p.0, p.1
            ));
        }
        if let Ok(mut g) = APP.lock() {
            if let Some(app) = g.as_mut() {
                app.on_touch(action, &pts);
            }
        }
        return 1;
    } else if ty == AINPUT_EVENT_TYPE_KEY {
        if let Ok(mut g) = APP.lock() {
            if let Some(app) = g.as_mut() {
                if app.on_key(ev) {
                    return 1;
                }
            }
        }
    }
    0
}

/// Прикрепить очередь ввода к looper текущего потока.
/// Колбэк не передаём: по документации ALooper он вызывается только при
/// ident == ALOOPER_POLL_CALLBACK (-2), а нам нужен обычный ident.
pub unsafe fn attach_input(q: *mut AInputQueue, looper: *mut ALooper) {
    if q.is_null() || looper.is_null() {
        return;
    }
    AInputQueue_attachLooper(q, looper, LOOPER_ID_INPUT, None, std::ptr::null_mut());
    logf("очередь ввода прикреплена к looper рендера");
}
