//! K95 input IDs and LED addresses are different protocol namespaces.
pub const LEFT_WINDOWS: usize = 61;
pub const RIGHT_WINDOWS: usize = 68;
pub const LOCK_LED: usize = 8;
pub const LED_COUNT: usize = 168;

#[derive(Clone, serde::Deserialize)]
#[serde(default)]
pub struct Colors {
    pub locked: [u8; 3],
    pub unlocked: [u8; 3],
}
impl Default for Colors {
    fn default() -> Self {
        Self {
            locked: [255, 0, 0],
            unlocked: [0, 255, 0],
        }
    }
}
impl Colors {
    pub fn palette(&self, colors: &[[u8; 3]], locked: bool) -> Vec<[u8; 3]> {
        let mut result: Vec<_> = (0..LED_COUNT)
            .map(|i| crate::sample(colors, i, LED_COUNT))
            .collect();
        result[LOCK_LED] = if locked { self.locked } else { self.unlocked };
        result
    }
}
pub fn input_mode(key: usize, locked: bool) -> u8 {
    if locked && matches!(key, LEFT_WINDOWS | RIGHT_WINDOWS) {
        return 0;
    }
    if crate::profile_buttons::k95_control_key(key) {
        0xc0
    } else {
        0x80
    }
}
pub fn windows_routing(locked: bool) -> [[u8; 65]; 2] {
    let mut routing = [0; 65];
    routing[1..4].copy_from_slice(&[7, 0x40, 2]);
    for (pair, key) in [LEFT_WINDOWS, RIGHT_WINDOWS].into_iter().enumerate() {
        routing[5 + pair * 2] = key as u8;
        routing[6 + pair * 2] = input_mode(key, locked);
    }
    let mut commit = [0; 65];
    commit[1..6].copy_from_slice(&[7, 5, 2, 0, 3]);
    [routing, commit]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lock_changes_only_windows_keys_and_preserves_abnt2_altgr() {
        for key in 0..152 {
            if [LEFT_WINDOWS, RIGHT_WINDOWS].contains(&key) {
                assert_eq!(input_mode(key, true), 0);
                assert_eq!(input_mode(key, false), 0x80);
            } else {
                assert_eq!(input_mode(key, true), input_mode(key, false));
                assert_ne!(input_mode(key, true) & 0x80, 0);
            }
        }
        assert_eq!(input_mode(67, true), 0x80); // AltGr, not right Windows.
        let reports = windows_routing(true);
        assert_eq!(&reports[0][1..9], &[7, 0x40, 2, 0, 61, 0, 68, 0]);
        assert!(reports[0][9..].iter().all(|b| *b == 0));
        assert_eq!(&windows_routing(false)[0][5..9], &[61, 0x80, 68, 0x80]);
        assert_eq!(&reports[1][1..6], &[7, 5, 2, 0, 3]);
    }
    #[test]
    fn only_the_lock_button_led_overrides_the_effect_even_when_brightness_is_zero() {
        let colors = Colors::default();
        let unlocked = colors.palette(&[[10, 20, 30]], false);
        let locked = colors.palette(&[[10, 20, 30]], true);
        for i in 0..LED_COUNT {
            assert_eq!(
                unlocked[i],
                if i == LOCK_LED {
                    [0, 255, 0]
                } else {
                    [10, 20, 30]
                }
            );
            assert_eq!(
                locked[i],
                if i == LOCK_LED {
                    [255, 0, 0]
                } else {
                    [10, 20, 30]
                }
            );
        }
        let custom = Colors {
            locked: [2, 4, 6],
            unlocked: [1, 3, 5],
        };
        assert_eq!(custom.palette(&[[0; 3]], true)[LOCK_LED], [2, 4, 6]);
        assert_eq!(custom.palette(&[[0; 3]], false)[LOCK_LED], [1, 3, 5]);
    }
}
