//! MSI Gaming X Trio 4070 (5136) only. All transactions are on the graphics
//! card's private LED controller. No DDC, flash or global SMBus scanning.
use crate::{Failures, Frame, Scan};
use std::{
    sync::OnceLock,
    time::{Duration, Instant},
};
const NAME: &str = "MSI RTX 4070 Gaming X Trio · NVAPI";
const WRITE_PAUSE: Duration = Duration::from_millis(20);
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
    color: ColorState,
    ready_at: Option<Instant>,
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
                        color: ColorState::default(),
                        ready_at: None,
                    });
                }
            }
        }
        None
    }
    fn write(&mut self, mut reg: u8, mut byte: u8) -> Result<(), String> {
        self.wait_ready();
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
        self.ready_at = Some(Instant::now() + WRITE_PAUSE);
        if status != 0 {
            return Err(format!("NVAPI {status} · registro {reg:02X}"));
        }
        Ok(())
    }
    pub fn wait_ready(&mut self) {
        if let Some(deadline) = self.ready_at.take() {
            std::thread::sleep(deadline.saturating_duration_since(Instant::now()));
        }
    }
    pub fn discover(scan: &mut Scan) -> Option<Self> {
        let gpu = Self::find()?;
        scan.inventory.push(format!(
            "{NAME} · PCI 10DE:2786 / 1462:5136 · ITE9 · cor por escrita"
        ));
        scan.targets.push(NAME.into());
        Some(gpu)
    }
    pub fn prepare(&mut self, frame: &Frame, failures: &mut Failures) {
        let mut color = std::mem::take(&mut self.color);
        if let Some(colors) = frame.get(NAME) {
            if let Err(error) = color.prepare(colors[0], |reg, value| self.write(reg, value)) {
                failures.insert(NAME.into(), error);
            }
        } else {
            color = ColorState::default();
        }
        self.color = color;
    }
    pub fn commit(&mut self, failures: &mut Failures) {
        let mut color = std::mem::take(&mut self.color);
        if let Err(error) = color.commit(|reg, value| self.write(reg, value)) {
            failures.insert(NAME.into(), error);
        }
        self.color = color;
    }
}
#[derive(Default)]
struct ColorState {
    last: Option<[u8; 3]>,
    pending: Option<[u8; 3]>,
}
impl ColorState {
    fn prepare(
        &mut self,
        color: [u8; 3],
        write: impl FnMut(u8, u8) -> Result<(), String>,
    ) -> Result<(), String> {
        self.pending = None;
        if self.last == Some(color) {
            return Ok(());
        }
        if let Err(error) = program_color(color, self.last, write) {
            self.last = None;
            return Err(error);
        }
        self.pending = Some(color);
        Ok(())
    }
    fn commit(
        &mut self,
        mut write: impl FnMut(u8, u8) -> Result<(), String>,
    ) -> Result<(), String> {
        if let Some(color) = self.pending.take() {
            // This is the only activation write. Never cache an uncommitted color.
            self.last = None;
            write(0x22, 0x13)?;
            self.last = Some(color);
        }
        Ok(())
    }
}
// ITE9 does not support color readback. PCI matching identifies the device.
// Only volatile lighting registers are written. Register 3F (save) is excluded.
fn program_color(
    color: [u8; 3],
    previous: Option<[u8; 3]>,
    mut write: impl FnMut(u8, u8) -> Result<(), String>,
) -> Result<(), String> {
    if previous.is_none() {
        write(0x2e, 0)?;
    }
    write(0x22, 0x1c)?;
    for (i, value) in color.into_iter().enumerate() {
        if previous.is_none_or(|last| last[i] != value) {
            write(0x30 + i as u8, value)?;
        }
    }
    if previous.is_none() {
        write(0x36, 100)?;
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn transport_retains_twenty_ms_between_writes_and_after_commit() {
        static CALLS: std::sync::Mutex<Vec<Instant>> = std::sync::Mutex::new(Vec::new());
        unsafe extern "C" fn query(_: u32) -> *const () {
            std::ptr::null()
        }
        unsafe extern "C" fn write(_: Handle, _: *mut Bus, _: *mut u32) -> i32 {
            CALLS.lock().unwrap().push(Instant::now());
            0
        }
        static MOCK: Api = Api { query, write };
        let mut gpu = Gpu {
            api: &MOCK,
            handle: 0,
            color: ColorState::default(),
            ready_at: None,
        };
        gpu.write(0x30, 42).unwrap();
        gpu.write(0x22, 0x13).unwrap();
        // Unrelated work may run here; the next GPU transaction still waits.
        gpu.wait_ready();
        let calls = CALLS.lock().unwrap();
        assert_eq!(calls.len(), 2);
        assert!(calls[1].duration_since(calls[0]) >= WRITE_PAUSE);
        assert!(calls[1].elapsed() >= WRITE_PAUSE);
    }
    #[test]
    fn direct_mode_sets_color_and_brightness_without_flash() {
        let mut writes = Vec::new();
        let mut state = ColorState::default();
        state
            .prepare([23, 45, 67], |r, v| {
                writes.push((r, v));
                Ok(())
            })
            .unwrap();
        assert_eq!(state.last, None);
        assert!(!writes.contains(&(0x22, 0x13)));
        state
            .commit(|r, v| {
                writes.push((r, v));
                Ok(())
            })
            .unwrap();
        assert_eq!(state.last, Some([23, 45, 67]));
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
        let result = program_color([0, 0, 0], None, |_, _| {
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
    fn confirmed_registers_are_reused_and_identical_frames_do_not_write() {
        let mut state = ColorState::default();
        state.prepare([10, 20, 30], |_, _| Ok(())).unwrap();
        state.commit(|_, _| Ok(())).unwrap();
        let mut writes = Vec::new();
        state
            .prepare([11, 20, 30], |r, v| {
                writes.push((r, v));
                Ok(())
            })
            .unwrap();
        assert_eq!(writes, vec![(0x22, 0x1c), (0x30, 11)]);
        state
            .commit(|r, v| {
                writes.push((r, v));
                Ok(())
            })
            .unwrap();
        assert_eq!(writes.len(), 3); // 60 ms of GPU pacing instead of 140 ms.
        state
            .prepare([11, 20, 30], |_, _| panic!("unchanged color"))
            .unwrap();
        state.commit(|_, _| panic!("unchanged color")).unwrap();
    }
    #[test]
    fn any_failed_write_forces_full_initialization_on_retry() {
        for fail_at in 1..=7 {
            let mut state = ColorState::default();
            let mut count = 0;
            let mut write = |_, _| {
                count += 1;
                if count == fail_at {
                    Err("transport".into())
                } else {
                    Ok(())
                }
            };
            let result = state
                .prepare([1, 2, 3], &mut write)
                .and_then(|()| state.commit(&mut write));
            assert!(result.is_err());
            assert_eq!(count, fail_at);
            assert_eq!(state.last, None);
            assert_eq!(state.pending, None);
            let mut retry = Vec::new();
            state
                .prepare([1, 2, 3], |r, v| {
                    retry.push((r, v));
                    Ok(())
                })
                .unwrap();
            state
                .commit(|r, v| {
                    retry.push((r, v));
                    Ok(())
                })
                .unwrap();
            assert_eq!(
                retry,
                vec![
                    (0x2e, 0),
                    (0x22, 0x1c),
                    (0x30, 1),
                    (0x31, 2),
                    (0x32, 3),
                    (0x36, 100),
                    (0x22, 0x13)
                ]
            );
        }
    }
    #[test]
    fn failed_delta_update_invalidates_previously_confirmed_registers() {
        let mut state = ColorState::default();
        state.prepare([10, 20, 30], |_, _| Ok(())).unwrap();
        state.commit(|_, _| Ok(())).unwrap();
        assert!(state
            .prepare([11, 20, 30], |r, _| if r == 0x30 {
                Err("transport".into())
            } else {
                Ok(())
            })
            .is_err());
        assert_eq!(state.last, None);
        state
            .commit(|_, _| panic!("must not activate a partial color"))
            .unwrap();
        let mut writes = Vec::new();
        state
            .prepare([11, 20, 30], |r, v| {
                writes.push((r, v));
                Ok(())
            })
            .unwrap();
        assert_eq!(writes.len(), 6);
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
