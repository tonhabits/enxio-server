//! Native X11 desktop window for enxio-app (zero external crates, links libX11).

use super::{
    cycle_font_scale, footer_line, log_line, next_page, next_theme, page_for_keysym,
    page_lines, save_prefs, status_line, GuiOptions, UiPrefs,
};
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

#[derive(Clone, Copy)]
struct Colors {
    bg: c_ulong,
    bar: c_ulong,
    fg: c_ulong,
    dim: c_ulong,
    green: c_ulong,
    blue: c_ulong,
    cyan: c_ulong,
    yellow: c_ulong,
    purple: c_ulong,
    red: c_ulong,
}

struct Fonts {
    loaded: Vec<(String, *mut XFontStruct, c_ulong)>,
}

impl Fonts {
    unsafe fn load(dpy: *mut c_void) -> Fonts {
        let mut loaded = Vec::new();
        for name in ["6x13", "7x13", "8x13", "9x15", "10x20", "12x24", "fixed"] {
            let c = CString::new(name).unwrap();
            let p = XLoadQueryFont(dpy, c.as_ptr());
            let fid = if p.is_null() { 0 } else { (*p).fid };
            loaded.push((name.to_string(), p, fid));
        }
        Fonts { loaded }
    }

    fn pick(&self, name: &str) -> c_ulong {
        for (n, _, fid) in &self.loaded {
            if n == name && *fid != 0 {
                return *fid;
            }
        }
        for (n, _, fid) in &self.loaded {
            if n == "fixed" && *fid != 0 {
                return *fid;
            }
        }
        0
    }

    unsafe fn free(&self, dpy: *mut c_void) {
        for (_, p, _) in &self.loaded {
            if !p.is_null() {
                XFreeFont(dpy, *p);
            }
        }
    }
}

fn font_names(scale: u32) -> (&'static str, &'static str, &'static str) {
    match scale {
        0 => ("10x20", "7x13", "6x13"),
        1 => ("10x20", "9x15", "6x13"),
        _ => ("12x24", "10x20", "8x13"),
    }
}

fn line_step(scale: u32) -> c_int {
    match scale {
        0 => 26,
        1 => 30,
        _ => 34,
    }
}

struct Ctx {
    dpy: *mut c_void,
    win: c_ulong,
    gc: *mut c_void,
    fonts: Fonts,
    dark: Colors,
    light: Colors,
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

    unsafe fn redraw(&self, lines: &[String], theme: &str, scale: u32, page: &str, status: &str) {
        let c = if theme == "light" { self.light } else { self.dark };
        let (ft, fb, fs) = font_names(scale);
        let fid_title = self.fonts.pick(ft);
        let fid_body = self.fonts.pick(fb);
        let fid_small = self.fonts.pick(fs);
        self.fill(0, 0, WIN_W as c_uint, WIN_H as c_uint, c.bg);
        self.fill(0, 0, WIN_W as c_uint, 88, c.bar);
        self.fill(0, 88, WIN_W as c_uint, 2, c.blue);
        self.text(28, 40, &format!("ENXIO-SERVER  v{}", VERSION), c.fg, fid_title);
        self.text(28, 70, "my vps, your vps, our vps(s)", c.dim, fid_small);
        self.text(
            560,
            70,
            &format!(
                "view: {}  theme: {}  text: {}",
                page,
                theme,
                match scale {
                    0 => "small",
                    1 => "normal",
                    _ => "large",
                }
            ),
            c.dim,
            fid_small,
        );
        let mut y: c_int = 132;
        let step = line_step(scale);
        for line in lines {
            let color = if line.starts_with("vision 1") || line.starts_with("V1") {
                c.blue
            } else if line.starts_with("vision 2") || line.starts_with("V2") {
                c.purple
            } else if line.starts_with("audit") {
                if line.contains("OK") {
                    c.green
                } else {
                    c.red
                }
            } else if line.starts_with("daemon") {
                c.cyan
            } else if line.starts_with("ENXIO-SERVER") || line.starts_with("Core") {
                c.green
            } else if line.starts_with("Keys") || line.starts_with("Tools") {
                c.cyan
            } else if line.contains("SIMULATION") {
                c.yellow
            } else {
                c.fg
            };
            self.text(30, y, line, color, fid_body);
            y += step;
        }
        self.fill(0, WIN_H as c_int - 54, WIN_W as c_uint, 1, c.bar);
        self.text(
            28,
            WIN_H as c_int - 24,
            &footer_line(status),
            c.dim,
            fid_small,
        );
    }
}

pub fn run(state_dir: &Path, opts: &GuiOptions) -> Result<(), String> {
    let display = std::env::var("DISPLAY").unwrap_or_default();
    if display.trim().is_empty() {
        return Err("DISPLAY is not set (no X server); use --once or --tui for text mode".to_string());
    }
    let (mut theme, mut font_scale, mut page) = opts.resolve();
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
        let dark = Colors {
            bg: alloc_color(dpy, cmap, 13, 17, 23),
            bar: alloc_color(dpy, cmap, 22, 27, 34),
            fg: alloc_color(dpy, cmap, 230, 237, 243),
            dim: alloc_color(dpy, cmap, 139, 148, 158),
            green: alloc_color(dpy, cmap, 126, 231, 135),
            blue: alloc_color(dpy, cmap, 121, 192, 255),
            cyan: alloc_color(dpy, cmap, 86, 212, 221),
            yellow: alloc_color(dpy, cmap, 210, 153, 34),
            purple: alloc_color(dpy, cmap, 188, 140, 255),
            red: alloc_color(dpy, cmap, 248, 81, 73),
        };
        let light = Colors {
            bg: alloc_color(dpy, cmap, 245, 247, 250),
            bar: alloc_color(dpy, cmap, 225, 230, 238),
            fg: alloc_color(dpy, cmap, 27, 31, 36),
            dim: alloc_color(dpy, cmap, 87, 96, 106),
            green: alloc_color(dpy, cmap, 17, 122, 61),
            blue: alloc_color(dpy, cmap, 9, 105, 218),
            cyan: alloc_color(dpy, cmap, 8, 105, 120),
            yellow: alloc_color(dpy, cmap, 154, 103, 0),
            purple: alloc_color(dpy, cmap, 130, 80, 223),
            red: alloc_color(dpy, cmap, 207, 34, 46),
        };
        let fonts = Fonts::load(dpy);
        let ctx = Ctx {
            dpy,
            win,
            gc,
            fonts,
            dark,
            light,
        };

        XMapWindow(dpy, win);
        XFlush(dpy);
        let mut lines = page_lines(state_dir, &page);
        ctx.redraw(&lines, &theme, font_scale, &page, &status_line(state_dir));
        XFlush(dpy);
        log_line(&format!(
            "gui window created 920x640 (X11) theme={} font_scale={} page={}",
            theme, font_scale, page
        ));
        super::emit(&format!(
            "gui window created 920x640 (X11) theme={} font_scale={} page={}",
            theme, font_scale, page
        ));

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
                        match ks {
                            0x71 | 0x51 | 0xff1b => {
                                quit = true;
                                break;
                            }
                            0x72 | 0x52 => {
                                lines = page_lines(state_dir, &page);
                                dirty = true;
                            }
                            0x74 | 0x54 => {
                                theme = next_theme(&theme);
                                save_prefs(&UiPrefs {
                                    theme: theme.clone(),
                                    font_scale,
                                });
                                log_line(&format!("ui theme={}", theme));
                                dirty = true;
                            }
                            0x2b | 0x3d => {
                                font_scale = cycle_font_scale(font_scale, 1);
                                save_prefs(&UiPrefs {
                                    theme: theme.clone(),
                                    font_scale,
                                });
                                dirty = true;
                            }
                            0x2d | 0x5f => {
                                font_scale = cycle_font_scale(font_scale, -1);
                                save_prefs(&UiPrefs {
                                    theme: theme.clone(),
                                    font_scale,
                                });
                                dirty = true;
                            }
                            0xff09 => {
                                page = next_page(&page);
                                lines = page_lines(state_dir, &page);
                                dirty = true;
                            }
                            0x6f | 0x4f | 0x66 | 0x46 | 0x61 | 0x41 | 0x68 | 0x48 => {
                                if let Some(target) = page_for_keysym(ks as u64) {
                                    page = target.to_string();
                                    lines = page_lines(state_dir, &page);
                                    dirty = true;
                                }
                            }
                            _ => {}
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
                lines = page_lines(state_dir, &page);
                last_refresh = Instant::now();
                dirty = true;
            }
            if dirty {
                ctx.redraw(&lines, &theme, font_scale, &page, &status_line(state_dir));
                XFlush(dpy);
            }
            if let Some(ms) = opts.exit_after_ms {
                if start.elapsed() >= Duration::from_millis(ms) {
                    break;
                }
            }
            thread::sleep(Duration::from_millis(25));
        }

        ctx.fonts.free(dpy);
        XFreeGC(dpy, ctx.gc);
        XDestroyWindow(dpy, win);
        XCloseDisplay(dpy);
        log_line("gui window closed cleanly");
        Ok(())
    }
}
