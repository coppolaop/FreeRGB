//! An allowlist of NXP keyboards sharing the documented input and 24-bit RGB
//! protocol. Never select by a marketing name or by vendor ID alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Keyboard {
    pub pid: u16,
    pub id: &'static str,
    pub name: &'static str,
    pub target: &'static str,
}
// ckb-next usb.h/keymap.c; OpenRGB CorsairPeripheralControllerDetect.cpp.
// K100, K70 PRO/CORE/TKL and K55 use other protocols and are deliberately absent.
pub const KEYBOARDS: &[Keyboard] = &[
    Keyboard {
        pid: 0x1b2d,
        id: "corsair:k95-platinum",
        name: "K95 RGB Platinum",
        target: "K95 RGB Platinum · USB",
    },
    Keyboard {
        pid: 0x1b49,
        id: "corsair:k70-mk2",
        name: "K70 RGB MK.2",
        target: "K70 RGB MK.2 · USB",
    },
    Keyboard {
        pid: 0x1b6b,
        id: "corsair:k70-mk2-se",
        name: "K70 RGB MK.2 SE",
        target: "K70 RGB MK.2 SE · USB",
    },
    Keyboard {
        pid: 0x1b55,
        id: "corsair:k70-mk2-lp",
        name: "K70 RGB MK.2 Low Profile",
        target: "K70 RGB MK.2 Low Profile · USB",
    },
];
pub fn keyboard(vid: u16, pid: u16) -> Option<&'static Keyboard> {
    (vid == 0x1b1c)
        .then(|| KEYBOARDS.iter().find(|k| k.pid == pid))
        .flatten()
}
pub fn control(
    vid: u16,
    pid: u16,
    interface: i32,
    page: u16,
    usage: u16,
) -> Option<&'static Keyboard> {
    if interface != 1 || page != 0xffc2 || usage != 4 {
        return None;
    }
    keyboard(vid, pid)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_exact_documented_models_are_allowed() {
        for k in KEYBOARDS {
            assert_eq!(keyboard(0x1b1c, k.pid), Some(k));
            assert!(keyboard(0x046d, k.pid).is_none());
            assert_eq!(
                KEYBOARDS
                    .iter()
                    .filter(|other| other.id == k.id || other.pid == k.pid)
                    .count(),
                1
            );
        }
        for pid in [0, 0xffff, 0x1b7c, 0x1b7d, 0x1bb3, 0x1b89, 0x1b3d, 0x1ba1] {
            assert!(keyboard(0x1b1c, pid).is_none());
        }
    }
    #[test]
    fn known_model_still_requires_the_exact_lighting_collection() {
        for k in KEYBOARDS {
            assert_eq!(control(0x1b1c, k.pid, 1, 0xffc2, 4), Some(k));
            for (interface, page, usage) in [
                (0, 0xffc0, 2),
                (0, 0xffc2, 3),
                (1, 1, 6),
                (1, 0xff42, 1),
                (2, 0xffc2, 4),
                (1, 0xffc2, 3),
            ] {
                assert!(control(0x1b1c, k.pid, interface, page, usage).is_none());
            }
        }
    }
}
