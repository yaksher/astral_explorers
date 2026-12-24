//! One private mailbox per request. A late result can't replace a
//! different play session or a later pause. A cancelled load can stop
//! halfway through simulation work without waiting on the main thread.
use std::{
    io,
    path::{Path, PathBuf},
    sync::{
        Arc, Weak,
        atomic::{AtomicU32, Ordering},
        mpsc::{self, Receiver, TryRecvError},
    },
    thread,
};

pub(crate) struct Progress(Weak<AtomicU32>);

impl Progress {
    pub fn update(&self, tick: u32, total: u32) -> bool {
        let Some(counter) = self.0.upgrade() else {
            return false;
        };
        let percent = (u64::from(tick) * 100 / u64::from(total.max(1))).min(100);
        counter.store(percent as u32, Ordering::Relaxed);
        true
    }
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Notice {
    #[default]
    Ready,
    Saving,
    Loading,
    Saved(u64),
    Loaded(u64),
    Error(&'static str),
}

impl Notice {
    pub fn busy(self) -> bool {
        matches!(self, Self::Saving | Self::Loading)
    }
}

pub(crate) struct Files<T> {
    family: String,
    progress: Option<Arc<AtomicU32>>,
    pub dir: Option<PathBuf>,
    pending: Option<Receiver<io::Result<T>>>,
    pub notice: Notice,
}

impl<T: Send + 'static> Files<T> {
    pub fn new(family: impl Into<String>) -> Self {
        let family = family.into();
        let dir = crate::platform::data_dir().map(|p| p.join(&family));
        Self {
            dir,
            family,
            progress: None,
            pending: None,
            notice: Notice::Ready,
        }
    }

    pub fn percent(&self) -> u32 {
        self.progress
            .as_ref()
            .map_or(0, |p| p.load(Ordering::Relaxed))
    }
    pub fn fail(&mut self, error: io::Error) {
        eprintln!("{} checkpoint failed ({error})", self.family);
        self.notice = Notice::Error(match error.kind() {
            io::ErrorKind::NotFound => "No saved run found",
            io::ErrorKind::InvalidData => "Damaged or incompatible save",
            io::ErrorKind::WouldBlock => "Save in use by another session",
            io::ErrorKind::PermissionDenied => "Permission denied. Check save folder access.",
            io::ErrorKind::ReadOnlyFilesystem => "Read-only storage. Use a writable save folder.",
            io::ErrorKind::StorageFull => "Storage full. Free space for saves.",
            _ if self.notice == Notice::Saving => "Could not save this run",
            _ => "Could not load the saved run",
        });
    }

    pub fn start(
        &mut self,
        action: Notice,
        job: impl FnOnce(&Path, Progress) -> io::Result<T> + Send + 'static,
    ) {
        let Some(dir) = self.dir.clone() else {
            self.notice = Notice::Error("No home folder for saves");
            return;
        };
        let (send, receive) = mpsc::sync_channel(1);
        self.notice = action;
        let counter = Arc::new(AtomicU32::new(0));
        let progress = Progress(Arc::downgrade(&counter));
        let task = thread::Builder::new()
            .name("checkpoint-storage".into())
            .spawn(move || {
                let _ = send.send(job(&dir, progress));
            });
        match task {
            Ok(_) => {
                self.pending = Some(receive);
                self.progress = Some(counter);
            }
            Err(e) => self.fail(e),
        }
    }

    // Let UI tests deliver a result at a precise point without relying
    // on the machine's disk or thread scheduling latency.
    #[cfg(test)]
    pub fn delayed_result(&mut self, action: Notice) -> mpsc::SyncSender<io::Result<T>> {
        let (send, receive) = mpsc::sync_channel(1);
        self.notice = action;
        self.pending = Some(receive);
        self.progress = Some(Arc::new(AtomicU32::new(0)));
        send
    }

    pub fn cancel_load(&mut self) {
        // A load abandoned by the player cannot publish into a later
        // pause or the next run. A save may finish during play.
        if self.notice == Notice::Loading {
            self.pending = None;
            self.progress = None;
            self.notice = Notice::Ready;
        }
    }

    pub fn poll(&mut self) -> Option<io::Result<T>> {
        let result = match self.pending.as_ref()?.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err(io::Error::other("file worker stopped")),
        };
        self.pending = None;
        self.progress = None;
        Some(result)
    }
}

#[test]
fn t09_storage_failure_guidance_is_distinct_and_does_not_include_paths() {
    use io::ErrorKind::*;
    for action in [Notice::Saving, Notice::Loading] {
        let mut files = Files::<()>::new("test");
        for (kind, message) in [
            (NotFound, "No saved run found"),
            (InvalidData, "Damaged or incompatible save"),
            (WouldBlock, "Save in use by another session"),
            (
                PermissionDenied,
                "Permission denied. Check save folder access.",
            ),
            (
                ReadOnlyFilesystem,
                "Read-only storage. Use a writable save folder.",
            ),
            (StorageFull, "Storage full. Free space for saves."),
            (
                Other,
                if action == Notice::Saving {
                    "Could not save this run"
                } else {
                    "Could not load the saved run"
                },
            ),
        ] {
            files.notice = action;
            files.fail(io::Error::new(kind, "synthetic OS details /example/path"));
            assert_eq!(files.notice, Notice::Error(message));
        }
    }
}
