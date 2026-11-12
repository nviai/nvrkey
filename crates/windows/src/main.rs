//! NVRKey (NVIAI Vietnamese Rust Key) for Windows: a tray app that watches the keyboard and mouse through low-level hooks
//! and types Vietnamese with `nvrkey-app`.
//!
//! `nvrkey-windows --settings` shows the settings window instead (the tray menu starts it as
//! a second process).

// no console window
#![cfg_attr(windows, windows_subsystem = "windows")]

// pure, so that their tests run on any OS
#[cfg_attr(not(windows), allow(dead_code))]
mod keymap;
#[cfg_attr(not(windows), allow(dead_code))]
mod names;

#[cfg(windows)]
mod app;
#[cfg(windows)]
mod hook;
#[cfg(windows)]
mod system;
#[cfg(windows)]
mod tray;

#[cfg(windows)]
fn main() {
    app::main();
}

#[cfg(not(windows))]
fn main() {
    eprintln!(
        "NVRKey for Windows only runs on Windows (build with --target x86_64-pc-windows-msvc)."
    );
    std::process::exit(1);
}
