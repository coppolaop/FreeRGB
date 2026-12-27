//! The microphone LED follows the Virtuoso capture endpoint, not another mic.
use std::time::{Duration, Instant};
use windows::Win32::{
    Devices::FunctionDiscovery::{
        PKEY_DeviceInterface_FriendlyName, PKEY_Device_DeviceDesc, PKEY_Device_FriendlyName,
    },
    Foundation::PROPERTYKEY,
    Media::Audio::{Endpoints::IAudioEndpointVolume, *},
    System::Com::{StructuredStorage::PropVariantToString, *},
    UI::Shell::PropertiesSystem::IPropertyStore,
};

#[derive(Clone, serde::Deserialize)]
#[serde(default)]
pub struct Config {
    pub enabled: bool,
    pub muted: [u8; 3],
    pub unmuted: [u8; 3],
}
impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: true,
            muted: [255, 0, 0],
            unmuted: [0, 255, 0],
        }
    }
}
#[derive(Default)]
pub struct Monitor {
    pub config: Config,
    muted: Option<bool>,
    checked: Option<Instant>,
    error: Option<String>,
    source: Option<String>,
}
impl Monitor {
    pub fn color(&self) -> [u8; 3] {
        if !self.config.enabled {
            return [0; 3];
        }
        match self.muted {
            Some(true) => self.config.muted,
            Some(false) => self.config.unmuted,
            None => [0; 3], // Never advertise a live mic when its state is unknown.
        }
    }
    pub fn poll(&mut self) {
        self.poll_with(Instant::now(), &mut WindowsCapture);
    }
    pub fn button_observation(&self) -> Option<crate::headset_button::Observed> {
        Some(crate::headset_button::Observed {
            source: self.source.clone()?,
            muted: self.muted?,
            when: self.checked?,
        })
    }
    pub fn invalidate(&mut self) {
        self.checked = None;
    }
    // ReadMute deliberately exposes no setter. Capture start/stop, HID input,
    // reconnection, profile edits and retries never authorize audio changes.
    fn poll_with(&mut self, now: Instant, audio: &mut impl ReadMute) {
        if self
            .checked
            .is_some_and(|t| now.saturating_duration_since(t) < Duration::from_millis(250))
        {
            return;
        }
        self.checked = Some(now);
        match audio.read_muted() {
            Ok((source, muted)) => {
                self.muted = Some(muted);
                self.source = Some(source);
                self.error = None;
            }
            Err(error) => {
                self.muted = None;
                self.source = None;
                self.error = Some(error);
            }
        }
    }
    pub fn status(&self) -> serde_json::Value {
        serde_json::json!({"muted": self.muted, "error": self.error})
    }
}

trait ReadMute {
    fn read_muted(&mut self) -> Result<(String, bool), String>;
}
struct WindowsCapture;
impl ReadMute for WindowsCapture {
    fn read_muted(&mut self) -> Result<(String, bool), String> {
        let _com = crate::Apartment::init()?;
        let (source, audio) = identified_endpoint().map_err(|e| e.to_string())?;
        unsafe { audio.GetMute() }
            .map(|muted| (source, muted.as_bool()))
            .map_err(|e| e.to_string())
    }
}

struct Capture {
    device: IMMDevice,
    name: String,
    interface: String,
    description: String,
}
impl Capture {
    fn compatible(&self) -> bool {
        headset_input(&[&self.name, &self.interface, &self.description])
    }
}

fn headset_input(names: &[&str]) -> bool {
    names.iter().any(|name| {
        let name = name.to_lowercase();
        name.contains("virtuoso") || (name.contains("corsair") && name.contains("slipstream"))
    })
}

fn selected_input(compatible: impl Iterator<Item = bool>) -> Result<usize, &'static str> {
    let matches: Vec<_> = compatible
        .enumerate()
        .filter_map(|(i, yes)| yes.then_some(i))
        .collect();
    match matches.as_slice() {
        [index] => Ok(*index),
        [] => Err("Microfone Virtuoso/Slipstream não encontrado entre as entradas ativas do Windows"),
        _ => Err("Mais de um microfone Virtuoso/Slipstream ativo no Windows; não foi possível identificar uma única entrada"),
    }
}

fn property(store: &IPropertyStore, key: &PROPERTYKEY) -> String {
    unsafe {
        let Ok(value) = store.GetValue(key) else {
            return String::new();
        };
        let mut text = [0u16; 512];
        if PropVariantToString(&value, &mut text).is_err() {
            return String::new();
        }
        let len = text.iter().position(|c| *c == 0).unwrap_or(text.len());
        String::from_utf16_lossy(&text[..len])
    }
}

fn capture_inputs() -> windows::core::Result<Vec<Capture>> {
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let endpoints = enumerator.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)?;
        let mut inputs = Vec::new();
        for i in 0..endpoints.GetCount()? {
            let device = endpoints.Item(i)?;
            // A missing property on a webcam/virtual mic must not hide the headset.
            let Ok(store) = device.OpenPropertyStore(STGM_READ) else {
                continue;
            };
            inputs.push(Capture {
                name: property(&store, &PKEY_Device_FriendlyName),
                interface: property(&store, &PKEY_DeviceInterface_FriendlyName),
                description: property(&store, &PKEY_Device_DeviceDesc),
                device,
            });
        }
        Ok(inputs)
    }
}

pub(crate) fn endpoint() -> windows::core::Result<IAudioEndpointVolume> {
    identified_endpoint().map(|(_, audio)| audio)
}
pub(crate) fn identified_endpoint() -> windows::core::Result<(String, IAudioEndpointVolume)> {
    let inputs = capture_inputs()?;
    let index = selected_input(inputs.iter().map(Capture::compatible)).map_err(|message| {
        windows::core::Error::new(windows::core::HRESULT(0x80070490u32 as i32), message)
    })?;
    unsafe {
        let id = inputs[index].device.GetId()?;
        let text = id.to_string();
        CoTaskMemFree(Some(id.0.cast()));
        Ok((text?, inputs[index].device.Activate(CLSCTX_ALL, None)?))
    }
}

// Read-only validation can run alongside the app: no HID discovery, LED writes
// or audio changes, and no dependence on the default/virtual microphone.
pub fn diagnostics() -> Result<serde_json::Value, String> {
    let _com = crate::Apartment::init()?;
    let inputs = capture_inputs().map_err(|e| e.to_string())?;
    let index = selected_input(inputs.iter().map(Capture::compatible))?;
    let audio: IAudioEndpointVolume =
        unsafe { inputs[index].device.Activate(CLSCTX_ALL, None) }.map_err(|e| e.to_string())?;
    let muted = unsafe { audio.GetMute() }
        .map_err(|e| e.to_string())?
        .as_bool();
    Ok(serde_json::json!({
        "inputs": inputs.iter().map(|input| serde_json::json!({
            "name": input.name, "interface": input.interface,
            "description": input.description, "compatible": input.compatible(),
        })).collect::<Vec<_>>(),
        "selected": inputs[index].name, "muted": muted,
    }))
}

// Opt-in hardware diagnosis: notification collections only, no HID writes,
// no audio capture and no mute setter. Records protocol events, not sound.
pub fn input_trace() -> Result<serde_json::Value, String> {
    let _com = crate::Apartment::init()?;
    let api = hidapi::HidApi::new().map_err(|e| e.to_string())?;
    let mut ports = Vec::new();
    let mut interfaces = Vec::new();
    for info in api.device_list().filter(|d| {
        d.vendor_id() == 0x1b1c
            && matches!(d.product_id(), 0x0a3d | 0x0a3e)
            && d.usage_page() == 0xff42
            && d.usage() == 2
    }) {
        if let Ok(device) = info.open_device(&api) {
            interfaces
                .push(serde_json::json!({"pid": info.product_id(), "name": info.product_string()}));
            ports.push((info.product_id(), device));
        }
    }
    if ports.is_empty() {
        return Err("Interface de notificações do headset não encontrada".into());
    }
    let start = Instant::now();
    let mut events = Vec::new();
    let mut checked = None::<Instant>;
    let mut saved = None::<Instant>;
    let mut dropped = 0usize;
    loop {
        for (pid, device) in &ports {
            for _ in 0..32 {
                let mut report = [0; 128];
                match device.read_timeout(&mut report, 0) {
                    Ok(0) => break,
                    Ok(n) => {
                        if events.len() < 10000 {
                            events.push(serde_json::json!({"ms": start.elapsed().as_millis(), "kind": "hid", "pid": pid, "report": &report[..n]}));
                        } else {
                            dropped += 1;
                        }
                    }
                    Err(error) => {
                        events.push(serde_json::json!({"ms": start.elapsed().as_millis(), "kind": "hid-error", "error": error.to_string()}));
                        break;
                    }
                }
            }
        }
        if checked.is_none_or(|t| t.elapsed() >= Duration::from_millis(100)) {
            let result = endpoint().map_err(|e| e.to_string()).and_then(|audio| {
                unsafe { audio.GetMute() }
                    .map(|value| value.as_bool())
                    .map_err(|e| e.to_string())
            });
            events.push(serde_json::json!({"ms": start.elapsed().as_millis(), "kind": "mute", "state": result}));
            checked = Some(Instant::now());
        }
        let complete = start.elapsed() >= Duration::from_secs(180)
            || std::path::Path::new("target/microphone-input-trace-stop").exists();
        if complete || saved.is_none_or(|t| t.elapsed() >= Duration::from_secs(1)) {
            let value = serde_json::json!({"complete": complete, "interfaces": interfaces, "events": events, "dropped": dropped});
            std::fs::write(
                "target/microphone-input-trace.json",
                serde_json::to_vec_pretty(&value).unwrap(),
            )
            .map_err(|e| e.to_string())?;
            saved = Some(Instant::now());
            if complete {
                return Ok(value);
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeCapture {
        muted: bool,
        recording: bool,
        connected: bool,
        reads: usize,
        last_notification: Vec<u8>,
    }
    impl FakeCapture {
        fn new(muted: bool) -> Self {
            Self {
                muted,
                recording: false,
                connected: true,
                reads: 0,
                last_notification: vec![],
            }
        }
        fn recording(&mut self, active: bool) {
            self.recording = active;
            self.last_notification = vec![0; 64];
            self.last_notification[..4].copy_from_slice(&[3, 1, 2, u8::from(active)]);
        }
        fn physical_button(&mut self) {
            self.muted = !self.muted;
        }
    }
    impl ReadMute for FakeCapture {
        fn read_muted(&mut self) -> Result<(String, bool), String> {
            self.reads += 1;
            if !self.connected {
                return Err("Entrada indisponível".into());
            }
            Ok(("headset-endpoint".into(), self.muted))
        }
    }

    #[test]
    fn starting_and_stopping_whatsapp_style_capture_never_mutes_or_unmutes() {
        for initial in [false, true] {
            let mut audio = FakeCapture::new(initial);
            let mut monitor = Monitor::default();
            let start = Instant::now();
            for step in 0..1000 {
                audio.recording(step % 2 == 0);
                monitor.poll_with(start + Duration::from_millis(step * 300), &mut audio);
                assert_eq!(
                    audio.muted, initial,
                    "capture transition must preserve native mute"
                );
                assert_eq!(monitor.muted, Some(initial));
                assert_eq!(
                    monitor.color(),
                    if initial { [255, 0, 0] } else { [0, 255, 0] }
                );
            }
        }
    }

    #[test]
    fn native_physical_button_changes_are_observed_once_and_never_undone() {
        let mut audio = FakeCapture::new(false);
        let mut monitor = Monitor::default();
        let start = Instant::now();
        audio.recording(true);
        monitor.poll_with(start, &mut audio);
        assert!(!audio.muted);
        for press in 1..=20 {
            audio.physical_button();
            let expected = audio.muted;
            for step in 0..10 {
                monitor.poll_with(
                    start + Duration::from_millis(press * 3000 + step * 300),
                    &mut audio,
                );
                assert_eq!(audio.muted, expected);
                assert_eq!(monitor.muted, Some(expected));
            }
        }
    }

    #[test]
    fn unreadable_endpoint_retries_reconnect_and_profile_edits_never_change_native_mute() {
        for initial in [false, true] {
            let mut audio = FakeCapture::new(initial);
            let mut monitor = Monitor::default();
            let start = Instant::now();
            for step in 0..100 {
                audio.connected = step % 3 == 0;
                monitor.config.enabled = step % 2 == 0;
                monitor.config.muted = [step as u8, 15, 30];
                monitor.config.unmuted = [10, step as u8, 5];
                monitor.poll_with(start + Duration::from_millis(step * 300), &mut audio);
                assert_eq!(audio.muted, initial);
                assert_eq!(monitor.muted, audio.connected.then_some(initial));
                if !audio.connected {
                    assert_eq!(monitor.color(), [0; 3]);
                }
            }
        }
    }

    #[test]
    fn queued_duplicate_malformed_and_random_notifications_cannot_authorize_audio_changes() {
        for initial in [false, true] {
            let mut audio = FakeCapture::new(initial);
            let mut monitor = Monitor::default();
            let start = Instant::now();
            let mut random = 0x194f03u32;
            for step in 0..10000 {
                audio.last_notification = vec![0; (step % 129) as usize];
                for byte in &mut audio.last_notification {
                    random = random.wrapping_mul(1664525).wrapping_add(1013904223);
                    *byte = (random >> 24) as u8;
                }
                // Include repeated packets that the old two-byte matcher
                // wrongly accepted, including other peripheral selectors.
                if step % 2 == 0 {
                    audio.last_notification = vec![3, (step % 5) as u8, 2, 1, 0, 0];
                }
                monitor.poll_with(start + Duration::from_millis(step * 300), &mut audio);
                assert_eq!(audio.muted, initial);
                assert_eq!(monitor.muted, Some(initial));
            }
        }
    }

    #[test]
    fn polling_throttle_never_replays_or_restores_cached_mute() {
        let mut audio = FakeCapture::new(false);
        let mut monitor = Monitor::default();
        let start = Instant::now();
        monitor.poll_with(start, &mut audio);
        audio.physical_button();
        monitor.poll_with(start + Duration::from_millis(100), &mut audio);
        assert!(audio.muted);
        assert_eq!(audio.reads, 1);
        monitor.poll_with(start + Duration::from_millis(250), &mut audio);
        assert!(audio.muted);
        assert_eq!(monitor.muted, Some(true));
        assert_eq!(audio.reads, 2);
    }
    #[test]
    fn wireless_receiver_name_identifies_the_headset_input() {
        assert!(headset_input(&[
            "Microfone do Headset (CORSAIR Slipstream Multi-Device Receiver)"
        ]));
        assert!(headset_input(&["Microphone (CORSAIR VIRTUOSO SE)"]));
        assert!(headset_input(&[
            "Meu microfone",
            "CORSAIR Slipstream Multi-Device Receiver"
        ]));
        assert!(headset_input(&[
            "Meu microfone",
            "",
            "CORSAIR VIRTUOSO USB"
        ]));
        assert!(!headset_input(&["Microfone (Voicemod)"]));
        assert!(!headset_input(&["Microfone (XWF-1080P)"]));
        assert!(!headset_input(&["CORSAIR outro produto"]));
        assert!(!headset_input(&["Slipstream outro fabricante"]));
    }
    #[test]
    fn receiver_input_is_selected_without_using_an_unrelated_default_mic() {
        let inputs = [
            "Microfone (Voicemod)",
            "Microfone do Headset (CORSAIR Slipstream Multi-Device Receiver)",
            "Microfone (XWF-1080P)",
        ];
        assert_eq!(
            selected_input(inputs.iter().map(|name| headset_input(&[name]))),
            Ok(1)
        );
        assert!(selected_input([false, false].into_iter())
            .unwrap_err()
            .contains("não encontrado"));
        assert!(selected_input([true, false, true].into_iter())
            .unwrap_err()
            .contains("Mais de um"));
    }
    #[test]
    fn indicator_uses_state_and_custom_colors_independent_of_global_brightness() {
        let mut monitor = Monitor::default();
        assert_eq!(monitor.color(), [0; 3]);
        monitor.muted = Some(true);
        assert_eq!(monitor.color(), [255, 0, 0]);
        monitor.muted = Some(false);
        assert_eq!(monitor.color(), [0, 255, 0]);
        monitor.config.unmuted = [5, 20, 30];
        assert_eq!(monitor.color(), [5, 20, 30]);
        monitor.config.enabled = false;
        assert_eq!(monitor.color(), [0; 3]);
    }
}
