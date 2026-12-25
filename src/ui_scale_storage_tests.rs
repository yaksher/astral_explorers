//! Preference storage only: no desktop rendering or game state.
use super::*;

struct Scratch(PathBuf);
impl Scratch {
    fn new(label: &str) -> Self {
        let id = NEXT_SETTINGS_TEMP.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("astral-ui-{label}-{}-{id}", std::process::id()));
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

#[test]
fn bounded_preference_reads_and_publication() {
    let dir = Scratch::new("bounded");
    let path = dir.path("ui.settings");
    let tmp = dir.path("settings.tmp");
    assert_eq!(read_scale(&path), None);
    for n in (70..=120).step_by(10) {
        let scale = UiScale(n);
        publish_scale(&path, &tmp, scale).unwrap();
        assert_eq!(read_scale(&path), Some(scale));
        assert_eq!(fs::read_to_string(&path).unwrap(), format!("1 {n}\n"));
        assert!(!tmp.exists());
    }
    let mut edge = "1 80".to_owned();
    edge.extend(std::iter::repeat_n(' ', MAX_SETTINGS_BYTES - edge.len()));
    fs::write(&path, &edge).unwrap();
    assert_eq!(read_scale(&path), Some(UiScale(80)));
    edge.push(' ');
    fs::write(&path, &edge).unwrap();
    assert_eq!(read_scale(&path), None);
    // Huge sparse fixture: only 65 bytes need to be touched by the reader.
    fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .unwrap()
        .set_len(1 << 30)
        .unwrap();
    assert_eq!(read_scale(&path), None);
    for corrupt in [&b"2 80"[..], b"1 95", b"1 120 garbage", b"\xff", b""] {
        fs::write(&path, corrupt).unwrap();
        assert_eq!(read_scale(&path), None);
    }
    publish_scale(&path, &tmp, UiScale(90)).unwrap();
    assert_eq!(read_scale(&path), Some(UiScale(90)));
}

#[test]
fn collision_preserves_previous_preference_and_foreign_temporary() {
    let dir = Scratch::new("collision");
    let path = dir.path("ui.settings");
    let tmp = dir.path("settings.tmp");
    publish_scale(&path, &tmp, UiScale(80)).unwrap();
    fs::write(&tmp, "interrupted or foreign writer").unwrap();
    assert_eq!(
        publish_scale(&path, &tmp, UiScale(120)).unwrap_err().kind(),
        io::ErrorKind::AlreadyExists
    );
    assert_eq!(fs::read(&path).unwrap(), b"1 80\n");
    assert_eq!(read_scale(&path), Some(UiScale(80)));
    assert_eq!(
        fs::read_to_string(&tmp).unwrap(),
        "interrupted or foreign writer"
    );
    let fresh = dir.path("fresh.tmp");
    publish_scale(&path, &fresh, UiScale(120)).unwrap();
    assert_eq!(read_scale(&path), Some(UiScale(120)));
    assert!(!fresh.exists());
}

#[test]
fn nonregular_preference_paths_are_rejected() {
    let dir = Scratch::new("invalid");
    let path = dir.path("ui.settings");
    let tmp = dir.path("settings.tmp");
    fs::create_dir(&path).unwrap();
    assert_eq!(read_scale(&path), None);
    assert!(publish_scale(&path, &tmp, UiScale(90)).is_err());
    assert!(path.is_dir());
    assert!(!tmp.exists());
    #[cfg(unix)]
    {
        fs::remove_dir(&path).unwrap();
        let target = dir.path("unrelated.txt");
        fs::write(&target, b"1 70\n").unwrap();
        std::os::unix::fs::symlink(&target, &path).unwrap();
        assert_eq!(read_scale(&path), None);
        assert!(publish_scale(&path, &tmp, UiScale(90)).is_err());
        assert_eq!(fs::read(&target).unwrap(), b"1 70\n");
        assert!(path.symlink_metadata().unwrap().is_symlink());
        assert!(!tmp.exists());
    }
}

#[test]
fn replacement_never_exposes_partial_record_to_readers() {
    let dir = Scratch::new("atomic");
    let path = dir.path("ui.settings");
    let tmp = dir.path("settings.tmp");
    publish_scale(&path, &tmp, UiScale(70)).unwrap();
    let done = std::sync::atomic::AtomicBool::new(false);
    let reads = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            reads.fetch_add(1, Ordering::Release);
            while !done.load(Ordering::Acquire) {
                assert!(matches!(read_scale(&path), Some(UiScale(70 | 120))));
                reads.fetch_add(1, Ordering::Release);
            }
        });
        while reads.load(Ordering::Acquire) == 0 {
            std::thread::yield_now();
        }
        let result = (0..64).try_for_each(|i| {
            publish_scale(&path, &tmp, UiScale(if i % 2 == 0 { 120 } else { 70 }))
        });
        done.store(true, Ordering::Release);
        result.unwrap();
    });
    assert_eq!(read_scale(&path), Some(UiScale(70)));
    assert!(!tmp.exists());
}
