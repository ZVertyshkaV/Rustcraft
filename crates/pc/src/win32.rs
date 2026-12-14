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

// Полноэкранный режим: нужны ещё четыре функции Win32. Они объявлены
// отдельным блоком, чтобы не переписывать основной список.
extern "system" {
fn SetWindowLongPtrW(h: HWND, index: c_int, value: isize) -> isize;
fn GetWindowLongPtrW(h: HWND, index: c_int) -> isize;
fn SetWindowPos(
    h: HWND,
    after: HWND,
    x: c_int,
    y: c_int,
    cx: c_int,
    cy: c_int,
    flags: c_uint,
) -> c_int;
fn GetSystemMetrics(index: c_int) -> c_int;
}

const GWL_STYLE: c_int = -16;
const GWL_EXSTYLE: c_int = -20;
const WS_POPUP: u32 = 0x8000_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const WS_EX_TOPMOST: u32 = 0x0000_0008;
const SWP_FRAMECHANGED: c_uint = 0x0020;
const SWP_SHOWWINDOW: c_uint = 0x0040;
const SM_CXSCREEN: c_int = 0;
const SM_CYSCREEN: c_int = 1;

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
    /// Клавиши, которые сейчас зажаты. Заполняется в `pump` по сообщениям окна.
    pub held: Vec<usize>,
    /// Окно развёрнуто на весь экран без рамки.
    pub fullscreen: bool,
    /// Стили окна до входа в полноэкранный режим.
    saved_style: u32,
    saved_exstyle: u32,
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
                held: Vec::new(),
                fullscreen: false,
                saved_style: WS_OVERLAPPEDWINDOW,
                saved_exstyle: 0,
            })
        }
    }

    /// Полноэкранный режим без рамки на весь основной монитор.
    ///
    /// Настоящий эксклюзивный режим (через изменение частоты обновления)
    /// здесь не нужен: игру рисует видеокарта в обычное окно, и окно без
    /// рамки на весь экран даёт тот же результат, но не ломается при
    /// Alt+Tab. Возврат — тем же вызовом с `on = false`.
    pub fn set_fullscreen(&mut self, on: bool) {
        if self.fullscreen == on {
            return;
        }
        unsafe {
            if on {
                // Сохраняем стиль, чтобы вернуть его при выходе.
                let style = GetWindowLongPtrW(self.hwnd, GWL_STYLE) as u32;
                let ex = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE) as u32;
                self.saved_style = style;
                self.saved_exstyle = ex;
                SetWindowLongPtrW(
                    self.hwnd,
                    GWL_STYLE,
                    (WS_POPUP | WS_VISIBLE) as isize,
                );
                SetWindowLongPtrW(
                    self.hwnd,
                    GWL_EXSTYLE,
                    (ex & !WS_EX_TOPMOST) as isize,
                );
                let sw = GetSystemMetrics(SM_CXSCREEN);
                let sh = GetSystemMetrics(SM_CYSCREEN);
                SetWindowPos(
                    self.hwnd,
                    std::ptr::null_mut(),
                    0,
                    0,
                    sw,
                    sh,
                    SWP_FRAMECHANGED | SWP_SHOWWINDOW,
                );
            } else {
                SetWindowLongPtrW(self.hwnd, GWL_STYLE, self.saved_style as isize);
                SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, self.saved_exstyle as isize);
                let w = self.width;
                let h = self.height;
                SetWindowPos(
                    self.hwnd,
                    std::ptr::null_mut(),
                    CW_USEDEFAULT,
                    CW_USEDEFAULT,
                    w,
                    h,
                    SWP_FRAMECHANGED | SWP_SHOWWINDOW,
                );
            }
            self.fullscreen = on;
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
            let dx = (p.x - cx) as f32;
            let dy = (p.y - cy) as f32;
            // Ограничиваем дельту.
            //
            // Раньше сюда попадало всё, что накопилось: стоит нажать Alt+Z
            // (оверлей NVIDIA), Discord или UAC — они забирают курсор, игра
            // продолжает его телепортировать в центр, и в момент возврата
            // получается скачок на пол-экрана. Персонаж крутился как юла.
            //
            // Живой ход мыши за один опрос — это единицы пикселей, редко
            // больше сотни. Всё, что сверху, — это не движение игрока,
            // а перехват курсора; такое отбрасываем.
            let limit = 120.0;
            let dx = dx.clamp(-limit, limit);
            let dy = dy.clamp(-limit, limit);
            (dx, dy)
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
    /// Накопленная «сырая» дельта колеса за кадр (120 = один щелчок).
    /// Отдельное поле, потому что тачпады присылают меньше 120 за раз,
    /// и целочисленное деление в `wheel` обнуляло такие движения.
    pub wheel_raw: i32,
    pub mouse_pos: (f32, f32),
    pub resized: bool,
    pub focus_lost: bool,
    /// Клавиши, которые сейчас физически зажаты (по сообщениям окна, не по
    /// глобальному опросу). Надёжнее `GetAsyncKeyState`: работает и когда окно
    /// не на переднем плане, и при захвате мыши.
    pub held: Vec<usize>,
    /// Введённые символы за кадр — только когда игра просит текстовый ввод
    /// (консоль формул). Обычно пусто: иначе буквы уходили бы в консоль
    /// во время движения.
    pub chars: Vec<char>,
}

pub fn pump(window: &mut Window, capture: bool) -> Events {
    pump_with_text(window, capture, false)
}

/// То же, что `pump`, но умеет принимать текст: при `text_input` символы
/// клавиш попадают в `ev.chars`, и игра может рисовать их в консоли.
pub fn pump_with_text(window: &mut Window, capture: bool, text_input: bool) -> Events {
    let mut ev = Events::default();
    unsafe {
        let mut msg: MSG = std::mem::zeroed();
        while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
            if msg.message == WM_QUIT {
                ev.quit = true;
                break;
            }
            match msg.message {
                WM_KEYDOWN | WM_SYSKEYDOWN => {
                    // Бит 30 в lParam — автоповтор при удержании. Без этой
                    // проверки удержание `G` переключало мир десятки раз
                    // подряд, `Esc` мигал паузой, а `E` открывал и тут же
                    // закрывал инвентарь.
                    let repeat = (msg.lParam >> 30) & 1 != 0;
                    if !repeat {
                        ev.keys_down.push(msg.wParam);
                    }
                    if !window.held.contains(&msg.wParam) {
                        window.held.push(msg.wParam);
                    }
                }
                WM_KEYUP | WM_SYSKEYUP => {
                    ev.keys_up.push(msg.wParam);
                    window.held.retain(|&k| k != msg.wParam);
                }
                WM_CHAR => {
                    if text_input {
                        if let Some(c) = char::from_u32(msg.wParam as u32) {
                            // Управляющие символы обрабатываем отдельно, в
                            // консоли им соответствуют Enter, Backspace и Esc.
                            if !c.is_control() {
                                ev.chars.push(c);
                            }
                        }
                    }
                }
                WM_LBUTTONDOWN => ev.left_down = true,
                WM_LBUTTONUP => ev.left_up = true,
                WM_RBUTTONDOWN => ev.right_down = true,
                WM_RBUTTONUP => ev.right_up = true,
                WM_MOUSEWHEEL => {
                    // Копим «сырую» дельту: тачпады и высокоточные колёса
                    // присылают значения меньше 120, и целочисленное деление
                    // обнуляло их — слоты не переключались вовсе.
                    let d = ((msg.wParam >> 16) as u16) as i16;
                    ev.wheel_raw += d as i32;
                }
                WM_MOUSEMOVE => {
                    let x = (msg.lParam & 0xFFFF) as i16 as f32;
                    let y = ((msg.lParam >> 16) & 0xFFFF) as i16 as f32;
                    ev.mouse_pos = (x, y);
                }
                WM_KILLFOCUS => {
                    ev.focus_lost = true;
                    window.focused = false;
                    // Потеряли фокус — сбрасываем зажатые клавиши, иначе игра
                    // продолжит идти вперёд, хотя вы уже в другом окне.
                    window.held.clear();
                }
                WM_SETFOCUS => window.focused = true,
                WM_CLOSE => ev.quit = true,
                _ => {}
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        // Зажатые клавиши собираем из сообщений окна, а не глобальным опросом.
        // GetAsyncKeyState видит нажатия в любом окне системы — в том числе в
        // Discord или браузере, из-за чего персонаж «сам» шёл вперёд.
        ev.held = window.held.clone();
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
    pub const T: usize = 0x54;
    pub const G: usize = 0x47;
    pub const C: usize = 0x43;
    pub const Q: usize = 0x51;
    pub const E: usize = 0x45;
    pub const R: usize = 0x52;
    pub const SHIFT: usize = 0x10;
    /// Левый и правый Shift. Windows присылает именно их в `WM_KEYDOWN`,
    /// а не общий `VK_SHIFT`, поэтому проверять надо оба кода.
    pub const LSHIFT: usize = 0xA0;
    pub const RSHIFT: usize = 0xA1;
    pub const F: usize = 0x46;
    pub const SPACE: usize = 0x20;
    pub const BACK: usize = 0x08;
    pub const ENTER: usize = 0x0D;
    pub const ESCAPE: usize = 0x1B;
    pub const D0: usize = 0x30;
    pub const D1: usize = 0x31;
    pub const D9: usize = 0x39;
    pub const F3: usize = 0x72;
    pub const F5: usize = 0x74;
    pub const F6: usize = 0x75;
    pub const F7: usize = 0x76;
    pub const F11: usize = 0x7A;
    /// Косая черта «/» — как в Minecraft и Quake: открыть консоль формул.
    /// F6 перехватывается системой на многих ноутбуках, «/» — нет.
    pub const SLASH: usize = 0xBF;
    /// «Ё» в русской раскладке — там же, где «/». Удобно, когда включена
    /// русская раскладка и «/» даёт «.».
    pub const TILDE: usize = 0xC0;
    /// `[` — уменьшить дальность прорисовки.
    pub const LBRACKET: usize = 0xDB;
    /// `]` — увеличить дальность прорисовки.
    pub const RBRACKET: usize = 0xDD;
    /// `P` — поставить/бросить выбранную взрывчатку или транспорт.
    pub const P: usize = 0x50;
    /// `B` — переключить тип взрывчатки.
    pub const B: usize = 0x42;
    /// `V` — переключить тип транспорта (машина/танк).
    pub const V: usize = 0x56;
    /// `H` — позвать человечка (появится рядом с игроком).
    pub const H: usize = 0x48;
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
