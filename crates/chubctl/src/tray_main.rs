#![windows_subsystem = "windows"]

mod autostart;
mod panel;
mod tray;

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::ptr;

type Hwnd = *mut core::ffi::c_void;

#[link(name = "user32")]
extern "system" {
    fn MessageBoxW(hwnd: Hwnd, text: *const u16, caption: *const u16, kind: u32) -> i32;
}

fn wide(value: &str) -> Vec<u16> {
    OsStr::new(value).encode_wide().chain(std::iter::once(0)).collect()
}

fn main() {
    if let Err(error) = tray::run() {
        let text = wide(&format!("chub-lite 启动失败:\n{error}"));
        let caption = wide("chub-lite");
        unsafe {
            MessageBoxW(ptr::null_mut(), text.as_ptr(), caption.as_ptr(), 0x10);
        }
    }
}
