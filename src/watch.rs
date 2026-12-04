use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};

/// How long to gather events before reporting, so a big delete arrives as one batch.
const BATCH: Duration = Duration::from_millis(200);

pub enum WatchMsg {
    /// Paths, spelled under the watched root as given, that no longer exist.
    Gone(Vec<PathBuf>),
    /// The system dropped events, so some deletions may never be reported.
    Overflow,
}

/// Live deletions under a folder. Dropping it stops watching.
pub struct Watch {
    _watcher: Box<RecommendedWatcher>,
    pub rx: Receiver<WatchMsg>,
}

/// Watches `root` recursively (FSEvents on macOS) and reports what was
/// deleted, calling `notify` after each message.
pub fn spawn(root: &Path, notify: impl Fn() + Send + 'static) -> notify::Result<Watch> {
    // The system reports real paths, e.g. /private/tmp for /tmp.
    let real = fs::canonicalize(root)?;
    let root = root.to_path_buf();
    let (event_tx, events) = mpsc::channel::<notify::Result<Event>>();
    let mut watcher = notify::recommended_watcher(event_tx)?;
    watcher.watch(&real, RecursiveMode::Recursive)?;
    let (tx, rx) = mpsc::channel();

    thread::spawn(move || {
        // Ends when the watcher, and with it the event sender, is dropped.
        while let Ok(first) = events.recv() {
            let mut gone = BTreeSet::new();
            let mut overflow = false;
            let mut take = |event: notify::Result<Event>| match event {
                Ok(event) => {
                    overflow |= event.need_rescan();
                    for path in event.paths {
                        let Ok(rel) = path.strip_prefix(&real) else {
                            continue;
                        };
                        if fs::symlink_metadata(&path)
                            .is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
                        {
                            gone.insert(root.join(rel));
                        }
                    }
                }
                Err(_) => overflow = true,
            };
            take(first);
            loop {
                match events.recv_timeout(BATCH) {
                    Ok(event) => take(event),
                    Err(RecvTimeoutError::Timeout) => break,
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
            let msgs = (!gone.is_empty())
                .then(|| WatchMsg::Gone(gone.into_iter().collect()))
                .into_iter()
                .chain(overflow.then_some(WatchMsg::Overflow));
            for msg in msgs {
                if tx.send(msg).is_err() {
                    return;
                }
                notify();
            }
        }
    });

    Ok(Watch {
        _watcher: Box::new(watcher),
        rx,
    })
}
