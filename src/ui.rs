//! Разметка всех экранов: превращает состояние в команды рисования.
use crate::app::*;
use crate::art::{self, Look, GRID};
use crate::dsp;
use crate::gfx::{self, icon, rect, text, Cmd, Icon};

pub const OUT: f32 = 0.28;
pub const IN: f32 = 0.34;
const TOP: i32 = 48;
/// Высота нижней панели с управлением и тайм-лайном.
const BAR: i32 = 128;
/// Место под большой обложкой: название, управление и тайм-лайн.
const BELOW: i32 = 196;
const MINI: i32 = 70;
const ROW: i32 = 34;

#[derive(Clone, Copy)]
struct Area { y: i32, w: i32, h: i32 }

impl App {
    pub fn render(&mut self, w: i32, h: i32) -> Vec<Cmd> {
        let mut c = Vec::with_capacity(2400);
        self.hits.clear();
        rect(&mut c, 0, 0, w, h, 0);
        self.background(&mut c, w, h);

        let below = if self.view == View::Player { BELOW } else { BAR };
        let area = Area { y: TOP, w, h: (h - TOP - below).max(0) };
        // m: 0 — большая обложка в центре, 1 — маленькая внизу
        let ease = |t: f32| t * t * (3.0 - 2.0 * t);
        let (m, q) = (ease(self.dock), ease(self.queue_anim));
        let lerp = |a: i32, b: i32, t: f32| a + ((b - a) as f32 * t).round() as i32;
        let space = (h - TOP - BELOW).max(0);
        let big = space.min(w - 170).clamp(0, 640);
        let (bx, by) = ((w - big) / 2, TOP + (space - big).max(0) / 2);
        // при открытой очереди обложка «отъезжает назад»: меньше, левее и темнее
        let back = lerp(big, big * 4 / 5, q);
        let (qx, qy) = (lerp(bx, (w * 3 / 10 - back / 2).max(4), q), lerp(by, by + big / 10, q));
        let (size, cx, cy) = (lerp(back, MINI, m), lerp(qx, 10, m), lerp(qy, h - BAR + 4, m));

        let mut content = Vec::new();
        match self.view {
            View::Player => {}
            View::Library => self.library(&mut content, area),
            View::Settings => self.settings_view(&mut content, area),
        }
        if self.view == View::Player {
            self.cover(&mut c, cx, cy, size, 1.0 - 0.72 * q);
            if !self.queue_open {
                self.center(&mut content, area);
            }
        }
        c.extend(content);
        if self.queue_anim > 0.0 && self.view == View::Player {
            self.queue_plate(&mut c, area, q);
        }
        self.top_bar(&mut c, w);
        self.bottom_bar(&mut c, w, h);
        if self.view != View::Player {
            self.cover(&mut c, cx, cy, size, 1.0);
        }
        self.popups(&mut c, w, h);
        if !self.status.is_empty() {
            let s = self.fit(&self.status, 14, w - 40);
            let sw = self.width(&s, 14);
            rect(&mut c, (w - sw) / 2 - 10, TOP + 5, sw + 20, 22, 25);
            text(&mut c, (w - sw) / 2, TOP + 8, 14, 235, s);
        }
        c
    }

    fn width(&self, s: &str, size: i32) -> i32 {
        (self.measure)(s, size, self.settings.font)
    }

    fn fit(&self, s: &str, size: i32, w: i32) -> String {
        if self.width(s, size) <= w {
            return s.to_string();
        }
        let mut n = s.chars().count();
        while n > 1 && self.width(&clip(s, n), size) > w {
            n -= 1;
        }
        clip(s, n)
    }

    fn centered(&self, c: &mut Vec<Cmd>, mid: i32, y: i32, size: i32, g: u8, s: &str, max: i32) {
        let s = self.fit(s, size, max);
        text(c, mid - self.width(&s, size) / 2, y, size, g, s);
    }

    fn hover(&self, x: i32, y: i32, w: i32, h: i32) -> bool {
        inside(self.mouse, x, y, w, h)
    }

    fn zone(&mut self, x: i32, y: i32, w: i32, h: i32, b: Button) {
        self.hits.push((x, y, w, h, Hit::Button(b)));
    }

    /// Текстовая кнопка с уголками. Возвращает ширину.
    fn button(&mut self, c: &mut Vec<Cmd>, x: i32, y: i32, label: &str, on: bool, b: Button) -> i32 {
        let (w, h) = (self.width(label, 14) + 28, 30);
        let hover = self.hover(x, y, w, h);
        rect(c, x, y, w, h, if on { 235 } else if hover { 55 } else { 8 });
        let g = if hover { 255 } else { 140 };
        for (px, py, dx, dy) in [(x, y, 1, 1), (x + w, y, -1, 1), (x, y + h, 1, -1), (x + w, y + h, -1, -1)] {
            rect(c, px.min(px + dx * 8), py.min(py + dy * 2), 8, 2, g);
            rect(c, px.min(px + dx * 2), py.min(py + dy * 8), 2, 8, g);
        }
        text(c, x + 14, y + 7, 14, if on { 0 } else { 238 }, label);
        self.zone(x, y, w, h, b);
        w
    }

    /// Кнопка-значок с центром в (mx, my).
    fn icon_button(&mut self, c: &mut Vec<Cmd>, mx: i32, my: i32, i: Icon, px: i32, on: bool, b: Option<Button>) {
        let half = px * 11 / 2 + if px == 2 { 7 } else { 8 };
        let (x, y, s) = (mx - half, my - half, half * 2);
        let hover = b.is_some() && self.hover(x, y, s, s);
        if on || hover {
            rect(c, x, y, s, s, if on { 230 } else { 55 });
        }
        let g = if b.is_none() { 65 } else if on { 0 } else if hover { 255 } else { 205 };
        icon(c, i, mx - px * 11 / 2, my - px * 11 / 2, px, g);
        if let Some(b) = b {
            self.zone(x, y, s, s, b);
        }
    }

    fn background(&self, c: &mut Vec<Cmd>, w: i32, h: i32) {
        let moving = self.animated(Anim::Rain);
        let t = if moving { self.time } else { 3.0 };
        let rows = (h / 18 + 14) as f32;
        for col in 0..(w / 24).max(0) as u64 {
            let speed = 3.0 + art::unit(col) * 7.0;
            let head = (t * speed + art::unit(col + 999) * rows) % rows;
            for k in 0..9 {
                let row = head as i32 - k;
                if row < 0 || row * 18 > h {
                    continue;
                }
                let g = if k == 0 { 115 } else { (62 - k * 6) as u8 };
                let ch = art::glyph(col * 1000 + row as u64 + (t * 3.0) as u64 * (k == 0) as u64);
                glyph(c, col as i32 * 24, row * 18, 16, gfx::gray(g), ch);
            }
        }
    }

    fn cover(&self, c: &mut Vec<Cmd>, x: i32, y: i32, size: i32, dim: f32) {
        if size < 30 {
            return;
        }
        let n = size as usize;
        let idle = !self.playing && self.current.is_some() && self.animated(Anim::Idle);
        // на паузе обложка стоит, но «дышит», а вокруг кружат символы
        let y = if idle { y + ((self.time * 1.6).sin() * size as f32 * 0.012) as i32 } else { y };
        let yaw = if idle { self.angle + (self.time * 0.9).sin() * 0.07 } else { self.angle };
        let (p, old) = match self.trans {
            Some(t) if t < OUT => (t / OUT, true),
            Some(t) => ((1.0 - (t - OUT) / IN).max(0.0), false),
            None => (0.0, false),
        };
        let (tex, has) = if old { (&self.old_cover, self.old_has_cover) } else { (&self.cover, self.has_cover) };
        let font = (size * 3 / 4 / GRID as i32 + 2).max(6);
        let frame = if self.settings.animations { (self.time * 18.0) as u64 } else { 0 };
        // узор вместо обложки приглушён, чтобы знак вопроса читался
        let look = Look { yaw, broken: p, dim: dim * if has { 1.0 } else { 0.55 }, color: self.settings.color };
        if self.settings.cover == 1 {
            let grid = (size / 11).clamp(8, 38) as usize;
            let font = (size * 7 / 10 / grid as i32 + 2).max(5);
            // символы сами по себе редкие: за очередью не темним сильнее половины
            let lit = Look { dim: look.dim.max(0.5 * if has { 1.0 } else { 0.55 }), ..look };
            for (sx, sy, color, cell) in art::points(tex, n, grid, &lit, true) {
                let ch = art::glyph(cell as u64 + if p > 0.0 { frame * 7919 } else { frame / 14 * ((cell % 11 == 0) as u64) });
                c.push(Cmd::Text { x: x + sx - font / 3, y: y + sy - font / 2, size: font, color, rain: true, text: ch.to_string() });
            }
        } else {
            c.push(Cmd::Image { x, y, size, pixels: art::model(tex, n, &look) });
            if p > 0.0 {
                for (sx, sy, color, cell) in art::points(tex, n, GRID, &look, false) {
                    // в мини-обложке рисуем каждый третий осколок, чтобы символы не слипались
                    if size < 200 && cell % 3 != 0 {
                        continue;
                    }
                    c.push(Cmd::Text { x: x + sx - font / 3, y: y + sy - font / 2, size: font, color, rain: true, text: art::glyph(cell as u64 + frame * 7919).to_string() });
                }
            }
        }
        if !has {
            self.question(c, x, y, size, dim, &look);
        }
        if idle && size > 150 {
            for k in 0..28u64 {
                let a = self.time * (0.25 + art::unit(k) * 0.3) + k as f32 * 0.2244;
                let r = size as f32 * (0.44 + art::unit(k + 50) * 0.08);
                let g = ((90.0 + (self.time * 2.0 + k as f32).sin() * 60.0) * dim) as u8;
                glyph(c, x + size / 2 + (a.cos() * r) as i32, y + size / 2 + (a.sin() * r * 0.92) as i32, 13, gfx::gray(g), art::glyph(k + (self.time * 2.0) as u64 * 31));
            }
        }
    }

    /// Нет обложки: на ней вопросительный знак, который собирается из символов и разлетается.
    fn question(&self, c: &mut Vec<Cmd>, x: i32, y: i32, size: i32, dim: f32, look: &Look) {
        let cycle = if self.settings.animations { (self.time * 0.28).fract() } else { 0.5 };
        let loose = if cycle < 0.18 { 1.0 - cycle / 0.18 } else if cycle > 0.78 { (cycle - 0.78) / 0.22 } else { 0.0 };
        let k = loose * loose;
        let sub = if size < 150 { 1 } else { 3 };
        let cell = (if sub == 1 { size / 15 } else { size / 40 }).max(3);
        let font = (cell + 1).max(6);
        let mut spots = Vec::new();
        for (row, bits) in gfx::question_mark().iter().enumerate() {
            for (col, b) in bits.bytes().enumerate() {
                if b != b'#' {
                    continue;
                }
                for i in 0..sub * sub {
                    let seed = (row * 100 + col * 20 + i) as u64;
                    // место на поверхности обложки: знак вращается вместе с ней
                    let u = ((col * sub + i % sub) as f32 + 0.5) / (5 * sub) as f32;
                    let v = ((row * sub + i / sub) as f32 + 0.5) / (7 * sub) as f32;
                    let (sx, sy) = art::face_point(look, size as usize, (u - 0.5) * 0.95, (v - 0.5) * 1.35);
                    let fx = (art::unit(seed + 3) - 0.5) * size as f32 * 0.9;
                    let fy = (art::unit(seed + 7) - 0.5) * size as f32 * 0.8;
                    spots.push((x + sx - cell / 2 + (fx * k) as i32, y + sy - cell / 2 + (fy * k) as i32, seed));
                }
            }
        }
        let assembled = k < 0.05;
        // собранный знак — светлый с чёрной обводкой, чтобы читался на любом узоре
        if assembled {
            for &(px, py, _) in &spots {
                rect(c, px - 3, py - 3, cell + 7, cell + 7, 0);
            }
            for &(px, py, _) in &spots {
                rect(c, px, py, cell + 1, cell + 1, (235.0 * dim) as u8);
            }
        }
        for (px, py, seed) in spots {
            let g = if assembled { (90.0 * dim) as u8 } else { ((255.0 - k * 120.0) * dim) as u8 };
            let ch = art::glyph(seed + (self.time * (2.0 + k * 14.0)) as u64 * 131);
            glyph(c, px, py - 1, font, gfx::gray(g), ch);
        }
    }

    /// Всё, что окружает большую обложку на главном экране.
    fn center(&mut self, c: &mut Vec<Cmd>, area: Area) {
        let mid = area.w / 2;
        let iy = area.y + area.h + 4;
        if self.tracks.is_empty() {
            let hint = if cfg!(target_os = "ios") { "ПОЛОЖИ МУЗЫКУ В ПАПКУ MUSIC" } else { "ПЕРЕТАЩИ СЮДА МУЗЫКУ" };
            self.centered(c, mid, iy + 4, 18, 230, hint, area.w - 40);
            if cfg!(target_os = "ios") {
                self.centered(c, mid, iy + 34, 13, 130, "Файлы -> На iPhone -> Matrix Player", area.w - 40);
            }
            return;
        }
        let (title, artist) = match self.current.map(|i| &self.tracks[i]) {
            Some(t) => (t.title.clone(), if t.artist.is_empty() { "НЕИЗВЕСТНЫЙ АРТИСТ".into() } else { t.artist.clone() }),
            None => ("НАЖМИ ИГРАТЬ".into(), String::new()),
        };
        let title = self.fit(&title, 24, area.w - 120);
        let tw = self.width(&title, 24);
        text(c, mid - tw / 2, iy, 24, 255, title);
        self.centered(c, mid, iy + 30, 15, 165, &artist, area.w - 40);
        if let Some(n) = self.upcoming() {
            let line = format!("ДАЛЕЕ: {}", self.tracks[n].title);
            self.centered(c, mid, iy + 50, 13, 95, &line, area.w - 40);
        }
    }

    fn top_bar(&mut self, c: &mut Vec<Cmd>, w: i32) {
        rect(c, 0, 0, w, TOP - 4, 0);
        let mut x = 12;
        if w > 760 {
            text(c, x, 13, 16, 255, "MATRIX PLAYER");
            x += self.width("MATRIX PLAYER", 16) + 36;
        }
        let tabs = [("БИБЛИОТЕКА", View::Library), ("НАСТРОЙКИ", View::Settings)];
        for (label, v) in tabs {
            let on = self.view == v;
            x += self.button(c, x, 7, label, on, Button::Show(v)) + 10;
        }
        rect(c, 0, TOP - 4, w, 1, 90);
    }

    /// Концы тайм-лайна: на главном экране он узкий и по центру, в разделах — во всю ширину.
    fn timeline_span(&self, w: i32) -> (i32, i32) {
        let width = if self.view == View::Player { (w - 60).clamp(0, 640) } else { (w - 40).max(0) };
        ((w - width) / 2, width)
    }

    fn bottom_bar(&mut self, c: &mut Vec<Cmd>, w: i32, h: i32) {
        if self.view != View::Player {
            rect(c, 0, h - BAR, w, BAR, 0);
            rect(c, 0, h - BAR, w, 1, 120);
        }
        let (mid, row) = (w / 2, h - 90);
        self.icon_button(c, mid - 112, row, Icon::Shuffle, 2, self.shuffle, Some(Button::Shuffle));
        self.icon_button(c, mid - 58, row, Icon::Prev, 2, false, Some(Button::Prev));
        // пауза — просто две палки, без квадрата вокруг
        let play = if self.playing { Icon::Pause } else { Icon::Play };
        self.icon_button(c, mid, row, play, 3, false, Some(Button::Play));
        self.icon_button(c, mid + 58, row, Icon::Next, 2, false, Some(Button::Next));
        let rep = if self.repeat == Repeat::One { Icon::RepeatOne } else { Icon::Repeat };
        self.icon_button(c, mid + 112, row, rep, 2, self.repeat != Repeat::Off, Some(Button::Repeat));

        if self.view != View::Player {
            if let Some(t) = self.current.map(|i| &self.tracks[i]) {
                let max = mid - 196 - MINI - 22;
                if max > 40 {
                    let (a, b) = (self.fit(&t.title, 16, max), self.fit(&t.artist, 13, max));
                    text(c, MINI + 18, h - 108, 16, 255, a);
                    text(c, MINI + 18, h - 84, 13, 150, b);
                }
            }
        }

        // полоса как в четвёртой версии: тонкая дорожка и белое заполнение
        let (x0, lw) = self.timeline_span(w);
        let ly = h - 52;
        let frac = if self.len > 0 { (self.pos as f32 / self.len as f32).min(1.0) } else { 0.0 };
        rect(c, x0, ly, lw, 2, 80);
        rect(c, x0, ly - 2, (lw as f32 * frac) as i32, 6, 255);
        self.hits.push((x0, ly - 10, lw.max(1), 22, Hit::Slider(Slider::Seek)));
        let mm = |ms: u32| format!("{:02}:{:02}", ms / 60000, ms / 1000 % 60);
        let under = h - 24;
        text(c, x0, under - 7, 13, 160, format!("{} / {}", mm(self.pos), mm(self.len)));
        let ix = x0 + lw - 15;
        self.icon_button(c, ix - 84, under, Icon::Queue, 2, self.queue_open, Some(Button::Queue));
        self.icon_button(c, ix - 42, under, Icon::Eq, 2, self.popup == Popup::Eq, Some(Button::Eq));
        self.icon_button(c, ix, under, Icon::Volume, 2, self.volume_open, Some(Button::Nothing));
    }

    fn popups(&mut self, c: &mut Vec<Cmd>, w: i32, h: i32) {
        // громкость: ползунок открыт, пока мышь на значке или на нём самом
        let (x0, lw) = self.timeline_span(w);
        let (vx, vy) = (x0 + lw - 15, h - 24);
        let panel = (vx - 30, vy - 218, 60, 196);
        self.volume_open = self.hover(vx - 19, vy - 19, 38, 38)
            || (self.volume_open && self.hover(panel.0 - 6, panel.1 - 6, panel.2 + 12, panel.3 + 30))
            || matches!(self.drag, Some((Slider::Volume, ..)));
        if self.volume_open {
            let (px, py, pw, ph) = panel;
            rect(c, px - 1, py - 1, pw + 2, ph + 2, 120);
            rect(c, px, py, pw, ph, 6);
            self.zone(px, py, pw, ph + 20, Button::Nothing);
            let (top, len) = (py + 14, ph - 48);
            let bars = len / 6;
            let beat = if self.settings.animations { self.level } else { 0.0 };
            for k in 0..bars {
                let f = 1.0 - k as f32 / bars as f32;
                let on = f <= self.volume as f32 / 100.0 + 0.001;
                // ширина делений пульсирует в такт музыке
                let jitter = (art::unit(k as u64 + (self.time * 20.0) as u64 * 97) * 0.5 + 0.5) * beat;
                let bw = if on { 10 + (34.0 * jitter) as i32 } else { 6 };
                rect(c, px + (pw - bw) / 2, top + k * 6, bw, 4, if on { 170 + (85.0 * jitter) as u8 } else { 55 });
            }
            let knob = top + ((1.0 - self.volume as f32 / 100.0) * len as f32) as i32;
            rect(c, px + 6, knob - 2, pw - 12, 4, 255);
            self.centered(c, px + pw / 2, py + ph - 24, 14, 235, &self.volume.to_string(), pw);
            self.hits.push((px, top, pw, len, Hit::Slider(Slider::Volume)));
        }
        if self.popup == Popup::Eq {
            let (pw, ph) = (540.min(w - 20), 330.min(h - TOP - BAR - 8));
            if pw < 300 || ph < 220 {
                return;
            }
            let (px, py) = (w - pw - 12, h - BAR - ph - 6);
            rect(c, px - 1, py - 1, pw + 2, ph + 2, 130);
            rect(c, px, py, pw, ph, 6);
            self.zone(px, py, pw, ph, Button::Nothing);
            text(c, px + 16, py + 12, 15, 255, "ЭКВАЛАЙЗЕР");
            let (mut x, mut y) = (px + 16, py + 40);
            for (i, (name, gains)) in dsp::PRESETS.iter().enumerate() {
                if x + self.width(name, 14) + 28 > px + pw - 10 {
                    x = px + 16;
                    y += 38;
                }
                let on = self.settings.eq == *gains;
                x += self.button(c, x, y, name, on, Button::Preset(i)) + 8;
            }
            let (top, bottom) = (y + 48, py + ph - 30);
            let len = (bottom - top).max(10);
            let step = (pw - 32) / 10;
            rect(c, px + 16, top + len / 2, pw - 32, 1, 50);
            for i in 0..10 {
                let bx = px + 16 + step * i as i32 + step / 2;
                let g = self.settings.eq[i];
                let knob = top + ((1.0 - (g as f32 / dsp::LIMIT as f32 + 1.0) / 2.0) * len as f32) as i32;
                rect(c, bx - 1, top, 3, len, 60);
                rect(c, bx - 1, knob.min(top + len / 2), 3, (knob - top - len / 2).abs(), 220);
                rect(c, bx - 12, knob - 3, 25, 7, 255);
                self.centered(c, bx, bottom + 8, 12, 160, dsp::LABELS[i], step);
                self.hits.push((bx - step / 2, top, step, len, Hit::Slider(Slider::Band(i))));
            }
        }
    }

    fn heading(&self, c: &mut Vec<Cmd>, area: Area, title: &str) {
        text(c, 32, area.y + 26, 20, 255, title);
        rect(c, 32, area.y + 56, (area.w - 64).max(0), 1, 70);
    }

    /// Номера видимых строк списка с учётом прокрутки.
    fn rows(&mut self, total: usize, height: i32) -> std::ops::Range<usize> {
        let fit = (height / ROW).max(0) as usize;
        self.scroll = self.scroll.min(total.saturating_sub(fit));
        self.scroll..(self.scroll + fit).min(total)
    }

    /// Строка трека: нажатие, сердечко, затемнение для дизлайка.
    fn track_row(&mut self, c: &mut Vec<Cmd>, x: i32, y: i32, w: i32, label: &str, rating: i8, current: bool, b: Button, reveal: f32) {
        let hover = self.hover(x, y, w, ROW - 4);
        let fill = if current { 215 } else if rating < 0 { 22 } else if hover { 45 } else { 0 };
        if fill > 0 {
            rect(c, x, y, w, ROW - 4, fill);
        }
        let g = if current { 0 } else if rating < 0 { 80 } else { 215 };
        let mut line = self.fit(label, 15, w - 50);
        if reveal < 1.0 {
            // строка проступает из символов слева направо
            let n = line.chars().count();
            line = line.chars().enumerate().map(|(i, ch)| {
                if (i as f32) < reveal * (n as f32 + 8.0) - art::unit(i as u64 + y as u64) * 8.0 { ch }
                else { art::glyph(i as u64 * 31 + y as u64 + (self.time * 20.0) as u64) }
            }).collect();
        }
        text(c, x + 10, y + 7, 15, g, line);
        self.zone(x, y, w, ROW - 4, b);
    }

    fn name(&self, i: usize) -> String {
        let t = &self.tracks[i];
        if t.artist.is_empty() { t.title.clone() } else { format!("{} - {}", t.artist, t.title) }
    }

    fn queue_plate(&mut self, c: &mut Vec<Cmd>, area: Area, q: f32) {
        let pw = (area.w * 52 / 100).max(280).min(area.w - 16);
        let px = area.w - (pw as f32 * q) as i32 - 8;
        let (py, ph) = (area.y + 10, area.h - 20);
        if ph < 80 {
            return;
        }
        rect(c, px - 1, py - 1, pw + 2, ph + 2, 110);
        rect(c, px, py, pw, ph, 4);
        self.zone(px, py, pw, ph, Button::Nothing);
        text(c, px + 16, py + 14, 16, 255, format!("ОЧЕРЕДЬ // {}", self.queue.len()));
        let reveal = if self.settings.animations { (self.queue_anim * 1.0).min(1.0) } else { 1.0 };
        if self.queue.is_empty() {
            text(c, px + 16, py + 52, 14, 150, "ПУСТО. ДОБАВЬ ИЗ БИБЛИОТЕКИ");
        }
        for (n, p) in self.rows(self.queue.len(), ph - 56).enumerate() {
            let i = self.queue[p];
            let y = py + 48 + n as i32 * ROW;
            let label = format!("{:02}  {}", p + 1, self.name(i));
            self.track_row(c, px + 8, y, pw - 108, &label, self.tracks[i].rating, self.current == Some(i), Button::Select(i), reveal);
            let bx = px + pw - 84;
            self.icon_button(c, bx, y + 15, Icon::Up, 1, false, Some(Button::Move(p, -1)));
            self.icon_button(c, bx + 30, y + 15, Icon::Down, 1, false, Some(Button::Move(p, 1)));
            self.icon_button(c, bx + 60, y + 15, Icon::Cross, 1, false, Some(Button::Remove(p)));
        }
    }

    fn library(&mut self, c: &mut Vec<Cmd>, area: Area) {
        let album = self.album.filter(|&n| n < self.albums.len());
        let list: Vec<usize> = match album {
            Some(n) if !self.picking => self.albums[n].tracks.clone(),
            _ => (0..self.tracks.len()).collect(),
        };
        let title = match album {
            Some(n) => format!("АЛЬБОМ // {} // {}", self.albums[n].name, self.albums[n].tracks.len()),
            None => format!("БИБЛИОТЕКА // {}", self.tracks.len()),
        };
        let title = self.fit(&title, 20, area.w - 64);
        self.heading(c, area, &title);
        let right = area.w - 32;
        let mut y = area.y + 68;
        if let Some(i) = self.input.as_ref() {
            let (label, ok) = if i.target.is_some() { ("НОВОЕ НАЗВАНИЕ", "СОХРАНИТЬ") } else { ("НАЗВАНИЕ АЛЬБОМА", "СОЗДАТЬ") };
            let typed = i.text.clone();
            text(c, 32, y + 7, 14, 200, label);
            let x = 32 + self.width(label, 14) + 16;
            let w = (right - x).clamp(80, 420);
            rect(c, x, y, w, 30, 130);
            rect(c, x + 1, y + 1, w - 2, 28, 4);
            let cursor = if (self.time * 2.0) as u64 % 2 == 0 { "_" } else { " " };
            let line = self.fit(&format!("{typed}{cursor}"), 15, w - 16);
            text(c, x + 8, y + 7, 15, 255, line);
            y += 40;
            let w = self.button(c, 32, y, ok, false, Button::InputOk);
            let w2 = self.button(c, 40 + w, y, "ОТМЕНА", false, Button::InputCancel);
            text(c, 56 + w + w2, y + 7, 13, 120, "Enter / Esc");
            return;
        }
        // полоска альбомов, переносится на следующие строки
        let mut x = 32;
        let mut chips: Vec<(String, bool, Button)> = vec![("ВСЯ МУЗЫКА".into(), album.is_none(), Button::Album(None))];
        chips.extend(self.albums.iter().enumerate().map(|(n, a)| (a.name.clone(), album == Some(n), Button::Album(Some(n)))));
        chips.push(("+ СОЗДАТЬ АЛЬБОМ".into(), false, Button::NewAlbum));
        for (label, on, b) in chips {
            let label = self.fit(&label, 14, (area.w - 100).clamp(40, 260));
            let w = self.width(&label, 14) + 28;
            if x + w > right && x > 32 {
                x = 32;
                y += 36;
            }
            x += self.button(c, x, y, &label, on, b) + 8;
        }
        y += 40;
        if album.is_some() {
            let pick = if self.picking { "ГОТОВО" } else { "ВЫБРАТЬ ТРЕКИ" };
            let delete = if self.confirm_delete { "ТОЧНО УДАЛИТЬ?" } else { "УДАЛИТЬ АЛЬБОМ" };
            let mut x = 32;
            let actions = [("ИГРАТЬ АЛЬБОМ", false, Button::PlayAlbum(None)), (pick, self.picking, Button::PickTracks), ("ПЕРЕИМЕНОВАТЬ", false, Button::RenameAlbum), (delete, self.confirm_delete, Button::DeleteAlbum)];
            for (label, on, b) in actions {
                let w = self.width(label, 14) + 28;
                if x + w > right && x > 32 {
                    x = 32;
                    y += 36;
                }
                x += self.button(c, x, y, label, on, b) + 8;
            }
            y += 42;
            if list.is_empty() && !self.picking {
                text(c, 32, y + 6, 15, 170, "ПУСТО. НАЖМИ [ВЫБРАТЬ ТРЕКИ]");
            }
        }
        if self.tracks.is_empty() {
            let hint = if cfg!(target_os = "ios") { "ПОЛОЖИ МУЗЫКУ В ПАПКУ MUSIC (ФАЙЛЫ)" } else { "ПЕРЕТАЩИ ФАЙЛЫ В ОКНО" };
            text(c, 32, y + 6 + if album.is_some() { 26 } else { 0 }, 15, 170, hint);
        }
        let mark = self.width("В АЛЬБОМЕ", 14) + 28;
        for (n, k) in self.rows(list.len(), area.y + area.h - y - 4).enumerate() {
            let i = list[k];
            let y = y + n as i32 * ROW;
            let label = self.name(i);
            let current = self.current == Some(i);
            match album {
                Some(a) if self.picking => {
                    let inside = self.albums[a].tracks.contains(&i);
                    let b = Button::AlbumToggle(a, i);
                    self.track_row(c, 32, y, area.w - 72 - mark, &label, self.tracks[i].rating, false, b, 1.0);
                    self.button(c, right - mark, y, if inside { "В АЛЬБОМЕ" } else { "ДОБАВИТЬ" }, inside, b);
                }
                Some(a) => {
                    let w = area.w - 64 - 52;
                    self.track_row(c, 32, y, w, &label, self.tracks[i].rating, current, Button::PlayAlbum(Some(i)), 1.0);
                    self.icon_button(c, 32 + w + 24, y + 15, Icon::Cross, 1, false, Some(Button::AlbumToggle(a, i)));
                }
                None => {
                    let w = area.w - 64 - 52;
                    self.track_row(c, 32, y, w, &label, self.tracks[i].rating, current, Button::Select(i), 1.0);
                    let queued = self.queue.contains(&i);
                    self.icon_button(c, 32 + w + 24, y + 15, Icon::Plus, 1, false, (!queued).then_some(Button::Enqueue(i)));
                }
            }
        }
    }

    fn settings_view(&mut self, c: &mut Vec<Cmd>, area: Area) {
        let mut x = 32;
        for (label, t) in [("АНИМАЦИЯ", Tab::Animation), ("ВИД", Tab::Look), ("О ПЛЕЕРЕ", Tab::About)] {
            let on = self.tab == t;
            x += self.button(c, x, area.y + 16, label, on, Button::SettingsTab(t)) + 8;
        }
        rect(c, 32, area.y + 58, (area.w - 64).max(0), 1, 70);
        let top = area.y + 74;
        match self.tab {
            Tab::Animation => {
                text(c, 32, top + 7, 15, 255, "ВСЕ АНИМАЦИИ");
                let on = self.settings.animations;
                self.button(c, 320, top, if on { "ВКЛ" } else { "ВЫКЛ" }, on, Button::Animations);
                for (i, label) in TOGGLES.iter().enumerate() {
                    let y = top + 38 + i as i32 * 36;
                    let v = self.settings.toggles[i];
                    text(c, 32, y + 7, 14, if on { 200 } else { 90 }, *label);
                    self.button(c, 320, y, if v { "ВКЛ" } else { "ВЫКЛ" }, v && on, Button::Toggle(i));
                }
                let y = top + 38 + 5 * 36 + 8;
                text(c, 32, y + 7, 15, 255, "ПЛАВНОСТЬ");
                let mut x = 200;
                for (i, label) in SMOOTH.iter().enumerate() {
                    let v = self.settings.smooth == i;
                    x += self.button(c, x, y, label, v, Button::Smooth(i)) + 8;
                }
            }
            Tab::Look => {
                text(c, 32, top, 15, 255, "ШРИФТ");
                for (i, (label, _)) in FONTS.iter().enumerate() {
                    let v = self.settings.font == i;
                    self.button(c, 32, top + 26 + i as i32 * 36, label, v, Button::Font(i));
                }
                // на узком экране телефона второй столбец уходит вниз
                let (x, oy) = if area.w < 640 { (32, 26 + FONTS.len() as i32 * 36 + 14) } else { ((area.w / 2).max(340), 0) };
                let top = top + oy;
                text(c, x, top, 15, 255, "ОБЛОЖКА");
                for (i, label) in COVER_MODES.iter().enumerate() {
                    let v = self.settings.cover == i;
                    self.button(c, x, top + 26 + i as i32 * 36, label, v, Button::Cover(i));
                }
                text(c, x, top + 114, 15, 255, "ЦВЕТ ОБЛОЖКИ");
                let color = self.settings.color;
                let bw = self.button(c, x, top + 140, "ЧЁРНО-БЕЛАЯ", !color, Button::Color(false));
                self.button(c, x + bw + 8, top + 140, "ЦВЕТНАЯ", color, Button::Color(true));
            }
            Tab::About => {
                text(c, 32, top, 22, 255, "MATRIX PLAYER");
                text(c, 32, top + 38, 16, 220, format!("ВЕРСИЯ {VERSION} {STAGE}"));
                text(c, 32, top + 68, 13, 130, "Альфа: функции ещё меняются, возможны ошибки.");
                if cfg!(target_os = "ios") {
                    text(c, 32, top + 104, 13, 130, "Касание — кнопки и ползунки.");
                    text(c, 32, top + 128, 13, 130, "Свайп вверх и вниз — прокрутка списков.");
                } else {
                    text(c, 32, top + 104, 13, 130, "Пробел — пауза, стрелки — треки и громкость, Esc — назад.");
                }
            }
        }
    }
}

fn inside(m: (i32, i32), x: i32, y: i32, w: i32, h: i32) -> bool {
    m.0 >= x && m.0 < x + w && m.1 >= y && m.1 < y + h
}

fn glyph(c: &mut Vec<Cmd>, x: i32, y: i32, size: i32, color: u32, ch: char) {
    c.push(Cmd::Text { x, y, size, color, rain: true, text: ch.to_string() });
}


