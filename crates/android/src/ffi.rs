//! Минимальные FFI для Android NativeActivity (без внешних крейтов).
//! Структуры повторяют `android/native_activity.h` из NDK.

#![allow(non_camel_case_types, non_snake_case)]

use std::os::raw::{c_char, c_int, c_void};

// ---------- ANativeActivity ----------

#[repr(C)]
pub struct ANativeWindow {
    _private: [u8; 0],
}
pub type ANativeWindowPtr = *mut ANativeWindow;
pub type AInputEvent = c_void;
pub type AInputQueue = c_void;
pub type ALooper = c_void;
pub type AAssetManager = c_void;

/// Порядок полей обязан совпадать с `android/native_activity.h` из NDK.
#[repr(C)]
pub struct ANativeActivityCallbacks {
    pub onStart: unsafe extern "C" fn(a: *mut ANativeActivity),
    pub onResume: unsafe extern "C" fn(a: *mut ANativeActivity),
    pub onSaveInstanceState: unsafe extern "C" fn(
        a: *mut ANativeActivity,
        out: *mut *mut c_void,
        size: *mut usize,
    ),
    pub onPause: unsafe extern "C" fn(a: *mut ANativeActivity),
    pub onStop: unsafe extern "C" fn(a: *mut ANativeActivity),
    pub onDestroy: unsafe extern "C" fn(a: *mut ANativeActivity),
    pub onWindowFocusChanged: unsafe extern "C" fn(a: *mut ANativeActivity, f: c_int),
    pub onNativeWindowCreated: unsafe extern "C" fn(a: *mut ANativeActivity, w: ANativeWindowPtr),
    pub onNativeWindowResized: unsafe extern "C" fn(a: *mut ANativeActivity, w: ANativeWindowPtr),
    pub onNativeWindowRedrawNeeded: unsafe extern "C" fn(a: *mut ANativeActivity, w: ANativeWindowPtr),
    pub onNativeWindowDestroyed: unsafe extern "C" fn(a: *mut ANativeActivity, w: ANativeWindowPtr),
    pub onInputQueueCreated: unsafe extern "C" fn(a: *mut ANativeActivity, q: *mut AInputQueue),
    pub onInputQueueDestroyed: unsafe extern "C" fn(a: *mut ANativeActivity, q: *mut AInputQueue),
    pub onContentRectChanged: unsafe extern "C" fn(a: *mut ANativeActivity, r: *const c_void),
    pub onConfigurationChanged: unsafe extern "C" fn(a: *mut ANativeActivity),
    pub onLowMemory: unsafe extern "C" fn(a: *mut ANativeActivity),
}

/// Точное соответствие `struct ANativeActivity` из NDK.
#[repr(C)]
pub struct ANativeActivity {
    pub callbacks: *mut ANativeActivityCallbacks,
    pub vm: *mut c_void,
    pub env: *mut c_void,
    pub clazz: *mut c_void,
    pub internalDataPath: *const c_char,
    pub externalDataPath: *const c_char,
    pub sdkVersion: i32,
    pub instance: *mut c_void,
    pub assetManager: *mut AAssetManager,
    pub obbPath: *const c_char,
}

pub const AINPUT_EVENT_TYPE_MOTION: i32 = 1;
pub const AINPUT_EVENT_TYPE_KEY: i32 = 2;
pub const AKEY_EVENT_ACTION_DOWN: i32 = 0;
pub const AKEYCODE_BACK: i32 = 4;
pub const AKEYCODE_ESCAPE: i32 = 111;

pub const ACTION_MASK: i32 = 0xFF;
pub const ACTION_DOWN: i32 = 0;
pub const ACTION_UP: i32 = 1;
pub const ACTION_MOVE: i32 = 2;
pub const ACTION_CANCEL: i32 = 3;
pub const ACTION_POINTER_DOWN: i32 = 5;
pub const ACTION_POINTER_UP: i32 = 6;

#[inline]
pub fn action_pointer_index(action: i32) -> usize {
    ((action >> 8) & 0xFF) as usize
}

#[link(name = "android")]
extern "C" {
    pub fn ANativeActivity_finish(activity: *mut ANativeActivity);
    /// `void _exit(int)` из libc — завершение процесса.
    pub fn _exit(code: c_int) -> !;
    pub fn ANativeWindow_acquire(w: ANativeWindowPtr);
    pub fn ANativeWindow_release(w: ANativeWindowPtr);
    pub fn ANativeWindow_getWidth(w: ANativeWindowPtr) -> c_int;
    pub fn ANativeWindow_getHeight(w: ANativeWindowPtr) -> c_int;
    pub fn AInputQueue_attachLooper(
        q: *mut AInputQueue,
        looper: *mut ALooper,
        ident: c_int,
        cb: Option<unsafe extern "C" fn(fd: c_int, events: c_int, data: *mut c_void) -> c_int>,
        data: *mut c_void,
    );
    pub fn AInputQueue_detachLooper(q: *mut AInputQueue);
    pub fn AInputQueue_getEvent(q: *mut AInputQueue, ev: *mut *mut AInputEvent) -> c_int;
    pub fn AInputQueue_hasEvents(q: *mut AInputQueue) -> c_int;
    pub fn AInputQueue_preDispatchEvent(q: *mut AInputQueue, ev: *mut AInputEvent) -> c_int;
    pub fn AInputQueue_finishEvent(q: *mut AInputQueue, ev: *mut AInputEvent, handled: c_int);
    pub fn AInputEvent_getType(ev: *const AInputEvent) -> i32;
    pub fn AInputEvent_getSource(ev: *const AInputEvent) -> i32;

    pub fn AMotionEvent_getAction(ev: *const AInputEvent) -> i32;
    pub fn AMotionEvent_getPointerCount(ev: *const AInputEvent) -> usize;
    pub fn AMotionEvent_getPointerId(ev: *const AInputEvent, index: usize) -> i32;
    pub fn AMotionEvent_getX(ev: *const AInputEvent, index: usize) -> f32;
    pub fn AMotionEvent_getY(ev: *const AInputEvent, index: usize) -> f32;
    pub fn AKeyEvent_getAction(ev: *const AInputEvent) -> i32;
    pub fn AKeyEvent_getKeyCode(ev: *const AInputEvent) -> i32;

    pub fn ALooper_prepare(opts: i32) -> *mut ALooper;
    pub fn ALooper_forThread() -> *mut ALooper;
    pub fn ALooper_pollAll(
        timeoutMillis: i32,
        outFd: *mut i32,
        outEvents: *mut i32,
        outData: *mut *mut c_void,
    ) -> i32;
    pub fn ALooper_pollOnce(
        timeoutMillis: i32,
        outFd: *mut i32,
        outEvents: *mut i32,
        outData: *mut *mut c_void,
    ) -> i32;
}

// ---------- EGL ----------

pub type EGLDisplay = *mut c_void;
pub type EGLSurface = *mut c_void;
pub type EGLContext = *mut c_void;
pub type EGLConfig = *mut c_void;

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

#[link(name = "EGL")]
extern "C" {
    pub fn eglGetDisplay(native_display: *mut c_void) -> EGLDisplay;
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
        win: ANativeWindowPtr,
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
    pub fn eglDestroySurface(dpy: EGLDisplay, surf: EGLSurface) -> u32;
    pub fn eglDestroyContext(dpy: EGLDisplay, ctx: EGLContext) -> u32;
    pub fn eglTerminate(dpy: EGLDisplay) -> u32;
    pub fn eglGetError() -> i32;
    pub fn eglSwapInterval(dpy: EGLDisplay, interval: i32) -> u32;
}

// ---------- GLES2 ----------

pub const GL_DEPTH_TEST: u32 = 0x0B71;
pub const GL_BLEND: u32 = 0x0BE2;
pub const GL_CULL_FACE: u32 = 0x0B44;
pub const GL_BACK: u32 = 0x0405;
pub const GL_TRIANGLES: u32 = 0x0004;
pub const GL_ARRAY_BUFFER: u32 = 0x8892;
pub const GL_STATIC_DRAW: u32 = 0x88E4;
pub const GL_DYNAMIC_DRAW: u32 = 0x88E8;
pub const GL_FLOAT: u32 = 0x1406;
pub const GL_TEXTURE_2D: u32 = 0x0DE1;
pub const GL_RGBA: u32 = 0x1908;
pub const GL_UNSIGNED_BYTE: u32 = 0x1401;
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
pub const GL_VERTEX_SHADER: u32 = 0x8B31;
pub const GL_FRAGMENT_SHADER: u32 = 0x8B30;
pub const GL_COMPILE_STATUS: u32 = 0x8B81;
pub const GL_LINK_STATUS: u32 = 0x8B82;
pub const GL_SRC_ALPHA: u32 = 0x0302;
pub const GL_ONE_MINUS_SRC_ALPHA: u32 = 0x0303;

#[link(name = "GLESv2")]
extern "C" {
    pub fn glClearColor(r: f32, g: f32, b: f32, a: f32);
    pub fn glClear(mask: u32);
    pub fn glEnable(cap: u32);
    pub fn glDisable(cap: u32);
    pub fn glViewport(x: i32, y: i32, w: i32, h: i32);
    pub fn glBlendFunc(s: u32, d: u32);
    pub fn glCullFace(m: u32);
    pub fn glDepthMask(flag: u8);
    pub fn glCreateShader(t: u32) -> u32;
    pub fn glShaderSource(sh: u32, count: i32, src: *const *const c_char, len: *const i32);
    pub fn glCompileShader(sh: u32);
    pub fn glGetShaderiv(sh: u32, pname: u32, params: *mut i32);
    pub fn glGetShaderInfoLog(sh: u32, max: i32, len: *mut i32, log: *mut c_char);
    pub fn glCreateProgram() -> u32;
    pub fn glAttachShader(prog: u32, sh: u32);
    pub fn glLinkProgram(prog: u32);
    pub fn glGetProgramiv(prog: u32, pname: u32, params: *mut i32);
    pub fn glGetProgramInfoLog(prog: u32, max: i32, len: *mut i32, log: *mut c_char);
    pub fn glUseProgram(prog: u32);
    pub fn glGetAttribLocation(prog: u32, name: *const c_char) -> i32;
    pub fn glGetUniformLocation(prog: u32, name: *const c_char) -> i32;
    pub fn glEnableVertexAttribArray(i: u32);
    pub fn glVertexAttribPointer(i: u32, size: i32, ty: u32, norm: u8, stride: i32, ptr: *const c_void);
    pub fn glGenBuffers(n: i32, buf: *mut u32);
    pub fn glBindBuffer(target: u32, buf: u32);
    pub fn glBufferData(target: u32, size: isize, data: *const c_void, usage: u32);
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
        data: *const c_void,
    );
    pub fn glTexParameteri(target: u32, pname: u32, param: i32);
    pub fn glActiveTexture(t: u32);
    pub fn glGetError() -> u32;
    pub fn glFinish();
}

pub const LOG_ERROR: i32 = 3;
pub const LOG_INFO: i32 = 4;

#[link(name = "log")]
extern "C" {
    pub fn __android_log_write(prio: i32, tag: *const c_char, text: *const c_char) -> i32;
}

pub fn log_msg(prio: i32, msg: &str) {
    if let (Ok(tag), Ok(text)) = (
        std::ffi::CString::new("RustCraft"),
        std::ffi::CString::new(msg.replace('\0', " ")),
    ) {
        unsafe {
            __android_log_write(prio, tag.as_ptr(), text.as_ptr());
        }
    }
}


