//! Narrow transport for the official signed PawnIO sensor modules.
use std::ffi::c_void;
type Execute = unsafe extern "system" fn(
    usize,
    *const u8,
    *const u64,
    usize,
    *mut u64,
    usize,
    *mut usize,
) -> i32;
type Close = unsafe extern "system" fn(usize) -> i32;
#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryExW(path: *const u16, file: usize, flags: u32) -> usize;
    fn GetProcAddress(module: usize, name: *const u8) -> *const ();
    fn FreeLibrary(module: usize) -> i32;
    fn CreateMutexW(attr: *const c_void, owner: i32, name: *const u16) -> usize;
    fn WaitForSingleObject(handle: usize, ms: u32) -> u32;
    fn ReleaseMutex(handle: usize) -> i32;
    fn CloseHandle(handle: usize) -> i32;
}
pub struct Module {
    dll: usize,
    handle: usize,
    execute: Execute,
    close: Close,
    mutex: usize,
}
pub struct Lock(usize);
impl Drop for Lock {
    fn drop(&mut self) {
        unsafe {
            ReleaseMutex(self.0);
        }
    }
}
impl Drop for Module {
    fn drop(&mut self) {
        unsafe {
            (self.close)(self.handle);
            CloseHandle(self.mutex);
            FreeLibrary(self.dll);
        }
    }
}
impl Module {
    pub fn open(blob: &[u8], bus: &str) -> Result<Self, String> {
        unsafe {
            let path = std::env::current_exe()
                .map_err(|e| e.to_string())?
                .with_file_name("PawnIOLib.dll");
            let wide: Vec<_> = path
                .to_string_lossy()
                .encode_utf16()
                .chain(Some(0))
                .collect();
            let dll = LoadLibraryExW(wide.as_ptr(), 0, 0x100 | 0x800);
            if dll == 0 {
                return Err("PawnIOLib.dll indisponível".into());
            }
            macro_rules! symbol {
                ($name:literal,$ty:ty) => {{
                    let p = GetProcAddress(dll, concat!($name, "\0").as_ptr());
                    if p.is_null() {
                        FreeLibrary(dll);
                        return Err("PawnIO incompatível".into());
                    }
                    std::mem::transmute::<*const (), $ty>(p)
                }};
            }
            let open = symbol!("pawnio_open", unsafe extern "system" fn(*mut usize) -> i32);
            let load = symbol!(
                "pawnio_load",
                unsafe extern "system" fn(usize, *const u8, usize) -> i32
            );
            let execute = symbol!("pawnio_execute", Execute);
            let close = symbol!("pawnio_close", Close);
            let mut handle = 0;
            let status = open(&mut handle);
            if status < 0 {
                FreeLibrary(dll);
                return Err(format!("PawnIO {status:08X}. Abra como administrador."));
            }
            let status = load(handle, blob.as_ptr(), blob.len());
            if status < 0 {
                close(handle);
                FreeLibrary(dll);
                return Err(format!("Módulo PawnIO {status:08X}"));
            }
            let name: Vec<_> = format!("Global\\{bus}\0").encode_utf16().collect();
            let mutex = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
            if mutex == 0 {
                close(handle);
                FreeLibrary(dll);
                return Err("Bloqueio do barramento indisponível".into());
            }
            Ok(Self {
                dll,
                handle,
                execute,
                close,
                mutex,
            })
        }
    }
    pub fn lock(&self) -> Result<Lock, String> {
        match unsafe { WaitForSingleObject(self.mutex, 1000) } {
            0 | 0x80 => Ok(Lock(self.mutex)),
            _ => Err("Barramento ocupado por outro controlador".into()),
        }
    }
    pub fn call(&self, name: &[u8], input: &[u64], output: &mut [u64]) -> Result<(), String> {
        let mut count = 0;
        let status = unsafe {
            (self.execute)(
                self.handle,
                name.as_ptr(),
                input.as_ptr(),
                input.len(),
                output.as_mut_ptr(),
                output.len(),
                &mut count,
            )
        };
        if status < 0 {
            return Err(format!("PawnIO {status:08X}"));
        }
        if count != output.len() {
            return Err("Resposta PawnIO incompleta".into());
        }
        Ok(())
    }
}
