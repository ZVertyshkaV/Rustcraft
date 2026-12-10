//! Android NativeActivity: ANativeActivity_onCreate + EGL/GLES2 + игровой цикл.

mod ffi;

use ffi::*;
use rustcraft_core::blocks;
use rustcraft_core::hud::Ui;
use rustcraft_core::texgen;
use rustcraft_core::Game;
use std::os::raw::{c_char, c_int, c_void};
use std::sync::Mutex;

const SAVE_NAME: &str = "world.rcw";

struct App {
    game: Game,
    save_path: String,
    window: ANativeWindowPtr,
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
    a_pos: i32,
    a_uv: i32,
    a_light: i32,
    ua_pos: i32,
    ua_uv: i32,
    ready: bool,
    tried_init: bool,
    last: std::time::Instant,
    // ввод
    look: Option<(i32, f32, f32)>,
    joy: Option<i32>,
    joy_center: (f32, f32),
    joy_radius: f32,
    tilted: bool,
}

unsafe impl Send for App {}

static APP: Mutex<Option<Box<App>>> = Mutex::new(None);

fn cstr(p: *const c_char) -> String {
    if p.is_null() {
        return String::new();
    }
    unsafe { std::ffi::CStr::from_ptr(p).to_string_lossy().to_string() }
}

fn gl_msg(prefix: &str, buf: &[c_char]) {
    let s = unsafe { std::ffi::CStr::from_ptr(buf.as_ptr()) }.to_string_lossy();
    log_msg(LOG_ERROR, &format!("{prefix}: {s}"));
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
void main() {
    gl_FragColor = uColor;
}
"#;

impl App {
    fn init_gl(&mut self) {
        log_msg(LOG_INFO, "init_gl: старт");
        unsafe {
            let dpy = eglGetDisplay(std::ptr::null_mut());
            log_msg(LOG_INFO, "init_gl: eglGetDisplay");
            let mut ma = 0;
            let mut mi = 0;
            if eglInitialize(dpy, &mut ma, &mut mi) == 0 {
                log_msg(LOG_ERROR, "eglInitialize failed");
                return;
            }
            let attrs = [
                EGL_RED_SIZE, 8, EGL_GREEN_SIZE, 8, EGL_BLUE_SIZE, 8, EGL_ALPHA_SIZE, 8,
                EGL_DEPTH_SIZE, 16, EGL_RENDERABLE_TYPE, EGL_OPENGL_ES2_BIT,
                EGL_SURFACE_TYPE, EGL_WINDOW_BIT, EGL_NONE,
            ];
            let mut cfg: EGLConfig = std::ptr::null_mut();
            let mut n = 0;
            eglChooseConfig(dpy, attrs.as_ptr(), &mut cfg, 1, &mut n);
            if n == 0 {
                log_msg(LOG_ERROR, "eglChooseConfig failed");
                return;
            }
            log_msg(LOG_INFO, &format!("init_gl: окно {:?}", self.window));
            let surf = eglCreateWindowSurface(dpy, cfg, self.window, std::ptr::null());
            if surf.is_null() {
                log_msg(LOG_ERROR, "eglCreateWindowSurface failed");
                return;
            }
            let ctx_attrs = [EGL_CONTEXT_CLIENT_VERSION, 2, EGL_NONE];
            let ctx = eglCreateContext(dpy, cfg, std::ptr::null_mut(), ctx_attrs.as_ptr());
            if ctx.is_null() {
                log_msg(LOG_ERROR, "eglCreateContext failed");
                return;
            }
            if eglMakeCurrent(dpy, surf, surf, ctx) == 0 {
                log_msg(LOG_ERROR, "eglMakeCurrent failed");
                return;
            }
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

            let u = |name: &str| -> i32 {
                let c = std::ffi::CString::new(name).unwrap();
                glGetUniformLocation(self.prog_world, c.as_ptr())
            };
            let uu = |name: &str| -> i32 {
                let c = std::ffi::CString::new(name).unwrap();
                glGetUniformLocation(self.prog_ui, c.as_ptr())
            };
            let a = |name: &str| -> i32 {
                let c = std::ffi::CString::new(name).unwrap();
                glGetAttribLocation(self.prog_world, c.as_ptr())
            };
            let aa = |name: &str| -> i32 {
                let c = std::ffi::CString::new(name).unwrap();
                glGetAttribLocation(self.prog_ui, c.as_ptr())
            };
            self.u_mvp = u("uMVP");
            self.u_skycol = u("uSkyCol");
            self.u_daylight = u("uDaylight");
            self.u_ui_ortho = uu("uOrtho");
            self.u_ui_tex = uu("uTex");
            self.u_ui_col = uu("uColor");
            self.a_pos = a("aPos");
            self.a_uv = a("aUV");
            self.a_light = a("aLight");
            self.ua_pos = aa("aPos");
            self.ua_uv = aa("aUV");
            self.ready = true;
            log_msg(LOG_INFO, "GL инициализирован");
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
            if w < 2.0 || h < 2.0 || !self.ready {
                return;
            }
            if (w - self.game.screen_w).abs() > 1.0 || (h - self.game.screen_h).abs() > 1.0 {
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
            let c = std::ffi::CString::new("uTex").unwrap();
            let loc = glGetUniformLocation(self.prog_world, c.as_ptr());
            glUniform1i(loc, 0);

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

            // HUD
            let mut ui = Ui::new(w, h);
            let mut verts: Vec<f32> = Vec::with_capacity(8192);
            build_ui(&self.game, &mut ui, &mut verts);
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
                (verts.len() * 4) as isize,
                verts.as_ptr() as *const c_void,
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
            let mut i = 0usize;
            while i + 48 <= verts.len() {
                let col = &verts[i + 4..i + 8];
                glUniform4f(self.u_ui_col, col[0], col[1], col[2], col[3]);
                glDrawArrays(GL_TRIANGLES, (i / 8) as i32, 6);
                i += 48;
            }
            glDisable(GL_BLEND);
            eglSwapBuffers(self.display, self.surface);
        }
    }

    fn frame(&mut self) {
        if self.window.is_null() || !self.ready {
            return;
        }
        let now = std::time::Instant::now();
        let dt = (now - self.last).as_secs_f32().min(0.05);
        self.last = now;
        if !self.game.paused {
            self.game.update(dt);
        }
        for _ in 0..6 {
            self.game.rebuild_dirty();
        }
        self.upload_dirty();
        self.render();
    }

    fn on_touch(&mut self, action: i32, pointers: &[(i32, f32, f32)]) {
        let (w, h) = (self.game.screen_w, self.game.screen_h);
        if w < 2.0 {
            return;
        }
        match action {
            ACTION_DOWN => {
                let Some(&(id, x, y)) = pointers.first() else { return };
                if self.game.paused {
                    let s = self.game.ui.scale;
                    let pw = 380.0 * s;
                    let ph = 130.0 * s;
                    let px = w * 0.5 - pw * 0.5;
                    let py = h * 0.5 - ph * 0.5;
                    if x > px && x < px + pw && y > py && y < py + ph {
                        self.game.paused = false;
                    }
                    return;
                }
                let s = self.game.ui.scale;
                let (bw, bh) = (86.0 * s, 86.0 * s);
                let bx = w - bw - 22.0 * s;
                for i in 0..4usize {
                    let by = h * 0.42 - i as f32 * (bh + 16.0 * s);
                    if x > bx && x < bx + bw && y > by && y < by + bh {
                        match i {
                            0 => self.game.press_dig(),
                            1 => self.game.press_place(),
                            2 => self.game.jump_held = true,
                            _ => {
                                self.game.paused = true;
                                let _ = std::fs::write(&self.save_path, self.game.save_data());
                            }
                        }
                        return;
                    }
                }
                let slots = 12usize;
                let sw = (w * 0.88) / slots as f32;
                let total = sw * slots as f32;
                let x0 = (w - total) * 0.5;
                let y0 = h - sw * 0.9 - 8.0;
                if y > y0 - 12.0 && y < y0 + sw && x > x0 && x < x0 + total {
                    self.game.selected = (((x - x0) / sw) as usize).min(slots - 1);
                    return;
                }
                if x < w * 0.5 && y > h * 0.45 {
                    self.joy = Some(id);
                    self.joy_center = (w * 0.15, h * 0.74);
                    self.joy_radius = (h * 0.15).max(56.0);
                    self.tilted = false;
                } else {
                    self.look = Some((id, x, y));
                }
            }
            ACTION_POINTER_DOWN => {
                // Второй палец
                if let Some(&(id, x, y)) = pointers.last() {
                    if self.joy.is_none() && x < w * 0.5 && y > h * 0.45 {
                        self.joy = Some(id);
                        self.joy_center = (w * 0.15, h * 0.74);
                        self.joy_radius = (h * 0.15).max(56.0);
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
                        let dx = (x - self.joy_center.0) / self.joy_radius;
                        let dy = (y - self.joy_center.1) / self.joy_radius;
                        let l = (dx * dx + dy * dy).sqrt();
                        self.game.joy = if l > 1.0 { [dx / l, dy / l] } else { [dx, dy] };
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
                if self.joy == up_id {
                    self.joy = None;
                    self.game.joy = [0.0, 0.0];
                }
                if action == ACTION_UP {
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
            if act == AKEY_EVENT_ACTION_DOWN {
                if code == AKEYCODE_BACK || code == AKEYCODE_ESCAPE {
                    self.game.paused = !self.game.paused;
                    let _ = std::fs::write(&self.save_path, self.game.save_data());
                    return true;
                }
            }
            false
        }
    }
}

fn build_ui(game: &Game, ui: &mut Ui, out: &mut Vec<f32>) {
    ui.clear();
    let w = ui.w;
    let h = ui.h;
    let s = ui.scale;

    let cx = w * 0.5;
    let cy = h * 0.5;
    let t = 2.0 * s;
    let col = [1.0, 1.0, 1.0, 0.8];
    ui.rect(cx - 10.0 * s, cy - t * 0.5, 20.0 * s, t, col);
    ui.rect(cx - t * 0.5, cy - 10.0 * s, t, 20.0 * s, col);

    let slots = 12usize;
    let sw = (w * 0.88) / slots as f32;
    let total = sw * slots as f32;
    let x0 = (w - total) * 0.5;
    let y0 = h - sw * 0.9 - 8.0;
    for i in 0..slots {
        let x = x0 + i as f32 * sw;
        let sel = i == game.selected;
        let bg = if sel { [0.20, 0.20, 0.22, 0.92] } else { [0.08, 0.08, 0.10, 0.68] };
        ui.rect(x + 2.0, y0, sw - 4.0, sw * 0.9, bg);
        let block = game.hotbar[i].block;
        let tile = blocks::face_tile(block, blocks::FACE_PY);
        let uv = texgen::tile_uv(tile);
        ui.rect_uv(x + sw * 0.17, y0 + sw * 0.11, sw * 0.66, sw * 0.66, uv, [1.0, 1.0, 1.0, 1.0]);
        if sel {
            ui.frame(x + 2.0, y0, sw - 4.0, sw * 0.9, 2.5 * s, [1.0, 0.85, 0.2, 1.0]);
        }
        if !game.creative && game.hotbar[i].count <= 0 {
            ui.rect(x + 2.0, y0, sw - 4.0, sw * 0.9, [0.0, 0.0, 0.0, 0.55]);
        }
    }

    let (bw, bh) = (86.0 * s, 86.0 * s);
    let bx = w - bw - 22.0 * s;
    for i in 0..4 {
        let by = h * 0.42 - i as f32 * (bh + 16.0 * s);
        ui.rect(bx, by, bw, bh, [0.0, 0.0, 0.0, 0.42]);
        ui.frame(bx, by, bw, bh, 2.0 * s, [1.0, 1.0, 1.0, 0.55]);
        match i {
            0 => {
                ui.rect(bx + bw * 0.28, by + bh * 0.46, bw * 0.44, 5.0 * s, [0.92, 0.82, 0.5, 0.95]);
                ui.rect(bx + bw * 0.46, by + bh * 0.28, 5.0 * s, bh * 0.46, [0.72, 0.58, 0.38, 0.95]);
            }
            1 => {
                let uv2 = texgen::tile_uv(blocks::face_tile(blocks::STONE, blocks::FACE_PY));
                ui.rect_uv(bx + bw * 0.28, by + bh * 0.28, bw * 0.44, bh * 0.44, uv2, [1.0, 1.0, 1.0, 1.0]);
            }
            2 => {
                let ax = bx + bw * 0.5;
                ui.rect(ax - 2.5 * s, by + bh * 0.30, 5.0 * s, bh * 0.28, [1.0, 1.0, 1.0, 0.95]);
                for k in 0..3 {
                    let ww = (14.0 - k as f32 * 4.0) * s;
                    ui.rect(ax - ww * 0.5, by + bh * (0.28 + k as f32 * 0.05), ww, 3.0 * s, [1.0, 1.0, 1.0, 0.95]);
                }
            }
            _ => {
                ui.rect(bx + bw * 0.32, by + bh * 0.26, 7.0 * s, bh * 0.46, [1.0, 1.0, 1.0, 0.9]);
                ui.rect(bx + bw * 0.52, by + bh * 0.26, 7.0 * s, bh * 0.46, [1.0, 1.0, 1.0, 0.9]);
            }
        }
    }

    let jc = (w * 0.15, h * 0.74);
    let jr = (h * 0.15).max(56.0);
    ui.circle(jc.0, jc.1, jr, [1.0, 1.0, 1.0, 0.10], 26);
    ui.ring(jc.0, jc.1, jr, 3.0 * s, [1.0, 1.0, 1.0, 0.32], 26);
    let knob = (jc.0 + game.joy[0] * jr * 0.55, jc.1 + game.joy[1] * jr * 0.55);
    ui.circle(knob.0, knob.1, jr * 0.26, [1.0, 1.0, 1.0, 0.5], 18);

    if game.paused {
        ui.rect(0.0, 0.0, w, h, [0.04, 0.06, 0.10, 0.6]);
        let pw = 380.0 * s;
        let ph = 130.0 * s;
        let px = w * 0.5 - pw * 0.5;
        let py = h * 0.5 - ph * 0.5;
        ui.rect(px, py, pw, ph, [0.10, 0.14, 0.18, 0.95]);
        ui.frame(px, py, pw, ph, 2.0 * s, [0.35, 0.85, 0.45, 1.0]);
        ui.rect(px + pw * 0.5 - 70.0 * s, py + ph * 0.45, 140.0 * s, 46.0 * s, [0.25, 0.65, 0.32, 0.95]);
    }

    out.clear();
    out.extend_from_slice(&ui.verts);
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
    let data = &mut *(activity as *mut ANativeActivity);
    let save_dir = cstr(data.internalDataPath);
    let save_path = format!("{save_dir}/{SAVE_NAME}");
    let saved = std::fs::read(&save_path).unwrap_or_default();
    let game = Game::from_save(&saved, 1337);

    let app = App {
        game,
        save_path,
        window: std::ptr::null_mut(),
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
        a_pos: -1,
        a_uv: -1,
        a_light: -1,
        ua_pos: -1,
        ua_uv: -1,
        ready: false,
        tried_init: false,
        last: std::time::Instant::now(),
        look: None,
        joy: None,
        joy_center: (0.0, 0.0),
        joy_radius: 80.0,
        tilted: false,
    };
    *APP.lock().unwrap() = Some(Box::new(app));

    // Регистрируем свои колбэки
    let cb = data.callbacks;
    (*cb).onInputQueueCreated = cb_input_queue_created;
    (*cb).onInputQueueDestroyed = cb_input_queue_destroyed;
    (*cb).onNativeWindowCreated = cb_window_created;
    (*cb).onNativeWindowDestroyed = cb_window_destroyed;
    (*cb).onNativeWindowRedrawNeeded = cb_window_redraw;
    (*cb).onDestroy = cb_destroy;

    // on_create обязан вернуться, иначе система не доставит колбэки окна.
    // Поэтому весь рендер живёт в фоновом потоке (EGL-контекст привязан к нему).
    std::thread::spawn(move || {
        // Looper этого потока: к нему привязываем очередь ввода
        // Looper готовим первым делом, а очередь привязываем позже,
        // когда система её создаст (иначе падение на attachLooper).
        let looper = unsafe { ALooper_prepare(0) };
        let mut attached = false;
        let mut it = 0u32;
        loop {
            it += 1;
            if !attached {
                let q = INPUT_QUEUE
                    .lock()
                    .map(|g| *g as *mut AInputQueue)
                    .unwrap_or(std::ptr::null_mut());
                if !q.is_null() {
                    unsafe { attach_input(q, looper) };
                    attached = true;
                }
            }
            // Обрабатываем ввод и оконные сообщения этого потока
            unsafe {
                ALooper_pollOnce(0, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut());
            }
            if it % 300 == 0 {
                if let Ok(g) = APP.lock() {
                    if let Some(a) = g.as_ref() {
                        log_msg(LOG_INFO, &format!("тик {} window={:?} ready={}", it, a.window, a.ready));
                    }
                }
            }
            let mut alive = false;
            let mut need_init = false;
            if let Ok(mut guard) = APP.lock() {
                match guard.as_mut() {
                    Some(app) => {
                        alive = true;
                        if !app.ready && !app.window.is_null() && !app.tried_init {
                            need_init = true;
                        } else if app.ready {
                            app.frame();
                        }
                    }
                    None => alive = false,
                }
            }
            if need_init {
                if let Ok(mut guard) = APP.lock() {
                    if let Some(app) = guard.as_mut() {
                        app.init_gl();
                    }
                }
            }
            if !alive {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    });
}

// Очередь ввода сохраняем — её отдаёт колбэк onInputQueueCreated
static INPUT_QUEUE: Mutex<usize> = Mutex::new(0);

unsafe extern "C" fn cb_input_queue_created(_a: *mut ANativeActivity, q: *mut AInputQueue) {
    if let Ok(mut g) = INPUT_QUEUE.lock() {
        *g = q as usize;
    }
    log_msg(LOG_INFO, "очередь ввода создана");
}

unsafe extern "C" fn cb_input_queue_destroyed(_a: *mut ANativeActivity, _q: *mut AInputQueue) {
    if let Ok(mut g) = INPUT_QUEUE.lock() {
        *g = 0;
    }
}

unsafe extern "C" fn cb_window_created(_a: *mut ANativeActivity, w: ANativeWindowPtr) {
    // Внимание: колбэк приходит из Java-потока. GL здесь вызывать нельзя —
    // только запоминаем окно, инициализацию сделает поток рендера.
    log_msg(LOG_INFO, "окно создано");
    if let Ok(mut g) = APP.lock() {
        if let Some(app) = g.as_mut() {
            app.window = w;
            app.ready = false;
            app.tried_init = false;
        }
    }
}

unsafe extern "C" fn cb_window_destroyed(_a: *mut ANativeActivity, _w: ANativeWindowPtr) {
    if let Ok(mut g) = APP.lock() {
        if let Some(app) = g.as_mut() {
            app.ready = false;
        }
    }
}

unsafe extern "C" fn cb_window_redraw(_a: *mut ANativeActivity, _w: ANativeWindowPtr) {
    if let Ok(mut g) = APP.lock() {
        if let Some(app) = g.as_mut() {
            app.frame();
        }
    }
}

unsafe extern "C" fn cb_destroy(_a: *mut ANativeActivity) {
    if let Ok(mut g) = APP.lock() {
        if let Some(app) = g.as_mut() {
            let _ = std::fs::write(&app.save_path, app.game.save_data());
        }
        *g = None;
    }
}

/// Забрать все накопившиеся события ввода (вызывается из looper потока рендера)
pub unsafe fn poll_input() {
    let q = INPUT_QUEUE.lock().ok().map(|g| *g as *mut AInputQueue).unwrap_or(std::ptr::null_mut());
    if q.is_null() {
        return;
    }
    unsafe {
        loop {
            let mut ev: *mut AInputEvent = std::ptr::null_mut();
            // 0 — успех, отрицательное — нет событий/ошибка
            let r = AInputQueue_getEvent(q, &mut ev);
            if r < 0 || ev.is_null() {
                break;
            }
            let mut handled = 0;
            if AInputEvent_getType(ev) == AINPUT_EVENT_TYPE_MOTION {
                let action = AMotionEvent_getAction(ev) & ACTION_MASK;
                let n = AMotionEvent_getPointerCount(ev);
                let mut pts = Vec::with_capacity(n);
                for i in 0..n {
                    pts.push((
                        AMotionEvent_getPointerId(ev, i),
                        AMotionEvent_getX(ev, i),
                        AMotionEvent_getY(ev, i),
                    ));
                }
                if let Ok(mut g) = APP.lock() {
                    if let Some(app) = g.as_mut() {
                        app.on_touch(action, &pts);
                    }
                }
                handled = 1;
            } else if AInputEvent_getType(ev) == AINPUT_EVENT_TYPE_KEY {
                if let Ok(mut g) = APP.lock() {
                    if let Some(app) = g.as_mut() {
                        if app.on_key(ev) {
                            handled = 1;
                        }
                    }
                }
            }
            AInputQueue_finishEvent(q, ev, handled);
        }
    }
}

/// Колбэк looper: пришли события ввода
unsafe extern "C" fn input_ready(_fd: c_int, _events: c_int, _data: *mut c_void) {
    poll_input();
}

/// Прикрепить очередь ввода к looper текущего потока
pub unsafe fn attach_input(q: *mut AInputQueue, looper: *mut ALooper) {
    if q.is_null() || looper.is_null() {
        return;
    }
    AInputQueue_attachLooper(q, looper, 1, Some(input_ready), std::ptr::null_mut());
    log_msg(LOG_INFO, "очередь ввода прикреплена к looper рендера");
}

















