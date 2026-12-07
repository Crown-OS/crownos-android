use std::time::{SystemTime, UNIX_EPOCH};

/// Milliseconds since the Unix epoch, or `None` when the clock is set before it.
pub fn unix_ms_now() -> Option<u64> {
    let since_epoch = SystemTime::now().duration_since(UNIX_EPOCH).ok()?;
    u64::try_from(since_epoch.as_millis()).ok()
}
