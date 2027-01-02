//! When winget last said which apps have updates. A window that opens again within minutes shows the saved list
//! (`cache.rs`) without asking once more: each time takes about 5 seconds and a PowerShell of 120 MB.

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// Short, because an app can also be updated without WinOrchard.
const RECENT: Duration = Duration::from_secs(10 * 60);

/// The one `list_updates` fills.
pub static LAST_CHECK: LastCheck = LastCheck(Mutex::new(None));

pub struct LastCheck(Mutex<Option<Instant>>);

impl LastCheck {
    pub fn note(&self) {
        *self.lock() = Some(Instant::now());
    }

    /// When the saved list may be wrong: an app changed, or a check began that can fail.
    pub fn forget(&self) {
        *self.lock() = None;
    }

    pub fn is_recent(&self) -> bool {
        self.is_recent_at(Instant::now())
    }

    fn is_recent_at(&self, now: Instant) -> bool {
        self.lock().is_some_and(|checked| now.duration_since(checked) < RECENT)
    }

    fn lock(&self) -> MutexGuard<'_, Option<Instant>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_check_is_recent_for_ten_minutes_or_until_something_changes() {
        let last_check = LastCheck(Mutex::new(None));
        assert!(!last_check.is_recent(), "WinOrchard just started");
        last_check.note();
        let now = Instant::now();
        assert!(last_check.is_recent_at(now));
        assert!(!last_check.is_recent_at(now + RECENT));
        last_check.forget();
        assert!(!last_check.is_recent_at(now));
    }
}
