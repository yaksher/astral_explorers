//! File-only regression with synthetic RGBA bytes, no mesh or simulation.
use super::*;
use std::{
    fs,
    sync::atomic::{AtomicUsize, Ordering},
};

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("astral-art-file-{}-{id}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn rejected(path: &Path, kind: io::ErrorKind) {
    // The preview header and full reads share this opener.
    assert_eq!(open_regular(path).unwrap_err().kind(), kind);
    assert_eq!(read(path, ALBEDO_BYTES).unwrap_err().kind(), kind);
    for direct in [false, true] {
        let mut pixels = vec![17, 18, 19, 20];
        let capacity = pixels.capacity();
        assert_eq!(
            read_page(path, &mut pixels, direct).unwrap_err().kind(),
            kind
        );
        assert_eq!(pixels, [17, 18, 19, 20]);
        assert_eq!(pixels.capacity(), capacity);
    }
}

#[test]
fn regular_asset_bytes_and_rollback_are_exact() {
    let scratch = Scratch::new();
    let path = scratch.path("pixels.rgba");
    for size in [0, ALBEDO_BYTES - 1, ALBEDO_BYTES, ALBEDO_BYTES + 1] {
        let bytes: Vec<u8> = (0..size).map(|i| (i % 251) as u8).collect();
        fs::write(&path, &bytes).unwrap();
        match read(&path, ALBEDO_BYTES) {
            Ok(actual) => assert_eq!(actual, bytes),
            Err(error) => {
                assert_eq!(size, ALBEDO_BYTES + 1);
                assert_eq!(error.kind(), io::ErrorKind::InvalidData);
            }
        }
        for direct in [false, true] {
            let prefix = vec![17, 18, 19, 20];
            let mut pixels = prefix.clone();
            let result = read_page(&path, &mut pixels, direct);
            if size == ALBEDO_BYTES {
                assert!(result.unwrap());
                assert_eq!(&pixels[..4], &prefix);
                assert_eq!(&pixels[4..], &bytes);
            } else {
                if size < ALBEDO_BYTES {
                    assert!(!result.unwrap());
                } else {
                    assert_eq!(result.unwrap_err().kind(), io::ErrorKind::InvalidData);
                }
                assert_eq!(pixels, prefix);
            }
        }
    }
}

#[test]
fn missing_directory_and_dangling_entries_fail_without_allocating() {
    let scratch = Scratch::new();
    let directory = scratch.path("folder.rgba");
    fs::create_dir(&directory).unwrap();
    rejected(&directory, io::ErrorKind::InvalidInput);
    rejected(&scratch.path("missing.rgba"), io::ErrorKind::NotFound);
    #[cfg(unix)]
    {
        let dangling = scratch.path("dangling.rgba");
        std::os::unix::fs::symlink(scratch.path("missing.rgba"), &dangling).unwrap();
        rejected(&dangling, io::ErrorKind::NotFound);
    }
}

#[cfg(unix)]
#[test]
fn fifo_and_fifo_alias_fail_without_writer_but_regular_alias_still_reads() {
    let scratch = Scratch::new();
    let fifo = scratch.path("pipe.rgba");
    assert!(
        std::process::Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .unwrap()
            .success()
    );
    rejected(&fifo, io::ErrorKind::InvalidInput);
    let link = scratch.path("pipe-alias.rgba");
    std::os::unix::fs::symlink(&fifo, &link).unwrap();
    rejected(&link, io::ErrorKind::InvalidInput);

    let regular = scratch.path("regular.rgba");
    let alias = scratch.path("regular-alias.rgba");
    let bytes = vec![79; ALBEDO_BYTES];
    fs::write(&regular, &bytes).unwrap();
    std::os::unix::fs::symlink(&regular, &alias).unwrap();
    assert_eq!(read(&alias, ALBEDO_BYTES).unwrap(), bytes);
    for direct in [false, true] {
        let mut pixels = vec![17];
        assert!(read_page(&alias, &mut pixels, direct).unwrap());
        assert_eq!(pixels[0], 17);
        assert_eq!(&pixels[1..], &bytes);
    }
}
