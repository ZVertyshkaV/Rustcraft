//! Тонкая обёртка над Win32: окно, сообщения, ввод, вывод кадра через GDI.
//! Без внешних крейтов — только user32/gdi32 через FFI.

#![cfg(windows)]
#![allow(non_snake_case, non_upper_case_globals)]

use std::ffi::c_void;
use std::os::raw::{c_int, c_uint, c_ushort};

pub type HWND = *mut c_void;
pub type HDC = *mut c_void;
pub type HINSTANCE = *mut c_void;
pub type WPARAM = usize;
pub type LPARAM = isize;
pub type LRESULT = isize;

const CS_HREDRAW: c_uint = 0x0002;
const CS_VREDRAW: c_uint = 0x0001;
const WS_OVERLAPPEDWINDOW: c_uint = 0x00CF_0000;
const CW_USEDEFAULT: c_int = -2147483648;
const SW_SHOW: c_int = 5;
const PM_REMOVE: c_uint = 0x0001;
const WM_DESTROY: c_uint = 0x0002;
const WM_CLOSE: c_uint = 0x0010;
const WM_QUIT: c_uint = 0x0012;
const WM_KEYDOWN: c_uint = 0x0100;
const WM_KEYUP: c_uint = 0x0101;
const WM_SYSKEYDOWN: c_uint = 0x0104;
const WM_SYSKEYUP: c_uint = 0x0105;
const WM_MOUSEMOVE: c_uint = 0x0200;
const WM_LBUTTONDOWN: c_uint = 0x0201;
const WM_LBUTTONUP: c_uint = 0x0202;
const WM_RBUTTONDOWN: c_uint = 0x0204;
const WM_RBUTTONUP: c_uint = 0x0205;
const WM_MOUSEWHEEL: c_uint = 0x020A;
const WM_CHAR: c_uint = 0x0102;
const WM_SETFOCUS: c_uint = 0x0007;
const WM_KILLFOCUS: c_uint = 0x0008;
const BI_RGB: u32 = 0;
const DIB_RGB_COLORS: c_uint = 0;
const COLORONCOLOR: c_int = 3;
const VK_ESCAPE: usize = 0x1B;
const VK_F3: usize = 0x72;
const VK_F11: usize = 0x7A;

#[repr(C)]
struct WNDCLASSW {
    style: c_uint,
    lpfnWndProc: Option<unsafe extern "system" fn(HWND, c_uint, WPARAM, LPARAM) -> LRESULT>,
    cbClsExtra: c_int,
    cbWndExtra: c_int,
    hInstance: HINSTANCE,
    hIcon: *mut c_void,
    hCursor: *mut c_void,
    hbrBackground: *mut c_void,
    lpszMenuName: *const u16,
    lpszClassName: *const u16,
}

#[repr(C)]
struct POINT {
    x: i32,
    y: i32,
}

#[repr(C)]
struct RECT {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
struct MSG {
    hwnd: HWND,
    message: c_uint,
    wParam: WPARAM,
    lParam: LPARAM,
    time: u32,
    pt: POINT,
    lPrivate: u32,
}

#[repr(C)]
struct BITMAPINFOHEADER {
    biSize: u32,
    biWidth: i32,
    biHeight: i32,
    biPlanes: u16,
    biBitCount: u16,
    biCompression: u32,
    biSizeImage: u32,
    biXPelsPerMeter: i32,
    biYPelsPerMeter: i32,
    biClrUsed: u32,
    biClrImportant: u32,
}

#[repr(C)]
struct BITMAPINFO {
    bmiHeader: BITMAPINFOHEADER,
    bmiColors: [u32; 3],
}

#[link(name = "user32")]
extern "system" {
    fn RegisterClassW(c: *const WNDCLASSW) -> c_ushort;
    fn CreateWindowExW(
        ex: u32,
        class: *const u16,
        title: *const u16,
        style: u32,
        x: c_int,
        y: c_int,
        w: c_int,
        h: c_int,
        parent: HWND,
        menu: *mut c_void,
        inst: HINSTANCE,
        param: *mut c_void,
    ) -> HWND;
    fn DefWindowProcW(h: HWND, m: c_uint, w: WPARAM, l: LPARAM) -> LRESULT;
    fn ShowWindow(h: HWND, cmd: c_int) -> c_int;
    fn UpdateWindow(h: HWND) -> c_int;
    fn PeekMessageW(msg: *mut MSG, h: HWND, min: c_uint, max: c_uint, remove: c_uint) -> c_int;
    fn TranslateMessage(msg: *const MSG) -> c_int;
    fn DispatchMessageW(msg: *const MSG) -> LRESULT;
    fn PostQuitMessage(code: c_int);
    fn GetMessageW(msg: *mut MSG, h: HWND, min: c_uint, max: c_uint) -> c_int;
    fn GetClientRect(h: HWND, r: *mut RECT) -> c_int;
    fn GetDC(h: HWND) -> HDC;
    fn ReleaseDC(h: HWND, dc: HDC) -> c_int;
    fn SetCapture(h: HWND) -> HWND;
    fn ReleaseCapture() -> c_int;
    fn GetCursorPos(p: *mut POINT) -> c_int;
    fn SetCursorPos(x: c_int, y: c_int) -> c_int;
    fn ShowCursor(show: c_int) -> c_int;
    fn SetCursor(c: *mut c_void) -> *mut c_void;
    fn LoadCursorW(inst: HINSTANCE, name: *const u16) -> *mut c_void;
    fn GetModuleHandleW(name: *const u16) -> HINSTANCE;
    fn SetWindowTextW(h: HWND, s: *const u16) -> c_int;
    fn MessageBoxW(h: HWND, text: *const u16, cap: *const u16, ty: c_uint) -> c_int;
    fn AdjustWindowRect(r: *mut RECT, style: u32, menu: c_int) -> c_int;
    fn SetForegroundWindow(h: HWND) -> c_int;
    fn GetAsyncKeyState(vk: c_int) -> i16;
    fn ScreenToClient(h: HWND, p: *mut POINT) -> c_int;
    fn ClientToScreen(h: HWND, p: *mut POINT) -> c_int;
    fn IsIconic(h: HWND) -> c_int;
}

#[link(name = "gdi32")]
extern "system" {
    fn StretchDIBits(
        dc: HDC,
        xd: c_int,
        yd: c_int,
        wd: c_int,
        hd: c_int,
        xs: c_int,
        ys: c_int,
        ws: c_int,
        hs: c_int,
        bits: *const c_void,
        bi: *const BITMAPINFO,
        usage: c_uint,
        rop: u32,
    ) -> c_int;
    fn SetStretchBltMode(dc: HDC, mode: c_int) -> c_int;
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub struct Window {
    pub hwnd: HWND,
    pub width: i32,
    pub height: i32,
    class: Vec<u16>,
    cursor_visible: bool,
    pub focused: bool,
}

impl Window {
    pub fn create(title: &str, width: i32, height: i32) -> Option<Window> {
        unsafe {
            let inst = GetModuleHandleW(std::ptr::null());
            let class = wide("RustCraftWindow");
            let wc = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(wndproc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: inst,
                hIcon: std::ptr::null_mut(),
                hCursor: LoadCursorW(std::ptr::null_mut(), 32512usize as *const u16),
                hbrBackground: std::ptr::null_mut(),
                lpszMenuName: std::ptr::null(),
                lpszClassName: class.as_ptr(),
            };
            RegisterClassW(&wc);

            let mut rect = RECT {
                left: 0,
                top: 0,
                right: width,
                bottom: height,
            };
            AdjustWindowRect(&mut rect, WS_OVERLAPPEDWINDOW, 0);
            let w = rect.right - rect.left;
            let h = rect.bottom - rect.top;
            let hwnd = CreateWindowExW(
                0,
                class.as_ptr(),
                wide(title).as_ptr(),
                WS_OVERLAPPEDWINDOW,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                w,
                h,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                inst,
                std::ptr::null_mut(),
            );
            if hwnd.is_null() {
                return None;
            }
            ShowWindow(hwnd, SW_SHOW);
            UpdateWindow(hwnd);
            SetForegroundWindow(hwnd);
            Some(Window {
                hwnd,
                width,
                height,
                class,
                cursor_visible: true,
                focused: true,
            })
        }
    }

    pub fn set_title(&self, t: &str) {
        unsafe {
            SetWindowTextW(self.hwnd, wide(t).as_ptr());
        }
    }

    pub fn client_size(&self) -> (i32, i32) {
        unsafe {
            let mut r = RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            GetClientRect(self.hwnd, &mut r);
            ((r.right - r.left).max(1), (r.bottom - r.top).max(1))
        }
    }

    /// Спрятать/показать курсор для режима «мышь смотрит».
    pub fn capture_mouse(&mut self, on: bool) {
        unsafe {
            if on {
                SetCapture(self.hwnd);
                let (cx, cy) = self.center();
                SetCursorPos(cx, cy);
                if self.cursor_visible {
                    ShowCursor(0);
                    self.cursor_visible = false;
                }
            } else {
                ReleaseCapture();
                if !self.cursor_visible {
                    ShowCursor(1);
                    self.cursor_visible = true;
                }
            }
        }
    }

    pub fn center(&self) -> (i32, i32) {
        unsafe {
            let (cw, ch) = self.client_size();
            let mut p = POINT { x: 0, y: 0 };
            ClientToScreen(self.hwnd, &mut p);
            (p.x + cw / 2, p.y + ch / 2)
        }
    }

    /// Положение курсора в координатах клиентской области.
    pub fn cursor_client(&self) -> (f32, f32) {
        unsafe {
            let mut p = POINT { x: 0, y: 0 };
            GetCursorPos(&mut p);
            ScreenToClient(self.hwnd, &mut p);
            (p.x as f32, p.y as f32)
        }
    }

    /// Дельта мыши от центра и возврат курсора в центр.
    pub fn mouse_delta(&self) -> (f32, f32) {
        unsafe {
            let mut p = POINT { x: 0, y: 0 };
            GetCursorPos(&mut p);
            let (cx, cy) = self.center();
            let _ = SetCursorPos(cx, cy);
            ((p.x - cx) as f32, (p.y - cy) as f32)
        }
    }

    /// Показать кадр RGB8 (top-down) на весь клиент.
    pub fn blit(&self, px: &[u8], w: usize, h: usize) {
        unsafe {
            let dc = GetDC(self.hwnd);
            if dc.is_null() {
                return;
            }
            SetStretchBltMode(dc, COLORONCOLOR);
            let bi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w as i32,
                    biHeight: -(h as i32),
                    biPlanes: 1,
                    biBitCount: 24,
                    biCompression: BI_RGB,
                    biSizeImage: 0,
                    biXPelsPerMeter: 0,
                    biYPelsPerMeter: 0,
                    biClrUsed: 0,
                    biClrImportant: 0,
                },
                bmiColors: [0; 3],
            };
            let (cw, ch) = self.client_size();
            StretchDIBits(
                dc,
                0,
                0,
                cw,
                ch,
                0,
                0,
                w as i32,
                h as i32,
                px.as_ptr() as *const c_void,
                &bi,
                DIB_RGB_COLORS,
                0x00CC_0020, // SRCCOPY
            );
            ReleaseDC(self.hwnd, dc);
        }
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        unsafe {
            if !self.cursor_visible {
                ShowCursor(1);
            }
            let _ = self.class;
        }
    }
}

/// События, которые нас интересуют.
#[derive(Default)]
pub struct Events {
    pub quit: bool,
    pub keys_down: Vec<usize>,
    pub keys_up: Vec<usize>,
    pub mouse_dx: f32,
    pub mouse_dy: f32,
    pub left_down: bool,
    pub left_up: bool,
    pub right_down: bool,
    pub right_up: bool,
    pub wheel: i32,
    pub mouse_pos: (f32, f32),
    pub resized: bool,
    pub focus_lost: bool,
}

pub fn pump(window: &mut Window, capture: bool) -> Events {
    let mut ev = Events::default();
    unsafe {
        let mut msg: MSG = std::mem::zeroed();
        while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
            if msg.message == WM_QUIT {
                ev.quit = true;
                break;
            }
            match msg.message {
                WM_KEYDOWN | WM_SYSKEYDOWN => ev.keys_down.push(msg.wParam),
                WM_KEYUP | WM_SYSKEYUP => ev.keys_up.push(msg.wParam),
                WM_LBUTTONDOWN => ev.left_down = true,
                WM_LBUTTONUP => ev.left_up = true,
                WM_RBUTTONDOWN => ev.right_down = true,
                WM_RBUTTONUP => ev.right_up = true,
                WM_MOUSEWHEEL => {
                    let d = ((msg.wParam >> 16) as u16) as i16;
                    ev.wheel += d as i32 / 120;
                }
                WM_MOUSEMOVE => {
                    let x = (msg.lParam & 0xFFFF) as i16 as f32;
                    let y = ((msg.lParam >> 16) & 0xFFFF) as i16 as f32;
                    ev.mouse_pos = (x, y);
                }
                WM_KILLFOCUS => {
                    ev.focus_lost = true;
                    window.focused = false;
                }
                WM_SETFOCUS => window.focused = true,
                WM_CLOSE => ev.quit = true,
                _ => {}
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        if capture {
            let (dx, dy) = window.mouse_delta();
            ev.mouse_dx = dx;
            ev.mouse_dy = dy;
        }
    }
    ev
}

pub fn key_pressed(vk: usize) -> bool {
    unsafe { (GetAsyncKeyState(vk as c_int) as u16 & 0x8000) != 0 }
}

/// Виртуальные коды клавиш, которые нужны игре.
pub mod VK {
    pub const W: usize = 0x57;
    pub const A: usize = 0x41;
    pub const S: usize = 0x53;
    pub const D: usize = 0x44;
    pub const C: usize = 0x43;
    pub const F: usize = 0x46;
    pub const SPACE: usize = 0x20;
    pub const ENTER: usize = 0x0D;
    pub const ESCAPE: usize = 0x1B;
    pub const D0: usize = 0x30;
    pub const D1: usize = 0x31;
    pub const D9: usize = 0x39;
    pub const F3: usize = 0x72;
    pub const F5: usize = 0x74;
    pub const F11: usize = 0x7A;
}

pub fn escape_pressed() -> bool {
    key_pressed(VK_ESCAPE)
}

pub fn f3_pressed() -> bool {
    key_pressed(VK_F3)
}

pub fn f11_pressed() -> bool {
    key_pressed(VK_F11)
}

unsafe extern "system" fn wndproc(h: HWND, m: c_uint, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        WM_CHAR => DefWindowProcW(h, m, w, l),
        _ => DefWindowProcW(h, m, w, l),
    }
}

pub fn message_box(text: &str, caption: &str) {
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            wide(text).as_ptr(),
            wide(caption).as_ptr(),
            0x10,
        );
    }
}
