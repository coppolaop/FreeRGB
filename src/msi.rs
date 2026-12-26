//! MSI Gaming X Trio 4070 (5136) only. All transactions are on the graphics
//! card's private LED controller. No DDC, flash or global SMBus scanning.
use crate::{Failures, Frame, Scan};
use std::sync::OnceLock;
const NAME: &str = "MSI RTX 4070 Gaming X Trio · NVAPI";
type Handle = usize;
type Query = unsafe extern "C" fn(u32) -> *const ();
type Io = unsafe extern "C" fn(Handle, *mut Bus, *mut u32) -> i32;
#[repr(C)]
struct Bus {
    version: u32,
    mask: u32,
    ddc: u8,
    address: u8,
    register: *mut u8,
    reg_len: u32,
    data: *mut u8,
    len: u32,
    speed: u32,
    khz: u32,
    port: u8,
    use_port: u32,
}
#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryExW(path: *const u16, file: usize, flags: u32) -> usize;
    fn GetProcAddress(module: usize, symbol: *const u8) -> *const ();
}

struct Api {
    query: Query,
    write: Io,
}
static API: OnceLock<Option<Api>> = OnceLock::new();
// SAFETY: only used for the fixed NVAPI entry point IDs and their exact C signatures.
macro_rules! entry {
    ($query:expr,$id:expr,$ty:ty) => {{
        let ptr = ($query)($id);
        if ptr.is_null() {
            return None;
        }
        std::mem::transmute::<*const (), $ty>(ptr)
    }};
}

fn load() -> Option<Api> {
    unsafe {
        let path: Vec<_> = "nvapi64.dll\0".encode_utf16().collect();
        let module = LoadLibraryExW(path.as_ptr(), 0, 0x800); // LOAD_LIBRARY_SEARCH_SYSTEM32
        if module == 0 {
            return None;
        }
        let symbol = GetProcAddress(module, c"nvapi_QueryInterface".as_ptr().cast());
        if symbol.is_null() {
            return None;
        }
        let query = std::mem::transmute::<*const (), Query>(symbol);
        let init = entry!(query, 0x0150E828, unsafe extern "C" fn() -> i32);
        if init() != 0 {
            return None;
        }
        Some(Api {
            query,
            write: entry!(query, 0x283AC65A, Io),
        })
    }
}

pub struct Gpu {
    api: &'static Api,
    handle: Handle,
    last: Option<[u8; 3]>,
}
impl Gpu {
    fn find() -> Option<Self> {
        let api = API.get_or_init(load).as_ref()?;
        unsafe {
            let list = entry!(
                api.query,
                0xe5ac921f,
                unsafe extern "C" fn(*mut Handle, *mut u32) -> i32
            );
            let pci = entry!(
                api.query,
                0x2ddfb66e,
                unsafe extern "C" fn(Handle, *mut u32, *mut u32, *mut u32, *mut u32) -> i32
            );
            let mut handles = [0; 64];
            let mut count = 0;
            if list(handles.as_mut_ptr(), &mut count) != 0 {
                return None;
            }
            for handle in handles.into_iter().take(count as usize) {
                let (mut id, mut sub, mut rev, mut ext) = (0, 0, 0, 0);
                if pci(handle, &mut id, &mut sub, &mut rev, &mut ext) == 0
                    && id == 0x278610de
                    && sub == 0x51361462
                {
                    return Some(Self {
                        api,
                        handle,
                        last: None,
                    });
                }
            }
        }
        None
    }
    fn write(&self, mut reg: u8, mut byte: u8) -> Result<(), String> {
        let mut info = Bus {
            version: (3 << 16) | std::mem::size_of::<Bus>() as u32,
            mask: 0,
            ddc: 0,
            address: 0xd0,
            register: &mut reg,
            reg_len: 1,
            data: &mut byte,
            len: 1,
            speed: 0xffff,
            khz: 0,
            port: 1,
            use_port: 1,
        };
        let io = self.api.write;
        let mut aux = [0u32; 4];
        let status = unsafe { io(self.handle, &mut info, aux.as_mut_ptr()) };
        if status != 0 {
            return Err(format!("NVAPI {status} · registro {reg:02X}"));
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
        Ok(())
    }
    pub fn discover(scan: &mut Scan) -> Option<Self> {
        let gpu = Self::find()?;
        scan.inventory.push(format!(
            "{NAME} · PCI 10DE:2786 / 1462:5136 · ITE9 · cor por escrita"
        ));
        scan.targets.push(NAME.into());
        Some(gpu)
    }
    fn color(&mut self, c: [u8; 3]) -> Result<(), String> {
        if self.last == Some(c) {
            return Ok(());
        }
        program_color(c, |reg, value| self.write(reg, value))?;
        self.last = Some(c);
        Ok(())
    }
    pub fn apply(&mut self, frame: &Frame, failures: &mut Failures) {
        if let Some(colors) = frame.get(NAME) {
            if let Err(error) = self.color(colors[0]) {
                self.last = None;
                failures.insert(NAME.into(), error);
            }
        } else {
            self.last = None
        }
    }
}
// ITE9 does not support color readback. PCI matching identifies the device.
// Only volatile lighting registers are written. Register 3F (save) is excluded.
fn program_color(
    mut_color: [u8; 3],
    mut write: impl FnMut(u8, u8) -> Result<(), String>,
) -> Result<(), String> {
    let [r, g, b] = mut_color;
    for (reg, value) in [
        (0x2e, 0),
        (0x22, 0x1c),
        (0x30, r),
        (0x31, g),
        (0x32, b),
        (0x36, 100),
        (0x22, 0x13),
    ] {
        write(reg, value)?;
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn direct_mode_sets_color_and_brightness_without_flash() {
        let mut writes = Vec::new();
        program_color([23, 45, 67], |r, v| {
            writes.push((r, v));
            Ok(())
        })
        .unwrap();
        assert_eq!(
            writes,
            vec![
                (0x2e, 0),
                (0x22, 0x1c),
                (0x30, 23),
                (0x31, 45),
                (0x32, 67),
                (0x36, 100),
                (0x22, 0x13)
            ]
        );
        assert!(!writes.iter().any(|&(r, _)| r == 0x3f));
    }
    #[test]
    fn stop_after_transport_error() {
        let mut count = 0;
        let result = program_color([0, 0, 0], |_, _| {
            count += 1;
            if count == 3 {
                Err("NVAPI indisponível".into())
            } else {
                Ok(())
            }
        });
        assert!(result.is_err());
        assert_eq!(count, 3);
    }
    #[test]
    fn nvapi_layout() {
        assert_eq!(std::mem::size_of::<Bus>(), 64);
        assert_eq!(std::mem::offset_of!(Bus, register), 16);
        assert_eq!(std::mem::offset_of!(Bus, data), 32);
        assert_eq!(std::mem::offset_of!(Bus, port), 52);
        assert_eq!(std::mem::offset_of!(Bus, use_port), 56);
    }
}
