//! Слой для iOS: плеер как статическая библиотека с C-интерфейсом.
//!
//! Swift-оболочка делает то, что умеет только система: показывает окно, ловит касания, рисует команды,
//! играет звук (AVAudioEngine), декодирует картинки и выбирает файлы. Всё остальное — этот же код,
//! что и в Windows-версии. Модуль не использует ничего, кроме стандартной библиотеки, поэтому
//! проверяется тестами на любой системе.
use crate::app::{App, Audio, Button, FONTS};
use crate::art::{CLEAR, COVER};
use crate::gfx::Cmd;
use std::ffi::{c_char, c_void, CStr};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Функции, которые передаёт Swift-оболочка.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Host {
    pub user: *mut c_void,
    /// открыть файл; вернуть длину в мс или -1
    pub load: extern "C" fn(*mut c_void, *const c_char) -> i64,
    pub play: extern "C" fn(*mut c_void),
    pub pause: extern "C" fn(*mut c_void),
    pub seek: extern "C" fn(*mut c_void, u32, i32),
    pub position: extern "C" fn(*mut c_void) -> u32,
    pub finished: extern "C" fn(*mut c_void) -> i32,
    pub volume: extern "C" fn(*mut c_void, u32),
    pub level: extern "C" fn(*mut c_void) -> f32,
    pub equalizer: extern "C" fn(*mut c_void, *const i8),
    /// подготовить обложку трека из медиатеки перед показом
    pub prepare: extern "C" fn(*mut c_void, *const c_char),
    /// ширина текста в точках: текст, размер, номер шрифта
    pub measure: extern "C" fn(*mut c_void, *const c_char, i32, i32) -> i32,
    /// картинку (jpg/png/...) в COVER x COVER пикселей 0x00RRGGBB; 1 — удалось
    pub decode: extern "C" fn(*mut c_void, *const u8, usize, *mut u32) -> i32,
}
unsafe impl Send for Host {}
unsafe impl Sync for Host {}

static HOST: OnceLock<Host> = OnceLock::new();

fn host() -> Option<&'static Host> {
    HOST.get()
}

fn cstr(s: &str) -> std::ffi::CString {
    std::ffi::CString::new(s.replace('\0', " ")).unwrap_or_default()
}

/// Звук: все вызовы уходят в Swift.
pub struct HostAudio { length: u32 }

impl Audio for HostAudio {
    fn load(&mut self, path: &Path) -> bool {
        let Some(h) = host() else { return false };
        let p = cstr(&path.to_string_lossy());
        let n = (h.load)(h.user, p.as_ptr());
        self.length = n.max(0) as u32;
        n >= 0
    }
    fn play(&mut self) { if let Some(h) = host() { (h.play)(h.user) } }
    fn pause(&mut self) { if let Some(h) = host() { (h.pause)(h.user) } }
    fn seek(&mut self, ms: u32, playing: bool) { if let Some(h) = host() { (h.seek)(h.user, ms, playing as i32) } }
    fn position(&mut self) -> u32 { host().map_or(0, |h| (h.position)(h.user)) }
    fn length(&mut self) -> u32 { self.length }
    fn finished(&mut self) -> bool { host().is_some_and(|h| (h.finished)(h.user) != 0) }
    fn volume(&mut self, v: u32) { if let Some(h) = host() { (h.volume)(h.user, v) } }
    fn level(&mut self) -> f32 { host().map_or(0.0, |h| (h.level)(h.user)).clamp(0.0, 1.0) }
    fn equalizer(&mut self, g: [i8; 10]) { if let Some(h) = host() { (h.equalizer)(h.user, g.as_ptr()) } }
    fn prepare(&mut self, path: &Path) {
        if let Some(h) = host() { (h.prepare)(h.user, cstr(&path.to_string_lossy()).as_ptr()) }
    }
}

fn measure(s: &str, size: i32, font: usize) -> i32 {
    match host() {
        Some(h) => (h.measure)(h.user, cstr(s).as_ptr(), size, font as i32),
        None => crate::app::text_width(s, size, font),
    }
}

fn decode(data: &[u8]) -> Option<Vec<u32>> {
    let h = host()?;
    let mut px = vec![0u32; COVER * COVER];
    ((h.decode)(h.user, data.as_ptr(), data.len(), px.as_mut_ptr()) == 1).then(|| px.iter().map(|p| p & 0x00FF_FFFF).collect())
}

pub struct Player {
    app: App,
    audio: HostAudio,
    file: PathBuf,
    frame: Vec<u8>,
    last_revision: u32,
    title: std::ffi::CString,
    artist: std::ffi::CString,
}

fn player<'a>(p: *mut Player) -> Option<&'a mut Player> {
    unsafe { p.as_mut() }
}

/// Создаёт плеер. dir — папка для библиотеки (Application Support). Колбэки задаются один раз.
#[no_mangle]
pub extern "C" fn mp_create(host: *const Host, dir: *const c_char) -> *mut Player {
    if host.is_null() || dir.is_null() {
        return std::ptr::null_mut();
    }
    let _ = HOST.set(unsafe { *host });
    let dir = PathBuf::from(unsafe { CStr::from_ptr(dir) }.to_string_lossy().into_owned());
    let _ = std::fs::create_dir_all(&dir);
    let file = dir.join("library.tsv");
    let mut app = App::new(decode);
    app.measure = measure;
    if let Ok(s) = std::fs::read_to_string(&file) {
        app.restore(&s);
    }
    let mut audio = HostAudio { length: 0 };
    audio.volume(app.volume);
    audio.equalizer(app.settings.eq);
    Box::into_raw(Box::new(Player {
        app, audio, file, frame: Vec::new(), last_revision: u32::MAX,
        title: Default::default(), artist: Default::default(),
    }))
}

#[no_mangle]
pub extern "C" fn mp_destroy(p: *mut Player) {
    if !p.is_null() {
        mp_save(p);
        drop(unsafe { Box::from_raw(p) });
    }
}

/// Записывает библиотеку на диск (вызывать при сворачивании приложения).
#[no_mangle]
pub extern "C" fn mp_save(p: *mut Player) {
    if let Some(p) = player(p) {
        if std::fs::write(&p.file, p.app.save()).is_ok() {
            p.app.dirty = false;
        }
    }
}

/// Один шаг времени. Возвращает паузу до следующего кадра в мс.
#[no_mangle]
pub extern "C" fn mp_tick(p: *mut Player, dt: f32) -> u32 {
    let Some(p) = player(p) else { return 100 };
    p.app.tick(dt.clamp(0.0, 0.25), &mut p.audio);
    p.app.frame_ms()
}

/// Нужно ли записать библиотеку.
#[no_mangle]
pub extern "C" fn mp_dirty(p: *mut Player) -> i32 {
    player(p).is_some_and(|p| p.app.dirty) as i32
}

/// Касание началось (кнопка или ползунок под пальцем).
#[no_mangle]
pub extern "C" fn mp_touch_down(p: *mut Player, x: i32, y: i32) {
    if let Some(p) = player(p) {
        p.app.mouse_move(x, y, &mut p.audio);
        p.app.mouse_down(x, y, &mut p.audio);
    }
}

#[no_mangle]
pub extern "C" fn mp_touch_move(p: *mut Player, x: i32, y: i32) {
    if let Some(p) = player(p) {
        p.app.mouse_move(x, y, &mut p.audio);
    }
}

#[no_mangle]
pub extern "C" fn mp_touch_up(p: *mut Player) {
    if let Some(p) = player(p) {
        p.app.mouse_up(&mut p.audio);
    }
}

/// Идёт ли сейчас перетаскивание ползунка (тогда свайп не прокручивает список).
#[no_mangle]
pub extern "C" fn mp_dragging(p: *mut Player) -> i32 {
    player(p).is_some_and(|p| p.app.is_dragging()) as i32
}

/// Ползунок ли под пальцем: его нужно тянуть сразу, а кнопки срабатывают при отпускании.
#[no_mangle]
pub extern "C" fn mp_slider_at(p: *mut Player, x: i32, y: i32) -> i32 {
    player(p).is_some_and(|p| p.app.slider_at(x, y)) as i32
}

/// Сторона картинки обложки в пикселях.
#[no_mangle]
pub extern "C" fn mp_cover_size() -> i32 {
    COVER as i32
}

/// Длина и позиция текущего трека в мс (для экрана блокировки).
#[no_mangle]
pub extern "C" fn mp_length(p: *mut Player) -> u32 {
    player(p).map_or(0, |p| p.audio.length)
}

#[no_mangle]
pub extern "C" fn mp_position(p: *mut Player) -> u32 {
    player(p).map_or(0, |p| p.app.pos)
}

/// Прокрутка списка на один шаг: 1 — вниз, 0 — вверх.
#[no_mangle]
pub extern "C" fn mp_wheel(p: *mut Player, down: i32) {
    if let Some(p) = player(p) {
        p.app.wheel(down != 0);
    }
}

/// Назад: закрывает окно или раздел.
#[no_mangle]
pub extern "C" fn mp_back(p: *mut Player) {
    if let Some(p) = player(p) {
        p.app.escape();
    }
}

#[no_mangle]
pub extern "C" fn mp_typing(p: *mut Player) -> i32 {
    player(p).is_some_and(|p| p.app.typing()) as i32
}

/// Символ с клавиатуры (название альбома): '\r' — готово, '\u{8}' — стереть.
#[no_mangle]
pub extern "C" fn mp_type(p: *mut Player, ch: u32) {
    if let (Some(p), Some(c)) = (player(p), char::from_u32(ch)) {
        p.app.type_char(c);
    }
}

/// Кнопки для экрана блокировки и наушников: 0 — пауза/играть, 1 — назад, 2 — вперёд.
#[no_mangle]
pub extern "C" fn mp_remote(p: *mut Player, what: i32) {
    if let Some(p) = player(p) {
        let b = [Button::Play, Button::Prev, Button::Next][what.clamp(0, 2) as usize];
        p.app.press(b, &mut p.audio);
    }
}

/// Добавляет файл или папку с музыкой.
#[no_mangle]
pub extern "C" fn mp_add(p: *mut Player, path: *const c_char) {
    if let (Some(p), false) = (player(p), path.is_null()) {
        p.app.add(Path::new(&*unsafe { CStr::from_ptr(path) }.to_string_lossy()));
    }
}

/// Добавляет трек из медиатеки iOS: номер, название, артист и (необязательно) путь будущей обложки.
#[no_mangle]
pub extern "C" fn mp_add_library(p: *mut Player, id: *const c_char, title: *const c_char, artist: *const c_char, cover: *const c_char) {
    let Some(p) = player(p) else { return };
    if id.is_null() || title.is_null() || artist.is_null() {
        return;
    }
    let s = |c: *const c_char| unsafe { CStr::from_ptr(c) }.to_string_lossy().into_owned();
    let cover = (!cover.is_null()).then(|| PathBuf::from(s(cover))).filter(|c| !c.as_os_str().is_empty());
    p.app.add_library(&s(id), &s(title), &s(artist), cover);
}

/// Играет ли плеер и есть ли трек.
#[no_mangle]
pub extern "C" fn mp_playing(p: *mut Player) -> i32 {
    player(p).is_some_and(|p| p.app.playing) as i32
}

/// Растёт при смене трека (по нему Swift обновляет экран блокировки).
#[no_mangle]
pub extern "C" fn mp_revision(p: *mut Player) -> u32 {
    player(p).map_or(0, |p| p.app.revision)
}

/// Название текущего трека; указатель действует до следующего вызова.
#[no_mangle]
pub extern "C" fn mp_title(p: *mut Player) -> *const c_char {
    let Some(p) = player(p) else { return std::ptr::null() };
    let (t, a) = p.app.now_playing().map(|(t, a, ..)| (t.to_string(), a.to_string())).unwrap_or_default();
    p.title = cstr(&t);
    p.artist = cstr(&a);
    p.title.as_ptr()
}

#[no_mangle]
pub extern "C" fn mp_artist(p: *mut Player) -> *const c_char {
    player(p).map_or(std::ptr::null(), |p| p.artist.as_ptr())
}

#[no_mangle]
pub extern "C" fn mp_font_count() -> i32 {
    FONTS.len() as i32
}

/// Кадр размером w x h точек в виде плоского списка команд (см. encode). Возвращает размер буфера;
/// сами байты — через mp_frame_data. Порядок команд — порядок рисования.
#[no_mangle]
pub extern "C" fn mp_frame(p: *mut Player, w: i32, h: i32) -> usize {
    let Some(p) = player(p) else { return 0 };
    let cmds = p.app.render(w, h);
    p.last_revision = p.app.revision;
    encode(&cmds, p.app.settings.font, &mut p.frame);
    p.frame.len()
}

#[no_mangle]
pub extern "C" fn mp_frame_data(p: *mut Player) -> *const u8 {
    player(p).map_or(std::ptr::null(), |p| p.frame.as_ptr())
}

/// Формат (все числа little-endian):
/// заголовок: u32 число команд, u32 номер шрифта.
/// 1 Rect:  i32 x, y, w, h; u32 цвет 0x00RRGGBB
/// 2 Text:  i32 x, y, size; u32 цвет; u8 rain; u32 длина; байты UTF-8
/// 3 Image: i32 x, y, size; затем size*size u32 (0x00RRGGBB, CLEAR = 0x01000000 — прозрачно)
pub fn encode(cmds: &[Cmd], font: usize, out: &mut Vec<u8>) {
    out.clear();
    out.extend_from_slice(&(cmds.len() as u32).to_le_bytes());
    out.extend_from_slice(&(font as u32).to_le_bytes());
    let i = |out: &mut Vec<u8>, v: i32| out.extend_from_slice(&v.to_le_bytes());
    let u = |out: &mut Vec<u8>, v: u32| out.extend_from_slice(&v.to_le_bytes());
    for c in cmds {
        match c {
            Cmd::Rect { x, y, w, h, color } => {
                out.push(1);
                for v in [*x, *y, *w, *h] { i(out, v) }
                u(out, *color);
            }
            Cmd::Text { x, y, size, color, rain, text } => {
                out.push(2);
                for v in [*x, *y, *size] { i(out, v) }
                u(out, *color);
                out.push(*rain as u8);
                u(out, text.len() as u32);
                out.extend_from_slice(text.as_bytes());
            }
            Cmd::Image { x, y, size, pixels } => {
                out.push(3);
                for v in [*x, *y, *size] { i(out, v) }
                // прозрачность передаётся старшим байтом, как ждёт CoreGraphics (premultiplied)
                for &p in pixels { u(out, if p == CLEAR { 0 } else { 0xFF00_0000 | p }) }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_roundtrip() {
        let cmds = vec![
            Cmd::Rect { x: 1, y: -2, w: 3, h: 4, color: 0x00AABBCC },
            Cmd::Text { x: 5, y: 6, size: 14, color: 0xFFFFFF, rain: true, text: "ма".into() },
            Cmd::Image { x: 0, y: 0, size: 2, pixels: vec![CLEAR, 0x123456, 0, 0xFFFFFF] },
        ];
        let mut b = Vec::new();
        encode(&cmds, 2, &mut b);
        assert_eq!(u32::from_le_bytes(b[0..4].try_into().unwrap()), 3);
        assert_eq!(u32::from_le_bytes(b[4..8].try_into().unwrap()), 2);
        assert_eq!(b[8], 1);
        assert_eq!(i32::from_le_bytes(b[13..17].try_into().unwrap()), -2);
        // Rect 21 байт, Text 1+12+4+1+4+4, Image 1+12+16
        assert_eq!(b.len(), 8 + 21 + 26 + 29);
        let img = &b[8 + 21 + 26 + 13..];
        assert_eq!(u32::from_le_bytes(img[0..4].try_into().unwrap()), 0);
        assert_eq!(u32::from_le_bytes(img[4..8].try_into().unwrap()), 0xFF123456);
    }

    extern "C" fn t_load(_: *mut c_void, _: *const c_char) -> i64 { 200_000 }
    extern "C" fn t_unit(_: *mut c_void) {}
    extern "C" fn t_seek(_: *mut c_void, _: u32, _: i32) {}
    extern "C" fn t_pos(_: *mut c_void) -> u32 { 5_000 }
    extern "C" fn t_fin(_: *mut c_void) -> i32 { 0 }
    extern "C" fn t_vol(_: *mut c_void, _: u32) {}
    extern "C" fn t_level(_: *mut c_void) -> f32 { 0.5 }
    extern "C" fn t_eq(_: *mut c_void, _: *const i8) {}
    extern "C" fn t_prepare(_: *mut c_void, _: *const c_char) {}
    extern "C" fn t_measure(_: *mut c_void, s: *const c_char, size: i32, _: i32) -> i32 {
        (unsafe { CStr::from_ptr(s) }.to_string_lossy().chars().count() as i32) * size * 6 / 10
    }
    extern "C" fn t_decode(_: *mut c_void, _: *const u8, _: usize, _: *mut u32) -> i32 { 0 }

    #[test]
    fn whole_interface_works_through_c_calls() {
        let host = Host {
            user: std::ptr::null_mut(), load: t_load, play: t_unit, pause: t_unit, seek: t_seek, position: t_pos,
            finished: t_fin, volume: t_vol, level: t_level, equalizer: t_eq, prepare: t_prepare, measure: t_measure, decode: t_decode,
        };
        let dir = std::env::temp_dir().join(format!("mp_ios_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let song = dir.join("a.mp3");
        std::fs::write(&song, b"-").unwrap();
        let (d, s) = (cstr(&dir.to_string_lossy()), cstr(&song.to_string_lossy()));
        let p = mp_create(&host, d.as_ptr());
        assert!(!p.is_null());
        mp_add(p, s.as_ptr());
        let (i, t, ar) = (cstr("123"), cstr("Песня"), cstr("Артист"));
        mp_add_library(p, i.as_ptr(), t.as_ptr(), ar.as_ptr(), std::ptr::null());
        mp_add_library(p, i.as_ptr(), t.as_ptr(), ar.as_ptr(), std::ptr::null());
        mp_remote(p, 0);
        for _ in 0..5 {
            assert!(mp_tick(p, 0.03) > 0);
        }
        let n = mp_frame(p, 430, 860);
        assert!(n > 1000 && !mp_frame_data(p).is_null());
        // нажатие на верхнюю кнопку «БИБЛИОТЕКА» и на «ДОБАВИТЬ МУЗЫКУ»
        mp_touch_down(p, 100, 22);
        mp_touch_up(p);
        for _ in 0..40 {
            mp_tick(p, 0.03);
            mp_frame(p, 430, 860);
        }
        for x in (400..430).step_by(10) {
            mp_touch_down(p, x, 80);
            mp_touch_up(p);
        }
        mp_save(p);
        let saved = std::fs::read_to_string(dir.join("library.tsv")).unwrap();
        assert!(saved.contains("a.mp3") && saved.matches("ipod:123").count() == 1, "{saved}");
        // после перезапуска трек из медиатеки возвращается с названием и артистом
        let again = mp_create(&host, d.as_ptr());
        mp_remote(again, 0);
        let tracks = player(again).unwrap().app.tracks.iter().map(|t| (t.title.clone(), t.artist.clone())).collect::<Vec<_>>();
        assert!(tracks.contains(&("Песня".to_string(), "Артист".to_string())), "{tracks:?}");
        mp_destroy(p);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
