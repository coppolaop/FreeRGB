#![windows_subsystem = "windows"]
//! FreeRGB compatibility marker. Exits automatically with its parent.
use std::ffi::c_void;
#[link(name = "kernel32")]
extern "system" {
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut c_void;
    fn WaitForSingleObject(handle: *mut c_void, ms: u32) -> u32;
    fn CloseHandle(handle: *mut c_void) -> i32;
}
fn main() {
    let Some(pid) = std::env::args().nth(1).and_then(|p| p.parse::<u32>().ok()) else {
        return;
    };
    unsafe {
        let h = OpenProcess(0x00100000, 0, pid);
        if h.is_null() {
            return;
        }
        WaitForSingleObject(h, u32::MAX);
        CloseHandle(h);
    }
}
