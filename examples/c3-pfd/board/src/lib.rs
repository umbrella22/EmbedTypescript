//! Single-owner ESP-IDF firmware and desktop reference runner.
#![cfg_attr(target_os = "none", no_std)]

extern crate alloc;

mod diagnostics;
mod drivers;
#[cfg(feature = "tsx")]
mod embedts;
mod renderer;
mod runtime;
mod schedule;

#[cfg(not(target_os = "none"))]
pub fn simulate() {
    runtime::run()
}

/// ESP-IDF calls this once from the display task after panel and heap setup.
///
/// # Safety
/// The caller must own the initialized panel and exclusively drive LVGL.
#[cfg(target_os = "none")]
#[no_mangle]
pub unsafe extern "C" fn pfd_start() {
    runtime::run()
}
