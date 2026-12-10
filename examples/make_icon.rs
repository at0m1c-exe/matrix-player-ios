//! Рисует значок приложения 1024x1024 (сырые байты RGBA) для iOS.
fn main() {
    let out = std::env::args().nth(1).expect("файл");
    let px = matrix_player::gfx::app_icon(1024);
    let bytes: Vec<u8> = px.iter().flat_map(|&p| [(p >> 16) as u8, (p >> 8) as u8, p as u8, (p >> 24) as u8]).collect();
    std::fs::write(out, bytes).unwrap();
}
