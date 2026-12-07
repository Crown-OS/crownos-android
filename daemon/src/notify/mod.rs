//! The resident setup card and one-off notices, through crownotify's
//! crownos-ipc service or, when it is not running, freedesktop
//! notifications.

mod close_reason;
pub mod content;
mod crownotify;
mod freedesktop;
#[cfg(test)]
mod tests;

use std::os::fd::{AsFd, BorrowedFd};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crownos_ipc::Pending;
use runtime::host::Buses;

use crate::notice::Notifier;
pub use close_reason::CloseReason;
pub use content::{Content, SetupNotice, setup_card};
use crownotify::crownotify as proto;
use freedesktop::{Freedesktop, Residence};

const APP_NAME: &str = "Android apps";
const ICON: &str = "android";
/// How long crownotify shows a one-off notice, in milliseconds.
const NOTICE_TIMEOUT_MS: u32 = 8000;

/// What the user did with a notification.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UserAction {
    Invoked { id: u32, action: String },
    Closed { id: u32, reason: CloseReason },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Channel {
    Crownotify,
    Freedesktop,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Posted {
    id: u32,
    channel: Channel,
}

/// What the setup card becomes once crownotify answers the request in
/// flight, which carries the id the next update replaces.
#[derive(Clone, Debug, PartialEq, Eq)]
enum SetupChange {
    Show(SetupNotice),
    Close,
}

pub struct Notifications {
    notifier: Notifier,
    buses: Option<Arc<Buses>>,
    /// Where crownotify's socket lives, `$XDG_RUNTIME_DIR/crownos`.
    socket_dir: PathBuf,
    crownotify: Option<proto::Client>,
    freedesktop: Option<Freedesktop>,
    setup: Option<(Posted, SetupNotice)>,
    /// A setup card request crownotify has not answered yet.
    setup_sending: Option<(Pending<u32>, SetupNotice)>,
    setup_next: Option<SetupChange>,
    /// One-off notices crownotify has not answered yet.
    notices_sending: Vec<Pending<u32>>,
}

impl Notifications {
    /// `buses` `None` turns the freedesktop fallback off.
    pub fn new(notifier: Notifier, buses: Option<Arc<Buses>>, socket_dir: PathBuf) -> Self {
        Self {
            notifier,
            buses,
            socket_dir,
            crownotify: None,
            freedesktop: None,
            setup: None,
            setup_sending: None,
            setup_next: None,
            notices_sending: Vec::new(),
        }
    }

    /// Shows `notice` on the one setup card, replacing what it said. The
    /// event loop never waits for crownotify: while a request is in flight,
    /// only the newest notice is kept and sent once the answer arrives.
    pub fn show_setup(&mut self, notice: SetupNotice) {
        let latest = match &self.setup_next {
            Some(SetupChange::Show(next)) => Some(next),
            Some(SetupChange::Close) => None,
            None => self
                .setup_sending
                .as_ref()
                .map(|(_, sending)| sending)
                .or(self.setup.as_ref().map(|(_, shown)| shown)),
        };
        if latest == Some(&notice) {
            return;
        }
        if self.setup_sending.is_some() {
            self.setup_next = Some(SetupChange::Show(notice));
            return;
        }
        self.send_setup(notice);
    }

    fn send_setup(&mut self, notice: SetupNotice) {
        let card = setup_card(&notice);
        let replaces = self.setup.as_ref().map(|(posted, _)| *posted);
        let replaces_id = replaces
            .filter(|posted| posted.channel == Channel::Crownotify)
            .map_or(0, |posted| posted.id);
        if let Some(client) = self.crownotify() {
            let sent = client.send_progress_notification(
                replaces_id,
                APP_NAME.into(),
                ICON.into(),
                card.summary.clone(),
                card.body.clone(),
                card.percent,
                card.action_list(),
            );
            match sent {
                Ok(pending) => {
                    self.setup_sending = Some((pending, notice));
                    return;
                }
                Err(error) => self.lost_crownotify(&error),
            }
        }
        self.post_setup_through_freedesktop(replaces, notice);
    }

    fn post_setup_through_freedesktop(&mut self, replaces: Option<Posted>, notice: SetupNotice) {
        let card = setup_card(&notice);
        let replaces_id = replaces
            .filter(|posted| posted.channel == Channel::Freedesktop)
            .map_or(0, |posted| posted.id);
        let notifier = self.notifier.clone();
        let Some(freedesktop) = self.freedesktop() else {
            log::warn!("could not show the setup notification: {}", card.summary);
            return;
        };
        match freedesktop.notify(
            replaces_id,
            APP_NAME,
            ICON,
            &card,
            Residence::Resident,
            &notifier,
        ) {
            Ok(id) => {
                let posted = Posted {
                    id,
                    channel: Channel::Freedesktop,
                };
                self.setup = Some((posted, notice));
            }
            Err(error) => log::warn!("freedesktop notifications failed: {error}"),
        }
    }

    /// Takes crownotify's answer to the setup card request in flight, then
    /// applies the change that waited for it.
    fn settle_setup(&mut self) {
        let (Some(client), Some((pending, _))) = (&mut self.crownotify, &self.setup_sending) else {
            return;
        };
        match client.take(pending) {
            Ok(None) => return,
            Ok(Some(id)) => {
                if let Some((_, notice)) = self.setup_sending.take() {
                    let posted = Posted {
                        id,
                        channel: Channel::Crownotify,
                    };
                    self.setup = Some((posted, notice));
                }
            }
            Err(error) => {
                self.lost_crownotify(&error);
                return;
            }
        }
        match self.setup_next.take() {
            Some(SetupChange::Show(notice)) => self.show_setup(notice),
            Some(SetupChange::Close) => self.close_setup(),
            None => {}
        }
    }

    /// The setup card's id, to match actions against.
    pub fn setup_id(&self) -> Option<u32> {
        self.setup.as_ref().map(|(posted, _)| posted.id)
    }

    /// Whether the setup card offers actions the user has not acted on.
    pub fn awaits_user(&self) -> bool {
        self.setup
            .as_ref()
            .is_some_and(|(_, notice)| !setup_card(notice).actions.is_empty())
    }

    /// Forgets the setup card when it is gone for good. After a dismiss,
    /// updates keep going to the same id, so no second card appears.
    pub fn closed(&mut self, id: u32, reason: CloseReason) {
        if self.setup_id() == Some(id) && reason.ends_card() {
            self.setup = None;
        }
    }

    /// Takes the setup card down.
    pub fn close_setup(&mut self) {
        if self.setup_sending.is_some() {
            self.setup_next = Some(SetupChange::Close);
            return;
        }
        let Some((posted, _)) = self.setup.take() else {
            return;
        };
        match posted.channel {
            Channel::Crownotify => {
                if let Some(client) = &mut self.crownotify {
                    let _ = client.close_notification(posted.id);
                }
            }
            Channel::Freedesktop => {
                if let Some(freedesktop) = &self.freedesktop {
                    freedesktop.close(posted.id);
                }
            }
        }
    }

    /// A one-off notice that expires by itself.
    pub fn post(&mut self, card: &Content) {
        if let Some(client) = self.crownotify() {
            let sent = client.send_general_notification(
                APP_NAME.into(),
                card.summary.clone(),
                card.body.clone(),
                NOTICE_TIMEOUT_MS,
                card.action_list(),
            );
            match sent {
                Ok(pending) => {
                    self.notices_sending.push(pending);
                    return;
                }
                Err(error) => self.lost_crownotify(&error),
            }
        }
        let notifier = self.notifier.clone();
        if let Some(freedesktop) = self.freedesktop()
            && let Err(error) =
                freedesktop.notify(0, APP_NAME, ICON, card, Residence::Transient, &notifier)
        {
            log::warn!("could not post a notification: {error}");
        }
    }

    /// Reads crownotify's events after its socket polled readable.
    pub fn pump(&mut self) -> Vec<UserAction> {
        let Some(client) = &mut self.crownotify else {
            return Vec::new();
        };
        if let Err(error) = client.handle_readable() {
            self.lost_crownotify(&error);
            return Vec::new();
        }
        let mut actions = Vec::new();
        while let Some(event) = client.next_event() {
            actions.push(match event {
                proto::Event::ActionInvoked(invoked) => UserAction::Invoked {
                    id: invoked.id,
                    action: invoked.action,
                },
                proto::Event::NotificationClosed(closed) => UserAction::Closed {
                    id: closed.id,
                    reason: CloseReason::from_wire(closed.reason.into()),
                },
            });
        }
        self.notices_sending
            .retain(|pending| matches!(client.take(pending), Ok(None)));
        if client.is_closed() {
            self.lost_crownotify(&crownos_ipc::Error::Disconnected);
            return actions;
        }
        self.settle_setup();
        actions
    }

    /// crownotify's socket, while connected.
    pub fn fd(&self) -> Option<BorrowedFd<'_>> {
        self.crownotify.as_ref().map(AsFd::as_fd)
    }

    pub fn wants_write(&self) -> bool {
        self.crownotify
            .as_ref()
            .is_some_and(|client| client.interest().write)
    }

    pub fn flush(&mut self) {
        if let Some(client) = &mut self.crownotify
            && let Err(error) = client.handle_writable()
        {
            self.lost_crownotify(&error);
        }
    }

    fn crownotify(&mut self) -> Option<&mut proto::Client> {
        if self.crownotify.is_none() {
            self.crownotify = connect_crownotify(&self.socket_dir);
        }
        self.crownotify.as_mut()
    }

    fn freedesktop(&mut self) -> Option<&mut Freedesktop> {
        if self.freedesktop.is_none() {
            let session = self.buses.as_ref()?.session().ok()?.clone();
            self.freedesktop = Some(Freedesktop::connect(session));
        }
        self.freedesktop.as_mut()
    }

    /// Drops the connection. A setup card request it did not answer goes
    /// to the freedesktop fallback instead.
    fn lost_crownotify(&mut self, error: &crownos_ipc::Error) {
        log::info!("crownotify is not reachable: {error}");
        self.crownotify = None;
        self.notices_sending.clear();
        if let Some((_, notice)) = self.setup_sending.take() {
            let replaces = self.setup.as_ref().map(|(posted, _)| *posted);
            self.post_setup_through_freedesktop(replaces, notice);
        }
    }
}

/// Connects and subscribes without waiting for the answers: a refused
/// subscription only means that no events arrive.
fn connect_crownotify(socket_dir: &Path) -> Option<proto::Client> {
    let mut client = proto::Client::connect_in(socket_dir).ok()?;
    let _ = client.subscribe::<proto::ActionInvoked>().ok()?;
    let _ = client.subscribe::<proto::NotificationClosed>().ok()?;
    Some(client)
}
