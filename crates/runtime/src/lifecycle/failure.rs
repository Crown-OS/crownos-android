use std::time::Instant;

use super::{AfterStop, Effect, FAILED_BOOTS_FOR_SAFE_MODE, Lifecycle, Milestone};

impl Lifecycle {
    /// A boot that reached the agent stage, or later, and will not reach
    /// `Ready`. It counts toward safe mode.
    pub(super) fn boot_failed(&mut self, reason: String, now: Instant) {
        self.persisted.failed_boots = self.persisted.failed_boots.saturating_add(1);
        self.persist();
        log::warn!(
            "boot {} in a row failed: {reason}",
            self.persisted.failed_boots
        );
        self.report_boot_failure(&reason);
        if self.persisted.failed_boots >= FAILED_BOOTS_FOR_SAFE_MODE && !self.in_safe_mode() {
            self.enter_safe_mode(reason, now);
            return;
        }
        self.fail_errands(&reason);
        self.begin_stop(AfterStop::Rest, now);
    }

    /// A boot that failed on the host before Android ran: no compositor,
    /// polkit, or a host step that timed out. It says nothing about the
    /// bundle, so it does not count toward safe mode.
    pub(super) fn host_failed(&mut self, reason: String, now: Instant) {
        log::warn!("could not start Android: {reason}");
        self.report_boot_failure(&reason);
        self.fail_errands(&reason);
        self.begin_stop(AfterStop::Rest, now);
    }

    fn report_boot_failure(&mut self, reason: &str) {
        self.report(Milestone::BootFailed {
            reason: reason.to_owned(),
        });
        if self.is_warming_up() {
            self.report(Milestone::WarmUpFailed {
                reason: reason.to_owned(),
            });
        }
    }

    /// A bundle mismatch, a failed handshake or a boot past the deadline.
    /// Already in safe mode, it is a failed boot instead.
    pub(super) fn trigger_safe_mode(&mut self, reason: &str, now: Instant) {
        if self.in_safe_mode() {
            self.boot_failed(reason.to_owned(), now);
        } else {
            self.enter_safe_mode(reason.to_owned(), now);
        }
    }

    /// Restarts in safe mode. Android may not answer now, so safe mode is
    /// stored only when Android confirms the prop, and the restarted boot
    /// sets it again.
    fn enter_safe_mode(&mut self, reason: String, now: Instant) {
        log::warn!("entering safe mode: {reason}");
        self.effects.push(Effect::SetSafeMode(true));
        self.report(Milestone::SafeModeEntered { reason });
        self.begin_stop(AfterStop::Restart { safe_mode: true }, now);
    }

    /// The answer to [`Effect::SetSafeMode`].
    pub fn safe_mode_set(&mut self, enabled: bool, verified: bool) {
        if !verified {
            log::warn!(
                "Android did not confirm safe mode {enabled}; it is set again at the next boot"
            );
            return;
        }
        let bundle = enabled.then(|| {
            self.installed()
                .and_then(|installed| installed.bundle.clone())
                .unwrap_or_default()
        });
        if self.persisted.safe_mode_bundle != bundle {
            self.persisted.safe_mode_bundle = bundle;
            self.persist();
        }
    }
}
