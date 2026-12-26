//! Volatile lighting and K95 input-mode initialization. No cooling or flash writes.
use crate::{sample, Frame, Scan};
use hidapi::{HidApi, HidDevice};
use std::collections::BTreeSet;
use std::ffi::CString;

const KB: &str = "K95 RGB Platinum · USB";
const PUMP: &str = "H115i Platinum · Bomba";
const FANS: &str = "H115i Platinum · ML140 (par)";

#[derive(Default)]
pub struct Usb {
    pub receiver: Vec<crate::slipstream::Receiver>,
    keyboard: Port,
    hydro: Port,
    sequence: u8,
}

#[derive(Default)]
struct Port {
    path: Option<CString>,
    handle: Option<HidDevice>,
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
    pub fn discover(&mut self, scan: &mut Scan) {
        *self = Self::default();
        let Ok(api) = HidApi::new() else {
            scan.inventory.push("Serviço HID indisponível".into());
            return;
        };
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
                0x1b2d
                    if d.path()
                        .to_string_lossy()
                        .to_ascii_lowercase()
                        .contains("mi_01") =>
                {
                    self.keyboard.path = Some(d.path().to_owned())
                }
                0x0c17 => self.hydro.path = Some(d.path().to_owned()),
                _ => {}
            }
        }
        scan.inventory.extend(found);
        self.receiver = crate::slipstream::Receiver::discover(&api, scan);
        if self.keyboard.path.is_some() {
            scan.targets.push(KB.into())
        }
        if self.hydro.path.is_some() {
            scan.targets.extend([PUMP.into(), FANS.into()])
        }
    }

    pub fn apply(&mut self, frame: &Frame, failures: &mut crate::Failures) {
        for receiver in &mut self.receiver {
            receiver.apply(frame, failures)
        }
        if let Err(error) = self.keyboard(frame) {
            restore_keyboard(&self.keyboard);
            self.keyboard.handle = None;
            failures.insert(KB.into(), error);
        }
        if let Err(error) = self.cooler(frame) {
            self.hydro.handle = None;
            for key in [PUMP, FANS] {
                failures.insert(key.into(), error.clone());
            }
        }
    }
    pub fn release(&mut self) {
        restore_keyboard(&self.keyboard);
        self.keyboard.handle = None;
        self.receiver.clear();
    }

    fn keyboard(&mut self, frame: &Frame) -> Result<(), String> {
        if let Some(colors) = frame.get(KB) {
            let initialize = self.keyboard.handle.is_none();
            let device = self.keyboard.connect()?;
            if initialize {
                for report in keyboard_init() {
                    keyboard_write(device, &report)?;
                }
            }
            for report in keyboard_reports(colors) {
                keyboard_write(device, &report)?;
            }
        } else {
            restore_keyboard(&self.keyboard);
            self.keyboard.handle = None
        }
        Ok(())
    }
    fn cooler(&mut self, frame: &Frame) -> Result<(), String> {
        if frame.contains_key(PUMP) || frame.contains_key(FANS) {
            let initialize = self.hydro.handle.is_none();
            let device = self.hydro.connect()?;
            for (command, payload) in hydro_data(frame, initialize) {
                self.sequence = self.sequence % 31 + 1;
                let mut report = [0u8; 65];
                report[1] = 0x3f;
                report[2] = (self.sequence << 3) | command;
                report[3..64].copy_from_slice(&payload);
                report[64] = crc(&report[2..64]);
                write(device, &report)?;
                let mut reply = [0; 64];
                let n = device
                    .read_timeout(&mut reply, 300)
                    .map_err(|e| e.to_string())?;
                if n != 64 || crc(&reply[1..]) != 0 {
                    return Err("H115i sem confirmação válida".into());
                }
            }
        } else {
            self.hydro.handle = None
        }
        Ok(())
    }
}

// K95 Platinum requires software mode, brightness and its key input table
// before accepting full-color reports. Only volatile settings are changed.
fn keyboard_init() -> Vec<[u8; 65]> {
    let mut reports = Vec::new();
    for payload in [&[7, 4, 2][..], &[7, 5, 2, 0, 3], &[7, 5, 8, 0, 1]] {
        let mut packet = [0; 65];
        packet[1..1 + payload.len()].copy_from_slice(payload);
        reports.push(packet);
    }
    // ABNT follows the non-ISO table in the reference controller.
    let skipped = [
        0x31, 0x3f, 0x41, 0x42, 0x51, 0x53, 0x55, 0x6f, 0x7e, 0x7f, 0x80, 0x81,
    ];
    let mut id = 0u8;
    for _ in 0..4 {
        let mut packet = [0; 65];
        packet[1..4].copy_from_slice(&[7, 0x40, 30]);
        for pair in 0..30 {
            while skipped.contains(&id) {
                id += 1
            }
            packet[5 + pair * 2] = id;
            packet[6 + pair * 2] = 0xc0;
            id += 1;
        }
        reports.push(packet);
    }
    reports
}
fn keyboard_write(device: &HidDevice, packet: &[u8; 65]) -> Result<(), String> {
    write(device, packet)?;
    std::thread::sleep(std::time::Duration::from_millis(3));
    Ok(())
}
fn restore_keyboard(port: &Port) {
    if let Some(device) = &port.handle {
        let mut packet = [0; 65];
        packet[1..4].copy_from_slice(&[7, 4, 1]);
        for _ in 0..2 {
            let _ = keyboard_write(device, &packet);
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
    }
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
    fn keyboard_initializes_before_colors() {
        let packets = keyboard_init();
        assert_eq!(&packets[0][1..4], &[7, 4, 2]);
        assert_eq!(&packets[1][1..6], &[7, 5, 2, 0, 3]);
        assert_eq!(packets.len(), 7);
        let ids: Vec<_> = packets[3..]
            .iter()
            .flat_map(|p| (0..30).map(move |i| p[5 + 2 * i]))
            .collect();
        assert_eq!(ids.len(), 120);
        assert!(ids.windows(2).all(|w| w[0] < w[1]));
        assert!(!ids.contains(&0x31));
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
