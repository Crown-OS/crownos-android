//! The setup card against a fake crownotify in the same thread, so the
//! test decides when crownotify answers.

#![allow(clippy::expect_used)]

use std::time::{Duration, Instant};

use crownos_ipc::{RemoteError, Server, ServiceBuilder};
use rustix::event::{PollFd, PollFlags, Timespec};
use setup_state::{SetupStatus, Stage};

use super::{Notifications, SetupNotice, proto};
use crate::notice::notice_channel;

const WAIT: Duration = Duration::from_secs(5);
/// Socket paths must fit `sun_path`; the build's own temp dir is too deep.
const SHORT_TEMP: &str = "/tmp";
const FIRST_ID: u32 = 7;

/// Records each progress card and answers with ids from [`FIRST_ID`] on.
#[derive(Default)]
struct FakeCrownotify {
    progress: Vec<(u32, String)>,
}

impl proto::Handler for FakeCrownotify {
    fn close_notification(&mut self, _: u32) {}

    fn send_general_notification(
        &mut self,
        _: String,
        _: String,
        _: String,
        _: u32,
        _: Vec<String>,
    ) -> Result<u32, RemoteError> {
        Ok(1)
    }

    fn send_progress_notification(
        &mut self,
        replaces_id: u32,
        _: String,
        _: String,
        summary: String,
        _: String,
        _: Option<u8>,
        _: Vec<String>,
    ) -> Result<u32, RemoteError> {
        self.progress.push((replaces_id, summary));
        Ok(if replaces_id == 0 {
            FIRST_ID
        } else {
            replaces_id
        })
    }
}

/// Serves requests until `fake` has seen `cards` progress cards.
fn serve_until(server: &mut Server, fake: &mut FakeCrownotify, cards: usize) {
    let deadline = Instant::now() + WAIT;
    while fake.progress.len() < cards {
        assert!(Instant::now() < deadline, "crownotify got no request");
        while server.accept().expect("accept").is_some() {}
        for peer in server.peer_ids() {
            let _ = server.handle_readable(peer);
            while let Some(message) = server.next_request(peer) {
                proto::dispatch(fake, server, peer, message).expect("dispatch");
            }
            let _ = server.handle_writable(peer);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn wait_readable(notifications: &Notifications) {
    let fd = notifications.fd().expect("connected to crownotify");
    let mut fds = [PollFd::from_borrowed_fd(fd, PollFlags::IN)];
    let timeout = Timespec::try_from(WAIT).expect("timeout");
    rustix::event::poll(&mut fds, Some(&timeout)).expect("poll");
}

fn progress(percent: u8) -> SetupNotice {
    SetupNotice::Progress(SetupStatus::new(
        Stage::Downloading,
        Some(percent),
        "Downloading Android",
    ))
}

#[test]
fn updates_wait_for_the_card_id_instead_of_blocking() {
    let dir = std::path::Path::new(SHORT_TEMP).join(format!("notify-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("socket dir");
    let mut server = ServiceBuilder::new(proto::SERVICE)
        .directory(&dir)
        .build()
        .expect("fake crownotify");
    let (notifier, _inbox) = notice_channel().expect("notice pipe");
    let mut notifications = Notifications::new(notifier, None, dir.clone());
    let mut fake = FakeCrownotify::default();

    notifications.show_setup(progress(10));
    notifications.show_setup(progress(20));
    notifications.show_setup(progress(30));
    serve_until(&mut server, &mut fake, 1);
    assert_eq!(
        notifications.setup_id(),
        None,
        "nothing waited for the answer"
    );

    wait_readable(&notifications);
    notifications.pump();
    assert_eq!(notifications.setup_id(), Some(FIRST_ID));
    serve_until(&mut server, &mut fake, 2);
    assert_eq!(fake.progress.len(), 2, "only the newest update follows");
    assert_eq!(fake.progress[1].0, FIRST_ID, "it replaces the first card");
    let _ = std::fs::remove_dir_all(&dir);
}
