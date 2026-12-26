//! NVAPI thermal and fan interfaces. Driver capabilities are checked at runtime.
use std::sync::OnceLock;
type Query = unsafe extern "C" fn(u32) -> *const ();
type FanFn = unsafe extern "C" fn(usize, *mut Control) -> i32;
#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryExW(path: *const u16, file: usize, flags: u32) -> usize;
    fn GetProcAddress(module: usize, name: *const u8) -> *const ();
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Item {
    id: u32,
    level: u32,
    mode: u32,
    reserved: [u32; 8],
}
#[repr(C)]
#[derive(Clone, Copy)]
struct Control {
    version: u32,
    reserved: u32,
    count: u32,
    padding: [u32; 8],
    items: [Item; 32],
}
impl Default for Control {
    fn default() -> Self {
        Self {
            version: ((1 << 16) | std::mem::size_of::<Self>()) as u32,
            reserved: 0,
            count: 0,
            padding: [0; 8],
            items: [Item::default(); 32],
        }
    }
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct StatusItem {
    id: u32,
    rpm: u32,
    min: u32,
    max: u32,
    level: u32,
    reserved: [u32; 8],
}
#[repr(C)]
struct Status {
    version: u32,
    count: u32,
    reserved: [u64; 4],
    items: [StatusItem; 32],
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Temp {
    controller: u32,
    min: u32,
    max: u32,
    current: u32,
    target: u32,
}
#[repr(C)]
struct Thermal {
    version: u32,
    count: u32,
    sensors: [Temp; 3],
}
pub struct Gpu {
    query: Query,
    handle: usize,
    pub identity: String,
}
static QUERY: OnceLock<Option<Query>> = OnceLock::new();
fn load() -> Option<Query> {
    unsafe {
        let path: Vec<_> = "nvapi64.dll\0".encode_utf16().collect();
        let dll = LoadLibraryExW(path.as_ptr(), 0, 0x800);
        if dll == 0 {
            return None;
        }
        let ptr = GetProcAddress(dll, c"nvapi_QueryInterface".as_ptr().cast());
        if ptr.is_null() {
            return None;
        }
        let query = std::mem::transmute::<*const (), Query>(ptr);
        let init = query(0x0150e828);
        if init.is_null()
            || std::mem::transmute::<*const (), unsafe extern "C" fn() -> i32>(init)() != 0
        {
            return None;
        }
        Some(query)
    }
}
impl Gpu {
    pub fn discover() -> Result<Self, String> {
        let query = QUERY
            .get_or_init(load)
            .as_ref()
            .copied()
            .ok_or("Driver NVIDIA indisponível")?;
        unsafe {
            let p = query(0xe5ac921f);
            let pci = query(0x2ddfb66e);
            if p.is_null() || pci.is_null() {
                return Err("NVAPI sem enumeração".into());
            }
            let enumerate = std::mem::transmute::<
                *const (),
                unsafe extern "C" fn(*mut usize, *mut u32) -> i32,
            >(p);
            let ids = std::mem::transmute::<
                *const (),
                unsafe extern "C" fn(usize, *mut u32, *mut u32, *mut u32, *mut u32) -> i32,
            >(pci);
            let mut handles = [0; 64];
            let mut count = 0;
            if enumerate(handles.as_mut_ptr(), &mut count) != 0 || count > 64 {
                return Err("Falha de enumeração NVIDIA".into());
            }
            // Current native support is explicitly scoped to the validated PCI model.
            for handle in handles.into_iter().take(count as usize) {
                let (mut id, mut sub, mut rev, mut ext) = (0, 0, 0, 0);
                if ids(handle, &mut id, &mut sub, &mut rev, &mut ext) == 0
                    && id == 0x278610de
                    && sub == 0x51361462
                {
                    return Ok(Self {
                        query,
                        handle,
                        identity: format!("{id:08x}:{sub:08x}"),
                    });
                }
            }
            Err("GPU sem controlador térmico nativo compatível".into())
        }
    }
    fn control(&self) -> Result<Control, String> {
        unsafe {
            let p = (self.query)(0x814b209f);
            if p.is_null() {
                return Err("Driver sem controle de ventoinhas".into());
            }
            let call = std::mem::transmute::<*const (), FanFn>(p);
            let mut c = Control::default();
            let status = call(self.handle, &mut c);
            if status != 0 || c.count > 32 {
                return Err(format!("NVAPI controle {status}"));
            }
            Ok(c)
        }
    }
    pub fn telemetry(
        &self,
    ) -> Result<(Vec<(String, f64)>, Vec<(u32, u32, f64, f64, f64, bool)>), String> {
        unsafe {
            let mut temps = Vec::new();
            let p = (self.query)(0xe3640a56);
            if !p.is_null() {
                let call = std::mem::transmute::<
                    *const (),
                    unsafe extern "C" fn(usize, i32, *mut Thermal) -> i32,
                >(p);
                let mut t = Thermal {
                    version: (2 << 16) | std::mem::size_of::<Thermal>() as u32,
                    count: 0,
                    sensors: [Temp::default(); 3],
                };
                if call(self.handle, 15, &mut t) == 0 && t.count <= 3 {
                    for s in t.sensors.into_iter().take(t.count as usize) {
                        if (1..125).contains(&s.current) {
                            temps.push((format!("GPU · sensor {}", s.target), s.current as f64));
                        }
                    }
                }
            }
            let p = (self.query)(0x35aed5e8);
            if p.is_null() {
                return Ok((temps, vec![]));
            }
            let call = std::mem::transmute::<
                *const (),
                unsafe extern "C" fn(usize, *mut Status) -> i32,
            >(p);
            let mut s = Status {
                version: (1 << 16) | std::mem::size_of::<Status>() as u32,
                count: 0,
                reserved: [0; 4],
                items: [StatusItem::default(); 32],
            };
            let status = call(self.handle, &mut s);
            if status != 0 || s.count > 32 {
                return Err(format!("NVAPI ventoinhas {status}"));
            }
            let c = self.control().ok();
            let can_write = !(self.query)(0xa58971a5).is_null();
            let fans = s
                .items
                .into_iter()
                .take(s.count as usize)
                .map(|f| {
                    let compatible = can_write
                        && c.as_ref().is_some_and(|c| {
                            c.items[..c.count as usize].iter().any(|i| i.id == f.id)
                        })
                        && f.min.max(30) <= f.max
                        && f.max <= 100;
                    (
                        f.id,
                        f.rpm,
                        f.level as f64,
                        f.min.max(30) as f64,
                        f.max as f64,
                        compatible,
                    )
                })
                .collect();
            Ok((temps, fans))
        }
    }
    pub fn set(&self, id: u32, duty: Option<f64>) -> Result<(), String> {
        let mut c = self.control()?;
        let item = c.items[..c.count as usize]
            .iter_mut()
            .find(|i| i.id == id)
            .ok_or("Canal NVIDIA ausente")?;
        if let Some(value) = duty {
            if !value.is_finite() || !(30.0..=100.0).contains(&value) {
                return Err("Velocidade GPU fora dos limites".into());
            }
            item.mode = 1;
            item.level = value.round() as u32;
        } else {
            item.mode = 0;
            item.level = 0;
        }
        unsafe {
            let p = (self.query)(0xa58971a5);
            if p.is_null() {
                return Err("NVAPI escrita indisponível".into());
            }
            let call = std::mem::transmute::<*const (), FanFn>(p);
            let status = call(self.handle, &mut c);
            if status != 0 {
                return Err(format!("NVAPI escrita {status}"));
            }
        }
        let verify = self.control()?;
        let actual = verify.items[..verify.count as usize]
            .iter()
            .find(|i| i.id == id)
            .ok_or("Canal ausente na confirmação")?;
        if actual.mode != u32::from(duty.is_some()) {
            return Err("GPU não confirmou o modo solicitado".into());
        }
        Ok(())
    }
}
