//! Минимальные FFI-объявления EGL и OpenGL ES 2.0 (без внешних крейтов).

#![allow(non_camel_case_types, dead_code)]

pub type EGLDisplay = *mut std::ffi::c_void;
pub type EGLSurface = *mut std::ffi::c_void;
pub type EGLContext = *mut std::ffi::c_void;
pub type EGLConfig = *mut std::ffi::c_void;

pub const EGL_NONE: i32 = 0x3038;
pub const EGL_RED_SIZE: i32 = 0x3024;
pub const EGL_GREEN_SIZE: i32 = 0x3023;
pub const EGL_BLUE_SIZE: i32 = 0x3022;
pub const EGL_ALPHA_SIZE: i32 = 0x3021;
pub const EGL_DEPTH_SIZE: i32 = 0x3025;
pub const EGL_RENDERABLE_TYPE: i32 = 0x3040;
pub const EGL_OPENGL_ES2_BIT: i32 = 0x0004;
pub const EGL_SURFACE_TYPE: i32 = 0x3033;
pub const EGL_WINDOW_BIT: i32 = 0x0004;
pub const EGL_CONTEXT_CLIENT_VERSION: i32 = 0x3098;

// GL
pub const GL_DEPTH_TEST: u32 = 0x0B71;
pub const GL_BLEND: u32 = 0x0BE2;
pub const GL_CULL_FACE: u32 = 0x0B44;
pub const GL_BACK: u32 = 0x0405;
pub const GL_TRIANGLES: u32 = 0x0004;
pub const GL_ARRAY_BUFFER: u32 = 0x8892;
pub const GL_STATIC_DRAW: u32 = 0x88E4;
pub const GL_DYNAMIC_DRAW: u32 = 0x88E8;
pub const GL_FLOAT: u32 = 0x1406;
pub const GL_UNSIGNED_BYTE: u32 = 0x1401;
pub const GL_TEXTURE_2D: u32 = 0x0DE1;
pub const GL_RGBA: u32 = 0x1908;
pub const GL_UNSIGNED_BYTE_T: u32 = 0x1401;
pub const GL_LINEAR: u32 = 0x2601;
pub const GL_NEAREST: u32 = 0x2600;
pub const GL_DEPTH_BUFFER_BIT: u32 = 0x0100;
pub const GL_COLOR_BUFFER_BIT: u32 = 0x4000;
pub const GL_TEXTURE0: u32 = 0x84C0;
pub const GL_TEXTURE_MIN_FILTER: u32 = 0x2801;
pub const GL_TEXTURE_MAG_FILTER: u32 = 0x2800;
pub const GL_TEXTURE_WRAP_S: u32 = 0x2802;
pub const GL_TEXTURE_WRAP_T: u32 = 0x2803;
pub const GL_CLAMP_TO_EDGE: u32 = 0x812F;
pub const GL_FALSE: u8 = 0;
pub const GL_TRUE: u8 = 1;
pub const GL_VERTEX_SHADER: u32 = 0x8B31;
pub const GL_FRAGMENT_SHADER: u32 = 0x8B30;
pub const GL_COMPILE_STATUS: u32 = 0x8B81;
pub const GL_LINK_STATUS: u32 = 0x8B82;
pub const GL_SRC_ALPHA: u32 = 0x0302;
pub const GL_ONE_MINUS_SRC_ALPHA: u32 = 0x0303;
pub const GL_TRIANGLE_FAN: u32 = 0x0006;
pub const GL_SAMPLE_ALPHA_TO_COVERAGE: u32 = 0x809E;

extern "C" {
    // EGL
    pub fn eglGetDisplay(native_display: *mut std::ffi::c_void) -> EGLDisplay;
    pub fn eglInitialize(dpy: EGLDisplay, major: *mut i32, minor: *mut i32) -> u32;
    pub fn eglChooseConfig(
        dpy: EGLDisplay,
        attrib_list: *const i32,
        configs: *mut EGLConfig,
        config_size: i32,
        num_config: *mut i32,
    ) -> u32;
    pub fn eglCreateWindowSurface(
        dpy: EGLDisplay,
        config: EGLConfig,
        win: *mut std::ffi::c_void,
        attrib_list: *const i32,
    ) -> EGLSurface;
    pub fn eglCreateContext(
        dpy: EGLDisplay,
        config: EGLConfig,
        share: EGLContext,
        attrib_list: *const i32,
    ) -> EGLContext;
    pub fn eglMakeCurrent(dpy: EGLDisplay, draw: EGLSurface, read: EGLSurface, ctx: EGLContext) -> u32;
    pub fn eglSwapBuffers(dpy: EGLDisplay, surf: EGLSurface) -> u32;
    pub fn eglGetConfigAttrib(dpy: EGLDisplay, config: EGLConfig, attribute: i32, value: *mut i32) -> u32;
    pub fn eglQuerySurface(dpy: EGLDisplay, surf: EGLSurface, attribute: i32, value: *mut i32) -> u32;
    pub fn eglDestroySurface(dpy: EGLDisplay, surf: EGLSurface) -> u32;
    pub fn eglDestroyContext(dpy: EGLDisplay, ctx: EGLContext) -> u32;
    pub fn eglTerminate(dpy: EGLDisplay) -> u32;

    // GLES2
    pub fn glClearColor(r: f32, g: f32, b: f32, a: f32);
    pub fn glClear(mask: u32);
    pub fn glEnable(cap: u32);
    pub fn glDisable(cap: u32);
    pub fn glViewport(x: i32, y: i32, w: i32, h: i32);
    pub fn glDepthFunc(f: u32);
    pub fn glBlendFunc(s: u32, d: u32);
    pub fn glCullFace(m: u32);
    pub fn glCreateShader(t: u32) -> u32;
    pub fn glShaderSource(sh: u32, count: i32, src: *const *const i8, len: *const i32);
    pub fn glCompileShader(sh: u32);
    pub fn glGetShaderiv(sh: u32, pname: u32, params: *mut i32);
    pub fn glGetShaderInfoLog(sh: u32, max: i32, len: *mut i32, log: *mut i8);
    pub fn glCreateProgram() -> u32;
    pub fn glAttachShader(prog: u32, sh: u32);
    pub fn glLinkProgram(prog: u32);
    pub fn glGetProgramiv(prog: u32, pname: u32, params: *mut i32);
    pub fn glGetProgramInfoLog(prog: u32, max: i32, len: *mut i32, log: *mut i8);
    pub fn glUseProgram(prog: u32);
    pub fn glGetAttribLocation(prog: u32, name: *const i8) -> i32;
    pub fn glGetUniformLocation(prog: u32, name: *const i8) -> i32;
    pub fn glEnableVertexAttribArray(i: u32);
    pub fn glVertexAttribPointer(i: u32, size: i32, ty: u32, norm: u8, stride: i32, ptr: *const std::ffi::c_void);
    pub fn glGenBuffers(n: i32, buf: *mut u32);
    pub fn glBindBuffer(target: u32, buf: u32);
    pub fn glBufferData(target: u32, size: isize, data: *const std::ffi::c_void, usage: u32);
    pub fn glBufferSubData(target: u32, offset: isize, size: isize, data: *const std::ffi::c_void);
    pub fn glDeleteBuffers(n: i32, buf: *const u32);
    pub fn glDrawArrays(mode: u32, first: i32, count: i32);
    pub fn glUniformMatrix4fv(loc: i32, count: i32, transpose: u8, v: *const f32);
    pub fn glUniform1i(loc: i32, v: i32);
    pub fn glUniform1f(loc: i32, v: f32);
    pub fn glUniform3f(loc: i32, x: f32, y: f32, z: f32);
    pub fn glUniform4f(loc: i32, x: f32, y: f32, z: f32, w: f32);
    pub fn glGenTextures(n: i32, tex: *mut u32);
    pub fn glBindTexture(target: u32, tex: u32);
    pub fn glTexImage2D(
        target: u32,
        level: i32,
        internal: i32,
        w: i32,
        h: i32,
        border: i32,
        format: u32,
        ty: u32,
        data: *const std::ffi::c_void,
    );
    pub fn glTexParameteri(target: u32, pname: u32, param: i32);
    pub fn glActiveTexture(t: u32);
    pub fn glPixelStorei(pname: u32, param: i32);
    pub fn glDepthMask(flag: u8);
    pub fn glGenVertexArrays(n: i32, arr: *mut u32);
    pub fn glBindVertexArray(a: u32);
}

