//! Volatile lighting, profile-button input routing and H115i thermal commands.
use crate::{sample, Frame, Scan};
use hidapi::{HidApi, HidDevice};
use std::collections::BTreeSet;
use std::ffi::CString;

const KB: &str = "K95 RGB Platinum · USB";
const PUMP: &str = "H115i Platinum · Bomba";
const FANS: &str = "H115i Platinum · ML140 (par)";

#[derive(Default)]
pub struct Usb {
    pub microphone: crate::microphone::Monitor,
    pub microphone_error: Option<String>,
    pub headset_button_error: Option<String>,
    pub receiver: Vec<crate::slipstream::Receiver>,
    keyboard: Port,
    keyboard_spec: Option<&'static crate::button_devices::Keyboard>,
    keyboard_input: crate::profile_buttons::Input,
    pub keyboard_colors: crate::keyboard_control::Colors,
    windows_locked: bool,
    keyboard_control_error: Option<String>,
    keyboard_palette: Vec<[u8; 3]>,
    brightness_presses: u32,
    hydro: Port,
    sequence: u8,
    hydro_lighting_initialized: bool,
}

struct Port<Handle = HidDevice> {
    path: Option<CString>,
    handle: Option<Handle>,
}

impl<Handle> Default for Port<Handle> {
    fn default() -> Self {
        Self {
            path: None,
            handle: None,
        }
    }
}

impl<Handle> Port<Handle> {
    // A scan of unrelated devices must not release an active RGB session.
    fn update_path(&mut self, path: Option<CString>) -> bool {
        if self.path == path {
            return false;
        }
        self.handle = None;
        self.path = path;
        true
    }
}

impl Port {
    fn connect(&mut self) -> Result<&HidDevice, String> {
        if self.handle.is_none() {
            let path = self.path.as_ref().ok_or("USB ausente")?;
            self.handle = Some(
                HidApi::new()
                    .and_then(|api| api.open_path(path))
                    .map_err(|e| e.to_string())?,
            );
        }
        Ok(self.handle.as_ref().unwrap())
    }
}

impl Usb {
    pub fn has_cooler(&self) -> bool {
        self.hydro.path.is_some()
    }
    fn hydro_exchange(&mut self, feature: u8, payload: &[u8]) -> Result<[u8; 64], String> {
        if payload.len() > 61 {
            return Err("Pacote H115i inválido".into());
        }
        let device = self.hydro.connect()?;
        // The same sequence and handle are shared by lighting and thermal traffic.
        let mut stale = [0; 64];
        for _ in 0..16 {
            if device
                .read_timeout(&mut stale, 0)
                .map_err(|e| e.to_string())?
                == 0
            {
                break;
            }
        }
        self.sequence = self.sequence % 31 + 1;
        let mut report = [0; 65];
        report[1] = 0x3f;
        report[2] = (self.sequence << 3) | feature;
        report[3..3 + payload.len()].copy_from_slice(payload);
        report[64] = crc(&report[2..64]);
        write(device, &report)?;
        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(600);
        while std::time::Instant::now() < deadline {
            let mut reply = [0; 64];
            let n = device
                .read_timeout(&mut reply, 100)
                .map_err(|e| e.to_string())?;
            if n > 0 && std::env::args().any(|a| a == "--thermal-diagnostics") {
                let _ = std::fs::write("hydro-reply.bin", &reply[..n]);
                let _ = std::fs::write("hydro-request.bin", report);
            }
            // Platinum status reports can retain the previous sequence even
            // for a fresh status query. Match the upstream protocol's length
            // and checksum checks; subsequent telemetry verifies the effect.
            if n == 64 && crc(&reply[1..]) == 0 {
                return Ok(reply);
            }
        }
        Err("H115i sem confirmação válida para esta transação".into())
    }
    pub fn cooling_status(&mut self) -> Result<HydroStatus, String> {
        let data = self.hydro_exchange(0, &[0xff])?;
        let temperature = data[8] as f64 + data[7] as f64 / 255.;
        if !(1.0..80.0).contains(&temperature) {
            return Err("Sensor do líquido inválido".into());
        }
        let mut rpm = [0; 3];
        let mut duty = [0.; 3];
        for (i, offset) in [14, 21, 28].into_iter().enumerate() {
            rpm[i] = u16::from_le_bytes([data[offset + 1], data[offset + 2]]) as u32;
            duty[i] = data[offset] as f64 * 100. / 255.;
        }
        Ok(HydroStatus {
            supported: (data[2] >> 4, data[2] & 15, data[3]) >= (1, 1, 0),
            temperature,
            rpm,
            duty,
        })
    }
    pub fn cooling_apply(&mut self, fans: &[HydroFan; 2], pump: u8) -> Result<(), String> {
        self.hydro_exchange(0, &cooling_payload(fans, pump)?)?;
        self.hydro_lighting_initialized = false;
        Ok(())
    }
    pub fn discover(&mut self, scan: &mut Scan) {
        let Ok(api) = HidApi::new() else {
            scan.inventory.push("Serviço HID indisponível".into());
            return;
        };
        let keyboard_candidates: Vec<_> = api.device_list().filter(|d| {
            crate::button_devices::control(d.vendor_id(), d.product_id(), d.interface_number(), d.usage_page(), d.usage()).is_some()
        }).collect();
        // Never pick an arbitrary device if several native keyboards are present.
        let keyboard_info = (keyboard_candidates.len() == 1).then(|| keyboard_candidates[0]);
        let keyboard_path = keyboard_info.map(|d| d.path().to_owned());
        let mut hydro_path = None;
        let mut found = BTreeSet::new();
        for d in api.device_list().filter(|d| d.vendor_id() == 0x1b1c) {
            let pid = d.product_id();
            found.insert(format!(
                "{} · USB 1B1C:{pid:04X}",
                d.product_string().unwrap_or("Corsair")
            ));
            if d.usage_page() < 0xff00 {
                continue;
            }
            match pid {
                0x0c17 => hydro_path = Some(d.path().to_owned()),
                _ => {}
            }
        }
        if self.keyboard.path != keyboard_path {
            restore_keyboard(&self.keyboard);
            self.windows_locked = false;
            self.keyboard_palette.clear();
        }
        self.keyboard.update_path(keyboard_path);
        self.keyboard_spec = keyboard_info.and_then(|d| crate::button_devices::keyboard(d.vendor_id(), d.product_id()));
        if keyboard_candidates.len() > 1 {
            scan.inventory.push("Botões Corsair nativos desativados: mais de um teclado compatível; use associações HID individuais".into());
        }
        if let Some(info) = keyboard_info {
            self.keyboard_input.discover(&api, info);
        } else {
            self.keyboard_input.clear();
        }
        if self.hydro.update_path(hydro_path) {
            self.sequence = 0;
            self.hydro_lighting_initialized = false;
        }
        scan.inventory.extend(found);
        self.receiver =
            crate::slipstream::Receiver::rediscover(&api, scan, std::mem::take(&mut self.receiver));
        if self.keyboard.path.is_some() {
            scan.targets.push(self.keyboard_target().into())
        }
        if self.hydro.path.is_some() {
            scan.targets.extend([PUMP.into(), FANS.into()])
        }
    }

    pub fn apply(&mut self, frame: &Frame, failures: &mut crate::Failures) {
        self.microphone_error = None;
        // The indicator only observes Windows mute state. HID notifications
        // must never be translated into microphone mute/unmute commands.
        self.poll_microphone();
        for receiver in &mut self.receiver {
            receiver.apply(frame, failures, self.microphone.color())
        }
        if let Err(error) = self.keyboard(frame) {
            restore_keyboard(&self.keyboard);
            self.keyboard.handle = None;
            self.keyboard_input.stop();
            self.windows_locked = false;
            self.keyboard_palette.clear();
            self.keyboard_control_error = Some(error.clone());
            failures.insert(self.keyboard_target().into(), error);
        }
        if let Err(error) = self.cooler(frame) {
            self.hydro.handle = None;
            self.hydro_lighting_initialized = false;
            for key in [PUMP, FANS] {
                failures.insert(key.into(), error.clone());
            }
        }
    }
    pub fn release(&mut self) {
        self.keyboard_input.stop();
        restore_keyboard(&self.keyboard);
        self.keyboard.handle = None;
        self.windows_locked = false;
        self.keyboard_palette.clear();
        self.receiver.clear();
    }

    pub fn poll_profile_buttons(&mut self) -> Vec<&'static str> {
        let mut events = Vec::new();
        let gkeys = crate::stream_deck::enabled() && self.keyboard_source() == "corsair:k95-platinum";
        if crate::stream_deck::enabled() && !gkeys { crate::stream_deck::publish(false, 0); }
        for action in self
            .keyboard_input
            .poll_keyboard(self.keyboard.handle.is_some(), gkeys)
        {
            match action {
                crate::profile_buttons::KeyboardAction::Profile => {
                    events.push(self.keyboard_source())
                }
                crate::profile_buttons::KeyboardAction::Brightness => self.brightness_presses += 1,
                crate::profile_buttons::KeyboardAction::WindowsLock => {
                    let _ = self.set_windows_locked(!self.windows_locked);
                }
            }
        }
        for receiver in &mut self.receiver {
            receiver.poll_profile_buttons(&mut events);
        }
        events
    }
    pub fn take_brightness_presses(&mut self) -> u32 {
        std::mem::take(&mut self.brightness_presses)
    }
    pub fn keyboard_status(&self) -> serde_json::Value {
        serde_json::json!({"source":self.keyboard_source(), "active": self.keyboard.handle.is_some(), "locked": self.windows_locked, "error": self.keyboard_control_error})
    }
    pub fn keyboard_source(&self) -> &'static str {
        self.keyboard_spec.map_or("corsair:k95-platinum", |k| k.id)
    }
    fn keyboard_target(&self) -> &'static str { self.keyboard_spec.map_or(KB, |k| k.target) }
    pub fn set_windows_locked(&mut self, locked: bool) -> Result<(), String> {
        if self.keyboard.handle.is_none() {
            self.windows_locked = false;
            return if locked {
                Err("Habilite o controle do teclado para bloquear a tecla Windows".into())
            } else {
                Ok(())
            };
        }
        if self.windows_locked == locked {
            return Ok(());
        }
        let result = (|| -> Result<(), String> {
            let device = self.keyboard.handle.as_ref().unwrap();
            for report in crate::keyboard_control::windows_routing(locked) {
                keyboard_write(device, &report)?;
            }
            self.windows_locked = locked;
            if !self.keyboard_palette.is_empty() {
                let colors = self.keyboard_colors.palette(&self.keyboard_palette, locked);
                for report in keyboard_reports(&colors) {
                    keyboard_write(device, &report)?;
                }
            }
            Ok(())
        })();
        match result {
            Ok(()) => {
                self.keyboard_control_error = None;
                Ok(())
            }
            Err(error) => {
                restore_keyboard(&self.keyboard);
                self.keyboard.handle = None;
                self.keyboard_input.stop();
                self.windows_locked = false;
                self.keyboard_palette.clear();
                self.keyboard_control_error = Some(error.clone());
                Err(error)
            }
        }
    }
    pub fn poll_microphone(&mut self) {
        if !self.receiver.iter().any(|r| r.headset_active()) {
            return;
        }
        self.microphone.poll();
        let color = self.microphone.color();
        for receiver in &mut self.receiver {
            if let Err(error) = receiver.refresh_microphone(color) {
                self.microphone_error = Some(error);
            }
        }
    }
    pub fn poll_headset_buttons(&mut self) -> Vec<crate::headset_button::Press> {
        let observation = self.microphone.button_observation();
        self.receiver
            .iter_mut()
            .filter_map(|receiver| receiver.poll_headset_button(observation.as_ref()))
            .collect()
    }
    pub fn profile_button_status(&self) -> Vec<serde_json::Value> {
        let mut keyboard = self.keyboard_input.status(self.keyboard.handle.is_some());
        keyboard["source"] = serde_json::json!(self.keyboard_source());
        let mut status = vec![keyboard];
        for receiver in &self.receiver {
            if let Some(item) = receiver.profile_button_status() {
                status.push(item);
            }
        }
        status
    }

    fn keyboard(&mut self, frame: &Frame) -> Result<(), String> {
        if let Some(colors) = frame.get(self.keyboard_target()) {
            let initialize = self.keyboard.handle.is_none();
            let gkeys = crate::stream_deck::enabled() && self.keyboard_source() == "corsair:k95-platinum";
            let device = self.keyboard.connect()?;
            if initialize {
                for report in keyboard_init(self.windows_locked, gkeys) {
                    keyboard_write(device, &report)?;
                }
            }
            let palette = self.keyboard_colors.palette(colors, self.windows_locked);
            for report in keyboard_reports(&palette) {
                keyboard_write(device, &report)?;
            }
            self.keyboard_palette = colors.clone();
            self.keyboard_control_error = None;
        } else {
            self.keyboard_input.stop();
            restore_keyboard(&self.keyboard);
            self.keyboard.handle = None;
            self.windows_locked = false;
            self.keyboard_palette.clear();
        }
        Ok(())
    }
    fn cooler(&mut self, frame: &Frame) -> Result<(), String> {
        if frame.contains_key(PUMP) || frame.contains_key(FANS) {
            let initialize = !self.hydro_lighting_initialized;
            for (command, payload) in hydro_data(frame, initialize) {
                self.hydro_exchange(command, &payload)?;
            }
            self.hydro_lighting_initialized = true;
        } else {
            self.hydro.handle = None;
            self.hydro_lighting_initialized = false;
        }
        Ok(())
    }
}

pub struct HydroStatus {
    pub supported: bool,
    pub temperature: f64,
    pub rpm: [u32; 3],
    pub duty: [f64; 3],
}
#[derive(Clone, Debug)]
pub enum HydroFan {
    Curve(Vec<(f64, f64)>),
    Fixed(f64),
}
pub fn balanced_hydro() -> HydroFan {
    HydroFan::Curve(vec![
        (25., 35.),
        (30., 40.),
        (35., 55.),
        (40., 75.),
        (45., 100.),
        (55., 100.),
        (60., 100.),
    ])
}
fn cooling_payload(fans: &[HydroFan; 2], pump: u8) -> Result<[u8; 61], String> {
    if pump > 2 {
        return Err("Modo da bomba inválido".into());
    }
    let mut payload = [0; 61];
    payload[0] = 0x14;
    let data = &mut payload[1..];
    data[..8].copy_from_slice(&[0, 255, 5, 255, 255, 255, 255, 255]);
    data[20] = pump;
    data[26] = 7;
    for (fan, (mode, duty, profile)) in fans.iter().zip([(8, 13, 27), (14, 19, 41)]) {
        match fan {
            HydroFan::Fixed(value) => {
                if !value.is_finite() || !(30.0..=100.0).contains(value) {
                    return Err("Velocidade H115i inválida".into());
                }
                data[mode] = 2;
                data[duty] = (value * 255. / 100.).round() as u8;
            }
            HydroFan::Curve(points) => {
                if points.is_empty()
                    || points.len() > 7
                    || points.iter().any(|(t, d)| {
                        !t.is_finite()
                            || !d.is_finite()
                            || !(0.0..=60.0).contains(t)
                            || !(30.0..=100.0).contains(d)
                    })
                    || points
                        .windows(2)
                        .any(|w| w[0].0 >= w[1].0 || w[0].1 > w[1].1)
                    || points.last() != Some(&(60., 100.))
                {
                    return Err("Curva local precisa de até sete pontos crescentes e terminar em 60°C / 100%".into());
                }
                data[mode] = 0;
                for i in 0..7 {
                    let (t, d) = points[i.min(points.len() - 1)];
                    data[profile + 2 * i] = t.round() as u8;
                    data[profile + 2 * i + 1] = (d * 255. / 100.).round() as u8;
                }
            }
        }
    }
    Ok(payload)
}

// NXP K95 software mode requires explicit input routing. Route all 152
// hardware IDs to standard HID, including international/ABNT2 keys; these
// IDs select the event source, not characters or Windows scan codes.
// ckb-next: keymap.h (N_KEYS_HW), device.h (IN_HID), device_keyboard.c.
const KEYBOARD_INPUT_KEYS: usize = 152;
fn keyboard_init(locked: bool, gkeys: bool) -> Vec<[u8; 65]> {
    let mut mode = [0; 65];
    mode[1..4].copy_from_slice(&[7, 4, 2]);
    let mut reports = vec![mode];
    for start in (0..KEYBOARD_INPUT_KEYS).step_by(30) {
        let count = (KEYBOARD_INPUT_KEYS - start).min(30);
        let mut packet = [0; 65];
        packet[1..4].copy_from_slice(&[7, 0x40, count as u8]);
        for pair in 0..count {
            packet[5 + pair * 2] = (start + pair) as u8;
            // Only the three dedicated controls also emit Corsair reports.
            // Windows lock suppresses only the two Windows keys, not AltGr.
            packet[6 + pair * 2] = if gkeys && crate::stream_deck::GKEYS.contains(&(start + pair)) {
                0x40 // Only the six macro keys use proprietary notifications exclusively.
            } else { crate::keyboard_control::input_mode(start + pair, locked) };
        }
        reports.push(packet);
    }
    // Commit input routing / brightness before submitting any colors.
    for payload in [&[7, 5, 2, 0, 3][..], &[7, 5, 8, 0, 1]] {
        let mut packet = [0; 65];
        packet[1..1 + payload.len()].copy_from_slice(payload);
        reports.push(packet);
    }
    reports
}
fn keyboard_write(device: &HidDevice, packet: &[u8; 65]) -> Result<(), String> {
    write(device, packet)?;
    std::thread::sleep(std::time::Duration::from_millis(
        if packet[1..4] == [7, 4, 2] || packet[1..6] == [7, 5, 2, 0, 3] {
            30
        } else {
            3
        },
    ));
    Ok(())
}
fn restore_keyboard(port: &Port) {
    if let Some(device) = &port.handle {
        for report in keyboard_restore_reports() {
            let _ = keyboard_write(device, &report);
            if report[1..4] == [7, 4, 1] {
                std::thread::sleep(std::time::Duration::from_millis(30));
            }
        }
    }
}
fn keyboard_restore_reports() -> Vec<[u8; 65]> {
    // Explicitly release Windows-key routing before leaving software mode.
    // No firmware profile or Windows registry setting is changed.
    let mut reports = crate::keyboard_control::windows_routing(false).to_vec();
    let mut mode = [0; 65];
    mode[1..4].copy_from_slice(&[7, 4, 1]);
    reports.extend([mode, mode]);
    reports
}
impl Drop for Usb {
    fn drop(&mut self) {
        restore_keyboard(&self.keyboard);
    }
}

fn write(device: &HidDevice, report: &[u8; 65]) -> Result<(), String> {
    let size = device.write(report).map_err(|e| e.to_string())?;
    if size != 65 {
        return Err("Envio USB incompleto".into());
    }
    Ok(())
}

fn keyboard_reports(colors: &[[u8; 3]]) -> Vec<[u8; 65]> {
    let mut reports = Vec::new();
    for channel in 0..3 {
        for (block, len) in [60, 60, 48].into_iter().enumerate() {
            let mut report = [0; 65];
            report[1..5].copy_from_slice(&[0x7f, block as u8 + 1, len as u8, 0]);
            for i in 0..len {
                report[i + 5] = sample(colors, block * 60 + i, 168)[channel];
            }
            reports.push(report);
        }
        let mut commit = [0; 65];
        commit[1..6].copy_from_slice(&[
            7,
            0x28,
            channel as u8 + 1,
            3,
            if channel == 2 { 2 } else { 1 },
        ]);
        reports.push(commit);
    }
    reports
}

fn hydro_data(frame: &Frame, initialize: bool) -> Vec<(u8, [u8; 61])> {
    let mut packets = Vec::new();
    if initialize {
        let mut config = [255; 61];
        config[..2].fill(1);
        config[15..19].fill(127);
        for i in (20..=45).step_by(5) {
            config[i] = 0
        }
        packets.push((1, config));
        for bank in 0..2 {
            let mut indexes = [255; 61];
            for i in 0..40 {
                indexes[i] = bank * 40 + i as u8
            }
            packets.push((bank + 2, indexes));
        }
    }
    let mut leds = [0; 72];
    for (key, offset, count) in [(PUMP, 0, 16), (FANS, 16, 8)] {
        if let Some(colors) = frame.get(key) {
            for i in 0..count {
                let [r, g, b] = sample(colors, i, count);
                let start = 3 * (offset + i);
                leds[start..start + 3].copy_from_slice(&[b, g, r]);
            }
        }
    }
    for (i, part) in leds.chunks(60).enumerate() {
        let mut data = [0; 61];
        data[..part.len()].copy_from_slice(part);
        packets.push((4 + i as u8, data));
    }
    packets
}

fn crc(bytes: &[u8]) -> u8 {
    let mut value = 0u8;
    for byte in bytes {
        value ^= byte;
        for _ in 0..8 {
            value = (value << 1) ^ if value & 128 != 0 { 7 } else { 0 }
        }
    }
    value
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rediscovery_keeps_active_session_until_device_changes() {
        let path = CString::new("keyboard-interface").unwrap();
        let mut port = Port {
            path: Some(path.clone()),
            handle: Some(String::from("active lighting session")),
        };
        for _ in 0..10 {
            assert!(!port.update_path(Some(path.clone())));
            assert_eq!(port.handle.as_deref(), Some("active lighting session"));
        }
        assert!(port.update_path(None));
        assert!(port.handle.is_none());
        assert!(port.update_path(Some(path)));
        assert!(port.handle.is_none());
    }

    #[test]
    fn replacement_device_requires_new_session() {
        let mut port = Port {
            path: Some(CString::new("old").unwrap()),
            handle: Some(String::from("old session")),
        };
        assert!(port.update_path(Some(CString::new("new").unwrap())));
        assert!(port.handle.is_none());
    }
    #[test]
    fn cooling_packet_keeps_both_fans_and_pump() {
        let packet = cooling_payload(&[balanced_hydro(), HydroFan::Fixed(70.)], 1).unwrap();
        assert_eq!(packet[0], 0x14);
        assert_eq!(packet[9], 0);
        assert_eq!(packet[15], 2);
        assert_eq!(packet[21], 1);
        assert_eq!(packet[27], 7);
        assert_eq!(&packet[40..42], &[60, 255]);
        assert_eq!(packet[20], 179);
    }
    #[test]
    fn unsafe_cooler_curve_is_rejected() {
        assert!(cooling_payload(
            &[
                HydroFan::Curve(vec![(20., 30.), (40., 50.)]),
                balanced_hydro()
            ],
            1
        )
        .is_err());
        assert!(cooling_payload(&[HydroFan::Fixed(0.), balanced_hydro()], 1).is_err());
    }
    #[test]
    fn keyboard_lighting_preserves_native_input() {
        let init = keyboard_init(false, false);
        assert_eq!(&init[0][1..4], &[7, 4, 2]);
        let commit = init
            .iter()
            .position(|p| p[1..6] == [7, 5, 2, 0, 3])
            .unwrap();
        let mut ids = Vec::new();
        for packet in &init[1..commit] {
            assert_eq!(&packet[1..3], &[7, 0x40]);
            let count = packet[3] as usize;
            assert!((1..=30).contains(&count));
            for pair in 0..count {
                ids.push(packet[5 + pair * 2]);
                assert_eq!(
                    packet[6 + pair * 2],
                    if start_key_is_control(packet[5 + pair * 2]) {
                        0xc0
                    } else {
                        0x80
                    }
                );
            }
            assert!(packet[5 + 2 * count..].iter().all(|b| *b == 0));
        }
        // Exact coverage, no ANSI omissions, duplicates or proprietary-only input.
        assert_eq!(ids, (0..152).collect::<Vec<u8>>());
        assert_eq!(init[commit - 1][3], 2);
        assert_eq!(&init[commit + 1][1..6], &[7, 5, 8, 0, 1]);
        assert_eq!(init.len(), commit + 2);
    }
    fn start_key_is_control(id: u8) -> bool {
        crate::profile_buttons::k95_control_key(id as usize)
    }
    #[test]
    fn stream_deck_routing_changes_only_six_macro_keys() {
        let normal = keyboard_init(false, false);
        let bridge = keyboard_init(false, true);
        let mut changes = Vec::new();
        for (before, after) in normal.iter().zip(&bridge) {
            if before[1..3] == [7, 0x40] {
                for pair in 0..before[3] as usize {
                    let at = 6 + pair * 2;
                    if before[at] != after[at] {
                        changes.push(before[at - 1] as usize);
                        assert_eq!(after[at], 0x40);
                    }
                }
            } else { assert_eq!(before, after); }
        }
        assert_eq!(changes, crate::stream_deck::GKEYS);
    }
    #[test]
    fn teardown_restores_both_windows_keys_before_returning_to_hardware_mode() {
        let reports = keyboard_restore_reports();
        assert_eq!(reports.len(), 4);
        assert_eq!(
            reports[..2],
            crate::keyboard_control::windows_routing(false)
        );
        assert!(reports[2..].iter().all(|r| r[1..4] == [7, 4, 1]));
        let mut usb = Usb::default();
        usb.windows_locked = true;
        usb.keyboard_palette = vec![[5, 6, 7]];
        usb.apply(&Frame::new(), &mut crate::Failures::new());
        assert!(!usb.windows_locked);
        assert!(usb.keyboard_palette.is_empty());
    }
    #[test]
    fn lock_indicator_is_encoded_at_its_led_address_not_its_input_key_id() {
        let colors = crate::keyboard_control::Colors::default();
        let packets = keyboard_reports(&colors.palette(&[[0; 3]], true));
        assert_eq!(packets[0][5 + 8], 255);
        assert_eq!(packets[4][5 + 8], 0);
        assert_eq!(packets[8][5 + 8], 0);
        assert_eq!(packets[1][5 + 96 - 60], 0);
    }
    #[test]
    fn unavailable_ports_are_isolated() {
        let mut usb = Usb::default();
        let mut failures = crate::Failures::new();
        usb.apply(&Frame::from([(KB.into(), vec![[1, 2, 3]])]), &mut failures);
        assert_eq!(failures.len(), 1);
        assert!(failures.contains_key(KB));
        failures.clear();
        usb.apply(
            &Frame::from([(PUMP.into(), vec![[4, 5, 6]])]),
            &mut failures,
        );
        assert!(failures.contains_key(PUMP) && failures.contains_key(FANS));
        assert!(!failures.contains_key(KB));
    }
    #[test]
    fn keyboard_channels() {
        let reports = keyboard_reports(&[[12, 34, 56]]);
        assert_eq!(reports.len(), 12);
        assert_eq!(reports[2][52], 12);
        assert_eq!(reports[4][5], 34);
        assert_eq!(reports[10][52], 56);
        assert_eq!(&reports[11][1..6], &[7, 40, 3, 3, 2]);
    }
    #[test]
    fn independent_zones() {
        let frame = Frame::from([
            (PUMP.into(), vec![[1, 2, 3]]),
            (FANS.into(), vec![[4, 5, 6]]),
        ]);
        let data = hydro_data(&frame, true);
        assert_eq!(data.len(), 5);
        assert_eq!(&data[3].1[45..51], &[3, 2, 1, 6, 5, 4]);
        assert_eq!(&data[4].1[9..12], &[6, 5, 4]);
        assert_eq!(crc(b"123456789"), 0xf4);
    }
}
