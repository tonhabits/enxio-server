//! Native X11 desktop window for enxio-app (zero external crates, links libX11).

use super::{dashboard_lines, log_line};
use crate::icon_rgba::{ICON_H, ICON_RGBA, ICON_W};
use enxio_core::VERSION;
use std::ffi::{c_char, c_int, c_long, c_uint, c_ulong, c_ushort, c_void, CString};
use std::path::Path;
use std::ptr;
use std::thread;
use std::time::{Duration, Instant};

#[repr(C)]
struct XColor {
    pixel: c_ulong,
    red: c_ushort,
    green: c_ushort,
    blue: c_ushort,
    flags: c_char,
    pad: c_char,
}

#[repr(C)]
struct XEvent {
    pad: [c_long; 24],
}

#[repr(C)]
struct XKeyEvent {
    kind: c_int,
    serial: c_ulong,
    send_event: c_int,
    display: *mut c_void,
    window: c_ulong,
    root: c_ulong,
    subwindow: c_ulong,
    time: c_ulong,
    x: c_int,
    y: c_int,
    x_root: c_int,
    y_root: c_int,
    state: c_uint,
    keycode: c_uint,
    same_screen: c_int,
}

#[repr(C)]
struct XClientMessageEvent {
    kind: c_int,
    serial: c_ulong,
    send_event: c_int,
    display: *mut c_void,
    window: c_ulong,
    message_type: c_ulong,
    format: c_int,
    data: [c_long; 5],
}

#[repr(C)]
struct XFontStruct {
    ext_data: *mut c_void,
    fid: c_ulong,
}

#[link(name = "X11")]
extern "C" {
    fn XOpenDisplay(name: *const c_char) -> *mut c_void;
    fn XCloseDisplay(dpy: *mut c_void) -> c_int;
    fn XDefaultScreen(dpy: *mut c_void) -> c_int;
    fn XRootWindow(dpy: *mut c_void, screen: c_int) -> c_ulong;
    fn XDefaultDepth(dpy: *mut c_void, screen: c_int) -> c_int;
    fn XCreateSimpleWindow(
        dpy: *mut c_void,
        parent: c_ulong,
        x: c_int,
        y: c_int,
        width: c_uint,
        height: c_uint,
        border_width: c_uint,
        border: c_ulong,
        background: c_ulong,
    ) -> c_ulong;
    fn XStoreName(dpy: *mut c_void, w: c_ulong, name: *const c_char) -> c_int;
    fn XSelectInput(dpy: *mut c_void, w: c_ulong, mask: c_long) -> c_int;
    fn XMapWindow(dpy: *mut c_void, w: c_ulong) -> c_int;
    fn XDestroyWindow(dpy: *mut c_void, w: c_ulong) -> c_int;
    fn XCreateGC(dpy: *mut c_void, drawable: c_ulong, mask: c_ulong, values: *mut c_void) -> *mut c_void;
    fn XFreeGC(dpy: *mut c_void, gc: *mut c_void) -> c_int;
    fn XDefaultColormap(dpy: *mut c_void, screen: c_int) -> c_ulong;
    fn XAllocColor(dpy: *mut c_void, colormap: c_ulong, color: *mut XColor) -> c_int;
    fn XSetForeground(dpy: *mut c_void, gc: *mut c_void, pixel: c_ulong) -> c_int;
    fn XFillRectangle(
        dpy: *mut c_void,
        drawable: c_ulong,
        gc: *mut c_void,
        x: c_int,
        y: c_int,
        w: c_uint,
        h: c_uint,
    ) -> c_int;
    fn XDrawString(
        dpy: *mut c_void,
        drawable: c_ulong,
        gc: *mut c_void,
        x: c_int,
        y: c_int,
        text: *const c_char,
        len: c_int,
    ) -> c_int;
    fn XDrawLine(
        dpy: *mut c_void,
        drawable: c_ulong,
        gc: *mut c_void,
        x1: c_int,
        y1: c_int,
        x2: c_int,
        y2: c_int,
    ) -> c_int;
    fn XFlush(dpy: *mut c_void) -> c_int;
    fn XPending(dpy: *mut c_void) -> c_int;
    fn XNextEvent(dpy: *mut c_void, event: *mut XEvent) -> c_int;
    fn XLookupKeysym(key: *mut XKeyEvent, index: c_int) -> c_ulong;
    fn XLoadQueryFont(dpy: *mut c_void, name: *const c_char) -> *mut XFontStruct;
    fn XSetFont(dpy: *mut c_void, gc: *mut c_void, font: c_ulong) -> c_int;
    fn XFreeFont(dpy: *mut c_void, font: *mut XFontStruct) -> c_int;
    fn XInternAtom(dpy: *mut c_void, name: *const c_char, only_if_exists: c_int) -> c_ulong;
    fn XChangeProperty(
        dpy: *mut c_void,
        w: c_ulong,
        property: c_ulong,
        type_: c_ulong,
        format: c_int,
        mode: c_int,
        data: *const u8,
        nelements: c_int,
    ) -> c_int;
    fn XSetWMProtocols(dpy: *mut c_void, w: c_ulong, protocols: *mut c_ulong, count: c_int) -> c_int;
}

const WIN_W: u32 = 920;
const WIN_H: u32 = 640;

struct Ctx {
    dpy: *mut c_void,
    win: c_ulong,
    gc: *mut c_void,
    font_title: *mut XFontStruct,
    font_body: *mut XFontStruct,
    font_small: *mut XFontStruct,
    fid_title: c_ulong,
    fid_body: c_ulong,
    fid_small: c_ulong,
    c_bg: c_ulong,
    c_bar: c_ulong,
    c_fg: c_ulong,
    c_dim: c_ulong,
    c_green: c_ulong,
    c_blue: c_ulong,
    c_cyan: c_ulong,
    c_yellow: c_ulong,
    c_purple: c_ulong,
    c_red: c_ulong,
}

unsafe fn alloc_color(dpy: *mut c_void, cmap: c_ulong, r: u8, g: u8, b: u8) -> c_ulong {
    let mut c = XColor {
        pixel: 0,
        red: (r as u16) * 257,
        green: (g as u16) * 257,
        blue: (b as u16) * 257,
        flags: 0,
        pad: 0,
    };
    XAllocColor(dpy, cmap, &mut c);
    c.pixel
}

impl Ctx {
    unsafe fn fill(&self, x: c_int, y: c_int, w: c_uint, h: c_uint, pixel: c_ulong) {
        XSetForeground(self.dpy, self.gc, pixel);
        XFillRectangle(self.dpy, self.win, self.gc, x, y, w, h);
    }

    unsafe fn text(&self, x: c_int, y: c_int, s: &str, pixel: c_ulong, font: c_ulong) {
        XSetForeground(self.dpy, self.gc, pixel);
        if font != 0 {
            XSetFont(self.dpy, self.gc, font);
        }
        XDrawString(
            self.dpy,
            self.win,
            self.gc,
            x,
            y,
            s.as_ptr() as *const c_char,
            s.len() as c_int,
        );
    }

    unsafe fn redraw(&self, lines: &[String]) {
        self.fill(0, 0, WIN_W as c_uint, WIN_H as c_uint, self.c_bg);
        self.fill(0, 0, WIN_W as c_uint, 88, self.c_bar);
        self.fill(0, 88, WIN_W as c_uint, 2, self.c_blue);
        self.text(28, 40, &format!("ENXIO-SERVER  v{}", VERSION), self.c_fg, self.fid_title);
        self.text(
            28,
            70,
            "my vps, your vps, our vps(s)  |  deterministic zero-LLM control plane",
            self.c_dim,
            self.fid_small,
        );
        let mut y: c_int = 132;
        for line in lines {
            let color = if line.starts_with("vision 1") {
                self.c_blue
            } else if line.starts_with("vision 2") {
                self.c_purple
            } else if line.starts_with("audit") {
                if line.contains("OK") {
                    self.c_green
                } else {
                    self.c_red
                }
            } else if line.starts_with("daemon") {
                self.c_cyan
            } else if line.contains("SIMULATION") {
                self.c_yellow
            } else {
                self.c_fg
            };
            self.text(30, y, line, color, self.fid_body);
            y += 30;
        }
        self.fill(0, WIN_H as c_int - 54, WIN_W as c_uint, 1, self.c_bar);
        self.text(
            28,
            WIN_H as c_int - 24,
            "[R] Refresh   [Q] Quit   |   SHA-256 proof trace   |   FAKTA vs SIMULASI labeled",
            self.c_dim,
            self.fid_small,
        );
    }
}

pub fn run(state_dir: &Path, exit_after_ms: Option<u64>) -> Result<(), String> {
    let display = std::env::var("DISPLAY").unwrap_or_default();
    if display.trim().is_empty() {
        return Err("DISPLAY is not set (no X server); use --once or --tui for text mode".to_string());
    }
    unsafe {
        let dpy = XOpenDisplay(ptr::null());
        if dpy.is_null() {
            return Err(format!("cannot open X display {:?}", display));
        }
        let screen = XDefaultScreen(dpy);
        let root = XRootWindow(dpy, screen);
        let depth = XDefaultDepth(dpy, screen);
        if depth < 24 {
            XCloseDisplay(dpy);
            return Err(format!("X display depth {} < 24 is not supported", depth));
        }
        let win = XCreateSimpleWindow(dpy, root, 0, 0, WIN_W, WIN_H, 0, 0, 0);
        if win == 0 {
            XCloseDisplay(dpy);
            return Err("XCreateSimpleWindow failed".to_string());
        }
        let title = CString::new(format!("ENXIO-SERVER v{}", VERSION)).unwrap();
        XStoreName(dpy, win, title.as_ptr());
        XSelectInput(dpy, win, 1 | 32768 | 131072);

        let wm_delete = XInternAtom(dpy, b"WM_DELETE_WINDOW\0".as_ptr() as *const c_char, 0);
        let mut protos = [wm_delete];
        XSetWMProtocols(dpy, win, protos.as_mut_ptr(), 1);

        let net_wm_icon = XInternAtom(dpy, b"_NET_WM_ICON\0".as_ptr() as *const c_char, 0);
        let mut icon_data: Vec<c_ulong> = Vec::with_capacity(2 + ICON_W * ICON_H);
        icon_data.push(ICON_W as c_ulong);
        icon_data.push(ICON_H as c_ulong);
        for px in ICON_RGBA.chunks(4) {
            let argb = ((px[3] as u32) << 24)
                | ((px[0] as u32) << 16)
                | ((px[1] as u32) << 8)
                | (px[2] as u32);
            icon_data.push(argb as c_ulong);
        }
        XChangeProperty(
            dpy,
            win,
            net_wm_icon,
            6,
            32,
            0,
            icon_data.as_ptr() as *const u8,
            icon_data.len() as c_int,
        );

        let gc = XCreateGC(dpy, win, 0, ptr::null_mut());
        let cmap = XDefaultColormap(dpy, screen);
        let load_font = |name: &str| -> *mut XFontStruct {
            let c = CString::new(name).unwrap();
            let f = XLoadQueryFont(dpy, c.as_ptr());
            if f.is_null() {
                let fallback = CString::new("fixed").unwrap();
                XLoadQueryFont(dpy, fallback.as_ptr())
            } else {
                f
            }
        };
        let font_title = load_font("10x20");
        let font_body = load_font("9x15");
        let font_small = load_font("6x13");
        let fid_title = if font_title.is_null() { 0 } else { (*font_title).fid };
        let fid_body = if font_body.is_null() { 0 } else { (*font_body).fid };
        let fid_small = if font_small.is_null() { 0 } else { (*font_small).fid };

        let ctx = Ctx {
            dpy,
            win,
            gc,
            font_title,
            font_body,
            font_small,
            fid_title,
            fid_body,
            fid_small,
            c_bg: alloc_color(dpy, cmap, 13, 17, 23),
            c_bar: alloc_color(dpy, cmap, 22, 27, 34),
            c_fg: alloc_color(dpy, cmap, 230, 237, 243),
            c_dim: alloc_color(dpy, cmap, 139, 148, 158),
            c_green: alloc_color(dpy, cmap, 126, 231, 135),
            c_blue: alloc_color(dpy, cmap, 121, 192, 255),
            c_cyan: alloc_color(dpy, cmap, 86, 212, 221),
            c_yellow: alloc_color(dpy, cmap, 210, 153, 34),
            c_purple: alloc_color(dpy, cmap, 188, 140, 255),
            c_red: alloc_color(dpy, cmap, 248, 81, 73),
        };

        XMapWindow(dpy, win);
        XFlush(dpy);
        let mut lines = dashboard_lines(state_dir);
        ctx.redraw(&lines);
        XFlush(dpy);
        log_line("gui window created 920x640 (X11)");
        super::emit("gui window created 920x640 (X11)");

        let start = Instant::now();
        let mut last_refresh = Instant::now();
        let mut quit = false;
        loop {
            let mut dirty = false;
            while XPending(dpy) > 0 {
                let mut ev = XEvent { pad: [0; 24] };
                XNextEvent(dpy, &mut ev);
                let kind = *(ev.pad.as_ptr() as *const c_int);
                match kind {
                    2 => {
                        let kev = &mut *(&mut ev as *mut XEvent as *mut XKeyEvent);
                        let ks = XLookupKeysym(kev, 0);
                        if ks == 0x71 || ks == 0x51 || ks == 0xff1b {
                            quit = true;
                            break;
                        }
                        if ks == 0x72 || ks == 0x52 {
                            lines = dashboard_lines(state_dir);
                            dirty = true;
                        }
                    }
                    12 => {
                        dirty = true;
                    }
                    33 => {
                        let cev = &*(&ev as *const XEvent as *const XClientMessageEvent);
                        if cev.data[0] as c_ulong == wm_delete {
                            quit = true;
                            break;
                        }
                    }
                    _ => {}
                }
            }
            if quit {
                break;
            }
            if last_refresh.elapsed() >= Duration::from_secs(2) {
                lines = dashboard_lines(state_dir);
                last_refresh = Instant::now();
                dirty = true;
            }
            if dirty {
                ctx.redraw(&lines);
                XFlush(dpy);
            }
            if let Some(ms) = exit_after_ms {
                if start.elapsed() >= Duration::from_millis(ms) {
                    break;
                }
            }
            thread::sleep(Duration::from_millis(25));
        }

        if !ctx.font_title.is_null() {
            XFreeFont(dpy, ctx.font_title);
        }
        if !ctx.font_body.is_null() {
            XFreeFont(dpy, ctx.font_body);
        }
        if !ctx.font_small.is_null() {
            XFreeFont(dpy, ctx.font_small);
        }
        XFreeGC(dpy, ctx.gc);
        XDestroyWindow(dpy, win);
        XCloseDisplay(dpy);
        log_line("gui window closed cleanly");
        Ok(())
    }
}
