//! Corsair 0A3E, interface 3, collection FF42:1. Report 2 out, report 1 in.
use crate::{sample, Failures, Frame, Scan};
use hidapi::{HidApi, HidDevice};
use std::ffi::CString;
use std::time::{Duration, Instant};

const MOUSE: u16 = 0x1b7e;
const MOUSE_PRO: u16 = 0x1b80;
fn is_mouse(pid: u16) -> bool { matches!(pid, MOUSE | MOUSE_PRO) }
fn mouse_source(pid: u16) -> &'static str { if pid == MOUSE_PRO { "corsair:dark-core-pro" } else { "corsair:dark-core-pro-se" } }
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
    presence: Option<u8>,
    pending_peers: bool,
    profile_input: Option<crate::profile_buttons::Input>,
    headset_input: crate::headset_button::Input,
    maintenance_at: Instant,
    maintenance_error: Option<String>,
}

// Bragi requires command 12 even while color frames are being written.
// The USB mouse reference uses 20s; Slipstream uses 10s for hub and peers.
const KEEP_ALIVE: Duration = Duration::from_secs(10);
const KEEP_ALIVE_RETRY: Duration = Duration::from_secs(2);

fn present_endpoints(presence: Option<u8>) -> Vec<u8> {
    (1..=7).filter(|slot| presence.is_none_or(|mask| mask & (1 << slot) != 0))
        .map(|slot| 8 + slot).collect()
}

fn heartbeat_endpoints(wireless: bool, peers: &[Peripheral]) -> Vec<u8> {
    let mut endpoints = Vec::new();
    if peers.iter().any(|p| is_mouse(p.pid) && !p.last_palette.is_empty()) {
        if wireless { endpoints.push(8); }
        endpoints.extend(peers.iter().filter(|p| is_mouse(p.pid) && !p.last_palette.is_empty()).map(|p| p.endpoint));
    }
    endpoints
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
        crate::hid_exchange::confirmed(
            || {
                let written = self.dev.write(&request[..size]).map_err(|e| e.to_string())?;
                if written != size { return Err("Envio incompleto".into()); }
                Ok(())
            },
            |wait| {
                let mut reply = [0; 64];
                let n = self.dev.read_timeout(&mut reply, wait).map_err(|e| e.to_string())?;
                if self.mouse_usb && n == 64 {
                    reply.copy_within(0..63, 1);
                    reply[0] = 1;
                }
                Ok((n == 64 && reply[..3] == [1, ep - 8, command[0]]).then_some(reply))
            },
            &format!("Canal {ep} sem confirmação para {:02X} após nova tentativa. Dispositivo indisponível ou em suspensão.", command[0]),
        )
    }

    fn identify(self, ep: u8) -> Result<u16, String> {
        let r = self.exchange(ep, &[2, 0x12])?;
        Ok(u16::from_le_bytes([r[4], r[5]]))
    }
    fn presence(self) -> Result<u8, String> {
        self.exchange(8, &[2, 0x36]).map(|reply| reply[4] & 0xfe)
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
fn mouse_selector(peers: &[Peripheral]) -> Option<u8> {
    let mut found = peers.iter().filter(|p| is_mouse(p.pid));
    let selector = found.next()?.endpoint.checked_sub(8)?;
    (selector <= 4 && found.next().is_none()).then_some(selector)
}
fn discard_ambiguous_peers(peers: &mut Vec<Peripheral>, known: &[(u8,u16)]) -> Vec<&'static str> {
    // Discovery may already have suppressed duplicate display names. Count the
    // physical endpoints, not the deduplicated UI list, before enabling input.
    let rejected: Vec<_> = peers.iter().filter(|p| known.iter().filter(|(_,pid)| *pid == p.pid).count() != 1).map(|p| p.name).collect();
    peers.retain(|p| !rejected.contains(&p.name));
    rejected
}

fn colors(pid: u16, palette: &[[u8; 3]], microphone: [u8; 3]) -> Vec<u8> {
    let count = if is_mouse(pid) { 12 } else { 3 };
    let mut packet = vec![0; 6 + 3 * count];
    packet[0] = 6;
    packet[2] = (3 * count) as u8;
    let zones = if is_mouse(pid) { 8 } else { 2 };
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
    fn invalidate(&mut self) {
        self.active = false;
        self.last_palette.clear();
    }
    fn transport<'a>(&self, dev: &'a HidDevice) -> Transport<'a> {
        Transport {
            dev,
            mouse_usb: self.endpoint == 8 && is_mouse(self.pid),
        }
    }
    fn restore(&mut self, dev: &HidDevice) {
        if self.active {
            let port = self.transport(dev);
            if self.endpoint == 8 || port.identify(self.endpoint) == Ok(self.pid) {
                let _ = port.exchange(self.endpoint, &[1, 3, 0, 1]);
            }
        }
        self.invalidate();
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
        }
        send_lighting(self.pid, initialize, palette, microphone, |command| {
            port.exchange_raw(ep, command)
        })?;
        self.active = true;
        self.last_palette = palette.to_vec();
        self.microphone_color = microphone;
        Ok(())
    }
}

impl Receiver {
    pub fn rediscover(api: &HidApi, scan: &mut Scan, mut previous: Vec<Self>) -> Vec<Self> {
        let mut detected = Self::discover(api, scan);
        // USB charging can move the same mouse away from its wireless slot.
        // Releasing that old slot would switch the mouse back to hardware mode
        // while its new transport is taking control.
        for old in &mut previous {
            for peer in &mut old.peers {
                if is_mouse(peer.pid) && detected.iter().any(|receiver| {
                    receiver.peers.iter().any(|next| {
                        next.pid == peer.pid
                            && (receiver.path != old.path || next.endpoint != peer.endpoint)
                    })
                }) {
                    peer.invalidate();
                }
            }
        }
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
                receiver.maintenance_at = old.maintenance_at;
                receiver.maintenance_error = old.maintenance_error.take();
                // Keep the freshly opened handle: a USB reconnect can reuse
                // the same path while the previous handle is already stale.
                if mouse_selector(&old.peers) == mouse_selector(&receiver.peers) {
                    if let Some(input) = old.profile_input.as_mut() { input.stop(); }
                    std::mem::swap(&mut old.profile_input, &mut receiver.profile_input);
                }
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
                MOUSE | MOUSE_PRO if info.interface_number() == 1 && info.usage_page() == 0xff42 && info.usage() == 1 => {
                    if pid == MOUSE_PRO { "Dark Core RGB Pro · USB" } else { "Dark Core RGB Pro SE · USB" }
                }
                _ => continue,
            };
            let matching = api.device_list().filter(|d| {
                d.vendor_id() == info.vendor_id() && d.product_id() == pid
                    && d.interface_number() == info.interface_number()
                    && d.usage_page() == info.usage_page() && d.usage() == info.usage()
            }).count();
            if matching != 1 {
                scan.inventory.push(format!("{name}: interfaces físicas ambíguas; controle desativado"));
                continue;
            }
            if scan.targets.iter().any(|n| n == name) {
                continue;
            }
            let opened = info.open_device(api);
            if let Err(error) = &opened {
                scan.inventory.push(format!("{name}: interface RGB indisponível: {error}"));
                scan.retry_required = true;
            }
            if let Ok(device) = opened {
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
                    profile_input: if is_mouse(pid) {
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
                    maintenance_at: Instant::now() + KEEP_ALIVE,
                    maintenance_error: None,
                    known: vec![],
                    presence: None,
                    pending_peers: false,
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
        let candidates: Vec<_> = api.device_list().filter(|d| {
            d.vendor_id() == 0x1b1c
                && d.product_id() == 0x0a3e
                && d.interface_number() == 3
                && d.usage_page() == 0xff42
                && d.usage() == 1
        }).collect();
        if candidates.len() != 1 {
            if candidates.len() > 1 { scan.inventory.push("Slipstream: múltiplos receptores; controle nativo desativado por ambiguidade".into()); }
            return None;
        }
        let info = candidates[0];
        let device = info
            .open_device(api)
            .map_err(|e| {
                scan.inventory.push(format!("Slipstream indisponível: {e}"));
                scan.retry_required = true;
            })
            .ok()?;
        let mut peers = Vec::new();
        let mut known = Vec::new();
        let port = Transport { dev: &device, mouse_usb: false };
        let presence = port.presence().ok();
        let mut pending_peers = false;
        for endpoint in present_endpoints(presence) {
            let pid = match port.identify(endpoint) {
                Ok(pid) => pid,
                Err(error) => {
                    if presence.is_some() {
                        pending_peers = true;
                        scan.retry_required = true;
                        scan.inventory.push(format!("Slipstream · canal {endpoint} conectado, mas sem resposta RGB: {error}. Nova tentativa automática."));
                    }
                    continue;
                }
            };
            let name = match pid {
                MOUSE => "Dark Core RGB Pro SE · Slipstream",
                MOUSE_PRO => "Dark Core RGB Pro · Slipstream",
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
        let ambiguous = discard_ambiguous_peers(&mut peers,&known);
        if !ambiguous.is_empty() {
            scan.inventory.push("Slipstream: periféricos com a mesma identidade; controle desses modelos desativado".into());
            scan.targets.retain(|name| !ambiguous.contains(&name.as_str()));
        }
        let mut profile_input =
            crate::profile_buttons::Input::new(crate::profile_buttons::Kind::MouseWireless(mouse_selector(&peers).unwrap_or(255)));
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
            maintenance_at: Instant::now() + KEEP_ALIVE,
            maintenance_error: None,
            known,
            presence,
            pending_peers,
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
        let presence = port.presence().ok();
        if self.pending_peers || presence != self.presence {
            return true;
        }
        let found: Vec<_> = present_endpoints(presence).into_iter()
            .filter_map(|endpoint| {
                let pid = port.identify(endpoint).ok()?;
                matches!(pid, MOUSE | MOUSE_PRO | HEADSET).then_some((endpoint, pid))
            })
            .collect();
        found != self.known
    }
    pub fn apply(&mut self, frame: &Frame, failures: &mut Failures, microphone: [u8; 3]) {
        for peer in &mut self.peers {
            if let Some(palette) = frame.get(peer.name) {
                if let Err(error) = peer.send(&self.device, palette, microphone) {
                    peer.invalidate();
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
    pub fn maintain_lighting(&mut self) {
        let now = Instant::now();
        if now < self.maintenance_at { return; }
        let endpoints = heartbeat_endpoints(self.wireless, &self.peers);
        let result = (|| -> Result<(), String> {
            for endpoint in endpoints {
                Transport { dev: &self.device, mouse_usb: !self.wireless }
                    .exchange(endpoint, &[0x12])?;
            }
            // After a missed heartbeat, reassert software mode and the saved
            // colors. No hardware-mode command is sent during recovery.
            if self.maintenance_error.is_some() {
                for peer in self.peers.iter_mut().filter(|p| is_mouse(p.pid) && !p.last_palette.is_empty()) {
                    let palette = peer.last_palette.clone();
                    peer.active = false;
                    peer.send(&self.device, &palette, peer.microphone_color)?;
                }
            }
            Ok(())
        })();
        self.maintenance_at = now + if result.is_ok() { KEEP_ALIVE } else { KEEP_ALIVE_RETRY };
        let error = result.err();
        if error != self.maintenance_error {
            // Sparse connection diagnostics, without recording HID input.
            use std::io::Write;
            if let Ok(mut log) = std::fs::OpenOptions::new().create(true).append(true).open("mouse-rgb.log") {
                let _ = writeln!(log, "{:?} {}: {}", std::time::SystemTime::now(), if self.wireless { "Slipstream" } else { "USB" }, error.as_deref().unwrap_or("sessão RGB recuperada"));
            }
        }
        self.maintenance_error = error;
    }
    fn mouse_active(&self) -> bool {
        self.peers.iter().any(|p| is_mouse(p.pid) && p.active)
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
                    peer.invalidate();
                    return Err(error);
                }
            }
        }
        Ok(())
    }
    pub fn poll_profile_buttons(&mut self, events: &mut Vec<&'static str>) {
        let active = self.mouse_active();
        let source = self.peers.iter().find(|p| is_mouse(p.pid)).map(|p| mouse_source(p.pid));
        if let Some(input) = &mut self.profile_input {
            for _ in 0..input.poll(active) {
                if let Some(source) = source { events.push(source); }
            }
        }
    }
    pub fn profile_button_status(&self) -> Option<serde_json::Value> {
        self.profile_input
            .as_ref()
            .map(|input| {
                let mut status = input.status(self.mouse_active());
                status["lightingError"] = serde_json::json!(self.maintenance_error);
                if let Some(peer) = self.peers.iter().find(|p| is_mouse(p.pid)) { status["source"] = serde_json::json!(mouse_source(peer.pid)); }
                status
            })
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
    fn receiver_presence_selects_connected_slots_including_the_last_slot() {
        assert_eq!(present_endpoints(Some(0x06)), [9, 10]);
        assert_eq!(present_endpoints(Some(0x80)), [15]);
        assert!(present_endpoints(Some(0)).is_empty());
        assert!(present_endpoints(Some(1)).is_empty()); // Bit 0 is the receiver.
        assert_eq!(present_endpoints(None), [9, 10, 11, 12, 13, 14, 15]);
    }

    #[test]
    fn mouse_keepalive_targets_usb_or_receiver_and_paired_mouse() {
        let usb = [peer(MOUSE, 8, true)];
        assert_eq!(heartbeat_endpoints(false, &usb), [8]);
        let wireless = [peer(HEADSET, 9, true), peer(MOUSE, 10, true)];
        assert_eq!(heartbeat_endpoints(true, &wireless), [8, 10]);
        let moved = [peer(MOUSE_PRO, 12, true)];
        assert_eq!(heartbeat_endpoints(true, &moved), [8, 12]);
    }

    #[test]
    fn mouse_keepalive_stops_when_control_is_disabled_but_recovers_a_lost_session() {
        let mut mouse = peer(MOUSE, 10, true);
        // A failed heartbeat retains the desired colors for recovery.
        mouse.active = false;
        assert_eq!(heartbeat_endpoints(true, std::slice::from_ref(&mouse)), [8, 10]);
        // Explicit disable/handoff invalidates those colors and stops traffic.
        mouse.invalidate();
        assert!(heartbeat_endpoints(true, &[mouse]).is_empty());
        assert!(heartbeat_endpoints(true, &[peer(HEADSET, 9, true)]).is_empty());
        assert!(heartbeat_endpoints(false, &[]).is_empty());
    }

    #[test]
    fn mouse_model_and_notification_source_are_explicit_and_unique() {
        for pid in [MOUSE, MOUSE_PRO] {
            assert!(is_mouse(pid));
            assert_eq!(colors(pid,&[[12,34,56]],[255,0,0]), colors(MOUSE,&[[12,34,56]],[0,255,0]));
            assert_eq!(mouse_selector(&[peer(HEADSET,9,true),peer(pid,10,true)]),Some(2));
            assert_eq!(mouse_selector(&[peer(pid,9,true),peer(MOUSE_PRO,10,true)]),None);
        }
        for pid in [HEADSET, 0x1b35, 0x1b4b, 0x1b5e, 0xffff] { assert!(!is_mouse(pid)); }
        assert_eq!(mouse_source(MOUSE_PRO),"corsair:dark-core-pro");
        assert_eq!(mouse_source(MOUSE),"corsair:dark-core-pro-se");
        assert_eq!(mouse_selector(&[peer(HEADSET,9,true)]),None);
    }
    #[test]
    fn duplicate_physical_peers_are_rejected_even_after_display_name_deduplication() {
        let mut peers=vec![peer(HEADSET,9,false),peer(MOUSE,11,false)];
        let rejected=discard_ambiguous_peers(&mut peers,&[(9,HEADSET),(10,HEADSET),(11,MOUSE)]);
        assert_eq!(rejected.len(),1);
        assert_eq!(headset_selector(&peers),None);
        assert_eq!(mouse_selector(&peers),Some(3));
        assert!(discard_ambiguous_peers(&mut peers,&[(11,MOUSE)]).is_empty());
    }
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
    fn failed_mouse_session_reopens_lighting_without_restoring_hardware_mode() {
        let mut mouse = peer(MOUSE, 10, true);
        mouse.invalidate();
        assert!(!mouse.active);
        assert!(mouse.last_palette.is_empty());
        let mut commands = Vec::new();
        send_lighting(mouse.pid, !mouse.active, &[[10, 20, 30]], [0; 3], |command| {
            commands.push(command.to_vec());
            Ok([0; 64])
        }).unwrap();
        assert_eq!(commands[0], [0x0d, 0, 1]);
        assert_eq!(commands[1][0], 6);
        assert_eq!(commands.len(), 2);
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
