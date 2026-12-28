//! Experimental FreeRGB iCUE v4 ABI adapter. No physical input is generated.
use std::{
    ffi::{c_char, c_void, CStr},
    io::Write,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
};
type Handler = unsafe extern "C" fn(*mut c_void, *const c_void);
static CONNECTED: AtomicBool = AtomicBool::new(false);
static EVENT: Mutex<Option<(Handler, usize)>> = Mutex::new(None);
fn log(s: &str) {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(p) = exe.parent() {
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(p.join("freergb-bridge.log"))
            {
                let _ = writeln!(f, "{s}");
            }
        }
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Version(i32, i32, i32);
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Details {
    client: Version,
    server: Version,
    host: Version,
}
fn details() -> Details {
    Details {
        client: Version(4, 0, 18),
        server: Version(4, 0, 19),
        host: Version(5, 54, 46),
    }
}
#[repr(C)]
pub struct State {
    state: i32,
    details: Details,
}
#[repr(C)]
pub struct Device {
    kind: i32,
    id: [u8; 128],
    serial: [u8; 128],
    model: [u8; 128],
    leds: i32,
    channels: i32,
}
const ID: &[u8] = b"FreeRGB-K95-Platinum-GKeys";
fn text(s: &[u8]) -> [u8; 128] {
    let mut a = [0; 128];
    a[..s.len().min(127)].copy_from_slice(&s[..s.len().min(127)]);
    a
}
fn device() -> Device {
    Device {
        kind: 1,
        id: text(ID),
        serial: text(b"FreeRGB-prototype"),
        model: text(b"K95 RGB PLATINUM"),
        leds: 168,
        channels: 0,
    }
}
unsafe fn valid(id: *const c_char) -> bool {
    !id.is_null() && CStr::from_ptr(id).to_bytes() == ID
}
#[repr(C)]
struct Connection {
    id: [u8; 128],
    connected: bool,
}
#[repr(C)]
struct Event {
    id: i32,
    data: *const c_void,
}
#[repr(C)]
pub struct Filter {
    mask: i32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Array {
    items: *mut i32,
    count: u32,
}
#[repr(C)]
pub union Value {
    integer: i32,
    array: Array,
}
#[repr(C)]
pub struct Property {
    kind: i32,
    value: Value,
}
#[no_mangle]
pub unsafe extern "C" fn CorsairConnect(cb: Option<Handler>, ctx: *mut c_void) -> i32 {
    log("Connect");
    let Some(cb) = cb else { return 4 };
    if CONNECTED.swap(true, Ordering::SeqCst) {
        return 5;
    }
    let ctx = ctx as usize;
    let generation = GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    std::thread::spawn(move || transport(cb, ctx, generation));
    0
}
#[no_mangle]
pub unsafe extern "C" fn CorsairGetSessionDetails(out: *mut Details) -> i32 {
    log("SessionDetails");
    if out.is_null() {
        return 4;
    }
    *out = details();
    0
}
#[no_mangle]
pub extern "C" fn CorsairDisconnect() -> i32 {
    log("Disconnect");
    CONNECTED.store(false, Ordering::SeqCst);
    GENERATION.fetch_add(1, Ordering::SeqCst);
    ONLINE.store(false, Ordering::SeqCst);
    *EVENT.lock().unwrap() = None;
    0
}
#[no_mangle]
pub unsafe extern "C" fn CorsairGetDevices(
    f: *const Filter,
    max: i32,
    out: *mut Device,
    n: *mut i32,
) -> i32 {
    log("GetDevices");
    if f.is_null() || n.is_null() || max < 0 || (max > 0 && out.is_null()) {
        return 4;
    }
    *n = 0;
    if !CONNECTED.load(Ordering::SeqCst) {
        return 1;
    }
    if max > 0 && (*f).mask & 1 != 0 {
        *out = device();
        *n = 1;
    }
    0
}
#[no_mangle]
pub unsafe extern "C" fn CorsairGetDeviceInfo(id: *const c_char, out: *mut Device) -> i32 {
    log("DeviceInfo");
    if out.is_null() {
        return 4;
    }
    if !valid(id) {
        return 6;
    }
    *out = device();
    0
}
#[no_mangle]
pub unsafe extern "C" fn CorsairSubscribeForEvents(cb: Option<Handler>, ctx: *mut c_void) -> i32 {
    log("Subscribe");
    let Some(cb) = cb else { return 4 };
    *EVENT.lock().unwrap() = Some((cb, ctx as usize));
    let generation = GENERATION.load(Ordering::SeqCst);
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(250));
        if ONLINE.load(Ordering::SeqCst) && GENERATION.load(Ordering::SeqCst) == generation {
            emit_connection(true);
        }
    });
    0
}
#[no_mangle]
pub extern "C" fn CorsairUnsubscribeFromEvents() -> i32 {
    *EVENT.lock().unwrap() = None;
    0
}
#[no_mangle]
pub unsafe extern "C" fn CorsairGetDevicePropertyInfo(
    id: *const c_char,
    p: i32,
    _index: u32,
    kind: *mut i32,
    flags: *mut u32,
) -> i32 {
    log(&format!("PropertyInfo {p}"));
    if !valid(id) {
        return 6;
    }
    if kind.is_null() || flags.is_null() {
        return 4;
    }
    *kind = if p == 1 || p == 8 { 17 } else { 1 };
    *flags = 1;
    if [1, 6, 7, 8].contains(&p) {
        0
    } else {
        5
    }
}
#[no_mangle]
pub unsafe extern "C" fn CorsairReadDeviceProperty(
    id: *const c_char,
    p: i32,
    _index: u32,
    out: *mut Property,
) -> i32 {
    log(&format!("ReadProperty {p}"));
    if !valid(id) {
        return 6;
    }
    if out.is_null() {
        return 4;
    }
    let vals = match p {
        1 => vec![6, 7, 8],
        8 => vec![1, 2, 3, 4, 5, 6],
        6 | 7 => {
            *out = Property {
                kind: 1,
                value: Value {
                    integer: if p == 6 { 5 } else { 6 },
                },
            };
            return 0;
        }
        _ => return 5,
    };
    let mut vals = vals.into_boxed_slice();
    let arr = Array {
        items: vals.as_mut_ptr(),
        count: vals.len() as u32,
    };
    std::mem::forget(vals);
    *out = Property {
        kind: 17,
        value: Value { array: arr },
    };
    0
}
#[no_mangle]
pub unsafe extern "C" fn CorsairFreeProperty(p: *mut Property) -> i32 {
    if p.is_null() {
        return 4;
    }
    if (*p).kind == 17 {
        let a = (*p).value.array;
        if !a.items.is_null() {
            drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(
                a.items,
                a.count as usize,
            )));
        }
        (*p).value = Value {
            array: Array {
                items: std::ptr::null_mut(),
                count: 0,
            },
        };
    }
    0
}
#[no_mangle]
pub unsafe extern "C" fn CorsairRequestControl(id: *const c_char, level: i32) -> i32 {
    log(&format!("RequestControl {level}"));
    if valid(id) {
        0
    } else {
        6
    }
}
#[no_mangle]
pub unsafe extern "C" fn CorsairReleaseControl(id: *const c_char) -> i32 {
    if valid(id) {
        0
    } else {
        6
    }
}
#[repr(C)]
pub struct Config {
    key: i32,
    intercept: bool,
}
#[no_mangle]
pub unsafe extern "C" fn CorsairConfigureKeyEvent(id: *const c_char, c: *const Config) -> i32 {
    if c.is_null() {
        return 4;
    }
    log(&format!(
        "Configure G{} intercepted={}",
        (*c).key,
        (*c).intercept
    ));
    if !valid(id) {
        6
    } else if (1..=6).contains(&(*c).key) {
        0
    } else {
        4
    }
}
#[no_mangle]
pub unsafe extern "C" fn CorsairGetLedPositions(
    _id: *const c_char,
    _max: i32,
    _out: *mut c_void,
    n: *mut i32,
) -> i32 {
    if n.is_null() {
        return 4;
    }
    *n = 0;
    0
}
#[no_mangle]
pub extern "C" fn CorsairSetLayerPriority(_p: u32) -> i32 {
    5
}
#[no_mangle]
pub extern "C" fn CorsairWriteDeviceProperty(
    _id: *const c_char,
    _p: i32,
    _i: u32,
    _v: *const Property,
) -> i32 {
    5
}
#[no_mangle]
pub extern "C" fn CorsairSetLedColors(_id: *const c_char, _n: i32, _v: *const c_void) -> i32 {
    5
}
#[no_mangle]
pub extern "C" fn CorsairSetLedColorsBuffer(_id: *const c_char, _n: i32, _v: *const c_void) -> i32 {
    5
}
#[no_mangle]
pub extern "C" fn CorsairGetLedColors(_id: *const c_char, _n: i32, _v: *mut c_void) -> i32 {
    5
}
#[no_mangle]
pub extern "C" fn CorsairGetLedLuidForKeyName(
    _id: *const c_char,
    _key: c_char,
    _out: *mut u32,
) -> i32 {
    5
}
#[no_mangle]
pub extern "C" fn CorsairSetLedColorsFlushBufferAsync(
    _cb: Option<unsafe extern "C" fn(*mut c_void, i32)>,
    _ctx: *mut c_void,
) -> i32 {
    5
}
// Transport helpers are private to the adapter, never exposed to SDK clients.
static ONLINE: AtomicBool = AtomicBool::new(false);
static GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
fn emit_connection(online: bool) {
    let h = *EVENT.lock().unwrap();
    if let Some((cb, ctx)) = h {
        let c = Connection {
            id: text(ID),
            connected: online,
        };
        let e = Event {
            id: 1,
            data: &c as *const _ as _,
        };
        log(if online {
            "Announce K95 connected"
        } else {
            "Announce K95 disconnected"
        });
        unsafe { cb(ctx as _, &e as *const _ as _) }
    }
}
#[repr(C)]
struct KeyEvent {
    id: [u8; 128],
    key: i32,
    pressed: bool,
}
fn emit_keys(previous: u8, current: u8) {
    for i in 0..6 {
        if (previous ^ current) & (1 << i) != 0 {
            let h = *EVENT.lock().unwrap();
            if let Some((cb, ctx)) = h {
                let key = KeyEvent {
                    id: text(ID),
                    key: i + 1,
                    pressed: current & (1 << i) != 0,
                };
                let e = Event {
                    id: 2,
                    data: &key as *const _ as _,
                };
                log(&format!(
                    "Forward G{} {}",
                    key.key,
                    if key.pressed { "down" } else { "up" }
                ));
                unsafe { cb(ctx as _, &e as *const _ as _) }
            }
        }
    }
}
fn transport(cb: Handler, ctx: usize, generation: u64) {
    use std::{
        io::Read,
        net::{SocketAddr, TcpStream},
        time::Duration,
    };
    while CONNECTED.load(Ordering::SeqCst) && GENERATION.load(Ordering::SeqCst) == generation {
        let Ok(mut stream) = TcpStream::connect_timeout(
            &SocketAddr::from(([127, 0, 0, 1], 28796)),
            Duration::from_millis(200),
        ) else {
            std::thread::sleep(Duration::from_millis(250));
            continue;
        };
        let _ = stream.set_read_timeout(Some(Duration::from_secs(1)));
        let mut hello = [0; 17];
        if stream.read_exact(&mut hello).is_err() || &hello != b"FreeRGB-GKeys-v1\n" {
            continue;
        }
        log("FreeRGB transport connected");
        let state = State {
            state: 6,
            details: details(),
        };
        unsafe { cb(ctx as _, &state as *const _ as _) }
        let mut previous = 0;
        loop {
            if !CONNECTED.load(Ordering::SeqCst) || GENERATION.load(Ordering::SeqCst) != generation
            {
                break;
            }
            let mut snapshot = [0; 2];
            match stream.read_exact(&mut snapshot) {
                Ok(()) => {
                    if GENERATION.load(Ordering::SeqCst) != generation {
                        return;
                    }
                    if snapshot[0] > 1 || snapshot[1] > 63 {
                        break;
                    }
                    let online = snapshot[0] == 1;
                    if ONLINE.swap(online, Ordering::SeqCst) != online {
                        emit_connection(online)
                    }
                    let mask = if online { snapshot[1] } else { 0 };
                    emit_keys(previous, mask);
                    previous = mask;
                }
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
                    ) =>
                {
                    continue
                }
                Err(_) => break,
            }
        }
        if !clear_connection(generation, previous) {
            return;
        }
        if CONNECTED.load(Ordering::SeqCst) && GENERATION.load(Ordering::SeqCst) == generation {
            let state = State {
                state: 5,
                details: details(),
            };
            unsafe { cb(ctx as _, &state as *const _ as _) }
        }
    }
}
fn clear_connection(generation: u64, previous: u8) -> bool {
    if GENERATION.load(Ordering::SeqCst) != generation {
        return false;
    }
    emit_keys(previous, 0);
    if ONLINE.swap(false, Ordering::SeqCst) {
        emit_connection(false);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    static RECEIVED: Mutex<Vec<(i32, bool)>> = Mutex::new(Vec::new());
    #[test]
    fn obsolete_connection_cannot_disconnect_the_new_session() {
        GENERATION.store(42, Ordering::SeqCst);
        ONLINE.store(true, Ordering::SeqCst);
        assert!(!clear_connection(41, 0));
        assert!(ONLINE.load(Ordering::SeqCst));
        ONLINE.store(false, Ordering::SeqCst);
    }
    unsafe extern "C" fn collect(_: *mut c_void, event: *const c_void) {
        let event = &*(event as *const Event);
        if event.id == 2 {
            let key = &*(event.data as *const KeyEvent);
            RECEIVED.lock().unwrap().push((key.key, key.pressed));
        }
    }
    #[test]
    fn all_six_keys_emit_press_release_without_repeating_held_keys() {
        *EVENT.lock().unwrap() = Some((collect, 0));
        RECEIVED.lock().unwrap().clear();
        emit_keys(0, 63);
        emit_keys(63, 63);
        emit_keys(63, 0);
        let received = RECEIVED.lock().unwrap().clone();
        assert_eq!(received.len(), 12);
        for key in 1..=6 {
            assert!(received.contains(&(key, true)));
            assert!(received.contains(&(key, false)));
        }
        *EVENT.lock().unwrap() = None;
        emit_keys(0, 63);
        assert_eq!(RECEIVED.lock().unwrap().len(), 12);
    }
    #[test]
    fn abi_layout_and_six_key_property() {
        unsafe {
            assert_eq!(std::mem::size_of::<Device>(), 396);
            assert_eq!(std::mem::size_of::<KeyEvent>(), 136);
            assert_eq!(std::mem::size_of::<Event>(), 16);
            assert_eq!(std::mem::size_of::<Property>(), 24);
            let id = std::ffi::CString::new(ID).unwrap();
            let mut prop = Property {
                kind: 0,
                value: Value { integer: 0 },
            };
            assert_eq!(CorsairReadDeviceProperty(id.as_ptr(), 8, 0, &mut prop), 0);
            assert_eq!(prop.kind, 17);
            let a = prop.value.array;
            assert_eq!(
                std::slice::from_raw_parts(a.items, a.count as usize),
                &[1, 2, 3, 4, 5, 6]
            );
            assert_eq!(CorsairFreeProperty(&mut prop), 0);
            assert_eq!(CorsairFreeProperty(&mut prop), 0);
            assert_eq!(
                CorsairReadDeviceProperty(std::ptr::null(), 8, 0, &mut prop),
                6
            );
            assert_eq!(
                CorsairReadDeviceProperty(id.as_ptr(), 8, 0, std::ptr::null_mut()),
                4
            );
        }
    }
}
