//! Opt-in, device-bound standard HID buttons. No vendor output, audio writes,
//! keyboard suppression or interpretation of microphone/capture notifications.
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex, OnceLock},
    time::{Duration, Instant},
};

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Binding {
    pub source: String,
    pub control: String,
    pub action: Action,
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Action {
    Profile,
    Brightness,
}
#[derive(Clone, Serialize)]
pub struct Device {
    pub source: String,
    pub name: String,
    pub controls: Vec<String>,
}
#[derive(Default)]
struct Edge {
    armed: bool,
    down: Option<Instant>,
}
impl Edge {
    fn update(&mut self, down: bool, now: Instant) -> bool {
        if down {
            if self.armed && self.down.is_none() {
                self.down = Some(now);
            }
            return false;
        }
        let fire = self.armed
            && self.down.take().is_some_and(|start| {
                now.checked_duration_since(start).is_some_and(|d| {
                    (Duration::from_millis(15)..=Duration::from_secs(2)).contains(&d)
                })
            });
        self.armed = true;
        fire
    }
}
#[derive(Default)]
pub struct Service {
    devices: HashMap<usize, Device>,
    bindings: Vec<Binding>,
    edges: HashMap<(String, String), Edge>,
    revision: u64,
    sequence: u64,
    pending: HashMap<u64, (Instant, u64, Binding)>,
    error: Option<String>,
    last_seen: Option<(String, String)>,
}
pub type Shared = Arc<Mutex<Service>>;

fn valid_control(control: &str) -> bool {
    matches!(control, "mouse4" | "mouse5") || (13..=24).any(|n| control == format!("F{n}"))
}
fn collection(path: &str) -> &str {
    // Raw Input and hidapi append different interface-class GUIDs (and
    // sometimes \\KBD). Keep the complete physical instance and collection.
    path.split("#{").next().unwrap_or(path)
}
impl Service {
    pub fn configure(&mut self, bindings: Vec<Binding>) -> Result<u64, String> {
        if bindings.len() > 64
            || bindings.iter().enumerate().any(|(i, b)| {
                b.source.len() > 4096
                    || !b.source.starts_with("raw:")
                    || !valid_control(&b.control)
                    || bindings[..i]
                        .iter()
                        .any(|other| other.source == b.source && other.control == b.control)
            })
        {
            return Err("Associação de botão inválida".into());
        }
        if self.bindings != bindings {
            self.bindings = bindings;
            self.edges.clear(); // Never inherit a held press across rebinding.
            self.pending.clear();
            self.revision += 1;
        }
        Ok(self.revision)
    }
    pub fn status(&self) -> serde_json::Value {
        let mut devices: Vec<_> = self.devices.values().collect();
        devices.sort_by(|a, b| a.source.cmp(&b.source));
        serde_json::json!({"devices":devices,"revision":self.revision,"error":self.error,"lastSeen":self.last_seen})
    }
    fn replace_devices(&mut self, devices: HashMap<usize, Device>) {
        // Clear gestures on every topology change, including reused Windows handles.
        self.devices = devices;
        self.edges.clear();
        self.pending.clear();
        self.revision += 1;
        self.last_seen = None;
    }
    fn event(
        &mut self,
        handle: usize,
        control: &str,
        down: bool,
        now: Instant,
    ) -> Option<serde_json::Value> {
        if handle == 0 {
            return None;
        }
        let device = self.devices.get(&handle)?;
        if !device.controls.iter().any(|c| c == control) {
            return None;
        }
        // An ambiguous identity is never allowed to operate another device.
        if self
            .devices
            .values()
            .filter(|d| d.source == device.source)
            .count()
            != 1
        {
            return None;
        }
        self.last_seen = Some((device.source.clone(), control.into()));
        let binding = self
            .bindings
            .iter()
            .find(|b| b.source == device.source && b.control == control)?
            .clone();
        let key = (binding.source.clone(), binding.control.clone());
        if !self.edges.entry(key).or_default().update(down, now) {
            return None;
        }
        if self.pending.len() >= 64 {
            self.pending.clear();
        }
        self.sequence += 1;
        self.pending
            .insert(self.sequence, (now, self.revision, binding));
        Some(serde_json::json!({"id":self.sequence}))
    }
    pub fn take(&mut self, id: u64, now: Instant) -> Option<Binding> {
        let (created, revision, binding) = self.pending.remove(&id)?;
        if revision != self.revision
            || now.checked_duration_since(created)? > Duration::from_millis(250)
            || !self.bindings.contains(&binding)
            || self
                .devices
                .values()
                .filter(|d| d.source == binding.source)
                .count()
                != 1
        {
            return None;
        }
        Some(binding)
    }
}
fn keyboard_event(vkey: u16, flags: u16, message: u32) -> Option<(String, bool)> {
    if !(0x7c..=0x87).contains(&vkey) || flags & !7 != 0 {
        return None;
    }
    let down = flags & 1 == 0;
    if !matches!(
        (down, message),
        (true, 0x100 | 0x104) | (false, 0x101 | 0x105)
    ) {
        return None;
    }
    Some((format!("F{}", vkey - 0x7c + 13), down))
}
fn mouse_events(flags: u16) -> Vec<(&'static str, bool)> {
    let mut result = Vec::new();
    for (control, down, up) in [("mouse4", 0x40, 0x80), ("mouse5", 0x100, 0x200)] {
        match flags & (down | up) {
            value if value == down => result.push((control, true)),
            value if value == up => result.push((control, false)),
            _ => {} // Conflicting transitions are not a click.
        }
    }
    result
}

// Raw Input identifies the originating collection. We do not use a global
// GetAsyncKeyState fallback, hook, NOLEGACY flag or SendInput.
mod native {
    use super::*;
    use windows::{
        core::w,
        Win32::{
            Foundation::{HWND, LPARAM, LRESULT, WPARAM},
            System::LibraryLoader::GetModuleHandleW,
            UI::{Input::*, WindowsAndMessaging::*},
        },
    };
    struct Runtime {
        state: Shared,
        emit: Box<dyn Fn(serde_json::Value) + Send + Sync>,
    }
    static RUNTIME: OnceLock<Runtime> = OnceLock::new();

    unsafe fn inventory() -> Result<HashMap<usize, Device>, String> {
        let size = std::mem::size_of::<RAWINPUTDEVICELIST>() as u32;
        let mut count = 0;
        if GetRawInputDeviceList(None, &mut count, size) == u32::MAX || count > 1024 {
            return Err("Falha ao enumerar dispositivos de entrada".into());
        }
        let mut list = vec![RAWINPUTDEVICELIST::default(); count as usize];
        let n = GetRawInputDeviceList(Some(list.as_mut_ptr()), &mut count, size);
        if n == u32::MAX || n as usize > list.len() {
            return Err("Lista de entrada mudou; tente novamente".into());
        }
        let mut result = HashMap::new();
        let hid = hidapi::HidApi::new().ok();
        for entry in &list[..n as usize] {
            if entry.hDevice.is_invalid()
                || ![RIM_TYPEKEYBOARD, RIM_TYPEMOUSE].contains(&entry.dwType)
            {
                continue;
            }
            let mut count = 0;
            if GetRawInputDeviceInfoW(Some(entry.hDevice), RIDI_DEVICENAME, None, &mut count)
                == u32::MAX
                || count == 0
                || count > 4096
            {
                continue;
            }
            let mut name = vec![0u16; count as usize];
            let n = GetRawInputDeviceInfoW(
                Some(entry.hDevice),
                RIDI_DEVICENAME,
                Some(name.as_mut_ptr().cast()),
                &mut count,
            );
            if n == u32::MAX || n as usize > name.len() {
                continue;
            }
            let path = String::from_utf16_lossy(&name[..n as usize])
                .trim_end_matches('\0')
                .to_ascii_lowercase();
            // Restrict persistent bindings to physical HID paths with VID/PID.
            if !path.starts_with("\\\\?\\hid#") || !path.contains("vid_") || !path.contains("pid_")
            {
                continue;
            }
            let keyboard = entry.dwType == RIM_TYPEKEYBOARD;
            let mut info = RID_DEVICE_INFO {
                cbSize: std::mem::size_of::<RID_DEVICE_INFO>() as u32,
                ..Default::default()
            };
            let mut bytes = info.cbSize;
            if GetRawInputDeviceInfoW(
                Some(entry.hDevice),
                RIDI_DEVICEINFO,
                Some((&mut info as *mut RID_DEVICE_INFO).cast()),
                &mut bytes,
            ) == u32::MAX
                || info.dwType != entry.dwType
            {
                continue;
            }
            let kind = if keyboard { "Teclado" } else { "Mouse" };
            let product = path.split('#').nth(1).unwrap_or("HID").to_ascii_uppercase();
            let controls: Vec<String> = if keyboard {
                (13..=24).map(|n| format!("F{n}")).collect()
            } else {
                [4, 5]
                    .into_iter()
                    .filter(|n| *n <= info.Anonymous.mouse.dwNumberOfButtons)
                    .map(|n| format!("mouse{n}"))
                    .collect()
            };
            if controls.is_empty() {
                continue;
            }
            let product_name = hid
                .as_ref()
                .and_then(|api| {
                    api.device_list().find(|d| {
                        collection(&d.path().to_string_lossy())
                            .eq_ignore_ascii_case(collection(&path))
                    })
                })
                .and_then(|d| d.product_string())
                .filter(|name| !name.trim().is_empty());
            result.insert(
                entry.hDevice.0 as usize,
                Device {
                    source: format!("raw:{}:{path}", if keyboard { "keyboard" } else { "mouse" }),
                    name: product_name.map_or_else(
                        || format!("{kind} HID · {product}"),
                        |name| format!("{name} · {kind}"),
                    ),
                    controls,
                },
            );
        }
        Ok(result)
    }
    unsafe fn refresh(runtime: &Runtime) {
        let mut state = runtime.state.lock().unwrap();
        // Failure invalidates all sources instead of retaining stale handles.
        match inventory() {
            Ok(devices) => {
                state.replace_devices(devices);
                state.error = None;
            }
            Err(error) => {
                state.replace_devices(HashMap::new());
                state.error = Some(error);
            }
        }
    }
    unsafe fn read(runtime: &Runtime, handle: HRAWINPUT) {
        let header = std::mem::size_of::<RAWINPUTHEADER>() as u32;
        let mut size = 0;
        if GetRawInputData(handle, RID_INPUT, None, &mut size, header) == u32::MAX {
            return;
        }
        // Fixed aligned storage: variable-length vendor HID packets are ignored.
        if size < header || size as usize > std::mem::size_of::<RAWINPUT>() {
            return;
        }
        let expected = size;
        let mut raw = RAWINPUT::default();
        if GetRawInputData(
            handle,
            RID_INPUT,
            Some((&mut raw as *mut RAWINPUT).cast()),
            &mut size,
            header,
        ) != expected
            || size != expected
            || raw.header.dwSize != expected
            || raw.header.hDevice.is_invalid()
        {
            return;
        }
        let now = Instant::now();
        let source = raw.header.hDevice.0 as usize;
        let mut events = Vec::new();
        match raw.header.dwType {
            1 if expected as usize
                >= std::mem::size_of::<RAWINPUTHEADER>() + std::mem::size_of::<RAWKEYBOARD>() =>
            {
                let key = raw.data.keyboard;
                if let Some((control, down)) = keyboard_event(key.VKey, key.Flags, key.Message) {
                    events.push((control, down));
                }
            }
            0 if expected as usize
                >= std::mem::size_of::<RAWINPUTHEADER>() + std::mem::size_of::<RAWMOUSE>() =>
            {
                events.extend(
                    mouse_events(raw.data.mouse.Anonymous.Anonymous.usButtonFlags)
                        .into_iter()
                        .map(|(c, d)| (c.into(), d)),
                );
            }
            _ => return,
        }
        for (control, down) in events {
            let action = runtime
                .state
                .lock()
                .unwrap()
                .event(source, &control, down, now);
            if let Some(action) = action {
                (runtime.emit)(action);
            }
        }
    }
    unsafe extern "system" fn procedure(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        if let Some(runtime) = RUNTIME.get() {
            match message {
                WM_INPUT_DEVICE_CHANGE => refresh(runtime),
                WM_INPUT => read(runtime, HRAWINPUT(l.0 as *mut _)),
                _ => {}
            }
        }
        // Required for foreground Raw Input cleanup; preserve native input.
        DefWindowProcW(hwnd, message, w, l)
    }
    unsafe fn run() -> Result<(), String> {
        let instance = GetModuleHandleW(None).map_err(|e| e.to_string())?;
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: instance.into(),
            lpszClassName: w!("FreeRGB.StandardButtons"),
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return Err("Falha ao registrar janela de entrada".into());
        }
        let window = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            class.lpszClassName,
            w!(""),
            WINDOW_STYLE::default(),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(instance.into()),
            None,
        )
        .map_err(|e| e.to_string())?;
        let devices = [2, 6].map(|usage| RAWINPUTDEVICE {
            usUsagePage: 1,
            usUsage: usage,
            dwFlags: RIDEV_INPUTSINK | RIDEV_DEVNOTIFY,
            hwndTarget: window,
        });
        RegisterRawInputDevices(&devices, std::mem::size_of::<RAWINPUTDEVICE>() as u32)
            .map_err(|e| e.to_string())?;
        refresh(RUNTIME.get().unwrap());
        let mut message = MSG::default();
        loop {
            let result = GetMessageW(&mut message, None, 0, 0).0;
            if result == -1 {
                return Err("Falha no monitor de entrada".into());
            }
            if result == 0 {
                break;
            }
            DispatchMessageW(&message);
        }
        Ok(())
    }
    pub fn start(state: Shared, emit: impl Fn(serde_json::Value) + Send + Sync + 'static) {
        if RUNTIME
            .set(Runtime {
                state: state.clone(),
                emit: Box::new(emit),
            })
            .is_err()
        {
            return;
        }
        std::thread::spawn(move || {
            if let Err(error) = unsafe { run() } {
                let mut state = state.lock().unwrap();
                state.replace_devices(HashMap::new());
                state.error = Some(error);
            }
        });
    }
    pub fn diagnostics() -> Result<serde_json::Value, String> {
        let devices = unsafe { inventory() }?;
        let mut service = Service::default();
        service.replace_devices(devices);
        Ok(service.status())
    }
}
pub use native::{diagnostics, start};

#[cfg(test)]
mod tests {
    use super::*;
    fn device(source: &str) -> Device {
        Device {
            source: source.into(),
            name: "Same name".into(),
            controls: vec!["mouse4".into(), "F13".into()],
        }
    }
    fn binding(source: &str) -> Binding {
        Binding {
            source: source.into(),
            control: "mouse4".into(),
            action: Action::Profile,
        }
    }
    fn setup() -> Service {
        let mut s = Service::default();
        s.replace_devices(HashMap::from([(1, device("raw:a")), (2, device("raw:b"))]));
        s.configure(vec![binding("raw:a")]).unwrap();
        s
    }
    #[test]
    fn only_explicit_bound_device_can_act_and_requires_release_after_registration() {
        let mut s = setup();
        let t = Instant::now();
        for h in [0, 1, 2, 999] {
            assert!(s.event(h, "mouse4", true, t).is_none());
        }
        assert!(s.event(1, "mouse4", false, t).is_none());
        assert!(s.event(1, "mouse4", true, t).is_none());
        assert!(s
            .event(1, "mouse4", true, t + Duration::from_millis(30))
            .is_none());
        assert!(s
            .event(2, "mouse4", false, t + Duration::from_millis(80))
            .is_none());
        assert!(s
            .event(1, "mouse4", false, t + Duration::from_millis(80))
            .is_some());
        assert!(s
            .event(1, "mouse4", false, t + Duration::from_millis(90))
            .is_none());
    }
    #[test]
    fn rebind_disconnect_ambiguity_and_expired_holds_cancel_gestures() {
        for mode in 0..4 {
            let mut s = setup();
            let t = Instant::now();
            s.event(1, "mouse4", false, t);
            s.event(1, "mouse4", true, t);
            match mode {
                0 => {
                    s.configure(vec![]).unwrap();
                    s.configure(vec![binding("raw:a")]).unwrap();
                }
                1 => s.replace_devices(HashMap::from([(1, device("raw:a"))])),
                2 => s.replace_devices(HashMap::from([(1, device("raw:a")), (2, device("raw:a"))])),
                _ => {}
            }
            assert!(s
                .event(1, "mouse4", false, t + Duration::from_secs(3))
                .is_none());
        }
    }
    #[test]
    fn no_default_actions_and_no_audio_or_lock_action_can_be_deserialized() {
        let mut s = Service::default();
        s.replace_devices(HashMap::from([(1, device("raw:a"))]));
        for down in [false, true, false] {
            assert!(s.event(1, "mouse4", down, Instant::now()).is_none());
        }
        for action in ["mute", "unmute", "mic", "sound", "windowsLock"] {
            assert!(serde_json::from_value::<Binding>(
                serde_json::json!({"source":"raw:a","control":"mouse4","action":action})
            )
            .is_err());
        }
        assert!(s
            .configure(vec![binding("raw:a"), binding("raw:a")])
            .is_err());
        let mut b = binding("raw:a");
        b.control = "mouse1".into();
        assert!(s.configure(vec![b]).is_err());
    }
    #[test]
    fn ordinary_input_capture_and_vendor_reports_are_not_button_events() {
        for key in 0..=255 {
            if !(0x7c..=0x87).contains(&key) {
                assert!(keyboard_event(key, 0, 0x100).is_none());
            }
        }
        for flags in [1, 2, 4, 8, 16, 32, 0x400, 0x800, 0xc0, 0x300] {
            assert!(mouse_events(flags).is_empty());
        }
        assert_eq!(mouse_events(0x40), vec![("mouse4", true)]);
        assert_eq!(mouse_events(0x200), vec![("mouse5", false)]);
        assert!(keyboard_event(0x7c, 1, 0x100).is_none());
        assert!(keyboard_event(0x7c, 8, 0x100).is_none());
        assert_eq!(keyboard_event(0x87, 1, 0x101), Some(("F24".into(), false)));
    }
    #[test]
    fn product_labels_share_only_the_exact_physical_collection_not_a_model_name() {
        let raw = "\\\\?\\hid#vid_1b1c&pid_1b2d&col01#instance-a#{raw-guid}";
        let hid = "\\\\?\\hid#vid_1b1c&pid_1b2d&col01#instance-a#{hid-guid}\\KBD";
        assert_eq!(collection(raw), collection(hid));
        assert_ne!(
            collection(raw),
            collection(&raw.replace("instance-a", "instance-b"))
        );
        assert_ne!(collection(raw), collection(&raw.replace("col01", "col02")));
    }
    #[test]
    fn consumed_actions_are_single_use_fresh_and_invalidated_by_topology_or_binding_changes() {
        for mode in 0..5 {
            let mut s = setup();
            let t = Instant::now();
            s.event(1, "mouse4", false, t);
            s.event(1, "mouse4", true, t);
            let event = s
                .event(1, "mouse4", false, t + Duration::from_millis(80))
                .unwrap();
            let id = event["id"].as_u64().unwrap();
            match mode {
                1 => {
                    s.configure(vec![]).unwrap();
                }
                2 => s.replace_devices(HashMap::from([(1, device("raw:a"))])),
                3 => s.replace_devices(HashMap::new()),
                _ => {}
            }
            let after = t + Duration::from_millis(if mode == 4 { 400 } else { 100 });
            assert_eq!(s.take(id, after).is_some(), mode == 0);
            assert!(s.take(id, after).is_none());
        }
    }
}
