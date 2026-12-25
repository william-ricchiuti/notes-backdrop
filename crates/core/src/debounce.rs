//! File events in batches, for the vault, config and presence watchers.
//!
//! The worker thread sleeps in [`Batches::next`] until something happens, then waits
//! for a short quiet window so a burst (a temp file and its rename, a sync client
//! landing many files) comes out as one batch. With no events nothing wakes up: a
//! debouncer that checks a queue on a timer costs a still wallpaper its idle CPU.

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use notify::{Event, EventKind, RecommendedWatcher};

/// A batch is handed over after this long even if events keep coming, so a folder that
/// is written to all the time still updates.
pub(crate) const MAX_WAIT: Duration = Duration::from_secs(1);

enum Signal {
    Changed(Vec<PathBuf>),
    /// Events were dropped, or the watcher reported an error: anything may have changed.
    Rescan,
    Poke,
    Stop,
}

/// What happened since the last batch.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Batch {
    /// Sorted, each path once. Empty after a [`Handle::poke`] alone.
    pub paths: Vec<PathBuf>,
    /// The paths don't tell the whole story: look at everything again.
    pub rescan: bool,
}

/// Dropping it ends the worker's loop.
pub(crate) struct Handle(mpsc::Sender<Signal>);

impl Handle {
    /// Wakes the worker with a batch even though no file event arrived.
    #[allow(dead_code)]
    pub fn poke(&self) {
        let _ = self.0.send(Signal::Poke);
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        let _ = self.0.send(Signal::Stop);
    }
}

/// The worker's end.
pub(crate) struct Batches {
    rx: mpsc::Receiver<Signal>,
    quiet: Duration,
    max_wait: Duration,
}

/// A watcher (watching nothing yet) whose events come out of [`Batches`] once `quiet`
/// has passed without another. Paths `keep` turns down are dropped and wake nothing.
/// `name` is for the log.
pub(crate) fn watcher(
    name: &'static str,
    quiet: Duration,
    keep: impl Fn(&Path) -> bool + Send + 'static,
) -> notify::Result<(RecommendedWatcher, Handle, Batches)> {
    let (tx, rx) = mpsc::channel();
    let handle = Handle(tx.clone());
    let watcher = notify::recommended_watcher(move |event: notify::Result<Event>| {
        if let Some(signal) = signal(name, event, &keep) {
            let _ = tx.send(signal);
        }
    })?;
    Ok((watcher, handle, Batches { rx, quiet, max_wait: MAX_WAIT }))
}

fn signal(name: &str, event: notify::Result<Event>, keep: &impl Fn(&Path) -> bool) -> Option<Signal> {
    match event {
        Ok(e) if e.need_rescan() => Some(Signal::Rescan),
        // Reading a file isn't a change (Linux reports it, macOS doesn't).
        Ok(e) if matches!(e.kind, EventKind::Access(_)) => None,
        Ok(mut e) => {
            e.paths.retain(|p| keep(p));
            (!e.paths.is_empty()).then_some(Signal::Changed(e.paths))
        }
        Err(e) => {
            eprintln!("{name} watcher error: {e}");
            Some(Signal::Rescan)
        }
    }
}

impl Batches {
    /// Blocks until something happens and things are quiet again (or `max_wait` is
    /// over). `None` once the [`Handle`] is gone.
    pub fn next(&self) -> Option<Batch> {
        let mut batch = Batch::default();
        if !batch.add(self.rx.recv().ok()?) {
            return None;
        }
        let deadline = Instant::now() + self.max_wait;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            match self.rx.recv_timeout(self.quiet.min(left)) {
                Ok(signal) => {
                    if !batch.add(signal) {
                        return None;
                    }
                    // Out of time: `recv_timeout(0)` would go on for as long as
                    // events are queued.
                    if left.is_zero() {
                        break;
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => break,
                Err(mpsc::RecvTimeoutError::Disconnected) => return None,
            }
        }
        batch.paths.sort_unstable();
        batch.paths.dedup();
        Some(batch)
    }
}

impl Batch {
    /// False when the worker should stop.
    fn add(&mut self, signal: Signal) -> bool {
        match signal {
            Signal::Changed(paths) => self.paths.extend(paths),
            Signal::Rescan => self.rescan = true,
            Signal::Poke => {}
            Signal::Stop => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use notify::event::{AccessKind, Flag, ModifyKind};
    use std::thread;

    fn pair(quiet: u64, max_wait: u64) -> (Handle, Batches) {
        let (tx, rx) = mpsc::channel();
        (Handle(tx), Batches { rx, quiet: Duration::from_millis(quiet), max_wait: Duration::from_millis(max_wait) })
    }

    fn changed(p: &str) -> Signal {
        Signal::Changed(vec![p.into()])
    }

    #[test]
    fn a_burst_is_one_batch() {
        let (h, b) = pair(50, 5000);
        for p in ["b", "a", "b"] {
            h.0.send(changed(p)).unwrap();
        }
        assert_eq!(b.next(), Some(Batch { paths: vec!["a".into(), "b".into()], rescan: false }));
        h.0.send(changed("c")).unwrap();
        h.0.send(Signal::Rescan).unwrap();
        assert_eq!(b.next(), Some(Batch { paths: vec!["c".into()], rescan: true }));
        h.poke();
        assert_eq!(b.next(), Some(Batch::default()));
    }

    #[test]
    fn constant_events_still_come_out() {
        // Never quiet for a second, so only the maximum wait can end the batch.
        let (h, b) = pair(1000, 200);
        let tx = h.0.clone();
        let writer = thread::spawn(move || while tx.send(changed("log")).is_ok() {
            thread::sleep(Duration::from_millis(5));
        });
        let start = Instant::now();
        assert!(b.next().is_some());
        assert!(start.elapsed() < Duration::from_millis(900), "{:?}", start.elapsed());
        drop(b);
        writer.join().unwrap();
    }

    #[test]
    fn dropping_the_handle_ends_the_worker() {
        let (h, b) = pair(50, 200);
        let keeps_a_sender = h.0.clone();
        let worker = thread::spawn(move || b.next());
        drop(h);
        assert_eq!(worker.join().unwrap(), None);
        drop(keeps_a_sender);
    }

    #[test]
    fn errors_and_dropped_events_ask_for_a_rescan() {
        let all = |_: &Path| true;
        assert!(matches!(signal("test", Err(notify::Error::generic("x")), &all), Some(Signal::Rescan)));
        let dropped = Event::new(EventKind::Other).set_flag(Flag::Rescan);
        assert!(matches!(signal("test", Ok(dropped), &all), Some(Signal::Rescan)));
        let read = Event::new(EventKind::Access(AccessKind::Any)).add_path("a".into());
        assert!(signal("test", Ok(read), &all).is_none());
        let edit = || Ok(Event::new(EventKind::Modify(ModifyKind::Any)).add_path("a".into()));
        assert!(matches!(signal("test", edit(), &all), Some(Signal::Changed(_))));
        assert!(signal("test", edit(), &|p: &Path| p != Path::new("a")).is_none());
    }
}
