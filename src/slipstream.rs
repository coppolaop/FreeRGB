//! Corsair 0A3E, interface 3, collection FF42:1. Report 2 out, report 1 in.
use crate::{sample, Failures, Frame, Scan};
use hidapi::{HidApi, HidDevice};

const MOUSE: u16 = 0x1b7e;
const HEADSET: u16 = 0x0a3d;

struct Peripheral {
    name: &'static str,
    endpoint: u8,
    pid: u16,
    active: bool,
}
pub struct Receiver {
    device: HidDevice,
    peers: Vec<Peripheral>,
    wireless: bool,
    known: Vec<(u8, u16)>,
    profile_input: Option<crate::profile_buttons::Input>,
}

// Direct mouse USB uses an unnumbered HID report. Audio and the
// multi-device receiver use numbered reports with the same payload.
#[derive(Clone, Copy)]
struct Transport<'a> {
    dev: &'a HidDevice,
    mouse_usb: bool,
}
impl Transport<'_> {
    fn exchange(self, ep: u8, command: &[u8]) -> Result<[u8; 64], String> {
        let mut request = [0u8; 65];
        request[0] = if self.mouse_usb { 0 } else { 2 };
        request[1] = ep;
        request[2..2 + command.len()].copy_from_slice(command);
        let size = if self.mouse_usb { 65 } else { 64 };
        if self
            .dev
            .write(&request[..size])
            .map_err(|e| e.to_string())?
            != size
        {
            return Err("Envio incompleto".into());
        }
        let mut reply = [0; 64];
        for _ in 0..4 {
            let n = self
                .dev
                .read_timeout(&mut reply, 350)
                .map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            if self.mouse_usb && n == 64 {
                reply.copy_within(0..63, 1);
                reply[0] = 1;
            }
            if n == 64 && reply[..3] == [1, ep - 8, command[0]] {
                if reply[3] != 0 {
                    return Err(format!(
                        "Comando {:02X} recusado ({:02X})",
                        command[0], reply[3]
                    ));
                }
                return Ok(reply);
            }
        }
        Err(format!(
            "Canal {ep} sem confirmação para {:02X}. Acorde o dispositivo e busque novamente.",
            command[0]
        ))
    }

    fn identify(self, ep: u8) -> Result<u16, String> {
        let r = self.exchange(ep, &[2, 0x12])?;
        Ok(u16::from_le_bytes([r[4], r[5]]))
    }
}

fn colors(pid: u16, palette: &[[u8; 3]]) -> Vec<u8> {
    let count = if pid == MOUSE { 12 } else { 3 };
    let mut packet = vec![0; 6 + 3 * count];
    packet[0] = 6;
    packet[2] = (3 * count) as u8;
    let zones = if pid == MOUSE { 8 } else { 2 };
    for i in 0..zones {
        let c = sample(palette, i, zones);
        for channel in 0..3 {
            packet[6 + channel * count + i] = c[channel]
        }
    }
    packet
}

impl Peripheral {
    fn transport<'a>(&self, dev: &'a HidDevice) -> Transport<'a> {
        Transport {
            dev,
            mouse_usb: self.endpoint == 8 && self.pid == MOUSE,
        }
    }
    fn restore(&mut self, dev: &HidDevice) {
        if self.active {
            let port = self.transport(dev);
            if self.endpoint == 8 || port.identify(self.endpoint) == Ok(self.pid) {
                let _ = port.exchange(self.endpoint, &[1, 3, 0, 1]);
            }
            self.active = false;
        }
    }
    fn send(&mut self, dev: &HidDevice, palette: &[[u8; 3]]) -> Result<(), String> {
        let ep = self.endpoint;
        let port = self.transport(dev);
        if !self.active {
            if ep != 8 && port.identify(ep)? != self.pid {
                return Err("Pareamento mudou. Atualize a lista.".into());
            }
            port.exchange(ep, &[1, 3, 0, 2])?;
            self.active = true;
            port.exchange(ep, &[0x0d, 0, 1])?;
        }
        port.exchange(ep, &colors(self.pid, palette))?;
        Ok(())
    }
}

impl Receiver {
    pub fn discover(api: &HidApi, scan: &mut Scan) -> Vec<Self> {
        let mut ports = vec![];
        for info in api.device_list().filter(|d| d.vendor_id() == 0x1b1c) {
            let pid = info.product_id();
            let name = match pid {
                HEADSET
                    if info.interface_number() == 3
                        && info.usage_page() == 0xff42
                        && info.usage() == 1 =>
                {
                    "Virtuoso RGB Wireless SE · USB"
                }
                MOUSE if info.interface_number() == 1 && info.usage_page() >= 0xff00 => {
                    "Dark Core RGB Pro SE · USB"
                }
                _ => continue,
            };
            if scan.targets.iter().any(|n| n == name) {
                continue;
            }
            if let Ok(device) = info.open_device(api) {
                scan.targets.push(name.into());
                ports.push(Self {
                    profile_input: if pid == MOUSE {
                        let mut input = crate::profile_buttons::Input::new(
                            crate::profile_buttons::Kind::MouseUsb,
                        );
                        input.discover(api, info);
                        Some(input)
                    } else {
                        None
                    },
                    device,
                    wireless: false,
                    known: vec![],
                    peers: vec![Peripheral {
                        name,
                        endpoint: 8,
                        pid,
                        active: false,
                    }],
                });
            }
        }
        if let Some(dongle) = Self::wireless(api, scan) {
            ports.push(dongle);
        }
        ports
    }
    fn wireless(api: &HidApi, scan: &mut Scan) -> Option<Self> {
        let info = api.device_list().find(|d| {
            d.vendor_id() == 0x1b1c
                && d.product_id() == 0x0a3e
                && d.interface_number() == 3
                && d.usage_page() == 0xff42
                && d.usage() == 1
        })?;
        let device = info
            .open_device(api)
            .map_err(|e| scan.inventory.push(format!("Slipstream indisponível: {e}")))
            .ok()?;
        let mut peers = Vec::new();
        let mut known = Vec::new();
        for endpoint in 9..=12 {
            let port = Transport {
                dev: &device,
                mouse_usb: false,
            };
            let Ok(pid) = port.identify(endpoint) else {
                continue;
            };
            let name = match pid {
                MOUSE => "Dark Core RGB Pro SE · Slipstream",
                HEADSET => "Virtuoso RGB Wireless SE · Slipstream",
                _ => continue,
            };
            known.push((endpoint, pid));
            if scan
                .targets
                .iter()
                .any(|s| s.starts_with(name.split(" · ").next().unwrap()))
            {
                continue;
            }
            if scan.targets.iter().any(|s| s == name) {
                continue;
            }
            scan.inventory
                .push(format!("{name} · canal {endpoint} · {pid:04X}"));
            scan.targets.push(name.into());
            peers.push(Peripheral {
                name,
                endpoint,
                pid,
                active: false,
            });
        }
        let mut profile_input =
            crate::profile_buttons::Input::new(crate::profile_buttons::Kind::MouseWireless);
        profile_input.discover(api, info);
        Some(Self {
            profile_input: Some(profile_input),
            device,
            peers,
            wireless: true,
            known,
        })
    }
    pub fn changed(&self) -> bool {
        if !self.wireless {
            return false;
        }
        let port = Transport {
            dev: &self.device,
            mouse_usb: false,
        };
        let found: Vec<_> = (9..=12)
            .filter_map(|endpoint| {
                let pid = port.identify(endpoint).ok()?;
                matches!(pid, MOUSE | HEADSET).then_some((endpoint, pid))
            })
            .collect();
        found != self.known
    }
    pub fn apply(&mut self, frame: &Frame, failures: &mut Failures) {
        for peer in &mut self.peers {
            if let Some(palette) = frame.get(peer.name) {
                if let Err(error) = peer.send(&self.device, palette) {
                    peer.restore(&self.device);
                    failures.insert(peer.name.into(), error);
                }
            } else {
                peer.restore(&self.device)
            }
        }
        if !self.mouse_active() {
            if let Some(input) = &mut self.profile_input {
                input.stop();
            }
        }
    }
    fn mouse_active(&self) -> bool {
        self.peers.iter().any(|p| p.pid == MOUSE && p.active)
    }
    pub fn poll_profile_buttons(&mut self, events: &mut Vec<&'static str>) {
        let active = self.mouse_active();
        if let Some(input) = &mut self.profile_input {
            for _ in 0..input.poll(active) {
                events.push("corsair:dark-core-pro-se");
            }
        }
    }
    pub fn profile_button_status(&self) -> Option<serde_json::Value> {
        self.profile_input
            .as_ref()
            .map(|input| input.status(self.mouse_active()))
    }
}
impl Drop for Receiver {
    fn drop(&mut self) {
        for peer in &mut self.peers {
            peer.restore(&self.device)
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn planar_channels() {
        let c = colors(MOUSE, &[[1, 2, 3], [4, 5, 6]]);
        assert_eq!(&c[..6], &[6, 0, 36, 0, 0, 0]);
        assert_eq!([c[6], c[18], c[30]], [1, 2, 3]);
        assert_eq!([c[13], c[25], c[37]], [4, 5, 6]);
        assert_eq!(
            &colors(HEADSET, &[[1, 2, 3]])[6..],
            &[1, 1, 0, 2, 2, 0, 3, 3, 0]
        );
    }
}
