//! Native Win32 desktop window for enxio-app (zero external crates, GDI + User32).

use super::{dashboard_lines, log_line};
use crate::icon_rgba::ICON_DIB;
use enxio_core::VERSION;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::{Mutex, OnceLock};

type HWND = *mut c_void;
type HINSTANCE = *mut c_void;
type HICON = *mut c_void;
type HBRUSH = *mut c_void;
type HFONT = *mut c_void;
type HDC = *mut c_void;
type HGDIOBJ = *mut c_void;
type HMENU = *mut c_void;
type LRESULT = isize;
type WPARAM = usize;
type LPARAM = isize;
type UINT = u32;
type DWORD = u32;
type ATOM = u16;
type BOOL = i32;

#[repr(C)]
struct POINT {
    x: i32,
    y: i32,
}

#[repr(C)]
struct MSG {
    hwnd: HWND,
    message: UINT,
    wParam: WPARAM,
    lParam: LPARAM,
    time: DWORD,
    pt: POINT,
    lPrivate: DWORD,
}

#[repr(C)]
struct RECT {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
struct PAINTSTRUCT {
    hdc: HDC,
    fErase: BOOL,
    rcPaint: RECT,
    fRestore: BOOL,
    fIncUpdate: BOOL,
    rgbReserved: [u8; 32],
}

#[repr(C)]
struct WNDCLASSEXW {
    cbSize: UINT,
    style: UINT,
    lpfnWndProc: extern "system" fn(HWND, UINT, WPARAM, LPARAM) -> LRESULT,
    cbClsExtra: i32,
    cbWndExtra: i32,
    hInstance: HINSTANCE,
    hIcon: HICON,
    hCursor: HICON,
    hbrBackground: HBRUSH,
    lpszMenuName: *const u16,
    lpszClassName: *const u16,
    hIconSm: HICON,
}

#[link(name = "user32")]
extern "system" {
    fn RegisterClassExW(lpwcx: *const WNDCLASSEXW) -> ATOM;
    fn CreateWindowExW(
        dwExStyle: DWORD,
        lpClassName: *const u16,
        lpWindowName: *const u16,
        dwStyle: DWORD,
        x: i32,
        y: i32,
        nWidth: i32,
        nHeight: i32,
        hWndParent: HWND,
        hMenu: HMENU,
        hInstance: HINSTANCE,
        lpParam: *mut c_void,
    ) -> HWND;
    fn ShowWindow(hwnd: HWND, nCmdShow: i32) -> BOOL;
    fn UpdateWindow(hwnd: HWND) -> BOOL;
    fn DefWindowProcW(hwnd: HWND, msg: UINT, wParam: WPARAM, lParam: LPARAM) -> LRESULT;
    fn GetMessageW(lpMsg: *mut MSG, hWnd: HWND, wMsgFilterMin: UINT, wMsgFilterMax: UINT) -> BOOL;
    fn TranslateMessage(lpMsg: *const MSG) -> BOOL;
    fn DispatchMessageW(lpMsg: *const MSG) -> LRESULT;
    fn BeginPaint(hwnd: HWND, lpPaint: *mut PAINTSTRUCT) -> HDC;
    fn EndPaint(hwnd: HWND, lpPaint: *const PAINTSTRUCT) -> BOOL;
    fn FillRect(hdc: HDC, lprc: *const RECT, hbr: HBRUSH) -> i32;
    fn InvalidateRect(hwnd: HWND, lpRect: *const RECT, bErase: BOOL) -> BOOL;
    fn SetTimer(hwnd: HWND, nIDEvent: usize, uElapse: UINT, lpTimerFunc: *mut c_void) -> usize;
    fn LoadCursorW(hInstance: HINSTANCE, lpCursorName: *const u16) -> HICON;
    fn PostQuitMessage(nExitCode: i32);
    fn SendMessageW(hwnd: HWND, msg: UINT, wParam: WPARAM, lParam: LPARAM) -> LRESULT;
    fn MessageBoxW(hwnd: HWND, lpText: *const u16, lpCaption: *const u16, uType: UINT) -> i32;
    fn GetClientRect(hwnd: HWND, lpRect: *mut RECT) -> BOOL;
    fn CreateIconFromResourceEx(
        presbits: *const u8,
        dwResSize: DWORD,
        fIcon: BOOL,
        dwVer: DWORD,
        cxDesired: i32,
        cyDesired: i32,
        flags: UINT,
    ) -> HICON;
}

#[link(name = "gdi32")]
extern "system" {
    fn CreateSolidBrush(color: DWORD) -> HBRUSH;
    fn SetBkMode(hdc: HDC, mode: i32) -> i32;
    fn SetTextColor(hdc: HDC, color: DWORD) -> DWORD;
    fn CreateFontW(
        cHeight: i32,
        cWidth: i32,
        cEscapement: i32,
        cOrientation: i32,
        cWeight: i32,
        bItalic: DWORD,
        bUnderline: DWORD,
        bStrikeOut: DWORD,
        iCharSet: DWORD,
        iOutPrecision: DWORD,
        iClipPrecision: DWORD,
        iQuality: DWORD,
        iPitchAndFamily: DWORD,
        pszFaceName: *const u16,
    ) -> HFONT;
    fn SelectObject(hdc: HDC, h: HGDIOBJ) -> HGDIOBJ;
    fn TextOutW(hdc: HDC, x: i32, y: i32, lpString: *const u16, c: i32) -> BOOL;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(lpModuleName: *const u16) -> HINSTANCE;
}

fn rgb(r: u8, g: u8, b: u8) -> DWORD {
    (r as DWORD) | ((g as DWORD) << 8) | ((b as DWORD) << 16)
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn wide_no_nul(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

struct GuiState {
    state_dir: PathBuf,
    lines: Vec<String>,
    f_title: isize,
    f_body: isize,
    f_small: isize,
    br_bg: isize,
    br_bar: isize,
    br_accent: isize,
}

static GUI: OnceLock<Mutex<GuiState>> = OnceLock::new();

fn refresh_state() {
    if let Some(m) = GUI.get() {
        if let Ok(mut st) = m.lock() {
            st.lines = dashboard_lines(&st.state_dir);
        }
    }
}

unsafe fn paint(hwnd: HWND, hdc: HDC) {
    let mut rc: RECT = std::mem::zeroed();
    GetClientRect(hwnd, &mut rc);
    let (w, h) = (rc.right, rc.bottom);
    let m = match GUI.get() {
        Some(m) => m,
        None => return,
    };
    let st = match m.lock() {
        Ok(g) => g,
        Err(_) => return,
    };
    SetBkMode(hdc, 1);
    let full = RECT {
        left: 0,
        top: 0,
        right: w,
        bottom: h,
    };
    FillRect(hdc, &full, st.br_bg as HBRUSH);
    let bar = RECT {
        left: 0,
        top: 0,
        right: w,
        bottom: 86,
    };
    FillRect(hdc, &bar, st.br_bar as HBRUSH);
    let accent = RECT {
        left: 0,
        top: 86,
        right: w,
        bottom: 89,
    };
    FillRect(hdc, &accent, st.br_accent as HBRUSH);

    let draw = |text: &str, x: i32, y: i32, font: isize, color: DWORD| {
        let wt = wide_no_nul(text);
        SelectObject(hdc, font as HGDIOBJ);
        SetTextColor(hdc, color);
        TextOutW(hdc, x, y, wt.as_ptr(), wt.len() as i32);
    };

    draw(
        &format!("ENXIO-SERVER  v{}", VERSION),
        28,
        16,
        st.f_title,
        rgb(230, 237, 243),
    );
    draw(
        "my vps, your vps, our vps(s)  |  deterministic zero-LLM control plane",
        28,
        54,
        st.f_small,
        rgb(139, 148, 158),
    );

    let mut y: i32 = 112;
    for line in &st.lines {
        let color = if line.starts_with("vision 1") {
            rgb(121, 192, 255)
        } else if line.starts_with("vision 2") {
            rgb(188, 140, 255)
        } else if line.starts_with("audit") {
            if line.contains("OK") {
                rgb(126, 231, 135)
            } else {
                rgb(248, 81, 73)
            }
        } else if line.starts_with("daemon") {
            rgb(86, 212, 221)
        } else if line.contains("SIMULATION") {
            rgb(210, 153, 34)
        } else {
            rgb(230, 237, 243)
        };
        draw(line, 30, y, st.f_body, color);
        y += 32;
    }

    let rule = RECT {
        left: 0,
        top: h - 54,
        right: w,
        bottom: h - 53,
    };
    FillRect(hdc, &rule, st.br_bar as HBRUSH);
    draw(
        "[R] Refresh   [Q] Quit   |   SHA-256 proof trace   |   FAKTA vs SIMULASI labeled",
        28,
        h - 40,
        st.f_small,
        rgb(139, 148, 158),
    );
}

extern "system" fn wndproc(hwnd: HWND, msg: UINT, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            0x000F => {
                let mut ps: PAINTSTRUCT = std::mem::zeroed();
                let hdc = BeginPaint(hwnd, &mut ps);
                paint(hwnd, hdc);
                EndPaint(hwnd, &ps);
                0
            }
            0x0100 => match wparam {
                0x1B | 0x51 => {
                    PostQuitMessage(0);
                    0
                }
                0x52 => {
                    refresh_state();
                    InvalidateRect(hwnd, ptr::null(), 1);
                    0
                }
                _ => DefWindowProcW(hwnd, msg, wparam, lparam),
            },
            0x0113 => {
                if wparam == 2 {
                    PostQuitMessage(0);
                    return 0;
                }
                refresh_state();
                InvalidateRect(hwnd, ptr::null(), 1);
                0
            }
            0x0002 => {
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

pub fn show_error_dialog(title: &str, msg: &str) {
    unsafe {
        let t = wide(title);
        let m = wide(msg);
        MessageBoxW(ptr::null_mut(), m.as_ptr(), t.as_ptr(), 0x00000010);
    }
}

pub fn run(state_dir: &Path, exit_after_ms: Option<u64>) -> Result<(), String> {
    unsafe {
        let hinstance = GetModuleHandleW(ptr::null());
        if hinstance.is_null() {
            return Err("GetModuleHandleW failed".to_string());
        }
        let class_name = wide("EnxioServerWindow");
        let title = wide(&format!("ENXIO-SERVER v{}", VERSION));
        let icon = CreateIconFromResourceEx(
            ICON_DIB.as_ptr(),
            ICON_DIB.len() as u32,
            1,
            0x00030000,
            32,
            32,
            0,
        );
        let cursor = LoadCursorW(ptr::null_mut(), 32512 as *const u16);
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0x0003,
            lpfnWndProc: wndproc,
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinstance,
            hIcon: icon,
            hCursor: cursor,
            hbrBackground: CreateSolidBrush(rgb(13, 17, 23)),
            lpszMenuName: ptr::null(),
            lpszClassName: class_name.as_ptr(),
            hIconSm: icon,
        };
        RegisterClassExW(&wc);
        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            title.as_ptr(),
            0x00CF0000,
            0x80000000u32 as i32,
            0x80000000u32 as i32,
            920,
            660,
            ptr::null_mut(),
            ptr::null_mut(),
            hinstance,
            ptr::null_mut(),
        );
        if hwnd.is_null() {
            return Err("CreateWindowExW failed".to_string());
        }
        if !icon.is_null() {
            SendMessageW(hwnd, 0x0080, 0, icon as LPARAM);
            SendMessageW(hwnd, 0x0080, 1, icon as LPARAM);
        }
        let face = wide("Consolas");
        let f_title = CreateFontW(-26, 0, 0, 0, 700, 0, 0, 0, 0, 0, 0, 0, 0, face.as_ptr());
        let f_body = CreateFontW(-18, 0, 0, 0, 400, 0, 0, 0, 0, 0, 0, 0, 0, face.as_ptr());
        let f_small = CreateFontW(-14, 0, 0, 0, 400, 0, 0, 0, 0, 0, 0, 0, 0, face.as_ptr());
        let st = GuiState {
            state_dir: state_dir.to_path_buf(),
            lines: dashboard_lines(state_dir),
            f_title: f_title as isize,
            f_body: f_body as isize,
            f_small: f_small as isize,
            br_bg: CreateSolidBrush(rgb(13, 17, 23)) as isize,
            br_bar: CreateSolidBrush(rgb(22, 27, 34)) as isize,
            br_accent: CreateSolidBrush(rgb(88, 166, 255)) as isize,
        };
        let _ = GUI.set(Mutex::new(st));
        ShowWindow(hwnd, 5);
        UpdateWindow(hwnd);
        SetTimer(hwnd, 1, 2000, ptr::null_mut());
        if let Some(ms) = exit_after_ms {
            SetTimer(hwnd, 2, ms as u32, ptr::null_mut());
        }
        log_line("gui window created 920x660 (Win32)");
        super::emit("gui window created 920x660 (Win32)");
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        log_line("gui window closed cleanly");
        Ok(())
    }
}
