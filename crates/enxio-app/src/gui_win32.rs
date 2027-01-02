//! Native Win32 desktop window for enxio-app (zero external crates, GDI + User32).

use super::{
    cycle_font_scale, log_line, next_page, next_theme, page_for_key, page_lines, save_prefs,
    GuiOptions, UiPrefs,
};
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
    fn DeleteObject(ho: HGDIOBJ) -> BOOL;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(lpModuleName: *const u16) -> HINSTANCE;
}

fn rgb(r: u8, g: u8, b: u8) -> DWORD {
    (r as DWORD) | ((g as DWORD) << 8) | ((b as DWORD) << 16)
}

#[derive(Clone, Copy)]
struct Palette {
    bg: DWORD,
    bar: DWORD,
    accent: DWORD,
    fg: DWORD,
    dim: DWORD,
    green: DWORD,
    blue: DWORD,
    cyan: DWORD,
    yellow: DWORD,
    purple: DWORD,
    red: DWORD,
}

fn palette(theme: &str) -> Palette {
    if theme == "light" {
        Palette {
            bg: rgb(245, 247, 250),
            bar: rgb(225, 230, 238),
            accent: rgb(9, 105, 218),
            fg: rgb(27, 31, 36),
            dim: rgb(87, 96, 106),
            green: rgb(17, 122, 61),
            blue: rgb(9, 105, 218),
            cyan: rgb(8, 105, 120),
            yellow: rgb(154, 103, 0),
            purple: rgb(130, 80, 223),
            red: rgb(207, 34, 46),
        }
    } else {
        Palette {
            bg: rgb(13, 17, 23),
            bar: rgb(22, 27, 34),
            accent: rgb(88, 166, 255),
            fg: rgb(230, 237, 243),
            dim: rgb(139, 148, 158),
            green: rgb(126, 231, 135),
            blue: rgb(121, 192, 255),
            cyan: rgb(86, 212, 221),
            yellow: rgb(210, 153, 34),
            purple: rgb(188, 140, 255),
            red: rgb(248, 81, 73),
        }
    }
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
    theme: String,
    font_scale: u32,
    page: String,
    f_title: isize,
    f_body: isize,
    f_small: isize,
    br_dark_bg: isize,
    br_dark_bar: isize,
    br_dark_accent: isize,
    br_light_bg: isize,
    br_light_bar: isize,
    br_light_accent: isize,
}

static GUI: OnceLock<Mutex<GuiState>> = OnceLock::new();

unsafe fn make_fonts(scale: u32) -> (isize, isize, isize) {
    let face = wide("Consolas");
    let (t, b, s) = match scale {
        0 => (-22, -15, -12),
        1 => (-26, -18, -14),
        _ => (-32, -23, -17),
    };
    let ft = CreateFontW(t, 0, 0, 0, 700, 0, 0, 0, 0, 0, 0, 0, 0, face.as_ptr());
    let fb = CreateFontW(b, 0, 0, 0, 400, 0, 0, 0, 0, 0, 0, 0, 0, face.as_ptr());
    let fs = CreateFontW(s, 0, 0, 0, 400, 0, 0, 0, 0, 0, 0, 0, 0, face.as_ptr());
    (ft as isize, fb as isize, fs as isize)
}

unsafe fn refresh_lines(st: &mut GuiState) {
    st.lines = page_lines(&st.state_dir, &st.page);
}

unsafe fn apply_key(hwnd: HWND, vk: usize) {
    let m = match GUI.get() {
        Some(m) => m,
        None => return,
    };
    let mut changed = false;
    if let Ok(mut st) = m.lock() {
        match vk {
            0x1B | 0x51 => {
                PostQuitMessage(0);
                return;
            }
            0x52 => {
                refresh_lines(&mut st);
                changed = true;
            }
            0x54 => {
                st.theme = next_theme(&st.theme);
                save_prefs(&UiPrefs {
                    theme: st.theme.clone(),
                    font_scale: st.font_scale,
                });
                log_line(&format!("ui theme={}", st.theme));
                changed = true;
            }
            0xBB | 0x6B => {
                let new_scale = cycle_font_scale(st.font_scale, 1);
                if new_scale != st.font_scale {
                    DeleteObject(st.f_title as HGDIOBJ);
                    DeleteObject(st.f_body as HGDIOBJ);
                    DeleteObject(st.f_small as HGDIOBJ);
                    let (ft, fb, fs) = make_fonts(new_scale);
                    st.f_title = ft;
                    st.f_body = fb;
                    st.f_small = fs;
                    st.font_scale = new_scale;
                    save_prefs(&UiPrefs {
                        theme: st.theme.clone(),
                        font_scale: st.font_scale,
                    });
                    changed = true;
                }
            }
            0xBD | 0x6D => {
                let new_scale = cycle_font_scale(st.font_scale, -1);
                if new_scale != st.font_scale {
                    DeleteObject(st.f_title as HGDIOBJ);
                    DeleteObject(st.f_body as HGDIOBJ);
                    DeleteObject(st.f_small as HGDIOBJ);
                    let (ft, fb, fs) = make_fonts(new_scale);
                    st.f_title = ft;
                    st.f_body = fb;
                    st.f_small = fs;
                    st.font_scale = new_scale;
                    save_prefs(&UiPrefs {
                        theme: st.theme.clone(),
                        font_scale: st.font_scale,
                    });
                    changed = true;
                }
            }
            0x09 => {
                st.page = next_page(&st.page);
                refresh_lines(&mut st);
                changed = true;
            }
            0x4F | 0x46 | 0x48 => {
                if let Some(target) = page_for_key(vk as u8 as char) {
                    st.page = target.to_string();
                    refresh_lines(&mut st);
                    changed = true;
                }
            }
            _ => {}
        }
    }
    if changed {
        InvalidateRect(hwnd, ptr::null(), 1);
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
    let pal = palette(&st.theme);
    let light = st.theme == "light";
    let br_bg = if light { st.br_light_bg } else { st.br_dark_bg } as HBRUSH;
    let br_bar = if light { st.br_light_bar } else { st.br_dark_bar } as HBRUSH;
    let br_accent = if light { st.br_light_accent } else { st.br_dark_accent } as HBRUSH;
    SetBkMode(hdc, 1);
    let full = RECT {
        left: 0,
        top: 0,
        right: w,
        bottom: h,
    };
    FillRect(hdc, &full, br_bg);
    let bar = RECT {
        left: 0,
        top: 0,
        right: w,
        bottom: 86,
    };
    FillRect(hdc, &bar, br_bar);
    let accent = RECT {
        left: 0,
        top: 86,
        right: w,
        bottom: 89,
    };
    FillRect(hdc, &accent, br_accent);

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
        pal.fg,
    );
    draw("my vps, your vps, our vps(s)", 28, 54, st.f_small, pal.dim);
    let badge = format!(
        "view: {}  theme: {}  text: {}",
        st.page,
        st.theme,
        match st.font_scale {
            0 => "small",
            1 => "normal",
            _ => "large",
        }
    );
    draw(&badge, w - 330, 54, st.f_small, pal.dim);

    let step: i32 = match st.font_scale {
        0 => 26,
        1 => 32,
        _ => 38,
    };
    let mut y: i32 = 112;
    for line in &st.lines {
        let color = if line.starts_with("vision 1") || line.starts_with("V1") {
            pal.blue
        } else if line.starts_with("vision 2") || line.starts_with("V2") {
            pal.purple
        } else if line.starts_with("audit") {
            if line.contains("OK") {
                pal.green
            } else {
                pal.red
            }
        } else if line.starts_with("daemon") {
            pal.cyan
        } else if line.starts_with("ENXIO-SERVER") || line.starts_with("Core") {
            pal.green
        } else if line.starts_with("Keys") || line.starts_with("Tools") {
            pal.cyan
        } else if line.contains("SIMULATION") {
            pal.yellow
        } else {
            pal.fg
        };
        draw(line, 30, y, st.f_body, color);
        y += step;
    }

    let rule = RECT {
        left: 0,
        top: h - 54,
        right: w,
        bottom: h - 53,
    };
    FillRect(hdc, &rule, br_bar);
    draw(
        "[Tab] View  [O/F/H] Views  [T] Theme  [+/-] Text  [R] Refresh  [Q] Quit",
        28,
        h - 40,
        st.f_small,
        pal.dim,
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
            0x0100 => {
                apply_key(hwnd, wparam);
                0
            }
            0x0113 => {
                if wparam == 2 {
                    PostQuitMessage(0);
                    return 0;
                }
                if let Some(m) = GUI.get() {
                    if let Ok(mut st) = m.lock() {
                        refresh_lines(&mut st);
                    }
                }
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

pub fn run(state_dir: &Path, opts: &GuiOptions) -> Result<(), String> {
    let (theme, font_scale, page) = opts.resolve();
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
        let (ft, fb, fs) = make_fonts(font_scale);
        let st = GuiState {
            state_dir: state_dir.to_path_buf(),
            lines: page_lines(state_dir, &page),
            theme: theme.clone(),
            font_scale,
            page: page.clone(),
            f_title: ft,
            f_body: fb,
            f_small: fs,
            br_dark_bg: CreateSolidBrush(rgb(13, 17, 23)) as isize,
            br_dark_bar: CreateSolidBrush(rgb(22, 27, 34)) as isize,
            br_dark_accent: CreateSolidBrush(rgb(88, 166, 255)) as isize,
            br_light_bg: CreateSolidBrush(rgb(245, 247, 250)) as isize,
            br_light_bar: CreateSolidBrush(rgb(225, 230, 238)) as isize,
            br_light_accent: CreateSolidBrush(rgb(9, 105, 218)) as isize,
        };
        let _ = GUI.set(Mutex::new(st));
        ShowWindow(hwnd, 5);
        UpdateWindow(hwnd);
        SetTimer(hwnd, 1, 2000, ptr::null_mut());
        if let Some(ms) = opts.exit_after_ms {
            SetTimer(hwnd, 2, ms as u32, ptr::null_mut());
        }
        let msg_created = format!(
            "gui window created 920x660 (Win32) theme={} font_scale={} page={}",
            theme, font_scale, page
        );
        log_line(&msg_created);
        super::emit(&msg_created);
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        log_line("gui window closed cleanly");
        Ok(())
    }
}
