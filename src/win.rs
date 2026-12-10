//! Окно, рисование (GDI) и картинки (GDI+) — напрямую через WinAPI.
#![allow(non_snake_case, clippy::upper_case_acronyms)]
use matrix_player::app::{App, Button, FONTS};
use matrix_player::gfx::{self, Cmd};
use crate::audio::Engine;
use matrix_player::art::{CLEAR, COVER};
use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::time::Instant;

type H = *mut c_void;
type WndProc = unsafe extern "system" fn(H, u32, usize, isize) -> isize;

#[repr(C)] struct WNDCLASSW { style: u32, proc_: WndProc, cls: i32, wnd: i32, inst: H, icon: H, cursor: H, bg: H, menu: *const u16, name: *const u16 }
#[repr(C)] struct MSG { hwnd: H, message: u32, wparam: usize, lparam: isize, time: u32, x: i32, y: i32, private: u32 }
#[repr(C)] #[derive(Clone, Copy)] struct RECT { l: i32, t: i32, r: i32, b: i32 }
#[repr(C)] struct PAINTSTRUCT { hdc: H, erase: i32, rc: RECT, restore: i32, inc: i32, reserved: [u8; 32] }
#[repr(C)] struct BITMAPINFO { size: u32, w: i32, h: i32, planes: u16, bits: u16, compression: u32, image: u32, xppm: i32, yppm: i32, used: u32, important: u32, colors: [u32; 1] }
#[repr(C)] struct ICONINFO { icon: i32, x: u32, y: u32, mask: H, color: H }
#[repr(C)] struct GdiplusStartupInput { version: u32, debug: H, no_thread: i32, no_codecs: i32 }

#[cfg_attr(windows, link(name = "kernel32"))]
extern "system" { fn GetModuleHandleW(n: *const u16) -> H; }

#[cfg_attr(windows, link(name = "user32"))]
extern "system" {
    fn RegisterClassW(c: *const WNDCLASSW) -> u16;
    fn CreateWindowExW(ex: u32, class: *const u16, title: *const u16, style: u32, x: i32, y: i32, w: i32, h: i32, parent: H, menu: H, inst: H, p: H) -> H;
    fn DefWindowProcW(h: H, m: u32, w: usize, l: isize) -> isize;
    fn GetMessageW(m: *mut MSG, h: H, a: u32, b: u32) -> i32;
    fn TranslateMessage(m: *const MSG) -> i32;
    fn DispatchMessageW(m: *const MSG) -> isize;
    fn PostQuitMessage(c: i32);
    fn LoadCursorW(h: H, n: usize) -> H;
    fn SetTimer(h: H, id: usize, ms: u32, f: H) -> usize;
    fn InvalidateRect(h: H, r: *const RECT, erase: i32) -> i32;
    fn BeginPaint(h: H, p: *mut PAINTSTRUCT) -> H;
    fn EndPaint(h: H, p: *const PAINTSTRUCT) -> i32;
    fn GetClientRect(h: H, r: *mut RECT) -> i32;
    fn IsIconic(h: H) -> i32;
    fn ReleaseDC(h: H, dc: H) -> i32;
    fn GetDC(h: H) -> H;
    fn FillRect(dc: H, r: *const RECT, brush: H) -> i32;
    fn SetProcessDPIAware() -> i32;
    fn SetCapture(h: H) -> H;
    fn ReleaseCapture() -> i32;
    fn CreateIconIndirect(i: *const ICONINFO) -> H;
    fn SendMessageW(h: H, m: u32, w: usize, l: isize) -> isize;
}

#[cfg_attr(windows, link(name = "gdi32"))]
extern "system" {
    fn CreateCompatibleDC(dc: H) -> H;
    fn CreateCompatibleBitmap(dc: H, w: i32, h: i32) -> H;
    fn SelectObject(dc: H, o: H) -> H;
    fn DeleteObject(o: H) -> i32;
    fn DeleteDC(dc: H) -> i32;
    fn BitBlt(dc: H, x: i32, y: i32, w: i32, h: i32, src: H, sx: i32, sy: i32, rop: u32) -> i32;
    fn GetStockObject(i: i32) -> H;
    fn SetDCBrushColor(dc: H, c: u32) -> u32;
    fn CreateBitmap(w: i32, h: i32, planes: u32, bits: u32, data: *const c_void) -> H;
    fn SetBkMode(dc: H, m: i32) -> i32;
    fn SetTextColor(dc: H, c: u32) -> u32;
    fn GetTextExtentPoint32W(dc: H, s: *const u16, n: i32, size: *mut [i32; 2]) -> i32;
    fn TextOutW(dc: H, x: i32, y: i32, s: *const u16, n: i32) -> i32;
    fn CreateFontW(h: i32, w: i32, e: i32, o: i32, weight: i32, italic: u32, under: u32, strike: u32, charset: u32, out: u32, clip: u32, quality: u32, pitch: u32, face: *const u16) -> H;
    fn StretchDIBits(dc: H, x: i32, y: i32, w: i32, h: i32, sx: i32, sy: i32, sw: i32, sh: i32, bits: *const c_void, info: *const BITMAPINFO, usage: u32, rop: u32) -> i32;
}

#[cfg_attr(windows, link(name = "shell32"))]
extern "system" {
    fn DragAcceptFiles(h: H, accept: i32);
    fn DragQueryFileW(drop: H, i: u32, buf: *mut u16, n: u32) -> u32;
    fn DragFinish(drop: H);
}

#[cfg_attr(windows, link(name = "shlwapi"))]
extern "system" { fn SHCreateMemStream(p: *const u8, n: u32) -> H; }

#[cfg_attr(windows, link(name = "gdiplus"))]
extern "system" {
    fn GdiplusStartup(token: *mut usize, input: *const GdiplusStartupInput, output: H) -> i32;
    fn GdipCreateBitmapFromStream(stream: H, bmp: *mut H) -> i32;
    fn GdipCreateBitmapFromScan0(w: i32, h: i32, stride: i32, format: i32, scan: *mut u8, bmp: *mut H) -> i32;
    fn GdipGetImageGraphicsContext(img: H, g: *mut H) -> i32;
    fn GdipDrawImageRectI(g: H, img: H, x: i32, y: i32, w: i32, h: i32) -> i32;
    fn GdipDeleteGraphics(g: H) -> i32;
    fn GdipDisposeImage(img: H) -> i32;
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Освобождает COM-объект (третий метод в таблице IUnknown).
unsafe fn release(obj: H) {
    let table = *(obj as *const *const usize);
    let f: unsafe extern "system" fn(H) -> u32 = std::mem::transmute(*table.add(2));
    f(obj);
}

fn decode_cover(data: &[u8]) -> Option<Vec<u32>> {
    unsafe {
        let stream = SHCreateMemStream(data.as_ptr(), data.len() as u32);
        if stream.is_null() {
            return None;
        }
        let mut src: H = null_mut();
        let mut out = None;
        if GdipCreateBitmapFromStream(stream, &mut src) == 0 {
            let mut px = vec![0u32; COVER * COVER];
            let mut dst: H = null_mut();
            let n = COVER as i32;
            if GdipCreateBitmapFromScan0(n, n, n * 4, 0x26200A, px.as_mut_ptr() as *mut u8, &mut dst) == 0 {
                let mut g: H = null_mut();
                if GdipGetImageGraphicsContext(dst, &mut g) == 0 {
                    if GdipDrawImageRectI(g, src, 0, 0, n, n) == 0 {
                        out = Some(px.iter().map(|&p| p & 0x00FF_FFFF).collect());
                    }
                    GdipDeleteGraphics(g);
                }
                GdipDisposeImage(dst);
            }
            GdipDisposeImage(src);
        }
        release(stream);
        out
    }
}

struct State {
    app: App, audio: Engine, last: Instant,
    fonts: HashMap<(i32, bool, usize), usize>, frame: u32, interval: u32,
}

thread_local!(static STATE: RefCell<Option<State>> = const { RefCell::new(None) });

/// Модальные окна и MCI могут повторно войти в оконную процедуру, поэтому try_borrow_mut.
fn with<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    STATE.with(|s| s.try_borrow_mut().ok().and_then(|mut g| g.as_mut().map(f)))
}

fn data_file() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_default();
    base.join("MatrixPlayer").join("library.tsv")
}

fn save(s: &mut State) {
    let f = data_file();
    if let Some(d) = f.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    if std::fs::write(f, s.app.save()).is_ok() {
        s.app.dirty = false;
    }
}

unsafe fn make_font(size: i32, rain: bool, font: usize) -> H {
    let face = wide(if rain { "MS Gothic" } else { FONTS[font.min(FONTS.len() - 1)].1 });
    // символы дождя полужирные; 4 — сглаживание
    CreateFontW(-size, 0, 0, 0, if rain { 600 } else { 400 }, 0, 0, 0, 1, 0, 0, 4, 0, face.as_ptr())
}

thread_local!(static MEASURE: RefCell<(usize, HashMap<(i32, usize), usize>)> = RefCell::new((0, HashMap::new())));

fn measure(s: &str, size: i32, face: usize) -> i32 {
    MEASURE.with(|m| unsafe {
        let mut m = m.borrow_mut();
        if m.0 == 0 {
            let screen = GetDC(null_mut());
            m.0 = CreateCompatibleDC(screen) as usize;
            ReleaseDC(null_mut(), screen);
        }
        let dc = m.0 as H;
        let font = *m.1.entry((size, face)).or_insert_with(|| make_font(size, false, face) as usize);
        SelectObject(dc, font as H);
        let t: Vec<u16> = s.encode_utf16().collect();
        let mut out = [0; 2];
        GetTextExtentPoint32W(dc, t.as_ptr(), t.len() as i32, &mut out);
        out[0]
    })
}

/// 0x00RRGGBB -> порядок байтов GDI.
fn colorref(c: u32) -> u32 {
    (c & 0xFF) << 16 | (c & 0xFF00) | (c >> 16 & 0xFF)
}

unsafe fn draw(s: &mut State, dc: H, w: i32, h: i32) {
    SetBkMode(dc, 1);
    let brush = GetStockObject(18); // DC_BRUSH: без создания кисти на каждый прямоугольник
    let face = s.app.settings.font;
    let mut selected = (0usize, u32::MAX);
    for cmd in s.app.render(w, h) {
        match cmd {
            Cmd::Rect { x, y, w, h, color } => {
                if w > 0 && h > 0 {
                    SetDCBrushColor(dc, colorref(color));
                    FillRect(dc, &RECT { l: x, t: y, r: x + w, b: y + h }, brush);
                }
            }
            Cmd::Text { x, y, size, color, rain, text } => {
                let font = *s.fonts.entry((size, rain, face)).or_insert_with(|| make_font(size, rain, face) as usize);
                if selected.0 != font {
                    SelectObject(dc, font as H);
                    selected.0 = font;
                }
                if selected.1 != color {
                    SetTextColor(dc, colorref(color));
                    selected.1 = color;
                }
                let mut buf = [0u16; 2];
                let mut chars = text.chars();
                match (chars.next(), chars.next()) {
                    (Some(c), None) => {
                        let t = c.encode_utf16(&mut buf);
                        TextOutW(dc, x, y, t.as_ptr(), t.len() as i32);
                    }
                    _ => {
                        let t: Vec<u16> = text.encode_utf16().collect();
                        TextOutW(dc, x, y, t.as_ptr(), t.len() as i32);
                    }
                }
            }
            Cmd::Image { x, y, size: n, pixels } => {
                let bi = BITMAPINFO { size: 40, w: n, h: -n, planes: 1, bits: 32, compression: 0, image: 0, xppm: 0, yppm: 0, used: 0, important: 0, colors: [0] };
                // прозрачность: сначала вырезаем форму маской (SRCAND), потом накладываем (SRCPAINT)
                let mask: Vec<u32> = pixels.iter().map(|&p| if p == CLEAR { 0x00FF_FFFF } else { 0 }).collect();
                let image: Vec<u32> = pixels.iter().map(|&p| if p == CLEAR { 0 } else { p }).collect();
                for (bits, rop) in [(&mask, 0x0088_00C6), (&image, 0x00EE_0086)] {
                    StretchDIBits(dc, x, y, n, n, 0, 0, n, n, bits.as_ptr() as *const c_void, &bi, 0, rop);
                }
            }
        }
    }
}

unsafe fn app_icon(n: usize) -> H {
    let px = gfx::app_icon(n);
    let mask = vec![0u8; n * n / 8 + n * 2];
    let color = CreateBitmap(n as i32, n as i32, 1, 32, px.as_ptr() as *const c_void);
    let mono = CreateBitmap(n as i32, n as i32, 1, 1, mask.as_ptr() as *const c_void);
    let icon = CreateIconIndirect(&ICONINFO { icon: 1, x: 0, y: 0, mask: mono, color });
    DeleteObject(color);
    DeleteObject(mono);
    icon
}

fn point(lp: isize) -> (i32, i32) {
    ((lp & 0xffff) as i16 as i32, ((lp >> 16) & 0xffff) as i16 as i32)
}

unsafe extern "system" fn wndproc(hwnd: H, msg: u32, wp: usize, lp: isize) -> isize {
    match msg {
        0x0113 => { // таймер
            let hidden = IsIconic(hwnd) != 0;
            let retime = with(|s| {
                let dt = s.last.elapsed().as_secs_f32().min(0.25);
                s.last = Instant::now();
                s.app.tick(dt, &mut s.audio);
                s.frame += 1;
                if s.app.dirty && s.frame % 60 == 0 {
                    save(s);
                }
                // свёрнутое окно не рисуется и обновляется реже
                let ms = if hidden { 150 } else { s.app.frame_ms() };
                (ms != s.interval).then(|| { s.interval = ms; ms })
            }).flatten();
            if let Some(ms) = retime {
                SetTimer(hwnd, 1, ms, null_mut());
            }
            if !hidden {
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        0x000F => { // отрисовка через буфер, без мерцания
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(hwnd, &mut ps);
            let mut r = RECT { l: 0, t: 0, r: 0, b: 0 };
            GetClientRect(hwnd, &mut r);
            if r.r > 0 && r.b > 0 {
                let mem = CreateCompatibleDC(dc);
                let bmp = CreateCompatibleBitmap(dc, r.r, r.b);
                let old = SelectObject(mem, bmp);
                if with(|s| draw(s, mem, r.r, r.b)).is_some() {
                    BitBlt(dc, 0, 0, r.r, r.b, mem, 0, 0, 0x00CC0020);
                }
                SelectObject(mem, old);
                DeleteObject(bmp);
                DeleteDC(mem);
            }
            EndPaint(hwnd, &ps);
            0
        }
        0x0014 => 1,
        0x0201 | 0x0203 => {
            let (x, y) = point(lp);
            SetCapture(hwnd);
            with(|s| s.app.mouse_down(x, y, &mut s.audio));
            0
        }
        0x0202 => {
            with(|s| s.app.mouse_up(&mut s.audio));
            ReleaseCapture();
            0
        }
        0x0200 => {
            let (x, y) = point(lp);
            with(|s| s.app.mouse_move(x, y, &mut s.audio));
            0
        }
        0x020A => {
            with(|s| s.app.wheel(((wp >> 16) as u16 as i16) < 0));
            0
        }
        0x0102 => { // набранный символ, нужен только для названия альбома
            if let Some(ch) = char::from_u32(wp as u32) {
                with(|s| s.app.type_char(ch));
            }
            0
        }
        0x0100 => {
            with(|s| match wp {
                _ if s.app.typing() => {}
                0x1B => s.app.escape(),
                0x20 => { s.app.press(Button::Play, &mut s.audio); }
                0x25 => { s.app.press(Button::Prev, &mut s.audio); }
                0x27 => { s.app.press(Button::Next, &mut s.audio); }
                0x26 => s.app.change_volume(5, &mut s.audio),
                0x28 => s.app.change_volume(-5, &mut s.audio),
                _ => {}
            });
            0
        }
        0x0233 => {
            let drop = wp as H;
            let count = DragQueryFileW(drop, u32::MAX, null_mut(), 0);
            let mut paths = Vec::new();
            for i in 0..count {
                let mut b = vec![0u16; 32768];
                let n = DragQueryFileW(drop, i, b.as_mut_ptr(), b.len() as u32);
                paths.push(PathBuf::from(String::from_utf16_lossy(&b[..n as usize])));
            }
            DragFinish(drop);
            with(|s| paths.iter().for_each(|p| s.app.add(p)));
            0
        }
        0x0002 => {
            with(save);
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

#[cfg(not(windows))]
pub fn run() {
    eprintln!("Этот плеер собирается и запускается только под Windows.");
}

#[cfg(windows)]
pub fn run() {
    unsafe {
        SetProcessDPIAware();
        let input = GdiplusStartupInput { version: 1, debug: null_mut(), no_thread: 0, no_codecs: 0 };
        let mut token = 0;
        GdiplusStartup(&mut token, &input, null_mut());
        let mut app = App::new(decode_cover);
        app.measure = measure;
        if let Ok(s) = std::fs::read_to_string(data_file()) {
            app.restore(&s);
        }
        STATE.with(|s| *s.borrow_mut() = Some(State {
            app, audio: Engine::start(), last: Instant::now(), fonts: HashMap::new(), frame: 0, interval: 33,
        }));
        let inst = GetModuleHandleW(null());
        let class = wide("MatrixPlayer");
        let title = wide("MATRIX PLAYER");
        let (big, small) = (app_icon(64), app_icon(32));
        let wc = WNDCLASSW { style: 3, proc_: wndproc, cls: 0, wnd: 0, inst, icon: big, cursor: LoadCursorW(null_mut(), 32512), bg: null_mut(), menu: null(), name: class.as_ptr() };
        RegisterClassW(&wc);
        let hwnd = CreateWindowExW(0, class.as_ptr(), title.as_ptr(), 0x10CF0000, 80, 30, 1100, 780, null_mut(), null_mut(), inst, null_mut());
        if hwnd.is_null() {
            return;
        }
        SendMessageW(hwnd, 0x80, 1, big as isize);
        SendMessageW(hwnd, 0x80, 0, small as isize);
        DragAcceptFiles(hwnd, 1);
        SetTimer(hwnd, 1, 33, null_mut());
        let mut m: MSG = std::mem::zeroed();
        while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
}
