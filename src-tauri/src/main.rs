// Release builds run as a pure GUI app: no console window alongside the interface.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    framepilot_lib::run();
}
