//! Состояние и логика плеера. Отрисовка — в ui.rs.
use crate::art;
use crate::dsp;
use crate::tags::{self, Tags};
use std::path::{Path, PathBuf};

pub const VERSION: &str = "0.9.7";
pub const STAGE: &str = "АЛЬФА";

pub trait Audio {
    fn load(&mut self, path: &Path) -> bool;
    fn play(&mut self);
    fn pause(&mut self);
    fn seek(&mut self, ms: u32, playing: bool);
    fn position(&mut self) -> u32;
    fn length(&mut self) -> u32;
    fn finished(&mut self) -> bool;
    fn volume(&mut self, v: u32);
    /// Громкость того, что звучит прямо сейчас, 0..1.
    fn level(&mut self) -> f32;
    fn equalizer(&mut self, gains: [i8; 10]);
    /// Вызывается перед показом обложки трека (на iOS здесь готовится картинка из медиатеки).
    fn prepare(&mut self, _path: &Path) {}
}

/// Декодер картинки в квадрат COVER x COVER (0x00RRGGBB).
pub type Decoder = fn(&[u8]) -> Option<Vec<u32>>;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Repeat { Off, Queue, One }

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum View { Player, Library, Settings }

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tab { Animation, Look, About }

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Popup { None, Eq }

#[cfg(target_os = "ios")]
pub const FONTS: [(&str, &str); 4] = [("Menlo", "Menlo"), ("Courier", "Courier"), ("Courier New", "Courier New"), ("Системный", "System")];
#[cfg(not(target_os = "ios"))]
pub const FONTS: [(&str, &str); 4] = [
    ("Windows Command Prompt", "Consolas"),
    ("Lucida Console", "Lucida Console"),
    ("Courier New", "Courier New"),
    ("Segoe UI", "Segoe UI"),
];
pub const COVER_MODES: [&str; 2] = ["3D ПЛАСТИНА", "ИЗ СИМВОЛОВ"];
/// Самое длинное название альбома.
const NAME_LIMIT: usize = 32;
pub const SMOOTH: [&str; 3] = ["РЕЗКАЯ", "ОБЫЧНАЯ", "ПЛАВНАЯ"];
pub const TOGGLES: [&str; 4] = ["ДОЖДЬ ИЗ СИМВОЛОВ", "ВРАЩЕНИЕ ОБЛОЖКИ", "РАСПАД ПРИ СМЕНЕ ТРЕКА", "АНИМАЦИЯ НА ПАУЗЕ"];

#[derive(Clone, PartialEq, Debug)]
pub struct Settings {
    pub animations: bool,
    pub toggles: [bool; 4],
    pub smooth: usize,
    pub font: usize,
    pub cover: usize,
    /// цветные обложки вместо чёрно-белых
    pub color: bool,
    pub eq: [i8; 10],
}

impl Default for Settings {
    fn default() -> Self {
        Settings { animations: true, toggles: [true; 4], smooth: 1, font: 0, cover: 0, color: false, eq: [0; 10] }
    }
}

#[derive(Clone, Copy)]
pub enum Anim { Rain, Spin, Morph, Idle }

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Button {
    Prev, Play, Next, Repeat, Shuffle, Queue, Eq,
    Show(View), SettingsTab(Tab), Select(usize), Enqueue(usize), Move(usize, isize), Remove(usize),
    Album(Option<usize>), NewAlbum, RenameAlbum, DeleteAlbum, PlayAlbum(Option<usize>), PickTracks, AlbumToggle(usize, usize), InputOk, InputCancel,
    Animations, Toggle(usize), Smooth(usize), Font(usize), Cover(usize), Color(bool), Preset(usize),
    /// фон всплывающей панели: гасит клики
    Nothing,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Action { None }

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Slider { Seek, Volume, Band(usize) }

#[derive(Clone, Copy)]
pub(crate) enum Hit { Button(Button), Slider(Slider) }

pub struct Track {
    pub path: PathBuf,
    pub title: String,
    pub artist: String,
    /// 1 — лайк, -1 — дизлайк
    pub rating: i8,
    pub own_cover: Option<PathBuf>,
}

/// Альбом пользователя: номера треков библиотеки в порядке добавления.
#[derive(Clone, PartialEq, Debug)]
pub struct Album {
    pub name: String,
    pub tracks: Vec<usize>,
}

/// Поле ввода названия альбома.
pub(crate) struct Input {
    /// None — новый альбом, Some — переименование
    pub target: Option<usize>,
    pub text: String,
}

pub struct App {
    pub tracks: Vec<Track>,
    /// порядок воспроизведения: номера в библиотеке
    pub queue: Vec<usize>,
    before_shuffle: Vec<usize>,
    pub shuffle: bool,
    pub current: Option<usize>,
    pub playing: bool,
    pub repeat: Repeat,
    pub view: View,
    pub tab: Tab,
    pub popup: Popup,
    pub queue_open: bool,
    pub volume: u32,
    pub settings: Settings,
    pub albums: Vec<Album>,
    /// открытый в библиотеке альбом; None — вся музыка
    pub album: Option<usize>,
    pub(crate) input: Option<Input>,
    /// в открытом альбоме выбираются треки
    pub(crate) picking: bool,
    pub(crate) confirm_delete: bool,
    pub dirty: bool,
    /// растёт при каждой смене трека или обложки (по нему обновляется экран блокировки)
    pub revision: u32,
    pub measure: fn(&str, i32, usize) -> i32,
    pub(crate) status: String,
    pub(crate) status_time: f32,
    /// картинка на модели; без своей обложки здесь узор
    pub(crate) cover: Vec<u32>,
    pub(crate) has_cover: bool,
    pub(crate) old_cover: Vec<u32>,
    pub(crate) old_has_cover: bool,
    pub(crate) angle: f32,
    pub(crate) trans: Option<f32>,
    pub(crate) time: f32,
    pub(crate) pos: u32,
    pub(crate) len: u32,
    pub(crate) level: f32,
    pub(crate) dock: f32,
    pub(crate) queue_anim: f32,
    pub(crate) mouse: (i32, i32),
    pub(crate) drag: Option<(Slider, i32, i32, i32, i32)>,
    pub(crate) volume_open: bool,
    pub(crate) scroll: usize,
    pub(crate) hits: Vec<(i32, i32, i32, i32, Hit)>,
    pub(crate) seed: u64,
    decoder: Decoder,
}

/// Трек из медиатеки iOS хранится как «ipod:<номер>\u{1f}название\u{1f}артист», настоящего файла у него нет.
pub const LIBRARY: &str = "ipod:";

pub fn library_tags(p: &Path) -> Option<Tags> {
    let s = p.to_str()?.strip_prefix(LIBRARY)?;
    let mut it = s.split('\u{1f}').skip(1);
    Some(Tags { title: it.next().unwrap_or("").to_string(), artist: it.next().unwrap_or("").to_string(), ..Default::default() })
}

pub fn is_audio(p: &Path) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| ["mp3", "wav", "wma", "m4a", "aac", "flac", "mp4"].iter().any(|x| e.eq_ignore_ascii_case(x)))
}

pub fn clip(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        s.chars().take(n.saturating_sub(1)).chain(['…']).collect()
    }
}

fn numbers(list: &str, map: &[Option<usize>]) -> Vec<usize> {
    list.split(',').filter_map(|i| map.get(i.parse::<usize>().ok()?).copied().flatten()).collect()
}

pub fn text_width(s: &str, size: i32, _font: usize) -> i32 {
    (s.chars().count() as f32 * size as f32 * 0.55).ceil() as i32
}

impl App {
    pub fn new(decoder: Decoder) -> Self {
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1);
        App {
            tracks: Vec::new(), queue: Vec::new(), before_shuffle: Vec::new(), shuffle: false,
            current: None, playing: false, repeat: Repeat::Off, view: View::Player, tab: Tab::Animation,
            popup: Popup::None, queue_open: false, volume: 80, settings: Settings::default(),
            albums: Vec::new(), album: None, input: None, picking: false, confirm_delete: false,
            dirty: false, revision: 0, measure: text_width, status: String::new(), status_time: 0.0,
            cover: art::procedural(1), has_cover: false, old_cover: art::procedural(1), old_has_cover: false,
            angle: 0.45, trans: None, time: 0.0, pos: 0, len: 0, level: 0.0, dock: 0.0, queue_anim: 0.0,
            mouse: (-1, -1), drag: None,
            volume_open: false, scroll: 0, hits: Vec::new(), seed, decoder,
        }
    }

    pub fn animated(&self, a: Anim) -> bool {
        self.settings.animations && self.settings.toggles[a as usize]
    }

    /// Пауза между кадрами в миллисекундах.
    pub fn frame_ms(&self) -> u32 {
        if !self.settings.animations {
            return 100;
        }
        [50, 33, 16][self.settings.smooth.min(2)]
    }

    /// Множитель длительности переходов.
    pub(crate) fn pace(&self) -> f32 {
        [0.6, 1.0, 1.7][self.settings.smooth.min(2)]
    }

    pub fn say(&mut self, s: impl Into<String>) {
        self.status = s.into();
        self.status_time = 6.0;
    }

    /// Название, артист, картинка на модели и есть ли у трека своя обложка.
    pub fn now_playing(&self) -> Option<(&str, &str, &[u32], bool)> {
        let t = self.tracks.get(self.current?)?;
        Some((&t.title, &t.artist, &self.cover, self.has_cover))
    }

    pub fn add(&mut self, path: &Path) {
        self.add_depth(path, 0);
    }

    fn add_depth(&mut self, path: &Path, depth: u32) {
        if path.is_dir() {
            if depth > 8 {
                return;
            }
            let mut items: Vec<PathBuf> = std::fs::read_dir(path).into_iter().flatten().flatten().map(|e| e.path()).collect();
            items.sort();
            for p in items {
                self.add_depth(&p, depth + 1);
            }
        } else if is_audio(path) {
            let i = match self.tracks.iter().position(|t| t.path == path) {
                Some(i) => i,
                None => {
                    let t = tags::read(path);
                    self.push(path.to_path_buf(), t, 0);
                    self.tracks.len() - 1
                }
            };
            // музыка, добавленная из открытого альбома, сразу попадает в него
            if self.view == View::Library {
                if let Some(a) = self.album.and_then(|a| self.albums.get_mut(a)) {
                    if !a.tracks.contains(&i) {
                        a.tracks.push(i);
                        self.dirty = true;
                    }
                }
            }
        } else if depth == 0 {
            self.say("ЭТОТ ФОРМАТ НЕ ПОДДЕРЖИВАЕТСЯ");
        }
    }

    /// Трек из медиатеки iOS (скачанная музыка приложения «Музыка»). key — «ipod:<номер>».
    pub fn add_library(&mut self, id: &str, title: &str, artist: &str, cover: Option<PathBuf>) {
        let clean = |s: &str| s.replace(['\t', '\n', '\r', '\u{1f}'], " ");
        let path = PathBuf::from(format!("{LIBRARY}{id}\u{1f}{}\u{1f}{}", clean(title), clean(artist)));
        let known = self.tracks.iter().position(|t| t.path.to_str().and_then(|s| s.strip_prefix(LIBRARY)).is_some_and(|s| s.split('\u{1f}').next() == Some(id)));
        match known {
            Some(i) => {
                if self.tracks[i].own_cover.is_none() && cover.is_some() {
                    self.tracks[i].own_cover = cover;
                }
            }
            None => {
                let t = Tags { title: if title.is_empty() { "Без названия".into() } else { clean(title) }, artist: clean(artist), ..Default::default() };
                self.push(path, t, 0);
                if let Some(last) = self.tracks.last_mut() {
                    last.own_cover = cover;
                }
            }
        }
    }

    pub fn push(&mut self, path: PathBuf, t: Tags, rating: i8) {
        self.queue.push(self.tracks.len());
        if self.shuffle {
            self.before_shuffle.push(self.tracks.len());
        }
        self.tracks.push(Track { path, title: t.title, artist: t.artist, rating, own_cover: None });
        self.dirty = true;
    }

    pub fn save(&self) -> String {
        let s = &self.settings;
        let list = |v: &[i8]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(",");
        let flags: Vec<i8> = s.toggles.iter().map(|&b| b as i8).collect();
        let mut out = format!("volume\t{}\nset\tanimations\t{}\nset\ttoggles\t{}\nset\tsmooth\t{}\nset\tfont\t{}\nset\tstyle\t{}\nset\tcolor\t{}\nset\teq\t{}\n",
            self.volume, s.animations as u8, list(&flags), s.smooth, s.font, s.cover, s.color as u8, list(&s.eq));
        let opt = |p: &Option<PathBuf>| p.as_ref().map(|p| p.display().to_string()).unwrap_or_default();
        for t in &self.tracks {
            out += &format!("track\t{}\t{}\t{}\n", t.rating, t.path.display(), opt(&t.own_cover));
        }
        let join = |v: &[usize]| v.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(",");
        for a in &self.albums {
            out += &format!("album\t{}\t{}\n", a.name, join(&a.tracks));
        }
        let order = if self.shuffle { &self.before_shuffle } else { &self.queue };
        let q: Vec<String> = order.iter().filter(|i| self.queue.contains(i)).map(|i| i.to_string()).collect();
        out += &format!("queue\t{}\n", q.join(","));
        out
    }

    pub fn restore(&mut self, data: &str) {
        // номера в файле -> номера после пропуска удалённых с диска треков
        let mut map = Vec::new();
        for line in data.lines() {
            let p: Vec<&str> = line.split('\t').collect();
            match p[..] {
                ["volume", v] => self.volume = v.parse().unwrap_or(80).min(100),
                ["set", key, v] => self.restore_setting(key, v),
                ["track", rating, path, ref rest @ ..] => {
                    let path = PathBuf::from(path);
                    let library = library_tags(&path);
                    if library.is_none() && !path.is_file() {
                        map.push(None);
                        continue;
                    }
                    map.push(Some(self.tracks.len()));
                    let t = library.unwrap_or_else(|| tags::read(&path));
                    let _ = rating; // оценки (лайк и дизлайк) убраны, старые значения не читаются
                    self.push(path, t, 0);
                    // лишние поля старых версий не читаются
                    if let Some(t) = self.tracks.last_mut() {
                        t.own_cover = rest.first().filter(|s| !s.is_empty()).map(PathBuf::from);
                    }
                }
                ["album", name, list] => {
                    self.albums.push(Album { name: name.to_string(), tracks: numbers(list, &map) });
                }
                ["queue", q] => {
                    self.queue = numbers(q, &map);
                }
                _ => {}
            }
        }
        self.dirty = false;
    }

    fn restore_setting(&mut self, key: &str, v: &str) {
        let n: usize = v.parse().unwrap_or(0);
        let list: Vec<i8> = v.split(',').filter_map(|x| x.parse().ok()).collect();
        let s = &mut self.settings;
        match key {
            "animations" => s.animations = n == 1,
            "toggles" => s.toggles.iter_mut().zip(list).for_each(|(a, b)| *a = b == 1),
            "smooth" => s.smooth = n.min(2),
            "font" => s.font = n.min(FONTS.len() - 1),
            "style" => s.cover = n.min(COVER_MODES.len() - 1),
            // в прошлой версии вариантов было три, символы шли последними
            "cover" => s.cover = (n == 2) as usize,
            "color" => s.color = n == 1,
            "eq" => s.eq.iter_mut().zip(list).for_each(|(a, b)| *a = b.clamp(-dsp::LIMIT, dsp::LIMIT)),
            _ => {}
        }
    }

    fn load_art(&self, i: usize) -> Option<Vec<u32>> {
        let t = &self.tracks[i];
        let small = |p: &PathBuf| std::fs::metadata(p).ok().filter(|m| m.len() < 20_000_000).and_then(|_| std::fs::read(p).ok());
        let own = t.own_cover.as_ref().and_then(small);
        (self.decoder)(&own.or_else(|| tags::read_full(&t.path).cover)?)
    }

    fn show_art(&mut self, i: usize) {
        let cover = self.load_art(i);
        let has = cover.is_some();
        let path = self.tracks[i].path.to_string_lossy().into_owned();
        let cover = cover.unwrap_or_else(|| art::procedural(path.bytes().fold(0, |h, b| art::hash(h ^ b as u64))));
        self.old_cover = std::mem::replace(&mut self.cover, cover);
        self.old_has_cover = std::mem::replace(&mut self.has_cover, has);
        self.trans = self.animated(Anim::Morph).then_some(0.0);
        self.revision += 1;
    }

    pub fn select(&mut self, i: usize, a: &mut dyn Audio) {
        if i >= self.tracks.len() {
            return;
        }
        if !self.queue.contains(&i) {
            let at = self.current.and_then(|c| self.queue.iter().position(|&x| x == c)).map_or(self.queue.len(), |p| p + 1);
            self.queue.insert(at, i);
        }
        self.current = Some(i);
        self.pos = 0;
        let key = self.tracks[i].path.clone();
        a.prepare(&key);
        self.show_art(i);
        let path = self.tracks[i].path.clone();
        if a.load(&path) {
            a.volume(self.volume);
            a.equalizer(self.settings.eq);
            a.play();
            self.len = a.length();
            self.playing = true;
            self.status.clear();
        } else {
            self.len = 0;
            self.playing = false;
            let ext = path.extension().map(|e| e.to_string_lossy().to_uppercase()).unwrap_or_default();
            self.say(if library_tags(&path).is_some() {
                "ТРЕК ЗАЩИЩЁН ИЛИ НЕ СКАЧАН (APPLE MUSIC)".to_string()
            } else if path.is_file() {
                format!("НЕ УДАЛОСЬ ОТКРЫТЬ ФАЙЛ {ext}")
            } else {
                "ФАЙЛ ПЕРЕМЕЩЁН ИЛИ УДАЛЁН".into()
            });
        }
    }

    /// Следующий (1) или предыдущий (-1) трек очереди. Дизлайки пропускаются.
    pub fn neighbour(&self, dir: isize, wrap: bool) -> Option<usize> {
        let n = self.queue.len() as isize;
        if n == 0 {
            return None;
        }
        let start = match self.current.and_then(|c| self.queue.iter().position(|&x| x == c)) {
            Some(p) => p as isize,
            None => if dir > 0 { -1 } else { n },
        };
        for step in 1..=n {
            let mut p = start + dir * step;
            if p < 0 || p >= n {
                if !(wrap || self.repeat == Repeat::Queue) {
                    return None;
                }
                p = p.rem_euclid(n);
            }
            let i = self.queue[p as usize];
            if self.tracks[i].rating >= 0 {
                return Some(i);
            }
        }
        None
    }

    /// Что заиграет само после текущего.
    pub fn upcoming(&self) -> Option<usize> {
        if self.repeat == Repeat::One { self.current } else { self.neighbour(1, false) }
    }

    fn skip(&mut self, dir: isize, a: &mut dyn Audio) {
        if let Some(i) = self.neighbour(dir, true) {
            self.select(i, a);
        }
    }

    fn finish(&mut self, a: &mut dyn Audio) {
        match self.upcoming() {
            Some(i) if Some(i) == self.current => a.seek(0, true),
            Some(i) => self.select(i, a),
            None => {
                self.playing = false;
                a.seek(0, false);
            }
        }
    }

    fn toggle_shuffle(&mut self) {
        self.shuffle = !self.shuffle;
        if self.shuffle {
            self.before_shuffle = self.queue.clone();
            for i in (1..self.queue.len()).rev() {
                self.seed = art::hash(self.seed);
                self.queue.swap(i, (self.seed % (i as u64 + 1)) as usize);
            }
            // играющий трек встаёт первым
            if let Some(p) = self.current.and_then(|c| self.queue.iter().position(|&x| x == c)) {
                self.queue.swap(0, p);
            }
        } else {
            let mut order: Vec<usize> = self.before_shuffle.iter().copied().filter(|i| self.queue.contains(i)).collect();
            order.extend(self.queue.iter().copied().filter(|i| !self.before_shuffle.contains(i)));
            self.queue = order;
        }
        self.dirty = true;
    }

    #[doc(hidden)]
    pub fn angle_for_preview(&mut self, a: f32) {
        self.angle = a;
    }

    pub fn set_view(&mut self, v: View) {
        if v == self.view {
            return;
        }
        self.view = v;
        self.scroll = 0;
        self.popup = Popup::None;
        self.queue_open = false;
        self.close_album_tools();
    }

    fn close_album_tools(&mut self) {
        self.input = None;
        self.picking = false;
        self.confirm_delete = false;
    }

    /// Идёт ввод названия: клавиши достаются полю, а не плееру.
    pub fn typing(&self) -> bool {
        self.input.is_some()
    }

    /// Символ с клавиатуры; сюда же приходят Backspace, Enter и Esc.
    pub fn type_char(&mut self, ch: char) {
        let Some(i) = self.input.as_mut() else { return };
        match ch {
            '\u{8}' => { i.text.pop(); }
            '\r' | '\n' => self.confirm_input(),
            '\u{1b}' => self.input = None,
            c if !c.is_control() && i.text.chars().count() < NAME_LIMIT => i.text.push(c),
            _ => {}
        }
    }

    fn confirm_input(&mut self) {
        let Some(i) = self.input.as_ref() else { return };
        let name = i.text.trim().to_string();
        if name.is_empty() {
            self.say("ВВЕДИ НАЗВАНИЕ АЛЬБОМА");
            return;
        }
        match i.target {
            Some(n) => if let Some(a) = self.albums.get_mut(n) { a.name = name; },
            None => {
                self.albums.push(Album { name, tracks: Vec::new() });
                self.album = Some(self.albums.len() - 1);
                // в новом альбоме сразу выбираются треки
                self.picking = !self.tracks.is_empty();
                self.scroll = 0;
            }
        }
        self.input = None;
        self.dirty = true;
    }

    /// Очередь заменяется альбомом; играть с указанного трека или с начала.
    fn play_album(&mut self, from: Option<usize>, a: &mut dyn Audio) {
        let Some(list) = self.album.and_then(|n| self.albums.get(n)).map(|x| x.tracks.clone()) else { return };
        let first = from.or_else(|| list.iter().copied().find(|&i| self.tracks[i].rating >= 0));
        let Some(first) = first else {
            self.say("В АЛЬБОМЕ НЕЧЕГО ИГРАТЬ");
            return;
        };
        let shuffle = self.shuffle;
        self.shuffle = false;
        self.queue = list;
        self.current = Some(first);
        if shuffle {
            self.toggle_shuffle();
        }
        self.select(first, a);
        self.dirty = true;
    }

    pub fn escape(&mut self) {
        if self.input.is_some() || self.picking || self.confirm_delete {
            self.close_album_tools();
        } else if self.popup != Popup::None {
            self.popup = Popup::None;
        } else if self.queue_open {
            self.queue_open = false;
        } else {
            self.set_view(View::Player);
        }
    }

    pub fn press(&mut self, b: Button, a: &mut dyn Audio) -> Action {
        match b {
            Button::Prev => self.skip(-1, a),
            Button::Next => self.skip(1, a),
            Button::Play => match self.current {
                None => self.skip(1, a),
                Some(_) if self.playing => { a.pause(); self.playing = false; }
                Some(_) if self.len > 0 => { a.play(); self.playing = true; }
                Some(i) => self.select(i, a),
            },
            Button::Repeat => self.repeat = match self.repeat {
                Repeat::Off => Repeat::Queue,
                Repeat::Queue => Repeat::One,
                Repeat::One => Repeat::Off,
            },
            Button::Shuffle => self.toggle_shuffle(),
            Button::Queue => {
                let open = !self.queue_open;
                self.set_view(View::Player);
                self.queue_open = open;
                self.popup = Popup::None;
                self.scroll = 0;
            }
            Button::Eq => self.popup = if self.popup == Popup::Eq { Popup::None } else { Popup::Eq },
            Button::Show(v) => self.set_view(if self.view == v { View::Player } else { v }),
            Button::SettingsTab(t) => if t != self.tab {
                // та же волна, что и между разделами
                self.set_view(View::Player);
                self.tab = t;
                self.view = View::Settings;
            },
            Button::Select(i) => self.select(i, a),
            Button::Enqueue(i) => {
                if i < self.tracks.len() && !self.queue.contains(&i) {
                    self.queue.push(i);
                    self.dirty = true;
                    self.say("ДОБАВЛЕНО В ОЧЕРЕДЬ");
                }
            }
            Button::Move(p, d) => {
                let q = p as isize + d;
                if p < self.queue.len() && q >= 0 && (q as usize) < self.queue.len() {
                    self.queue.swap(p, q as usize);
                    self.dirty = true;
                }
            }
            Button::Remove(p) => if p < self.queue.len() {
                self.queue.remove(p);
                self.dirty = true;
            },
            Button::Album(n) => {
                self.close_album_tools();
                self.album = n.filter(|&n| n < self.albums.len());
                self.scroll = 0;
            }
            Button::NewAlbum => {
                self.close_album_tools();
                self.input = Some(Input { target: None, text: String::new() });
            }
            Button::RenameAlbum => if let Some((n, x)) = self.album.and_then(|n| Some((n, self.albums.get(n)?))) {
                let text = x.name.clone();
                self.close_album_tools();
                self.input = Some(Input { target: Some(n), text });
            },
            Button::DeleteAlbum => if let Some(n) = self.album.filter(|&n| n < self.albums.len()) {
                // второе нажатие подтверждает; сами треки остаются в библиотеке
                if self.confirm_delete {
                    self.albums.remove(n);
                    self.album = None;
                    self.close_album_tools();
                    self.dirty = true;
                } else {
                    self.confirm_delete = true;
                }
            },
            Button::PlayAlbum(from) => self.play_album(from, a),
            Button::PickTracks => {
                self.picking = !self.picking;
                self.confirm_delete = false;
                self.scroll = 0;
            }
            Button::AlbumToggle(n, i) => if i < self.tracks.len() {
                if let Some(x) = self.albums.get_mut(n) {
                    match x.tracks.iter().position(|&t| t == i) {
                        Some(p) => { x.tracks.remove(p); }
                        None => x.tracks.push(i),
                    }
                    self.dirty = true;
                }
            },
            Button::InputOk => self.confirm_input(),
            Button::InputCancel => self.input = None,
            Button::Animations => { self.settings.animations ^= true; self.trans = None; self.dirty = true; }
            Button::Toggle(i) => if let Some(t) = self.settings.toggles.get_mut(i) { *t ^= true; self.dirty = true; },
            Button::Smooth(i) => { self.settings.smooth = i.min(2); self.dirty = true; }
            Button::Font(i) => { self.settings.font = i.min(FONTS.len() - 1); self.dirty = true; }
            Button::Cover(i) => { self.settings.cover = i.min(COVER_MODES.len() - 1); self.dirty = true; }
            Button::Color(v) => { self.settings.color = v; self.dirty = true; }
            Button::Preset(i) => if let Some(p) = dsp::PRESETS.get(i) {
                self.settings.eq = p.1;
                a.equalizer(p.1);
                self.dirty = true;
            },
            Button::Nothing => {}
        }
        Action::None
    }

    /// Своя обложка трека; None — вернуть как было.
    pub fn customize(&mut self, i: usize, cover: Option<PathBuf>) {
        let Some(t) = self.tracks.get_mut(i) else { return };
        t.own_cover = cover;
        self.dirty = true;
        if self.current == Some(i) {
            self.show_art(i);
        }
    }

    pub fn mouse_down(&mut self, x: i32, y: i32, a: &mut dyn Audio) -> Action {
        self.mouse = (x, y);
        // верхние элементы нарисованы последними
        let hit = self.hits.iter().rev().find(|h| x >= h.0 && x < h.0 + h.2 && y >= h.1 && y < h.1 + h.3).copied();
        match hit {
            Some((.., Hit::Button(b))) => return self.press(b, a),
            Some((hx, hy, w, h, Hit::Slider(s))) => {
                self.drag = Some((s, hx, hy, w, h));
                self.slide(a, false);
            }
            None => self.popup = Popup::None,
        }
        Action::None
    }

    pub fn mouse_move(&mut self, x: i32, y: i32, a: &mut dyn Audio) {
        self.mouse = (x, y);
        if self.drag.is_some() {
            self.slide(a, false);
        }
    }

    pub fn mouse_up(&mut self, a: &mut dyn Audio) {
        if self.drag.is_some() {
            self.slide(a, true);
            self.drag = None;
        }
    }

    fn slide(&mut self, a: &mut dyn Audio, release: bool) {
        let Some((s, x, y, w, h)) = self.drag else { return };
        let across = ((self.mouse.0 - x) as f32 / w.max(1) as f32).clamp(0.0, 1.0);
        let up = (1.0 - (self.mouse.1 - y) as f32 / h.max(1) as f32).clamp(0.0, 1.0);
        match s {
            Slider::Seek if self.len > 0 => {
                self.pos = (across * self.len as f32) as u32;
                // перемотка один раз, когда кнопку отпустили
                if release {
                    a.seek(self.pos.min(self.len.saturating_sub(200)), self.playing);
                }
            }
            Slider::Volume => {
                self.volume = (up * 100.0).round() as u32;
                a.volume(self.volume);
                self.dirty = true;
            }
            Slider::Band(i) => {
                let g = ((up * 2.0 - 1.0) * dsp::LIMIT as f32).round() as i8;
                if self.settings.eq.get(i).is_some_and(|&old| old != g) {
                    self.settings.eq[i] = g;
                    a.equalizer(self.settings.eq);
                    self.dirty = true;
                }
            }
            _ => {}
        }
    }

    /// Под точкой (x, y) ползунок, а не кнопка.
    pub fn slider_at(&self, x: i32, y: i32) -> bool {
        let hit = self.hits.iter().rev().find(|h| x >= h.0 && x < h.0 + h.2 && y >= h.1 && y < h.1 + h.3);
        matches!(hit, Some((.., Hit::Slider(_))))
    }

    /// Сейчас тянут ползунок.
    pub fn is_dragging(&self) -> bool {
        self.drag.is_some()
    }

    pub fn wheel(&mut self, down: bool) {
        self.scroll = if down { self.scroll + 3 } else { self.scroll.saturating_sub(3) };
    }

    pub fn change_volume(&mut self, delta: i32, a: &mut dyn Audio) {
        self.volume = (self.volume as i32 + delta).clamp(0, 100) as u32;
        a.volume(self.volume);
        self.dirty = true;
    }

    pub fn tick(&mut self, dt: f32, a: &mut dyn Audio) {
        self.time += dt;
        self.status_time = (self.status_time - dt).max(0.0);
        if self.status_time == 0.0 {
            self.status.clear();
        }
        let pace = self.pace();
        let smooth = self.settings.animations;
        let approach = |v: &mut f32, on: bool| {
            let step = if smooth { dt / (0.32 * pace) } else { 1.0 };
            *v = if on { (*v + step).min(1.0) } else { (*v - step).max(0.0) };
        };
        approach(&mut self.dock, self.view != View::Player);
        approach(&mut self.queue_anim, self.queue_open);
        if let Some(t) = self.trans {
            let t = t + dt / pace;
            self.trans = (t < crate::ui::OUT + crate::ui::IN).then_some(t);
        }
        let mut level = 0.0;
        if self.playing {
            if self.animated(Anim::Spin) {
                self.angle = (self.angle + dt * 0.95) % std::f32::consts::TAU;
            }
            if !matches!(self.drag, Some((Slider::Seek, ..))) {
                self.pos = a.position();
            }
            level = a.level();
            if a.finished() {
                self.finish(a);
            }
        }
        // уровень падает плавно, чтобы ползунок не дёргался
        self.level = level.max(self.level - dt * 2.5);
    }

}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Fake { done: bool, seeks: u32, eq: [i8; 10] }
    impl Audio for Fake {
        fn load(&mut self, _: &Path) -> bool { true }
        fn play(&mut self) {}
        fn pause(&mut self) {}
        fn seek(&mut self, _: u32, _: bool) { self.seeks += 1; self.done = false; }
        fn position(&mut self) -> u32 { 0 }
        fn length(&mut self) -> u32 { 100_000 }
        fn finished(&mut self) -> bool { self.done }
        fn volume(&mut self, _: u32) {}
        fn level(&mut self) -> f32 { 0.5 }
        fn equalizer(&mut self, g: [i8; 10]) { self.eq = g; }
    }

    fn app() -> App {
        let mut a = App::new(|_| None);
        for n in ["a", "b", "c"] {
            a.push(format!("{n}.mp3").into(), Tags { title: n.into(), ..Default::default() }, 0);
        }
        a
    }

    #[test]
    fn queue_end_and_repeat() {
        let (mut a, mut f) = (app(), Fake::default());
        a.select(2, &mut f);
        f.done = true;
        a.tick(0.03, &mut f);
        assert!(!a.playing);
        a.repeat = Repeat::Queue;
        assert_eq!(a.upcoming(), Some(0));
        a.repeat = Repeat::One;
        assert_eq!(a.upcoming(), Some(2));
        a.select(1, &mut f);
        a.press(Button::Next, &mut f);
        assert_eq!(a.current, Some(2));
        assert_eq!(a.neighbour(-1, true), Some(1));
    }

    #[test]
    fn queue_editing_and_shuffle() {
        let (mut a, mut f) = (app(), Fake::default());
        a.press(Button::Move(2, -1), &mut f);
        assert_eq!(a.queue, [0, 2, 1]);
        a.press(Button::Remove(1), &mut f);
        assert_eq!((a.queue.clone(), a.tracks.len()), (vec![0, 1], 3));
        a.select(1, &mut f);
        a.press(Button::Shuffle, &mut f);
        assert_eq!(a.queue[0], 1);
        a.press(Button::Shuffle, &mut f);
        assert_eq!(a.queue, [0, 1]);
        a.select(2, &mut f);
        assert_eq!(a.queue, [0, 1, 2]);
    }

    #[test]
    fn state_survives_restart() {
        let dir = std::env::temp_dir().join(format!("mp_test_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut a = App::new(|_| None);
        for n in ["x", "y"] {
            let p = dir.join(format!("{n}.mp3"));
            std::fs::write(&p, b"-").unwrap();
            a.add(&p);
        }
        let mut f = Fake::default();
        a.press(Button::Move(1, -1), &mut f);
        a.press(Button::Preset(1), &mut f);
        a.press(Button::Cover(1), &mut f);
        make_album(&mut a, &mut f, "Ночь");
        a.press(Button::AlbumToggle(0, 1), &mut f);
        a.press(Button::Color(true), &mut f);
        a.press(Button::Toggle(0), &mut f);
        a.customize(0, Some(dir.join("x.mp3")));
        let mut b = App::new(|_| None);
        b.restore(&a.save());
        assert_eq!(b.queue, [1, 0]);
        assert_eq!(b.settings, a.settings);
        assert_eq!(b.tracks[0].own_cover, a.tracks[0].own_cover);
        assert_eq!(b.albums, a.albums);
        assert_eq!(f.eq, dsp::PRESETS[1].1);
        // старый формат прошлой версии тоже читается
        let mut c = App::new(|_| None);
        c.restore(&format!("set\tcover\t2\ntrack\t1\t{}\t\told.lrc\n", dir.join("y.mp3").display()));
        assert_eq!((c.tracks[0].rating, c.queue.len(), c.settings.cover), (0, 1, 1));
        // пропавший файл не сдвигает состав альбома
        let mut d = App::new(|_| None);
        d.restore(&format!("track\t0\tнет.mp3\ntrack\t0\t{}\nalbum\tA\t0,1,7\n", dir.join("y.mp3").display()));
        assert_eq!(d.albums[0].tracks, [0]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    fn make_album(a: &mut App, f: &mut Fake, name: &str) {
        a.press(Button::NewAlbum, f);
        name.chars().for_each(|c| a.type_char(c));
        a.type_char('\r');
    }

    #[test]
    fn albums() {
        let (mut a, mut f) = (app(), Fake::default());
        a.press(Button::NewAlbum, &mut f);
        a.type_char('\r');
        assert!(a.typing() && a.albums.is_empty());
        "Дорогаx".chars().for_each(|c| a.type_char(c));
        a.type_char('\u{8}');
        a.type_char('\t');
        a.type_char('\r');
        assert_eq!((a.albums[0].name.as_str(), a.album, a.typing()), ("Дорога", Some(0), false));
        a.press(Button::PlayAlbum(None), &mut f);
        assert_eq!((a.current, a.queue.len()), (None, 3));
        a.press(Button::AlbumToggle(0, 2), &mut f);
        a.press(Button::AlbumToggle(0, 0), &mut f);
        a.press(Button::PlayAlbum(None), &mut f);
        assert_eq!((a.current, a.queue.clone()), (Some(2), vec![2, 0]));
        a.press(Button::Shuffle, &mut f);
        a.press(Button::PlayAlbum(Some(0)), &mut f);
        assert_eq!((a.current, a.queue[0], a.shuffle), (Some(0), 0, true));
        a.press(Button::AlbumToggle(0, 2), &mut f);
        assert_eq!(a.albums[0].tracks, [0]);
        a.press(Button::RenameAlbum, &mut f);
        a.type_char('!');
        a.type_char('\u{1b}');
        assert_eq!(a.albums[0].name, "Дорога");
        a.press(Button::DeleteAlbum, &mut f);
        assert_eq!(a.albums.len(), 1);
        a.press(Button::DeleteAlbum, &mut f);
        assert_eq!((a.albums.len(), a.album, a.tracks.len()), (0, None, 3));
    }

    #[test]
    fn every_screen_renders_and_survives_clicks() {
        let (mut a, mut f) = (app(), Fake::default());
        a.select(0, &mut f);
        make_album(&mut a, &mut f, "Альбом с очень длинным названием");
        a.press(Button::AlbumToggle(0, 0), &mut f);
        let views = [View::Player, View::Library, View::Settings, View::Library, View::Settings];
        for (w, h) in [(0, 0), (240, 160), (1084, 741)] {
            for (n, v) in views.into_iter().enumerate() {
                a.set_view(v);
                a.tab = [Tab::Animation, Tab::Look, Tab::About][n % 3];
                a.settings.cover = n % 2;
                a.album = (n == 3).then_some(0);
                a.picking = n == 3 && w > 500;
                a.queue_open = n == 0;
                a.popup = if n == 1 { Popup::Eq } else { Popup::None };
                for k in 0..30 {
                    a.mouse_move((k * 37) % w.max(1), (k * 29) % h.max(1), &mut f);
                    a.tick(0.03, &mut f);
                    a.render(w, h);
                    a.wheel(true);
                }
            }
        }
        for t in [Tab::Animation, Tab::Look, Tab::About] {
            a.set_view(View::Settings);
            a.tab = t;
            a.render(1084, 741);
        }
        for y in (0..741).step_by(17) {
            for x in (0..1084).step_by(31) {
                a.mouse_down(x, y, &mut f);
                a.mouse_up(&mut f);
                a.tick(0.05, &mut f);
                a.render(1084, 741);
            }
        }
    }

}
