//! PTY output is already in the VT when the reader signals. Only the
//! notification can be coalesced. Never block the reader on a GUI frame.
use std::time::Instant;
use tokio::sync::mpsc::{Receiver, Sender, channel};

#[derive(Clone)]
pub(crate) struct OutputWake {
    tx: Sender<Option<Instant>>,
    profile: bool,
}

impl OutputWake {
    pub(crate) fn channel(profile: bool) -> (Self, Receiver<Option<Instant>>) {
        let (tx, rx) = channel(1);
        (Self { tx, profile }, rx)
    }

    pub(crate) fn signal(&self) {
        // Full means a pending refresh will see the latest VT state. Closed
        // means the view was dropped. Timestamp only the first queued wake.
        if let Ok(slot) = self.tx.try_reserve() {
            slot.send(self.profile.then(Instant::now));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stalled_view_has_one_wake_and_can_rearm_during_refresh() {
        let (wake, mut rx) = OutputWake::channel(true);
        let before = Instant::now();
        wake.signal();
        let after = Instant::now();
        let reader = wake.clone();
        std::thread::spawn(move || {
            for _ in 0..10_000 {
                reader.signal();
            }
        })
        .join()
        .unwrap();
        assert!((before..=after).contains(&rx.try_recv().unwrap().unwrap()));
        assert!(rx.try_recv().is_err());
        // A write after dequeue must request another refresh even if the UI
        // has not finished processing the preceding wake yet.
        wake.signal();
        assert!(rx.try_recv().unwrap().is_some());
        drop(wake);
        assert!(rx.blocking_recv().is_none());
    }

    #[test]
    fn unprofiled_reader_tolerates_view_teardown() {
        let (wake, mut rx) = OutputWake::channel(false);
        wake.signal();
        assert_eq!(rx.try_recv().unwrap(), None);
        drop(rx);
        wake.signal();
    }
}
