#![cfg_attr(windows, windows_subsystem = "windows")]
//! Separate example application; not an everythingcli automation client.
#[cfg(windows)]
#[path = "../platform/windows_labels.rs"]
mod editor;

#[cfg(windows)]
fn main() {
    editor::run()
}

#[cfg(target_os = "macos")]
fn main() {
    // The standalone example does not depend on the desktop library. Keep
    // each native dependency on its own extern block.
    #[link(name = "AppKit", kind = "framework")]
    unsafe extern "C" {}
    #[link(name = "Foundation", kind = "framework")]
    unsafe extern "C" {}
    #[link(name = "ec_labeldesk", kind = "static")]
    unsafe extern "C" {
        fn ec_sample();
    }
    // SAFETY: this is the initial thread, and the example owns the application loop.
    unsafe { ec_sample() }
}
