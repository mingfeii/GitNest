#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(feature = "desktop")]
mod desktop;
mod git;

#[cfg(feature = "desktop")]
fn main() {
    desktop::run();
}

#[cfg(not(feature = "desktop"))]
fn main() {}
