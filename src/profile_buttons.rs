//! Dedicated Corsair profile buttons. Only the profile bit is interpreted;
//! ordinary keyboard/mouse input stays with the Windows HID driver.
use hidapi::{DeviceInfo, HidApi, HidDevice};
use std::{
    ffi::CString,
    time::{Duration, Instant},
};

// Protocol facts: ckb-next keymap.c / device.h (NXP profswitch is key 70,
// report 03), and OpenLinkHub darkcorergbproseWU.go (Bragi button 0x80).
// These are key indices, not LED addresses (the K95 profile LED is 0x7d).
pub const K95_PROFILE_KEY: usize = 70;
pub const K95_BRIGHTNESS_KEY: usize = 71;
pub const K95_LOCK_KEY: usize = 96;
pub fn k95_control_key(key: usize) -> bool {
    matches!(key, K95_PROFILE_KEY | K95_BRIGHTNESS_KEY | K95_LOCK_KEY)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyboardAction {
    Profile,
    Brightness,
    WindowsLock,
}
#[derive(Default)]
struct KeyboardEdges {
    down: [bool; 3],
}
impl KeyboardEdges {
    fn update(&mut self, report: &[u8], fresh: bool) -> Vec<KeyboardAction> {
        if fresh && report.is_empty() {
            *self = Self::default();
            return vec![];
        }
        if report.len() != 64 || report[0] != 3 {
            return vec![];
        }
        let mut actions = Vec::new();
        for (i, (key, action)) in [
            (K95_PROFILE_KEY, KeyboardAction::Profile),
            (K95_BRIGHTNESS_KEY, KeyboardAction::Brightness),
            (K95_LOCK_KEY, KeyboardAction::WindowsLock),
        ]
        .into_iter()
        .enumerate()
        {
            let pressed = report[1 + key / 8] & (1 << (key % 8)) != 0;
            if pressed && !self.down[i] && !fresh {
                actions.push(action);
            }
            self.down[i] = pressed;
        }
        actions
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Kind {
    Keyboard,
    MouseUsb,
    MouseWireless(u8),
}

impl Kind {
    pub fn source(self) -> &'static str {
        match self {
            Self::Keyboard => "corsair:k95-platinum",
            _ => "corsair:dark-core-pro-se",
        }
    }
    fn pressed(self, report: &[u8]) -> Option<bool> {
        match self {
            Self::Keyboard if report.len() == 64 && report[0] == 3 => {
                Some(report[1 + K95_PROFILE_KEY / 8] & (1 << (K95_PROFILE_KEY % 8)) != 0)
            }
            // Windows preserves numbered report IDs. Bragi mouse events use
            // 00 02 over USB and a receiver device selector (01/02) wirelessly.
            Self::MouseUsb if matches!(report.len(), 6 | 64) && report[..2] == [0, 2] => {
                Some(report[2] & 0x80 != 0)
            }
            Self::MouseWireless(selector)
                if matches!(report.len(), 6 | 64) && selector <= 4 && report[0] == selector && report[1] == 2 =>
            {
                Some(report[2] & 0x80 != 0)
            }
            _ => None,
        }
    }
}

#[derive(Default)]
struct Edge {
    down: bool,
}
impl Edge {
    fn update(&mut self, pressed: bool) -> bool {
        let fire = pressed && !self.down;
        self.down = pressed;
        fire
    }
}

pub struct Input {
    kind: Kind,
    path: Option<CString>,
    device: Option<HidDevice>,
    edge: Edge,
    keyboard_edges: KeyboardEdges,
    macro_mask: u8,
    retry: Option<Instant>,
    events: u64,
    reports: u64,
    error: Option<String>,
}
impl Default for Input {
    fn default() -> Self {
        Self::new(Kind::Keyboard)
    }
}
impl Input {
    pub fn new(kind: Kind) -> Self {
        Self {
            kind,
            path: None,
            device: None,
            edge: Edge::default(),
            keyboard_edges: KeyboardEdges::default(),
            macro_mask: 0,
            retry: None,
            events: 0,
            reports: 0,
            error: None,
        }
    }
    pub fn discover(&mut self, api: &HidApi, control: &DeviceInfo) {
        // Windows exposes the receiver's notification endpoint as FF42:2
        // on interface 3; Linux calls it interface 2. Match the collection,
        // and the physical device's serial, rather than an interface number.
        let (page, usage) = match self.kind {
            // Verified on the user's K95 HID descriptor: FFC0:2 has input
            // report 03; FFC2:3 has report 0E (command replies, not keys).
            Kind::Keyboard => (0xffc0, 2),
            _ => (0xff42, 2),
        };
        let candidates: Vec<_> = api
            .device_list()
            .filter(|d| {
                d.vendor_id() == control.vendor_id()
                    && d.product_id() == control.product_id()
                    && d.usage_page() == page
                    && d.usage() == usage
                    && d.serial_number() == control.serial_number()
            })
            .collect();
        let path = if candidates.len() == 1 {
            Some(candidates[0].path().to_owned())
        } else {
            None
        };
        if self.path != path {
            self.stop();
            self.path = path;
        }
    }
    pub fn clear(&mut self) {
        self.stop();
        self.path = None;
    }
    pub fn stop(&mut self) {
        self.device = None;
        self.edge = Edge::default();
        self.keyboard_edges = KeyboardEdges::default();
        self.macro_mask = 0;
        self.retry = None;
        self.error = None;
    }
    // Nonblocking, bounded reads. This handle is a different HID collection
    // from lighting commands, so it cannot consume their replies.
    pub fn poll(&mut self, active: bool) -> u32 {
        let kind = self.kind;
        let mut edge = std::mem::take(&mut self.edge);
        let mut events = 0;
        let mut reports = 0;
        let ok = self.read_reports(active, |report, fresh| {
            if let Some(pressed) = kind.pressed(report) {
                reports += 1;
                if edge.update(pressed) && !fresh {
                    events += 1;
                }
            }
        });
        if ok {
            self.edge = edge;
        } else {
            events = 0;
        }
        self.reports += reports;
        self.events += events as u64;
        events
    }
    pub fn poll_keyboard(&mut self, active: bool, gkeys: bool) -> Vec<KeyboardAction> {
        if !matches!(self.kind, Kind::Keyboard) {
            return vec![];
        }
        let mut edges = std::mem::take(&mut self.keyboard_edges);
        let mut actions = Vec::new();
        let mut reports = 0;
        let mut macro_masks = Vec::new();
        let ok = self.read_reports(active, |report, fresh| {
            if report.len() == 64 && report[0] == 3 {
                reports += 1;
            }
            actions.extend(edges.update(report, fresh));
            if gkeys && !fresh {
                if let Some(mask) = crate::stream_deck::mask(report) { macro_masks.push(mask); }
            }
        });
        if ok {
            self.keyboard_edges = edges;
        } else {
            actions.clear();
        }
        self.reports += reports;
        self.events += actions.len() as u64;
        if gkeys {
            if ok {
                for mask in macro_masks { self.macro_mask = mask; crate::stream_deck::publish(true, mask); }
                crate::stream_deck::publish(true, self.macro_mask);
            } else { self.macro_mask = 0; crate::stream_deck::publish(false, 0); }
        }
        actions
    }
    pub fn read_reports(&mut self, active: bool, mut receive: impl FnMut(&[u8], bool)) -> bool {
        if !active {
            self.stop();
            return false;
        }
        let Some(path) = &self.path else {
            self.error = Some("Interface do botão de perfil não encontrada".into());
            return false;
        };
        if self
            .retry
            .is_some_and(|t| t.elapsed() < Duration::from_secs(2))
        {
            return false;
        }
        let fresh = self.device.is_none();
        if fresh {
            match HidApi::new().and_then(|api| api.open_path(path)) {
                Ok(device) => {
                    self.device = Some(device);
                    self.error = None;
                    self.retry = None;
                }
                Err(e) => {
                    self.error = Some(e.to_string());
                    self.retry = Some(Instant::now());
                    return false;
                }
            }
        }
        if fresh {
            receive(&[], true);
        }
        let mut drained = false;
        for _ in 0..64 {
            let mut data = [0; 128];
            match self.device.as_ref().unwrap().read_timeout(&mut data, 0) {
                Ok(0) => {
                    drained = true;
                    break;
                }
                Ok(n) => {
                    receive(&data[..n], fresh);
                }
                Err(e) => {
                    self.device = None;
                    self.edge = Edge::default();
                    self.error = Some(e.to_string());
                    self.retry = Some(Instant::now());
                    return false;
                }
            }
        }
        drained
    }
    pub fn status(&self, active: bool) -> serde_json::Value {
        serde_json::json!({"source": self.kind.source(), "active": active,
            "listening": self.device.is_some(), "available": self.path.is_some(),
            "presses": self.events, "reports": self.reports, "error": self.error})
    }
}

pub fn diagnostics() -> Result<serde_json::Value, String> {
    let api = HidApi::new().map_err(|e| e.to_string())?;
    let bindings: Vec<_> = api.device_list().filter_map(|d| {
        let kind = if crate::button_devices::control(d.vendor_id(),d.product_id(),d.interface_number(),d.usage_page(),d.usage()).is_some() { Kind::Keyboard } else { match (d.product_id(), d.usage_page(), d.usage()) {
            (0x1b7e | 0x1b80, 0xff42, 1) => Kind::MouseUsb,
            (0x0a3e, 0xff42, 1) => Kind::MouseWireless(255),
            _ => return None,
        }};
        if d.vendor_id() != 0x1b1c { return None; }
        let mut input = Input::new(kind);
        input.discover(&api, d);
        let mut status = input.status(false);
        if let Some(k) = crate::button_devices::keyboard(d.vendor_id(),d.product_id()) { status["source"] = serde_json::json!(k.id); }
        else if d.product_id() == 0x1b80 { status["source"] = serde_json::json!("corsair:dark-core-pro"); }
        Some(serde_json::json!({"transport": format!("{kind:?}"), "status": status}))
    }).collect();
    Ok(
        serde_json::json!({"bindings": bindings, "interfaces": api.device_list()
        .filter(|d| d.vendor_id() == 0x1b1c && (crate::button_devices::keyboard(d.vendor_id(),d.product_id()).is_some() || matches!(d.product_id(), 0x1b7e | 0x1b80 | 0x0a3e)))
        .map(|d| serde_json::json!({
            "product": d.product_string(), "pid": format!("{:04X}", d.product_id()),
            "interface": d.interface_number(), "usagePage": d.usage_page(), "usage": d.usage(),
            "path": d.path().to_string_lossy(),
            "open": if d.usage_page() >= 0xff00 { d.open_device(&api).map(|_| "ok".to_string()).unwrap_or_else(|e| e.to_string()) } else { "Windows HID".into() }
        })).collect::<Vec<_>>() }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn controls(keys: &[usize]) -> [u8; 64] {
        let mut report = [0; 64];
        report[0] = 3;
        for key in keys {
            report[1 + key / 8] |= 1 << (key % 8);
        }
        report
    }
    #[test]
    fn each_k95_control_fires_once_until_released_even_with_other_keys_held() {
        let mut edges = KeyboardEdges::default();
        let all = controls(&[K95_PROFILE_KEY, K95_BRIGHTNESS_KEY, K95_LOCK_KEY, 5]);
        assert_eq!(
            edges.update(&all, false),
            [
                KeyboardAction::Profile,
                KeyboardAction::Brightness,
                KeyboardAction::WindowsLock
            ]
        );
        assert!(edges.update(&all, false).is_empty());
        assert!(edges
            .update(&controls(&[K95_PROFILE_KEY, K95_LOCK_KEY, 5]), false)
            .is_empty());
        assert_eq!(edges.update(&all, false), [KeyboardAction::Brightness]);
        assert!(edges.update(&controls(&[]), false).is_empty());
        assert_eq!(
            edges.update(&controls(&[K95_LOCK_KEY]), false),
            [KeyboardAction::WindowsLock]
        );
        assert!(edges.update(&controls(&[K95_LOCK_KEY]), false).is_empty());
    }
    #[test]
    fn queued_held_controls_and_ordinary_abnt2_keys_do_not_trigger_actions() {
        let mut edges = KeyboardEdges::default();
        let all = controls(&[K95_PROFILE_KEY, K95_BRIGHTNESS_KEY, K95_LOCK_KEY]);
        assert!(edges.update(&all, true).is_empty());
        assert!(edges.update(&all, false).is_empty());
        assert!(edges.update(&controls(&[]), false).is_empty());
        for key in 0..152 {
            if k95_control_key(key) {
                continue;
            }
            assert!(edges.update(&controls(&[key]), false).is_empty());
        }
        for report in [&[3; 10][..], &[0x0e; 64], &[1; 64]] {
            assert!(edges.update(report, false).is_empty());
        }
        assert_eq!(
            edges.update(&controls(&[K95_BRIGHTNESS_KEY]), false),
            [KeyboardAction::Brightness]
        );
    }

    #[test]
    fn headset_capture_notifications_never_trigger_a_mouse_profile_action() {
        for selector in 0..=4 {
            for status in 0..=1 {
                let mut report = [0; 64];
                report[..4].copy_from_slice(&[3, selector, 2, status]);
                assert_eq!(Kind::MouseUsb.pressed(&report), None);
                assert_eq!(Kind::MouseWireless(2).pressed(&report), None);
            }
        }
    }

    fn k95(down: bool) -> [u8; 64] {
        let mut packet = [0; 64];
        packet[0] = 3;
        // NXP input key 70, not the LED address 0x7d.
        if down {
            packet[9] = 0x40;
        }
        packet
    }
    #[test]
    fn only_profile_bit_changes_trigger_edges() {
        let mut edge = Edge::default();
        for (packet, expected) in [
            (k95(false), false),
            (k95(true), true),
            (k95(true), false),
            (k95(false), false),
            (k95(true), true),
        ] {
            assert_eq!(
                edge.update(Kind::Keyboard.pressed(&packet).unwrap()),
                expected
            );
        }
        let mut unrelated = k95(false);
        unrelated[9] = 0x80;
        unrelated[16] = 0x20;
        assert_eq!(Kind::Keyboard.pressed(&unrelated), Some(false));
        assert_eq!(Kind::Keyboard.pressed(&[3; 10]), None);
        assert_eq!(Kind::Keyboard.pressed(&[0x0e; 64]), None);
        assert_eq!(Kind::Keyboard.pressed(&[1; 64]), None);
    }
    #[test]
    fn dark_core_profile_works_with_other_buttons_held() {
        let mut edge = Edge::default();
        for (mask, expected) in [
            (1, false),
            (0x81, true),
            (0x83, false),
            (3, false),
            (0x83, true),
        ] {
            let report = [0, 2, mask, 0, 0, 0];
            assert_eq!(
                edge.update(Kind::MouseUsb.pressed(&report).unwrap()),
                expected
            );
        }
    }
    #[test]
    fn receiver_rejects_keyboard_battery_and_command_responses() {
        for selector in [1, 2] {
            assert_eq!(
                Kind::MouseWireless(selector).pressed(&[selector, 2, 0x80, 0, 0, 0]),
                Some(true)
            );
            assert_eq!(
                Kind::MouseWireless(selector).pressed(&[selector, 2, 0x60, 0, 0, 0]),
                Some(false)
            );
        }
        for report in [
            [3, 2, 0x80, 0, 0, 0],
            [1, 1, 0x80, 0, 0, 0],
            [1, 9, 0x80, 0, 0, 0],
        ] {
            // Battery notifications have a different type (01) and cannot
            // generate a release or press in the profile state machine.
            assert_eq!(Kind::MouseWireless(2).pressed(&report), None);
        }
        assert_eq!(Kind::MouseUsb.pressed(&[0, 2, 0x80]), None);
        assert_eq!(Kind::MouseUsb.pressed(&[2, 2, 0x80, 0, 0, 0]), None);
        for wrong in [0,1,3,4,255] {
            assert_eq!(Kind::MouseWireless(2).pressed(&[wrong,2,0x80,0,0,0]),None);
        }
        assert_eq!(Kind::MouseWireless(255).pressed(&[2,2,0x80,0,0,0]),None);
        assert_eq!(Kind::MouseUsb.pressed(&[0,2,0x80,0,0,0,0]),None);
    }
    #[test]
    fn reconnect_baseline_does_not_repeat_a_held_button() {
        let mut edge = Edge::default();
        // Priming records the baseline but deliberately ignores its edge.
        edge.update(true);
        assert!(!edge.update(true));
        assert!(!edge.update(false));
        assert!(edge.update(true));
    }
    #[test]
    fn inactive_capture_closes_and_resets_without_firing() {
        let mut input = Input::new(Kind::Keyboard);
        input.edge.update(true);
        input.error = Some("disconnected".into());
        assert_eq!(input.poll(false), 0);
        assert!(!input.edge.down);
        assert!(input.error.is_none());
        assert_eq!(input.status(false)["listening"], false);
    }
}
