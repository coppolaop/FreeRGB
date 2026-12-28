use std::time::{Duration, Instant};

// Only use for volatile, idempotent commands: a lost acknowledgement does not
// mean that the device failed to apply the first write.
pub fn confirmed<T>(
    mut send: impl FnMut() -> Result<(), String>,
    mut read: impl FnMut(i32) -> Result<Option<T>, String>,
    timeout: &str,
) -> Result<T, String> {
    for _ in 0..2 {
        send()?;
        let deadline = Instant::now() + Duration::from_millis(600);
        while let Some(remaining) = deadline.checked_duration_since(Instant::now()) {
            let wait = remaining.as_millis().clamp(1, 100) as i32;
            if let Some(reply) = read(wait)? {
                return Ok(reply);
            }
        }
    }
    Err(timeout.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notifications_do_not_exhaust_the_reply_budget() {
        let mut reads = 0;
        let mut writes = 0;
        let result = confirmed(|| { writes += 1; Ok(()) }, |_| {
            reads += 1;
            Ok((reads == 12).then_some(42))
        }, "timeout");
        assert_eq!(result, Ok(42));
        assert_eq!(writes, 1);
    }

    #[test]
    fn lost_reply_retries_once_and_persistent_timeout_is_reported() {
        for recover in [false, true] {
            let writes = std::cell::Cell::new(0);
            let result = confirmed(|| { writes.set(writes.get() + 1); Ok(()) }, |wait| {
                if recover && writes.get() == 2 { return Ok(Some(42)); }
                std::thread::sleep(Duration::from_millis(wait as u64));
                Ok(None)
            }, "timeout");
            assert_eq!(writes.get(), 2);
            assert_eq!(result, if recover { Ok(42) } else { Err("timeout".into()) });
        }
    }

    #[test]
    fn transport_errors_are_not_retried() {
        let mut writes = 0;
        let result = confirmed(|| { writes += 1; Ok(()) }, |_| {
            Err::<Option<()>, _>("disconnected".into())
        }, "timeout");
        assert_eq!(result, Err("disconnected".into()));
        assert_eq!(writes, 1);
    }
}
