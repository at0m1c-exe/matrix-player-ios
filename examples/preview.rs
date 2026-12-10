//! Выгружает кадры интерфейса в текст, чтобы проверить разметку без Windows.
use matrix_player::app::*;
use matrix_player::gfx::Cmd;
use matrix_player::art::COVER;
use matrix_player::tags::Tags;
use std::io::Write;
use std::path::Path;

static WIDTHS: std::sync::OnceLock<std::collections::HashMap<u32, f32>> = std::sync::OnceLock::new();

fn measure(s: &str, size: i32, _font: usize) -> i32 {
    let w = WIDTHS.get();
    s.chars().map(|c| w.and_then(|m| m.get(&(c as u32))).copied().unwrap_or(0.6) * size as f32).sum::<f32>() as i32
}

struct Fake;
impl Audio for Fake {
    fn load(&mut self, _: &Path) -> bool { true }
    fn play(&mut self) {}
    fn pause(&mut self) {}
    fn seek(&mut self, _: u32, _: bool) {}
    fn position(&mut self) -> u32 { 73_000 }
    fn length(&mut self) -> u32 { 214_000 }
    fn finished(&mut self) -> bool { false }
    fn volume(&mut self, _: u32) {}
    fn level(&mut self) -> f32 { 0.7 }
    fn equalizer(&mut self, _: [i8; 10]) {}
}

fn main() {
    let out = std::env::args().nth(1).expect("папка");
    let table = std::fs::read_to_string(format!("{out}/widths.tsv")).unwrap_or_default();
    let _ = WIDTHS.set(table.lines().filter_map(|l| l.split_once(' ')).filter_map(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?))).collect());
    // тестовая цветная «обложка» для демонстрации
    let mut a = App::new(|b| Some((0..COVER * COVER).map(|i| {
        let (x, y) = ((i % COVER) as f32 / COVER as f32 - 0.5, (i / COVER) as f32 / COVER as f32 - 0.5);
        let s = ((x * x + y * y).sqrt() * 28.0 + (y.atan2(x) * (b[0] % 7 + 3) as f32).sin() * 2.0).sin() * 0.5 + 0.5;
        ((s * 255.0) as u32) << 16 | (((1.0 - s) * 170.0) as u32) << 8 | ((0.5 + x) * 255.0) as u32
    }).collect()));
    a.measure = measure;
    for (i, t) in ["Белый шум", "Красная таблетка", "Кроличья нора", "Сигнал", "Выход в город"].iter().enumerate() {
        let path = std::path::PathBuf::from(format!("{out}/demo{i}.mp3"));
        a.push(path.clone(), Tags { title: t.to_string(), artist: "Демо-артист".into(), ..Default::default() }, 0);
        if i != 3 {
            let cover = std::path::PathBuf::from(format!("{out}/cov{i}"));
            std::fs::write(&cover, [i as u8 + 1]).unwrap();
            a.customize(i, Some(cover));
        }
    }
    let mut f = Fake;
    a.select(1, &mut f);
    run(&mut a, &mut f, 90);
    a.mouse_move(-1, -1, &mut f);
    run(&mut a, &mut f, 2);
    dump(&mut a, &out, "1_main");
    a.mouse_move(-1, -1, &mut f);
    dump(&mut a, &out, "tmp");
    run(&mut a, &mut f, 3);
    dump(&mut a, &out, "2_volume");
    a.mouse_move(0, 0, &mut f);
    a.press(Button::Queue, &mut f);
    run(&mut a, &mut f, 40);
    dump(&mut a, &out, "3_queue");
    a.press(Button::Queue, &mut f);
    a.press(Button::Show(View::Library), &mut f);
    run(&mut a, &mut f, 40);
    dump(&mut a, &out, "4_library");
    a.press(Button::NewAlbum, &mut f);
    "Ночные треки".chars().for_each(|c| a.type_char(c));
    dump(&mut a, &out, "4b_new_album");
    a.type_char('\r');
    a.press(Button::AlbumToggle(0, 1), &mut f);
    a.press(Button::AlbumToggle(0, 4), &mut f);
    dump(&mut a, &out, "4c_pick");
    a.press(Button::PickTracks, &mut f);
    dump(&mut a, &out, "4d_album");
    a.press(Button::Show(View::Library), &mut f);
    run(&mut a, &mut f, 40);
    a.press(Button::Eq, &mut f);
    a.press(Button::Preset(1), &mut f);
    dump(&mut a, &out, "5_eq");
    a.press(Button::Eq, &mut f);
    a.press(Button::Show(View::Settings), &mut f);
    a.press(Button::SettingsTab(Tab::Animation), &mut f);
    run(&mut a, &mut f, 7);
    dump(&mut a, &out, "6_wave");
    run(&mut a, &mut f, 40);
    a.press(Button::SettingsTab(Tab::Look), &mut f);
    run(&mut a, &mut f, 40);
    dump(&mut a, &out, "7_settings");
    a.press(Button::Show(View::Settings), &mut f);
    a.settings.color = true;
    run(&mut a, &mut f, 40);
    a.angle_for_preview(0.75);
    dump(&mut a, &out, "8_color");
    a.angle_for_preview(1.45);
    dump(&mut a, &out, "9_edge");
    a.settings.cover = 1;
    a.angle_for_preview(1.2);
    dump(&mut a, &out, "10_symbols");
    a.press(Button::Queue, &mut f);
    run(&mut a, &mut f, 40);
    dump(&mut a, &out, "10b_symbols_queue");
    a.press(Button::Queue, &mut f);
    run(&mut a, &mut f, 40);
    a.settings.cover = 0;
    a.settings.color = false;
    a.select(3, &mut f);
    run(&mut a, &mut f, 75);
    a.angle_for_preview(0.4);
    dump(&mut a, &out, "11_nocover");
}

fn run(a: &mut App, f: &mut Fake, n: u32) {
    for _ in 0..n {
        a.tick(0.033, f);
        a.render(vw(), vh());
    }
}

fn dump(a: &mut App, dir: &str, name: &str) {
    let mut s = std::fs::File::create(format!("{dir}/{name}.txt")).unwrap();
    for (i, c) in a.render(vw(), vh()).into_iter().enumerate() {
        match c {
            Cmd::Rect { x, y, w, h, color } => writeln!(s, "R\t{x}\t{y}\t{w}\t{h}\t{color}").unwrap(),
            Cmd::Text { x, y, size, color, rain, text } => writeln!(s, "T\t{x}\t{y}\t{size}\t{color}\t{}\t{text}", rain as u8).unwrap(),
            Cmd::Image { x, y, size, pixels } => {
                let p = format!("{dir}/{name}{i}.gray");
                std::fs::write(&p, pixels.iter().flat_map(|&v| [(v >> 16) as u8, (v >> 8) as u8, v as u8, if v == matrix_player::art::CLEAR { 0 } else { 255 }]).collect::<Vec<_>>()).unwrap();
                writeln!(s, "I\t{x}\t{y}\t{p}\t{size}").unwrap()
            }
        }
    }
}

fn vw() -> i32 { std::env::var("VW").ok().and_then(|v| v.parse().ok()).unwrap_or(1084) }
fn vh() -> i32 { std::env::var("VH").ok().and_then(|v| v.parse().ok()).unwrap_or(741) }
