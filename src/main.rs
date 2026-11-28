// A Windows release build opens no console window; a dev build keeps it for logs.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    bevy_td_sandbox::run();
}
