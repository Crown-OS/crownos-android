use std::time::{Duration, Instant};

use agent_wire::{Record, WIRE_VERSION};

use super::idle::IdleStep;
use super::phase::GsfWait;
use super::{AfterStop, BootStage, Effect, Lifecycle, Link, Milestone, Phase, Run};

/// The warm-up waits this long for Google services to get an id.
const GSF_WAIT: Duration = Duration::from_secs(60);
const GSF_QUERY_INTERVAL: Duration = Duration::from_secs(10);

impl Lifecycle {
    /// One record from the agent. Once Android is stopping, only the
    /// answers that the user waits for still count: a task or keep-alive
    /// record that arrives in the same batch as the stop must not change
    /// the state of the next boot.
    pub fn agent_record(&mut self, record: Record, now: Instant) {
        let live = matches!(self.phase, Phase::Booting(_) | Phase::Running(_));
        match record {
            Record::LaunchFailed { package, reason } => {
                self.effects.push(Effect::FailSplash { package, reason });
            }
            Record::InstallResult { path, ok, message } => {
                self.report(Milestone::InstallFinished { path, ok, message });
            }
            other if !live => {
                log::debug!("ignoring agent record {:#06x} after the stop", other.kind());
            }
            Record::Hello { wire, bundle } => self.hello(wire, &bundle, now),
            Record::Ready { boot_ms } => self.ready(boot_ms, now),
            Record::TaskOpened { task, package } => self.task_opened(task, package),
            Record::TaskClosed { task } => {
                self.tasks.remove(&task);
                self.windows_changed(now);
            }
            Record::Tasks { tasks } => {
                self.tasks.retain(|task, _| tasks.contains(task));
                for task in tasks {
                    self.tasks.entry(task).or_insert(None);
                }
                self.windows_changed(now);
            }
            Record::KeepAlive { reasons } => {
                if self.idle.keep_alive(reasons.any(), now) == IdleStep::Stop {
                    log::info!("nothing keeps Android awake, stopping");
                    self.begin_stop(AfterStop::Rest, now);
                } else {
                    self.effects.push(Effect::StatusChanged);
                }
            }
            Record::GsfId { id } => self.gsf_id(id, now),
            other => log::warn!("ignoring agent record {:#06x}", other.kind()),
        }
    }

    /// A new task, or a launch that raised a task that was open already,
    /// for example one adopted without its package. Only a new window in
    /// task-window mode takes the splash's place, so the other cases close
    /// the splash at once.
    fn task_opened(&mut self, task: u32, package: String) {
        let already_open = self.tasks.insert(task, Some(package.clone())).is_some();
        self.idle.disarm();
        self.effects.push(if already_open || self.in_safe_mode() {
            Effect::CloseSplash { package }
        } else {
            Effect::ExpectWindow { package }
        });
        self.effects.push(Effect::StatusChanged);
    }

    fn windows_changed(&mut self, now: Instant) {
        if self.tasks.is_empty() {
            if !self.idle.is_armed() {
                self.idle.arm(now);
            }
        } else {
            self.idle.disarm();
        }
        self.effects.push(Effect::StatusChanged);
    }

    fn hello(&mut self, wire: u32, bundle: &str, now: Instant) {
        let handshaking = match &self.phase {
            Phase::Booting(boot) => boot.stage == BootStage::Handshake,
            Phase::Running(run) => matches!(run.link, Link::Handshake { .. }),
            _ => false,
        };
        if !handshaking {
            return;
        }
        if wire != WIRE_VERSION {
            self.effects.push(Effect::DropAgent);
            if let Phase::Running(run) = &mut self.phase
                && run.safe_mode
            {
                log::warn!("crown-agent speaks wire version {wire}; safe mode runs on without it");
                run.link = Link::Refused;
                return;
            }
            self.trigger_safe_mode(
                &format!("crown-agent speaks wire version {wire}, not {WIRE_VERSION}."),
                now,
            );
            return;
        }
        let expected = self
            .installed()
            .and_then(|installed| installed.bundle.as_deref());
        if !self.in_safe_mode() && expected != Some(bundle) {
            let reason = format!(
                "Android loaded bundle {bundle:?} instead of {:?}.",
                expected.unwrap_or_default()
            );
            self.trigger_safe_mode(&reason, now);
            return;
        }
        match &mut self.phase {
            Phase::Booting(boot) => boot.stage = BootStage::Ready,
            Phase::Running(run) => {
                if let Link::Handshake { lost_since } = run.link {
                    run.link = Link::AwaitReady { lost_since };
                }
                self.effects.push(Effect::SendAgent(Record::ListTasks));
            }
            _ => {}
        }
    }

    fn ready(&mut self, boot_ms: u32, now: Instant) {
        match &self.phase {
            Phase::Booting(boot) if boot.stage == BootStage::Ready => {
                log::info!("Android is ready after {boot_ms} ms");
                let safe_mode = boot.safe_mode;
                self.boot_succeeded(safe_mode);
                self.phase = Phase::Running(Run {
                    safe_mode,
                    link: Link::Up,
                    gsf_wait: None,
                    served_errands: false,
                });
                self.effects.push(Effect::HoldSleepInhibitor);
                self.effects.push(Effect::SendAgent(Record::ListTasks));
                self.idle.arm(now);
                self.perform_errands();
                if self.is_warming_up() {
                    self.warm_up_ready(now);
                }
                self.effects.push(Effect::StatusChanged);
            }
            Phase::Running(run) if matches!(run.link, Link::AwaitReady { .. }) => {
                let warm_up_waits = run.gsf_wait.is_none() && self.is_warming_up();
                if let Phase::Running(run) = &mut self.phase {
                    run.link = Link::Up;
                }
                self.idle.arm_if_idle(self.tasks.is_empty(), now);
                self.perform_errands();
                if warm_up_waits {
                    self.warm_up_ready(now);
                }
                self.effects.push(Effect::StatusChanged);
            }
            _ => {}
        }
    }

    /// Android answers now, so a safe mode prop that it may have missed is
    /// set again. A new bundle leaves safe mode at the next boot.
    fn boot_succeeded(&mut self, safe_mode: bool) {
        self.persisted.failed_boots = 0;
        self.persist();
        let installed_bundle = self
            .installed()
            .and_then(|installed| installed.bundle.as_ref());
        let new_bundle = self
            .persisted
            .safe_mode_bundle
            .as_ref()
            .is_some_and(|bundle| Some(bundle) != installed_bundle);
        if new_bundle {
            log::info!("a new bundle is installed, leaving safe mode at the next boot");
            self.effects.push(Effect::SetSafeMode(false));
        } else if safe_mode {
            self.effects.push(Effect::SetSafeMode(true));
        }
    }

    /// A safe mode session that runs before, or without, the agent. Errands
    /// go through Waydroid until the agent connects; the warm-up and the
    /// idle stop wait for it, as only the agent knows the windows.
    pub(super) fn run_safe_mode_without_agent(&mut self, now: Instant) {
        log::info!("safe mode: Android runs without waiting for the agent");
        self.boot_succeeded(true);
        self.phase = Phase::Running(Run {
            safe_mode: true,
            link: Link::Lost { since: now },
            gsf_wait: None,
            served_errands: false,
        });
        self.effects.push(Effect::HoldSleepInhibitor);
        self.perform_errands();
        self.effects.push(Effect::StatusChanged);
    }

    fn perform_errands(&mut self) {
        if self.errands.is_empty() {
            return;
        }
        if let Phase::Running(run) = &mut self.phase {
            run.served_errands = true;
        }
        for errand in std::mem::take(&mut self.errands) {
            self.dispatch(errand);
        }
    }

    fn warm_up_ready(&mut self, now: Instant) {
        let wants_gsf = self
            .installed()
            .is_some_and(|installed| installed.google_play)
            && self.persisted.gsf_id.is_none();
        if !wants_gsf {
            self.finish_warm_up(now);
            return;
        }
        if let Phase::Running(run) = &mut self.phase {
            run.gsf_wait = Some(GsfWait {
                until: now + GSF_WAIT,
                next_query: now + GSF_QUERY_INTERVAL,
            });
        }
        self.effects.push(Effect::SendAgent(Record::QueryGsfId));
    }

    pub(super) fn poll_gsf_wait(&mut self, now: Instant) {
        let Phase::Running(run) = &mut self.phase else {
            return;
        };
        let Some(wait) = &mut run.gsf_wait else {
            return;
        };
        if now >= wait.until {
            run.gsf_wait = None;
            self.finish_warm_up(now);
        } else if now >= wait.next_query {
            wait.next_query = now + GSF_QUERY_INTERVAL;
            self.effects.push(Effect::SendAgent(Record::QueryGsfId));
        }
    }

    fn gsf_id(&mut self, id: String, now: Instant) {
        if id.is_empty() {
            return;
        }
        if self.persisted.gsf_id.as_deref() != Some(&id) {
            self.persisted.gsf_id = Some(id.clone());
            self.persist();
        }
        self.report(Milestone::GsfId { id });
        if let Phase::Running(run) = &mut self.phase
            && run.gsf_wait.take().is_some()
        {
            self.finish_warm_up(now);
        }
    }

    fn finish_warm_up(&mut self, now: Instant) {
        if !self.is_warming_up() {
            return;
        }
        self.persisted.warmed_up = true;
        self.persist();
        self.report(Milestone::WarmUpFinished);
        let served = matches!(&self.phase, Phase::Running(run) if run.served_errands);
        if self.tasks.is_empty() && !served {
            self.begin_stop(AfterStop::Rest, now);
        }
    }
}
