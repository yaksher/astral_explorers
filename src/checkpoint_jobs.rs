//! One private mailbox per request. A late result can't replace a
//! different play session or a later pause. Cancellation discards the
//! result without waiting for disk I/O on the main thread.
use std::{
    io,
    path::{Path, PathBuf},
    sync::{
        Arc, Weak,
        mpsc::{self, Receiver, TryRecvError},
    },
    thread,
};

pub(crate) struct Request(Weak<()>);

impl Request {
    pub fn active(&self) -> bool {
        self.0.strong_count() > 0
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
    request: Option<Arc<()>>,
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
            request: None,
            pending: None,
            notice: Notice::Ready,
        }
    }

    pub fn fail(&mut self, error: io::Error) {
        eprintln!("{} checkpoint failed ({error})", self.family);
        self.notice = Notice::Error(match error.kind() {
            io::ErrorKind::AlreadyExists => "A world with that name already exists",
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
        job: impl FnOnce(&Path, Request) -> io::Result<T> + Send + 'static,
    ) {
        let Some(dir) = self.dir.clone() else {
            self.notice = Notice::Error("No home folder for saves");
            return;
        };
        let (send, receive) = mpsc::sync_channel(1);
        self.notice = action;
        let token = Arc::new(());
        let request = Request(Arc::downgrade(&token));
        let task = thread::Builder::new()
            .name("checkpoint-storage".into())
            .spawn(move || {
                let _ = send.send(job(&dir, request));
            });
        match task {
            Ok(_) => {
                self.pending = Some(receive);
                self.request = Some(token);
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
        self.request = Some(Arc::new(()));
        send
    }

    pub fn cancel_load(&mut self) {
        // A load abandoned by the player cannot publish into a later
        // pause or the next run. A save may finish during play.
        if self.notice == Notice::Loading {
            self.pending = None;
            self.request = None;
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
        self.request = None;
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
