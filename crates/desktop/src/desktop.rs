//! Десктопный клиент RustCraft: окно, OpenGL, игровой цикл, ввод.
use rustcraft_core::*;
use glow::HasContext as _;
use raw_window_handle::{HasDisplayHandle, HasWindowHandle};
use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::*;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowAttributes};

fn cast_slice<T>(slice: &[T]) -> &[u8] {
    unsafe {
        std::slice::from_raw_parts(
            slice.as_ptr() as *const u8,
            slice.len() * std::mem::size_of::<T>(),
        )
    }
}

const TARGET_FPS: f32 = 60.0;
const FRAME_TIME: Duration = Duration::from_nanos((1_000_000_000.0 / TARGET_FPS) as u64);

struct GlContext {
    gl: Arc<glow::Context>,
    program: glow::Program,
    vao: glow::VertexArray,
    vbo: glow::Buffer,
    u_vp: glow::UniformLocation,
    u_atlas: glow::UniformLocation,
    u_tint: glow::UniformLocation,
    u_fog: glow::UniformLocation,
    u_sky: glow::UniformLocation,
    atlas_tex: glow::Texture,
    vertex_count: i32,
}

impl GlContext {
    fn new(gl: Arc<glow::Context>, atlas: &[u8]) -> Result<Self, String> {
        unsafe {
            // Шейдеры
            let vs_src = include_str!("shaders/vert.glsl");
            let fs_src = include_str!("shaders/frag.glsl");

            let program = gl.create_program()?;
            let vs = gl.create_shader(glow::VERTEX_SHADER)?;
            gl.shader_source(vs, vs_src);
            gl.compile_shader(vs);
            if !gl.get_shader_compile_status(vs) {
                return Err(format!("VS compile error: {}", gl.get_shader_info_log(vs)));
            }
            let fs = gl.create_shader(glow::FRAGMENT_SHADER)?;
            gl.shader_source(fs, fs_src);
            gl.compile_shader(fs);
            if !gl.get_shader_compile_status(fs) {
                return Err(format!("FS compile error: {}", gl.get_shader_info_log(fs)));
            }
            gl.attach_shader(program, vs);
            gl.attach_shader(program, fs);
            gl.link_program(program);
            if !gl.get_program_link_status(program) {
                return Err(format!("Program link error: {}", gl.get_program_info_log(program)));
            }
            gl.delete_shader(vs);
            gl.delete_shader(fs);

            // VAO/VBO
            let vao = gl.create_vertex_array()?;
            gl.bind_vertex_array(Some(vao));

            let vbo = gl.create_buffer()?;
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));

            // Атрибуты: pos3, uv2, light3 = 8 floats
            let stride = 8 * 4;
            gl.enable_vertex_attrib_array(0);
            gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, stride, 0);
            gl.enable_vertex_attrib_array(1);
            gl.vertex_attrib_pointer_f32(1, 2, glow::FLOAT, false, stride, 3 * 4);
            gl.enable_vertex_attrib_array(2);
            gl.vertex_attrib_pointer_f32(2, 3, glow::FLOAT, false, stride, 5 * 4);

            gl.bind_vertex_array(None);
            gl.bind_buffer(glow::ARRAY_BUFFER, None);

            // Uniforms
            let u_vp = gl.get_uniform_location(program, "u_vp").unwrap();
            let u_atlas = gl.get_uniform_location(program, "u_atlas").unwrap();
            let u_tint = gl.get_uniform_location(program, "u_tint").unwrap();
            let u_fog = gl.get_uniform_location(program, "u_fog").unwrap();
            let u_sky = gl.get_uniform_location(program, "u_sky").unwrap();

            // Атлас текстуры
            let atlas_tex = gl.create_texture()?;
            gl.bind_texture(glow::TEXTURE_2D, Some(atlas_tex));
            gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::RGBA as i32,
                ATLAS as i32,
                ATLAS as i32,
                0,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(Some(atlas)),
            );
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::NEAREST as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::NEAREST as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);
            gl.bind_texture(glow::TEXTURE_2D, None);

            gl.enable(glow::DEPTH_TEST);
            gl.enable(glow::CULL_FACE);
            gl.cull_face(glow::BACK);
            gl.front_face(glow::CCW);
            gl.enable(glow::BLEND);
            gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);

            Ok(Self {
                gl,
                program,
                vao,
                vbo,
                u_vp,
                u_atlas,
                u_tint,
                u_fog,
                u_sky,
                atlas_tex,
                vertex_count: 0,
            })
        }
    }

    fn update_mesh(&self, vertices: &[f32]) {
        unsafe {
            self.gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.vbo));
            self.gl.buffer_data_u8_slice(
                glow::ARRAY_BUFFER,
                cast_slice(vertices),
                glow::DYNAMIC_DRAW,
            );
            self.gl.bind_buffer(glow::ARRAY_BUFFER, None);
        }
        self.vertex_count = (vertices.len() / 8) as i32;
    }

    fn draw(&self, vp: &[f32; 16], tint: V3, fog_near: f32, fog_far: f32, sky: V3) {
        if self.vertex_count == 0 {
            return;
        }
        unsafe {
            self.gl.use_program(Some(self.program));
            self.gl.bind_vertex_array(Some(self.vao));

            // VP matrix (column-major)
            self.gl.uniform_matrix_4_f32_slice(Some(&self.u_vp), false, vp);

            self.gl.uniform_1_i32(Some(&self.u_atlas), 0);
            self.gl.active_texture(glow::TEXTURE0);
            self.gl.bind_texture(glow::TEXTURE_2D, Some(self.atlas_tex));

            self.gl.uniform_3_f32(Some(&self.u_tint), tint.x, tint.y, tint.z);
            self.gl.uniform_2_f32(Some(&self.u_fog), fog_near, fog_far);
            self.gl.uniform_3_f32(Some(&self.u_sky), sky.x, sky.y, sky.z);

            // Два прохода: непрозрачные + прозрачные (альфа)
            self.gl.disable(glow::BLEND);
            self.gl.depth_mask(true);
            self.gl.draw_arrays(glow::TRIANGLES, 0, self.vertex_count);

            self.gl.enable(glow::BLEND);
            self.gl.depth_mask(false);
            self.gl.draw_arrays(glow::TRIANGLES, 0, self.vertex_count);
            self.gl.depth_mask(true);

            self.gl.bind_vertex_array(None);
            self.gl.use_program(None);
        }
    }
}

struct DesktopApp {
    event_loop: Option<EventLoop<()>>,
    window: Option<Arc<Window>>,
    gl_ctx: Option<GlContext>,
    game: Option<Game>,
    last_frame: Instant,
    mouse_grabbed: bool,
    first_mouse: bool,
    last_cursor_pos: (f64, f64),
    keys_pressed: std::collections::HashSet<KeyCode>,
}

impl DesktopApp {
    fn new() -> Self {
        Self {
            event_loop: None,
            window: None,
            gl_ctx: None,
            game: None,
            last_frame: Instant::now(),
            mouse_grabbed: false,
            first_mouse: true,
            last_cursor_pos: (0.0, 0.0),
            keys_pressed: std::collections::HashSet::new(),
        }
    }

    fn init_window(&mut self, el: &ActiveEventLoop) -> Result<(), String> {
        let attrs = WindowAttributes::default()
            .with_title("RustCraft")
            .with_inner_size(PhysicalSize::new(1280, 720))
            .with_resizable(true);
        let window = Arc::new(el.create_window(attrs).map_err(|e| e.to_string())?);
        self.window = Some(window.clone());

        // Создаём OpenGL контекст через winit + glow
        use winit::platform::windows::WindowAttributesExtWindows;
        let display_handle = window.display_handle().map_err(|e| e.to_string())?;
        let window_handle = window.window_handle().map_err(|e| e.to_string())?;

        let gl_config = glow::Config::default();
        let gl = unsafe {
            glow::Context::from_wgl_display_handle(display_handle, window_handle, &gl_config)
                .map_err(|e| e.to_string())?
        };
        let gl = Arc::new(gl);

        // Инициализируем игру
        let mut game = Game::new(1337);
        game.world.ensure_around(game.player.pos.x, game.player.pos.z, 4);
        for _ in 0..60 {
            game.rebuild_dirty();
        }
        game.set_size(1280.0, 720.0);
        let atlas = texgen::build_atlas();

        let gl_ctx = GlContext::new(gl.clone(), &atlas)?;
        self.gl_ctx = Some(gl_ctx);
        self.game = Some(game);
        self.last_frame = Instant::now();

        // Граб мыши
        window.set_cursor_grab(winit::window::CursorGrabMode::Confined).ok();
        window.set_cursor_visible(false);
        self.mouse_grabbed = true;

        Ok(())
    }

    fn handle_input(&mut self, dt: f32) {
        let Some(game) = &mut self.game else { return };
        let mut wish = [0.0f32, 0.0f32];
        let mut jump = false;
        let mut sprint = false;

        for key in &self.keys_pressed {
            match key {
                KeyCode::KeyW => wish[1] += 1.0,
                KeyCode::KeyS => wish[1] -= 1.0,
                KeyCode::KeyA => wish[0] -= 1.0,
                KeyCode::KeyD => wish[0] += 1.0,
                KeyCode::Space => jump = true,
                KeyCode::ShiftLeft => sprint = true,
                KeyCode::KeyF => game.flying = !game.flying,
                KeyCode::KeyC => game.creative = !game.creative,
                KeyCode::Digit1 => game.selected = 0,
                KeyCode::Digit2 => game.selected = 1,
                KeyCode::Digit3 => game.selected = 2,
                KeyCode::Digit4 => game.selected = 3,
                KeyCode::Digit5 => game.selected = 4,
                KeyCode::Digit6 => game.selected = 5,
                KeyCode::Digit7 => game.selected = 6,
                KeyCode::Digit8 => game.selected = 7,
                KeyCode::Digit9 => game.selected = 8,
                KeyCode::KeyQ => game.selected = 9,
                KeyCode::KeyE => game.selected = 10,
                KeyCode::KeyR => game.selected = 11,
                KeyCode::Escape => {
                    if self.mouse_grabbed {
                        if let Some(w) = &self.window {
                            w.set_cursor_grab(winit::window::CursorGrabMode::None).ok();
                            w.set_cursor_visible(true);
                            self.mouse_grabbed = false;
                        }
                    }
                }
                _ => {}
            }
        }

        // Нормализация wish
        let len = (wish[0] * wish[0] + wish[1] * wish[1]).sqrt();
        if len > 0.0 {
            wish[0] /= len;
            wish[1] /= len;
        }

        game.joy = wish;
        game.jump_held = jump;

        // Sprint логика как в update()
        let sprint_active = wish[0] * wish[0] + wish[1] * wish[1] > 0.85 || sprint;

        if game.flying {
            // Flying handled in Game::update
        }
    }

    fn handle_mouse_motion(&mut self, dx: f64, dy: f64) {
        if !self.mouse_grabbed {
            return;
        }
        let Some(game) = &mut self.game else { return };
        let sensitivity = 0.002;
        game.player.yaw -= dx as f32 * sensitivity;
        game.player.pitch = game.player.pitch - dy as f32 * sensitivity;
        game.player.pitch = game.player.pitch.clamp(-1.54, 1.54);
    }

    fn render(&mut self) {
        let Some(game) = &mut self.game else { return };
        let Some(gl_ctx) = &self.gl_ctx else { return };
        let Some(window) = &self.window else { return };

        let size = window.inner_size();
        if size.width == 0 || size.height == 0 {
            return;
        }

        // Обновляем игру
        let now = Instant::now();
        let dt = (now - self.last_frame).as_secs_f32().min(0.05);
        self.last_frame = now;

        self.handle_input(dt);
        game.update(dt);
        game.rebuild_dirty();

        // Собираем вершины всех чанков
        let mut vertices = Vec::new();
        for c in game.world.chunks.values() {
            if let Some(m) = &c.opaque_mesh {
                vertices.extend_from_slice(m);
            }
        }
        for c in game.world.chunks.values() {
            if let Some(m) = &c.alpha_mesh {
                vertices.extend_from_slice(m);
            }
        }

        gl_ctx.update_mesh(&vertices);

        // Рендер
        unsafe {
            gl_ctx.gl.clear_color(0.53, 0.79, 0.92, 1.0);
            gl_ctx.gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);
            gl_ctx.gl.viewport(0, 0, size.width as i32, size.height as i32);
        }

        let vp = game.view_proj();
        let tint = {
            let amb = game.ambient();
            V3::new(amb, amb, amb)
        };
        gl_ctx.draw(&vp, tint, FOG_NEAR, FOG_FAR, game.sky_color());

        // Swap buffers
        #[cfg(target_os = "windows")]
        unsafe {
            use winit::platform::windows::WindowHandleExtWindows;
            if let Ok(handle) = window.window_handle() {
                if let raw_window_handle::RawWindowHandle::Win32(h) = handle.as_raw() {
                    let hdc = windows::Win32::Graphics::Gdi::GetDC(windows::Win32::Foundation::HWND(h.hwnd.get()));
                    windows::Win32::Graphics::OpenGL::wglSwapLayerBuffers(hdc, 0);
                    windows::Win32::Graphics::Gdi::ReleaseDC(windows::Win32::Foundation::HWND(h.hwnd.get()), hdc);
                }
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            // На других платформах нужен EGL/GLX swap
        }

        window.request_redraw();
    }
}

impl ApplicationHandler for DesktopApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_none() {
            if let Err(e) = self.init_window(event_loop) {
                eprintln!("Failed to init window: {}", e);
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _window_id: winit::window::WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => {
                event_loop.exit();
            }
            WindowEvent::Resized(size) => {
                if let Some(game) = &mut self.game {
                    game.set_size(size.width as f32, size.height as f32);
                }
            }
            WindowEvent::RedrawRequested => {
                self.render();
            }
            WindowEvent::KeyboardInput { event, .. } => {
                match event.physical_key {
                    PhysicalKey::Code(code) => {
                        if event.state == ElementState::Pressed {
                            self.keys_pressed.insert(code);
                        } else {
                            self.keys_pressed.remove(&code);
                        }
                    }
                    _ => {}
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if button == MouseButton::Left && state == ElementState::Pressed {
                    if let Some(game) = &mut self.game {
                        if !game.paused {
                            game.press_dig();
                        }
                    }
                } else if button == MouseButton::Right && state == ElementState::Pressed {
                    if let Some(game) = &mut self.game {
                        if !game.paused {
                            game.press_place();
                        }
                    }
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                if self.first_mouse {
                    self.last_cursor_pos = (position.x, position.y);
                    self.first_mouse = false;
                } else {
                    let dx = position.x - self.last_cursor_pos.0;
                    let dy = position.y - self.last_cursor_pos.1;
                    self.last_cursor_pos = (position.x, position.y);
                    self.handle_mouse_motion(dx, dy);
                }
            }
            WindowEvent::Focused(focused) => {
                if !focused && self.mouse_grabbed {
                    if let Some(w) = &self.window {
                        w.set_cursor_grab(winit::window::CursorGrabMode::None).ok();
                        w.set_cursor_visible(true);
                        self.mouse_grabbed = false;
                    }
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        // Request redraw for continuous rendering
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Poll);

    let mut app = DesktopApp::new();
    event_loop.run_app(&mut app)?;

    Ok(())
}