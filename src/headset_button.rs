//! Explicit physical gestures, isolated from the read-only LED monitor.
use std::time::{Duration, Instant};

// Confirmed against the user's FF42:2 notification trace. Source 1 is the
// headset, source 2 the mouse on that receiver; callers resolve it by PID,
// rather than hardcoding that assignment. Both sources use report/type 03/02.
fn pressed(selector: u8, report: &[u8]) -> Option<bool> {
    if selector > 4
        || report.len() != 64
        || report[..3] != [3, selector, 2]
        || report[3] > 1
        || report[4..].iter().any(|b| *b != 0)
    {
        return None;
    }
    Some(report[3] == 1)
}

// There is no public constructor or Clone. A notification count, a color
// change or an arbitrary HID packet cannot manufacture a mute authorization.
#[derive(Clone)]
pub struct Observed {
    pub source: String,
    pub muted: bool,
    pub when: Instant,
}
pub struct Press {
    before: Observed,
    released: Instant,
}
impl Press {
    pub fn desired(self, now: Instant, source: &str, current: bool) -> Option<bool> {
        if now.checked_duration_since(self.released)? > Duration::from_millis(250) {
            return None;
        }
        // Preserve an external/native change made since the button went down.
        // In particular, never invert a native mute a second time.
        (source == self.before.source && current == self.before.muted).then_some(!self.before.muted)
    }
}

#[derive(Default)]
pub struct Gesture {
    held: bool,
    down: Option<(Instant, Observed)>,
    last: Option<Instant>,
    pending: Option<Press>,
    count: u32,
}
impl Gesture {
    fn begin(&mut self) {
        self.pending = None;
        self.count = 0;
    }
    fn report(
        &mut self,
        selector: u8,
        report: &[u8],
        now: Instant,
        fresh: bool,
        observation: Option<&Observed>,
    ) {
        if fresh && report.is_empty() {
            *self = Self::default();
            return;
        }
        let Some(down) = pressed(selector, report) else {
            return;
        };
        if fresh {
            self.held = down;
            self.down = None;
            return;
        }
        if down {
            if self.held {
                return;
            }
            self.held = true;
            if self
                .last
                .is_some_and(|t| now.saturating_duration_since(t) < Duration::from_millis(150))
            {
                return;
            }
            if let Some(before) = observation
                .filter(|o| now.saturating_duration_since(o.when) <= Duration::from_millis(500))
            {
                self.down = Some((now, before.clone()));
            }
            return;
        }
        self.held = false;
        let Some((start, before)) = self.down.take() else {
            return;
        };
        // Long holds control sidetone. Coalesced old queues and switch bounce
        // are not evidence of a new short physical press.
        if !(Duration::from_millis(20)..=Duration::from_secs(1))
            .contains(&now.saturating_duration_since(start))
        {
            return;
        }
        self.last = Some(now);
        self.count += 1;
        self.pending = Some(Press {
            before,
            released: now,
        });
    }
    fn take(&mut self) -> Option<Press> {
        if self.count == 1 {
            self.pending.take()
        } else {
            self.pending = None;
            None
        }
    }
}

pub struct Input {
    reader: Option<crate::profile_buttons::Input>,
    selector: u8,
    gesture: Gesture,
}
impl Input {
    pub fn new(selector: u8) -> Self {
        Self {
            reader: None,
            selector,
            gesture: Gesture::default(),
        }
    }
    pub fn discover(&mut self, api: &hidapi::HidApi, info: &hidapi::DeviceInfo) {
        let mut reader =
            crate::profile_buttons::Input::new(crate::profile_buttons::Kind::MouseWireless(255));
        reader.discover(api, info);
        self.reader = Some(reader);
    }
    pub fn poll(&mut self, active: bool, observation: Option<&Observed>) -> Option<Press> {
        self.gesture.begin();
        let Some(reader) = &mut self.reader else {
            return None;
        };
        let selector = self.selector;
        let gesture = &mut self.gesture;
        if !reader.read_reports(active, |report, fresh| {
            gesture.report(selector, report, Instant::now(), fresh, observation)
        }) {
            *gesture = Gesture {
                held: true,
                ..Gesture::default()
            };
            return None;
        }
        self.gesture.take()
    }
    pub fn cancel(&mut self) {
        self.gesture = Gesture::default();
        if let Some(reader) = &mut self.reader {
            reader.stop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn packet(source: u8, down: bool) -> [u8; 64] {
        let mut report = [0; 64];
        report[..4].copy_from_slice(&[3, source, 2, u8::from(down)]);
        report
    }
    fn observed(now: Instant, muted: bool) -> Observed {
        Observed {
            source: "headset-endpoint".into(),
            muted,
            when: now,
        }
    }
    fn gesture(selector: u8, muted: bool) -> Press {
        let now = Instant::now() - Duration::from_millis(100);
        let mut button = Gesture::default();
        button.begin();
        button.report(
            selector,
            &packet(selector, true),
            now,
            false,
            Some(&observed(now, muted)),
        );
        button.report(
            selector,
            &packet(selector, false),
            now + Duration::from_millis(100),
            false,
            Some(&observed(now, muted)),
        );
        button.take().unwrap()
    }

    #[test]
    fn real_receiver_mouse_clicks_never_mute_or_unmute_even_during_capture() {
        let trace: serde_json::Value = serde_json::from_str(include_str!(
            "../tools/fixtures/virtuoso-slipstream-notifications.json"
        ))
        .unwrap();
        let selector = trace["headsetSelector"].as_u64().unwrap() as u8;
        let mouse = trace["mouseSelector"].as_u64().unwrap() as u8;
        assert_ne!(selector, mouse);
        let events = trace["events"].as_array().unwrap();
        assert!(events.iter().any(|e| e["report"][1] == mouse));
        assert!(events.iter().any(|e| e["report"][1] == mouse && e["report"][2] == 2 && e["report"][3] == 1),
            "fixture must contain the exact mouse packets wrongly accepted by the old matcher");
        for initial in [false, true] {
            for recording in [false, true] {
                let mut button = Gesture::default();
                let now = Instant::now();
                let muted = initial;
                let mut writes = 0;
                for event in events.iter().filter(|e| e["report"][1] == mouse) {
                    let data: Vec<u8> = event["report"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|v| v.as_u64().unwrap() as u8)
                        .collect();
                    let time = now + Duration::from_millis(event["ms"].as_u64().unwrap());
                    button.begin();
                    button.report(selector, &data, time, false, Some(&observed(time, muted)));
                    if button.take().is_some() {
                        writes += 1;
                    }
                    assert_eq!(muted, initial, "recording={recording}");
                }
                assert_eq!(
                    writes, 0,
                    "mouse notifications must not authorize audio writes"
                );
            }
        }
    }

    #[test]
    fn captured_headset_presses_authorize_manual_mute_while_recording() {
        let trace: serde_json::Value = serde_json::from_str(include_str!(
            "../tools/fixtures/virtuoso-slipstream-notifications.json"
        ))
        .unwrap();
        let selector = trace["headsetSelector"].as_u64().unwrap() as u8;
        let now = Instant::now();
        let mut button = Gesture::default();
        let mut muted = false;
        let mut writes = 0;
        for event in trace["events"].as_array().unwrap() {
            let data: Vec<u8> = event["report"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_u64().unwrap() as u8)
                .collect();
            let time = now + Duration::from_millis(event["ms"].as_u64().unwrap());
            button.begin();
            button.report(selector, &data, time, false, Some(&observed(time, muted)));
            if let Some(press) = button.take() {
                assert_eq!(data[1], selector);
                assert_eq!(data[3], 0, "act only after a complete physical gesture");
                if let Some(desired) = press.desired(time, "headset-endpoint", muted) {
                    muted = desired;
                    writes += 1;
                }
            }
        }
        assert!(
            writes >= 2,
            "actual manual gestures must work, not merely be ignored"
        );
    }

    #[test]
    fn each_assigned_usb_or_wireless_source_requires_a_complete_gesture() {
        for selector in 0..=4 {
            assert_eq!(
                gesture(selector, false).desired(Instant::now(), "headset-endpoint", false),
                Some(true)
            );
            assert_eq!(
                gesture(selector, true).desired(Instant::now(), "headset-endpoint", true),
                Some(false)
            );
            for wrong in 0..=4 {
                if wrong != selector {
                    assert_eq!(pressed(selector, &packet(wrong, true)), None);
                }
            }
        }
    }

    #[test]
    fn malformed_headers_lengths_status_and_nonzero_payload_never_authorize() {
        let valid = packet(1, true);
        for length in 0..=128 {
            if length == 64 {
                continue;
            }
            let mut invalid = vec![0; length];
            let size = length.min(64);
            invalid[..size].copy_from_slice(&valid[..size]);
            assert_eq!(pressed(1, &invalid), None);
        }
        for byte in 0..64 {
            for value in 0..=255 {
                if value == valid[byte] || (byte == 3 && value == 0) {
                    continue;
                }
                let mut invalid = valid;
                invalid[byte] = value;
                assert_eq!(pressed(1, &invalid), None, "byte={byte} value={value}");
            }
        }
    }

    #[test]
    fn repeats_releases_long_holds_queued_and_stale_reports_do_not_replay_actions() {
        let now = Instant::now();
        let sample = observed(now, false);
        let mut button = Gesture::default();
        button.begin();
        button.report(1, &packet(1, true), now, false, Some(&sample));
        for ms in [10, 20, 40, 60] {
            button.report(
                1,
                &packet(1, true),
                now + Duration::from_millis(ms),
                false,
                Some(&sample),
            );
        }
        button.report(
            1,
            &packet(2, false),
            now + Duration::from_millis(70),
            false,
            Some(&sample),
        );
        assert!(button.take().is_none());
        button.report(
            1,
            &packet(1, false),
            now + Duration::from_millis(100),
            false,
            Some(&sample),
        );
        assert!(button.take().is_some());
        assert!(button.take().is_none());
        button.report(
            1,
            &packet(1, false),
            now + Duration::from_millis(110),
            false,
            Some(&sample),
        );
        assert!(button.take().is_none());

        for (fresh, sample_age, duration) in [
            (true, 0, 100),
            (false, 501, 100),
            (false, 0, 0),
            (false, 0, 2000),
        ] {
            let mut button = Gesture::default();
            let time = now + Duration::from_millis(sample_age);
            button.begin();
            button.report(1, &packet(1, true), time, fresh, Some(&sample));
            button.report(
                1,
                &packet(1, false),
                time + Duration::from_millis(duration),
                false,
                Some(&sample),
            );
            assert!(button.take().is_none());
        }
        let mut unknown = Gesture::default();
        unknown.begin();
        unknown.report(1, &packet(1, true), now, false, None);
        unknown.report(
            1,
            &packet(1, false),
            now + Duration::from_millis(100),
            false,
            None,
        );
        assert!(unknown.take().is_none());
    }

    #[test]
    fn expired_wrong_endpoint_or_already_changed_mute_is_preserved() {
        let press = gesture(1, false);
        assert_eq!(
            press.desired(
                Instant::now() + Duration::from_secs(2),
                "headset-endpoint",
                false
            ),
            None
        );
        assert_eq!(
            gesture(1, false).desired(Instant::now(), "other-endpoint", false),
            None
        );
        assert_eq!(
            gesture(1, false).desired(Instant::now(), "headset-endpoint", true),
            None
        );
        assert_eq!(
            gesture(1, true).desired(Instant::now(), "headset-endpoint", false),
            None
        );
    }
}
