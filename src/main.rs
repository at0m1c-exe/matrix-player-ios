#![cfg_attr(windows, windows_subsystem = "windows")]
#![cfg_attr(not(windows), allow(dead_code))]

mod audio;
mod win;

fn main() {
    win::run();
}
