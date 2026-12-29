//! Protocol facts: ckb-next src/daemon/{usb.h,keymap.c,bragi_proto.h}.
//! Separate from RGB compatibility: matching a model never enables RGB writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protocol { Nxp, Bragi }
#[derive(Clone, Copy, Debug)]
pub struct Model {
    pub pid: u16,
    pub name: &'static str,
    pub protocol: Protocol,
    pub packet_size: usize,
}
pub const MODELS: &[Model] = &[
    Model { pid: 0x1b2d, name: "K95 RGB Platinum", protocol: Protocol::Nxp, packet_size: 64 },
    Model { pid: 0x1b3d, name: "K55 RGB", protocol: Protocol::Nxp, packet_size: 64 },
    Model { pid: 0x1b89, name: "K95 RGB Platinum XT", protocol: Protocol::Bragi, packet_size: 64 },
    Model { pid: 0x1ba4, name: "K55 RGB PRO", protocol: Protocol::Bragi, packet_size: 64 },
    Model { pid: 0x1ba1, name: "K55 RGB PRO XT", protocol: Protocol::Bragi, packet_size: 64 },
    Model { pid: 0x1b7c, name: "K100 RGB OPX", protocol: Protocol::Bragi, packet_size: 1024 },
    Model { pid: 0x1b7d, name: "K100 RGB Mechanical", protocol: Protocol::Bragi, packet_size: 1024 },
    Model { pid: 0x1bc5, name: "K100 RGB OPX V2", protocol: Protocol::Bragi, packet_size: 1024 },
];
pub fn find(vid: u16, pid: u16) -> Option<&'static Model> {
    (vid == 0x1b1c).then(|| MODELS.iter().find(|m| m.pid == pid)).flatten()
}
impl Model {
    pub fn restore_mode(&self, current: u16, experimental: bool) -> Result<Option<u16>, String> {
        match current {
            2 => Ok(None),
            1 if experimental => Ok(Some(1)),
            1 => Err(format!("{} em modo hardware; mudanca experimental exige --experimental-software-mode (pode afetar RGB e controles extras)", self.name)),
            _ => Err(format!("Modo Bragi desconhecido: {current}")),
        }
    }
    pub fn control(&self) -> (u16, u16) {
        match self.protocol { Protocol::Nxp => (0xffc2, 4), Protocol::Bragi => (0xff42, 1) }
    }
    pub fn input(&self) -> (u16, u16) {
        match self.protocol { Protocol::Nxp => (0xffc0, 2), Protocol::Bragi => (0xff42, 2) }
    }
    pub fn mask(&self, report: &[u8]) -> Option<u8> {
        match self.protocol {
            Protocol::Nxp => crate::stream_deck::mask(report),
            // Bragi notifications have their own 64-byte report regardless of
            // command size. Byte zero is the wired device's report ID, not 08.
            Protocol::Bragi if report.len() == 64 && report[..2] == [0, 2] => {
                Some((0..6).fold(0, |mask, i| {
                    let bit = 131 + i;
                    mask | (((report[2 + bit / 8] >> (bit % 8)) & 1) << i)
                }))
            }
            _ => None,
        }
    }
    pub fn bragi_command(&self, command: u8, property: u8, value: u16) -> Vec<u8> {
        let mut packet = vec![0; self.packet_size + 1];
        packet[1..7].copy_from_slice(&[8, command, property, 0, value as u8, (value >> 8) as u8]);
        packet
    }
    pub fn bragi_response(&self, command: u8, report: &[u8]) -> Option<Result<u16, String>> {
        // Wired replies use selector 00; 08 is the request address.
        if report.len() != self.packet_size || report[..2] != [0, command] { return None; }
        Some(if report[2] == 0 {
            Ok(u16::from_le_bytes([report[3], report[4]]))
        } else { Err(format!("Bragi comando {command:02x}: status {}", report[2])) })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_model_and_protocol_selection() {
        for model in MODELS {
            assert!(find(0x1234, model.pid).is_none());
            assert_eq!(find(0x1b1c, model.pid).unwrap().protocol, model.protocol);
            assert_eq!(MODELS.iter().filter(|m| m.pid == model.pid).count(), 1);
        }
        // Legacy K95/K90, receivers and ordinary K70s are not six-key models.
        for pid in [0x1b11, 0x1b08, 0x1b02, 0x1ba6, 0x1b49, 0xffff] {
            assert!(find(0x1b1c, pid).is_none());
        }
    }
    #[test]
    fn bragi_extracts_only_gkeys_not_dial_media_or_replies() {
        for model in MODELS.iter().filter(|m| m.protocol == Protocol::Bragi) {
            for bit in 0..152 {
                let mut report = [0; 64]; report[1] = 2;
                report[2 + bit / 8] |= 1 << (bit % 8);
                let expected = if (131..137).contains(&bit) { 1 << (bit - 131) } else { 0 };
                assert_eq!(model.mask(&report), Some(expected), "{} bit {bit}", model.name);
            }
            for header in [[0, 1], [0, 5], [8, 2], [1, 2], [3, 2]] {
                let mut report = [255; 64]; report[..2].copy_from_slice(&header);
                assert_eq!(model.mask(&report), None);
            }
            assert_eq!(model.mask(&[0; 63]), None);
            let packet = model.bragi_command(1, 3, 2);
            assert_eq!(packet.len(), model.packet_size + 1);
            assert_eq!(&packet[..7], &[0, 8, 1, 3, 0, 2, 0]);
            assert!(packet[7..].iter().all(|b| *b == 0));
        }
    }
    #[test]
    fn bragi_responses_require_matching_selector_command_and_length() {
        for model in MODELS.iter().filter(|m| m.protocol == Protocol::Bragi) {
            let mut response = vec![0; model.packet_size]; response[1] = 2; response[3] = 1;
            assert_eq!(model.bragi_response(2, &response), Some(Ok(1)));
            assert_eq!(model.bragi_response(1, &response), None);
            assert_eq!(model.bragi_response(2, &response[..63]), None);
            response[0] = 8;
            assert_eq!(model.bragi_response(2, &response), None);
            response[0] = 0; response[2] = 5;
            assert!(model.bragi_response(2, &response).unwrap().is_err());
        }
    }
    #[test]
    fn hardware_mode_changes_require_explicit_option_and_have_rollback() {
        let model = find(0x1b1c, 0x1b89).unwrap();
        assert!(model.restore_mode(1, false).is_err());
        assert_eq!(model.restore_mode(1, true), Ok(Some(1)));
        assert_eq!(model.restore_mode(2, false), Ok(None));
        assert_eq!(model.restore_mode(2, true), Ok(None));
        for mode in [0, 3, 255] { assert!(model.restore_mode(mode, true).is_err()); }
    }
}
