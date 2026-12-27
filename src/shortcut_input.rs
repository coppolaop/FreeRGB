//! A key already held at startup/rebinding does not constitute a new shortcut.
#[derive(Default)]
pub struct Gate {
    bindings: [u8; 4],
    down: [bool; 4],
    ready: [bool; 4],
}
impl Gate {
    pub fn sample(&mut self, bindings: [u8; 4], pressed: [bool; 4]) -> Vec<usize> {
        let mut actions = Vec::new();
        for i in 0..4 {
            if bindings[i] != self.bindings[i] {
                self.ready[i] = !pressed[i];
                self.down[i] = pressed[i];
            } else if !pressed[i] {
                self.ready[i] = true;
            } else if bindings[i] != 0 && self.ready[i] && !self.down[i] {
                actions.push(i);
            }
            self.down[i] = pressed[i];
        }
        self.bindings = bindings;
        actions
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn held_mute_shortcut_at_startup_requires_release_and_a_new_press() {
        let mut gate = Gate::default();
        let keys = [0, 0, 5, 0];
        assert!(gate.sample(keys, [false, false, true, false]).is_empty());
        for _ in 0..100 {
            assert!(gate.sample(keys, [false, false, true, false]).is_empty());
        }
        assert!(gate.sample(keys, [false; 4]).is_empty());
        assert_eq!(gate.sample(keys, [false, false, true, false]), [2]);
        assert!(gate.sample(keys, [false, false, true, false]).is_empty());
    }
    #[test]
    fn rebinding_or_reenabling_a_held_key_never_triggers_mute() {
        let mut gate = Gate::default();
        gate.sample([0, 0, 5, 0], [false; 4]);
        for keys in [[0, 0, 6, 0], [0; 4], [0, 0, 6, 0]] {
            assert!(gate.sample(keys, [false, false, true, false]).is_empty());
        }
        assert!(gate.sample([0, 0, 6, 0], [false; 4]).is_empty());
        assert_eq!(gate.sample([0, 0, 6, 0], [false, false, true, false]), [2]);
    }
}
