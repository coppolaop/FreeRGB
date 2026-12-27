//! Corsair 0A3E, interface 3, collection FF42:1. Report 2 out, report 1 in.
use crate::{sample, Failures, Frame, Scan};
use hidapi::{HidApi, HidDevice};
use std::ffi::CString;

const MOUSE: u16 = 0x1b7e;
const HEADSET: u16 = 0x0a3d;

struct Peripheral {
    name: &'static str,
    endpoint: u8,
    pid: u16,
    active: bool,
    last_palette: Vec<[u8; 3]>,
    microphone_color: [u8; 3],
}
pub struct Receiver {
    path: CString,
    device: HidDevice,
    peers: Vec<Peripheral>,
    wireless: bool,
    known: Vec<(u8, u16)>,
    profile_input: Option<crate::profile_buttons::Input>,
    headset_input: crate::headset_button::Input,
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
        let reply = self.exchange_raw(ep, command)?;
        validate_status(command, reply[3], false)?;
        Ok(reply)
    }
    fn exchange_raw(self, ep: u8, command: &[u8]) -> Result<[u8; 64], String> {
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

fn validate_status(command: &[u8], status: u8, headset: bool) -> Result<(), String> {
    // Virtuoso can answer 0D/03 when its lighting handle is already open.
    // Only tolerate that exact opening response; the following color write
    // must still receive its own successful acknowledgement.
    if status == 0 || (headset && command == [0x0d, 0, 1] && status == 3) {
        Ok(())
    } else {
        Err(format!(
            "Comando {:02X} recusado ({status:02X})",
            command[0]
        ))
    }
}

fn send_lighting(
    pid: u16,
    initialize: bool,
    palette: &[[u8; 3]],
    microphone: [u8; 3],
    mut exchange: impl FnMut(&[u8]) -> Result<[u8; 64], String>,
) -> Result<(), String> {
    if initialize {
        let open = [0x0d, 0, 1];
        let reply = exchange(&open)?;
        validate_status(&open, reply[3], pid == HEADSET)?;
    }
    let packet = colors(pid, palette, microphone);
    let reply = exchange(&packet)?;
    validate_status(&packet, reply[3], false)
}

fn retain_peer_sessions(previous: &mut [Peripheral], detected: &mut [Peripheral]) {
    for peer in detected {
        if let Some(existing) = previous
            .iter_mut()
            .find(|p| p.endpoint == peer.endpoint && p.pid == peer.pid && p.name == peer.name)
        {
            std::mem::swap(peer, existing);
        }
    }
}

fn headset_selector(peers: &[Peripheral]) -> Option<u8> {
    let mut found = peers.iter().filter(|p| p.pid == HEADSET);
    let selector = found.next()?.endpoint.checked_sub(8)?;
    (selector <= 4 && found.next().is_none()).then_some(selector)
}

fn colors(pid: u16, palette: &[[u8; 3]], microphone: [u8; 3]) -> Vec<u8> {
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
    if pid == HEADSET {
        // Planar RGB: zone 2 is the boom microphone; zones 0/1 retain the effect.
        for channel in 0..3 {
            packet[6 + channel * count + 2] = microphone[channel];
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
            self.last_palette.clear();
        }
    }
    fn send(
        &mut self,
        dev: &HidDevice,
        palette: &[[u8; 3]],
        microphone: [u8; 3],
    ) -> Result<(), String> {
        let ep = self.endpoint;
        let port = self.transport(dev);
        let initialize = !self.active;
        if initialize {
            if ep != 8 && port.identify(ep)? != self.pid {
                return Err("Pareamento mudou. Atualize a lista.".into());
            }
            port.exchange(ep, &[1, 3, 0, 2])?;
            self.active = true;
        }
        send_lighting(self.pid, initialize, palette, microphone, |command| {
            port.exchange_raw(ep, command)
        })?;
        self.last_palette = palette.to_vec();
        self.microphone_color = microphone;
        Ok(())
    }
}

impl Receiver {
    pub fn rediscover(api: &HidApi, scan: &mut Scan, mut previous: Vec<Self>) -> Vec<Self> {
        let mut detected = Self::discover(api, scan);
        for receiver in &mut detected {
            if let Some(index) = previous.iter().position(|old| old.path == receiver.path) {
                let mut old = previous.swap_remove(index);
                let same_headset = old
                    .peers
                    .iter()
                    .find(|p| p.pid == HEADSET)
                    .map(|p| p.endpoint)
                    == receiver
                        .peers
                        .iter()
                        .find(|p| p.pid == HEADSET)
                        .map(|p| p.endpoint);
                retain_peer_sessions(&mut old.peers, &mut receiver.peers);
                std::mem::swap(&mut old.device, &mut receiver.device);
                std::mem::swap(&mut old.profile_input, &mut receiver.profile_input);
                if same_headset {
                    old.headset_input.cancel();
                    std::mem::swap(&mut old.headset_input, &mut receiver.headset_input);
                }
                // Matched old peers are now inactive placeholders. Dropping
                // old releases only removed peers, never an unchanged headset.
            }
        }
        detected
    }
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
                    path: info.path().to_owned(),
                    headset_input: {
                        let mut input = crate::headset_button::Input::new(0);
                        if pid == HEADSET {
                            input.discover(api, info);
                        }
                        input
                    },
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
                        last_palette: vec![],
                        microphone_color: [0; 3],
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
                last_palette: vec![],
                microphone_color: [0; 3],
            });
        }
        let mut profile_input =
            crate::profile_buttons::Input::new(crate::profile_buttons::Kind::MouseWireless);
        profile_input.discover(api, info);
        Some(Self {
            path: info.path().to_owned(),
            headset_input: {
                let selector = headset_selector(&peers).unwrap_or(255);
                let mut input = crate::headset_button::Input::new(selector);
                input.discover(api, info);
                input
            },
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
    pub fn apply(&mut self, frame: &Frame, failures: &mut Failures, microphone: [u8; 3]) {
        for peer in &mut self.peers {
            if let Some(palette) = frame.get(peer.name) {
                if let Err(error) = peer.send(&self.device, palette, microphone) {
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
    pub fn headset_active(&self) -> bool {
        self.peers.iter().any(|p| p.pid == HEADSET && p.active)
    }
    pub fn poll_headset_button(
        &mut self,
        observation: Option<&crate::headset_button::Observed>,
    ) -> Option<crate::headset_button::Press> {
        self.headset_input.poll(self.headset_active(), observation)
    }
    pub fn refresh_microphone(&mut self, color: [u8; 3]) -> Result<(), String> {
        for peer in &mut self.peers {
            if peer.pid == HEADSET
                && peer.active
                && peer.microphone_color != color
                && !peer.last_palette.is_empty()
            {
                let palette = peer.last_palette.clone();
                if let Err(error) = peer.send(&self.device, &palette, color) {
                    peer.restore(&self.device);
                    return Err(error);
                }
            }
        }
        Ok(())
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
    fn headset_existing_lighting_handle_still_requires_successful_color_write() {
        for (open_status, write_status, expected, count) in [
            (0, 0, true, 2),
            (3, 0, true, 2),
            (3, 3, false, 2),
            (5, 0, false, 1),
        ] {
            let mut commands = Vec::new();
            let result = send_lighting(HEADSET, true, &[[1, 2, 3]], [0, 255, 0], |command| {
                commands.push(command.to_vec());
                let mut reply = [0; 64];
                reply[3] = if command[0] == 0x0d {
                    open_status
                } else {
                    write_status
                };
                Ok(reply)
            });
            assert_eq!(result.is_ok(), expected);
            assert_eq!(commands.len(), count);
            assert_eq!(commands[0], [0x0d, 0, 1]);
            if count == 2 {
                assert_eq!(commands[1][0], 6);
            }
        }
        assert!(validate_status(&[0x0d, 0, 1], 3, false).is_err());
        assert!(validate_status(&[1, 3, 0, 2], 3, true).is_err());
        assert!(validate_status(&[0x0d, 1, 1], 3, true).is_err());
        let mut calls = 0;
        assert!(send_lighting(HEADSET, true, &[[1, 2, 3]], [0; 3], |_| {
            calls += 1;
            Err("timeout".into())
        })
        .is_err());
        assert_eq!(calls, 1);
    }

    fn peer(pid: u16, endpoint: u8, active: bool) -> Peripheral {
        Peripheral {
            name: if pid == HEADSET {
                "Virtuoso RGB Wireless SE · Slipstream"
            } else {
                "Dark Core RGB Pro SE · Slipstream"
            },
            pid,
            endpoint,
            active,
            last_palette: if active { vec![[10, 20, 30]] } else { vec![] },
            microphone_color: [0, 255, 0],
        }
    }

    #[test]
    fn rediscovery_retains_active_peers_without_reopening_or_restoring_them() {
        let mut previous = [peer(HEADSET, 9, true), peer(MOUSE, 10, true)];
        let mut detected = [peer(MOUSE, 10, false), peer(HEADSET, 9, false)];
        retain_peer_sessions(&mut previous, &mut detected);
        assert!(detected.iter().all(|p| p.active));
        assert!(previous.iter().all(|p| !p.active));
        assert_eq!(detected[1].last_palette, [[10, 20, 30]]);
        let mut commands = Vec::new();
        send_lighting(
            detected[1].pid,
            !detected[1].active,
            &detected[1].last_palette,
            detected[1].microphone_color,
            |command| {
                commands.push(command.to_vec());
                Ok([0; 64])
            },
        )
        .unwrap();
        assert_eq!(commands.len(), 1);
        assert_eq!(commands[0][0], 6);
    }

    #[test]
    fn a_replaced_wireless_peer_never_inherits_the_old_session() {
        let mut previous = [peer(HEADSET, 9, true)];
        let mut detected = [peer(MOUSE, 9, false), peer(HEADSET, 11, false)];
        retain_peer_sessions(&mut previous, &mut detected);
        assert!(detected.iter().all(|p| !p.active));
        assert!(previous[0].active); // Removed session remains eligible for release.
    }
    #[test]
    fn mute_event_source_follows_identified_headset_pid_not_mouse_slot_or_order() {
        assert_eq!(
            headset_selector(&[peer(HEADSET, 9, false), peer(MOUSE, 10, false)]),
            Some(1)
        );
        assert_eq!(
            headset_selector(&[peer(MOUSE, 9, false), peer(HEADSET, 11, false)]),
            Some(3)
        );
        assert_eq!(headset_selector(&[peer(MOUSE, 10, false)]), None);
        assert_eq!(
            headset_selector(&[peer(HEADSET, 9, false), peer(HEADSET, 11, false)]),
            None
        );
    }
    #[test]
    fn planar_channels() {
        let c = colors(MOUSE, &[[1, 2, 3], [4, 5, 6]], [90, 80, 70]);
        assert_eq!(&c[..6], &[6, 0, 36, 0, 0, 0]);
        assert_eq!([c[6], c[18], c[30]], [1, 2, 3]);
        assert_eq!([c[13], c[25], c[37]], [4, 5, 6]);
        assert_eq!(
            &colors(HEADSET, &[[1, 2, 3]], [255, 0, 0])[6..],
            &[1, 1, 255, 2, 2, 0, 3, 3, 0]
        );
    }
    #[test]
    fn microphone_is_separate_from_headset_effect_and_mouse() {
        let palette = [[1, 2, 3], [4, 5, 6]];
        let red = colors(HEADSET, &palette, [255, 0, 0]);
        let green = colors(HEADSET, &palette, [0, 255, 0]);
        assert_eq!(&green[..6], &[6, 0, 9, 0, 0, 0]);
        assert_eq!([green[8], green[11], green[14]], [0, 255, 0]);
        for i in [6, 7, 9, 10, 12, 13] {
            assert_eq!(red[i], green[i]);
        }
        assert_eq!(
            colors(MOUSE, &palette, [255, 0, 0]),
            colors(MOUSE, &palette, [0, 255, 0])
        );
        assert_eq!(
            &colors(HEADSET, &[[0; 3]], [7, 8, 9])[6..],
            &[0, 0, 7, 0, 0, 8, 0, 0, 9]
        );
    }
}
