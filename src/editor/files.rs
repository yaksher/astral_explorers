//! The filename is the VAB title. Each file is an ordinary encoded craft.
use astral_explorers::craft::Craft;
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

pub(super) const MAX_NAME_CHARS: usize = 48;
const FOLDER: &str = "Craft folder unavailable";

pub(super) fn validate(name: &str) -> Result<(), &'static str> {
    validate_for_platform(name, cfg!(windows))
}

fn validate_for_platform(name: &str, windows: bool) -> Result<(), &'static str> {
    if name.trim().is_empty() {
        return Err("Enter a craft name");
    }
    // The game's shared glyph atlas covers printable ASCII.
    if !name.is_ascii() {
        return Err("Use letters A-Z, numbers, spaces or punctuation");
    }
    if name.len() > MAX_NAME_CHARS {
        return Err("Use 48 characters or fewer");
    }
    if name.starts_with('.') || name.trim() != name {
        return Err("Remove leading dots or surrounding spaces");
    }
    if name.contains(['/', '\\', ':']) || name.chars().any(char::is_control) {
        return Err("No slashes, colons or control characters");
    }
    if windows {
        if name.contains(['<', '>', '"', '|', '?', '*']) {
            return Err("Windows filenames cannot use < > \" | ? *");
        }
        // The application appends .craft. DOS device aliases remain
        // reserved when followed by extensions, including multiple dots.
        // A space immediately before that extension is not a safe escape.
        let base = name.split('.').next().unwrap().trim_end_matches(' ');
        let device = ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"]
            .iter()
            .any(|reserved| base.eq_ignore_ascii_case(reserved));
        let port = base.len() == 4
            && base.as_bytes()[3].is_ascii_digit()
            && (base[..3].eq_ignore_ascii_case("COM") || base[..3].eq_ignore_ascii_case("LPT"));
        if device || port {
            return Err("Choose a name other than a reserved Windows device");
        }
    }
    Ok(())
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum SaveError {
    Exists,
    Other(&'static str),
}
use SaveError::{Exists, Other};

pub(super) struct Library(Option<PathBuf>);

impl Default for Library {
    fn default() -> Self {
        Self(crate::platform::data_dir())
    }
}

impl Library {
    #[cfg(test)]
    pub(super) fn at(dir: PathBuf) -> Self {
        Self(Some(dir))
    }

    fn folder(&self) -> Result<&Path, &'static str> {
        let dir = self.0.as_deref().ok_or(FOLDER)?;
        match dir.symlink_metadata() {
            Ok(m) if m.is_dir() => Ok(dir),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(dir),
            _ => Err(FOLDER),
        }
    }

    fn path(&self, name: &str) -> Result<PathBuf, &'static str> {
        validate(name)?;
        Ok(self.folder()?.join(format!("{name}.craft")))
    }

    pub(super) fn names(&self) -> Result<Vec<String>, &'static str> {
        let entries = match self.folder()?.read_dir() {
            Ok(entries) => entries,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(_) => return Err(FOLDER),
        };
        let mut names = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|_| FOLDER)?;
            let Ok(mut filename) = entry.file_name().into_string() else {
                continue;
            };
            if let Some(name) = filename.strip_suffix(".craft")
                && validate(name).is_ok()
                && entry.file_type().is_ok_and(|ty| ty.is_file())
            {
                let len = name.len();
                filename.truncate(len);
                names.push(filename);
            }
        }
        sort_names(&mut names);
        Ok(names)
    }

    pub(super) fn load(&self, name: &str) -> Result<Craft, &'static str> {
        let path = self.path(name)?;
        if !regular(&path).map_err(|_| "Cannot read craft")? {
            return Err("Craft no longer available");
        }
        let mut text = String::new();
        let mut options = File::options();
        #[cfg(target_os = "macos")]
        {
            // Reject a symlink swapped in between the metadata check and open.
            use std::os::unix::fs::OpenOptionsExt;
            const O_NOFOLLOW: i32 = 0x100;
            options.custom_flags(O_NOFOLLOW);
        }
        options
            .read(true)
            .open(path)
            .and_then(|f| {
                f.take(Craft::MAX_SAVE_BYTES as u64 + 1)
                    .read_to_string(&mut text)
            })
            .map_err(|_| "Cannot read craft")?;
        Craft::decode(&text)
    }

    pub(super) fn save(&self, name: &str, craft: &Craft, replace: bool) -> Result<(), SaveError> {
        let dest = self.path(name).map_err(Other)?;
        fs::create_dir_all(self.folder().map_err(Other)?).map_err(|_| Other(FOLDER))?;
        if regular(&dest).map_err(|_| Other("Invalid craft file"))? && !replace {
            return Err(Exists);
        }
        let tmp = dest.with_extension(format!("craft.{}.tmp", std::process::id()));
        let mut file = File::create_new(&tmp).map_err(|_| Other("Cannot create craft file"))?;
        let result = file
            .write_all(craft.encode().as_bytes())
            .and_then(|()| file.sync_all())
            .map_err(|_| Other("Cannot save craft"))
            .and_then(|()| {
                if replace {
                    fs::rename(&tmp, &dest).map_err(|_| Other("Cannot replace craft"))
                } else {
                    publish_new(&tmp, &dest)
                }
            });
        if !replace || result.is_err() {
            let _ = fs::remove_file(tmp);
        }
        result
    }

    pub(super) fn rename(&self, old: &str, new: &str) -> Result<(), SaveError> {
        let from = self.path(old).map_err(Other)?;
        let to = self.path(new).map_err(Other)?;
        let failed = |_| Other("Cannot rename craft");
        if !regular(&from).map_err(failed)? {
            return Err(Other("Craft no longer available"));
        }
        if old == new {
            return Ok(());
        }
        if regular(&to).map_err(failed)? {
            // A spelling change on a case-insensitive volume can resolve
            // to the very same directory entry.
            if from.canonicalize().map_err(failed)? == to.canonicalize().map_err(failed)? {
                return fs::rename(from, to).map_err(failed);
            }
            return Err(Exists);
        }
        publish_new(&from, &to)?;
        fs::remove_file(from).map_err(failed)
    }
}

// Names have passed ASCII/printable validation, including the exclusion
// of NUL bytes. A zero-padded fixed key therefore preserves lexicographic
// case-fold order without allocating one lowercase String per entry.
fn sort_names(names: &mut [String]) {
    // Small lists do not need a temporary key array. Keep the already
    // accepted deterministic exact-spelling tie order in either path.
    if names.len() < 64 {
        names.sort_unstable_by(|a, b| {
            a.bytes()
                .map(|c| c.to_ascii_lowercase())
                .cmp(b.bytes().map(|c| c.to_ascii_lowercase()))
                .then_with(|| a.cmp(b))
        });
        return;
    }
    names.sort_by_cached_key(|s| {
        let mut key = [0_u8; MAX_NAME_CHARS];
        key[..s.len()].copy_from_slice(s.as_bytes());
        key.make_ascii_lowercase();
        key
    });
    // Equal folded keys are contiguous. Compare exact spelling only in
    // those runs, instead of storing a second large key for every file.
    let mut start = 0;
    while start < names.len() {
        let mut end = start + 1;
        while end < names.len() && names[start].eq_ignore_ascii_case(&names[end]) {
            end += 1;
        }
        if end - start > 1 {
            names[start..end].sort_unstable();
        }
        start = end;
    }
}

// Create the new directory entry atomically, even if another instance
// saved the same name after the existence check.
fn publish_new(from: &Path, to: &Path) -> Result<(), SaveError> {
    fs::hard_link(from, to).map_err(|e| match e.kind() {
        io::ErrorKind::AlreadyExists => Exists,
        _ => Other("Cannot create craft file"),
    })
}

// A missing name is available. Never open a symlink, directory or device.
fn regular(path: &Path) -> io::Result<bool> {
    match path.symlink_metadata() {
        Ok(m) if m.is_file() => Ok(true),
        Ok(_) => Err(io::Error::other("Not a regular craft file")),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(label: &str, run: impl FnOnce(&Library, &Path)) {
        let dir = std::env::temp_dir().join(format!("vab-{label}-{}", std::process::id()));
        let lib = Library::at(dir.clone());
        assert!(!dir.exists());
        assert!(lib.names().unwrap().is_empty());
        run(&lib, &dir);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    #[ignore = "release-only saved design I/O benchmark"]
    fn profile_saved_design_write() {
        use crate::thread_clock::thread_ns;
        use std::{fmt::Write as _, hint::black_box, time::Instant};
        const BATCHES: usize = 31;
        fn sample(label: &str, count: usize, mut run: impl FnMut()) {
            for _ in 0..count {
                run();
            }
            let mut cpu = [0_u64; BATCHES];
            let mut wall = [0_u128; BATCHES];
            for i in 0..BATCHES {
                let start = thread_ns();
                let elapsed = Instant::now();
                for _ in 0..count {
                    run();
                }
                wall[i] = elapsed.elapsed().as_nanos() / count as u128;
                cpu[i] = (thread_ns() - start) / count as u64;
            }
            cpu.sort_unstable();
            wall.sort_unstable();
            let p95 = (95 * BATCHES).div_ceil(100) - 1;
            println!(
                "design_write,{label},{count},{},{},{},{}",
                cpu[BATCHES / 2],
                cpu[p95],
                wall[BATCHES / 2],
                wall[p95]
            );
        }
        let dir =
            std::env::temp_dir().join(format!("astral-design-profile-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let library = Library::at(dir.clone());
        let out = std::env::var_os("ASTRAL_DESIGN_WRITE_OUT").map(PathBuf::from);
        if let Some(out) = &out {
            fs::create_dir_all(out).unwrap();
        }
        let radial = |count: usize| {
            // One radial tank on every second central tank. Spacing is
            // valid, and each ring adds exactly one logical piece.
            let mut design = format!("KSP7 0 Aa{}", "Ba".repeat(2 * count));
            for i in 0..count {
                write!(design, " {},90,0,1,0,0,Ba", 2 * i + 1).unwrap();
            }
            let craft = Craft::decode(&design).unwrap();
            assert_eq!(craft.encode(), design);
            craft
        };
        let mut cases = vec![
            ("stock", Craft::default()),
            (
                "center514",
                Craft::decode(&format!("KSP7 0 Aa{}Da", "Ba".repeat(512))).unwrap(),
            ),
        ];
        for (name, count) in [("radial128", 128), ("radial512", 512), ("radial2048", 2048)] {
            cases.push((name, radial(count)));
        }
        for (name, craft) in cases {
            let reference = craft.encode();
            assert_eq!(Craft::decode(&reference).unwrap(), craft);
            println!(
                "design_write_size,{name},{},{}",
                craft.logical_len(),
                reference.len()
            );
            let repeats = if name == "stock" {
                64
            } else if name == "radial2048" {
                1
            } else {
                8
            };
            sample(&format!("{name}_encode"), repeats, || {
                black_box(black_box(&craft).encode());
            });
            library.save(name, &craft, false).unwrap();
            sample(&format!("{name}_save"), 1, || {
                library.save(name, black_box(&craft), true).unwrap();
            });
            let saved = fs::read(dir.join(format!("{name}.craft"))).unwrap();
            assert_eq!(saved, reference.as_bytes());
            assert_eq!(library.load(name).unwrap(), craft);
            if let Some(out) = &out {
                fs::write(out.join(format!("{name}.craft")), saved).unwrap();
            }
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    #[ignore = "release-only saved design read benchmark"]
    fn profile_saved_design_read() {
        use crate::thread_clock::thread_ns;
        use std::{fmt::Write as _, hint::black_box, time::Instant};
        const BATCHES: usize = 31;
        fn sample(label: &str, count: usize, mut run: impl FnMut()) {
            for _ in 0..count {
                run();
            }
            let mut cpu = [0_u64; BATCHES];
            let mut wall = [0_u128; BATCHES];
            for i in 0..BATCHES {
                let start = thread_ns();
                let elapsed = Instant::now();
                for _ in 0..count {
                    run();
                }
                wall[i] = elapsed.elapsed().as_nanos() / count as u128;
                cpu[i] = (thread_ns() - start) / count as u64;
            }
            cpu.sort_unstable();
            wall.sort_unstable();
            let p95 = (95 * BATCHES).div_ceil(100) - 1;
            println!(
                "design_read,{label},{count},{},{},{},{}",
                cpu[BATCHES / 2],
                cpu[p95],
                wall[BATCHES / 2],
                wall[p95]
            );
        }
        let dir = std::env::temp_dir().join(format!("astral-design-read-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let library = Library::at(dir.clone());
        let out = std::env::var_os("ASTRAL_DESIGN_READ_OUT").map(PathBuf::from);
        if let Some(out) = &out {
            fs::create_dir_all(out).unwrap();
        }
        let radial = |count: usize, nested: bool| {
            let center = 2 * count + 1;
            let mut design = format!("KSP7 0 Aa{}", "Ba".repeat(2 * count));
            for i in 0..count {
                write!(design, " {},90,0,1,0,0,Ba", 2 * i + 1).unwrap();
                if nested {
                    write!(design, " {},0,0,1,0,0,Ba", center + 2 * i).unwrap();
                }
            }
            design
        };
        let cases = [
            ("stock", Craft::default().encode()),
            ("center514", format!("KSP7 0 Aa{}Da", "Ba".repeat(512))),
            ("radial128", radial(128, false)),
            ("radial512", radial(512, false)),
            ("radial2048", radial(2048, false)),
            ("nested512", radial(512, true)),
        ];
        for (name, design) in cases {
            fs::write(dir.join(format!("{name}.craft")), &design).unwrap();
            let reference = Craft::decode(&design).unwrap();
            assert_eq!(reference.encode(), design);
            assert_eq!(library.load(name).unwrap(), reference);
            println!(
                "design_read_size,{name},{},{}",
                reference.logical_len(),
                design.len()
            );
            let repeats = if name == "stock" {
                32
            } else if name == "radial2048" {
                1
            } else {
                4
            };
            sample(&format!("{name}_decode"), repeats, || {
                black_box(Craft::decode(black_box(&design)).unwrap());
            });
            sample(&format!("{name}_load"), repeats, || {
                black_box(library.load(black_box(name)).unwrap());
            });
            let restored = library.load(name).unwrap();
            assert_eq!(restored, reference);
            assert_eq!(restored.encode(), design);
            assert_eq!(
                fs::read_to_string(dir.join(format!("{name}.craft"))).unwrap(),
                design
            );
            if let Some(out) = &out {
                fs::write(out.join(format!("{name}.craft")), restored.encode()).unwrap();
            }
        }
        // Real file-loading error path, with messages from the exact
        // prerequisite, including nested parent and symmetry checks.
        let malformed = [
            ("KSP7 0 Ba 1,90,0,1,0,0,Ba", "Missing radial parent"),
            (
                "KSP7 0 Ba 0,90,0,2,0,0,Ba 1,0,0,1,0,0,Ba",
                "Invalid surface position",
            ),
            (
                "KSP8 0 Ba 0,90,0,m2,0,0,Ba 1,0,0,2,0,0,Ba",
                "Invalid surface position",
            ),
            ("KSP7 1 Ba;0,0,0,0,0,0,0,0", "Invalid stage assignment"),
            (
                "KSP7 0 Ba;0,-1,1001,0,0,0,0,0",
                "Part transform out of range",
            ),
            (
                "KSP7 0 Ba 0,90,0,1,1,0,Ba 1,0,0,1,0,0,Ba",
                "Attach to a hull wall",
            ),
        ];
        for (index, (design, expected)) in malformed.into_iter().enumerate() {
            let name = format!("invalid{index}");
            fs::write(dir.join(format!("{name}.craft")), design).unwrap();
            assert_eq!(Craft::decode(design), Err(expected));
            assert_eq!(library.load(&name), Err(expected));
            if let Some(out) = &out {
                fs::write(out.join(format!("{name}.error")), expected).unwrap();
            }
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn saves_and_renames_keep_designs_independent() {
        check("designs", |lib, dir| {
            let demo = Craft::default();
            let blank = Craft::empty();
            lib.save("Kestrel", &demo, false).unwrap();
            lib.save("Aquila 2", &blank, false).unwrap();
            assert_eq!(lib.save("Kestrel", &blank, false), Err(Exists));
            assert_eq!(lib.rename("Kestrel", "Aquila 2"), Err(Exists));
            assert_eq!(lib.load("Kestrel").unwrap(), demo);
            assert_eq!(lib.load("Aquila 2").unwrap(), blank);

            lib.save("Aquila 2", &demo, true).unwrap();
            lib.save("Kestrel", &blank, true).unwrap();
            lib.rename("Aquila 2", "Aquila 2").unwrap();
            lib.rename("Kestrel", "kestrel").unwrap();
            lib.rename("Aquila 2", "Starlight").unwrap();
            let reopened = Library::at(dir.to_owned());
            assert_eq!(reopened.names().unwrap(), ["kestrel", "Starlight"]);
            assert_eq!(reopened.load("Starlight").unwrap(), demo);
            assert_eq!(reopened.load("kestrel").unwrap(), blank);
            assert!(reopened.load("Aquila 2").is_err());
        });
    }

    #[test]
    fn desktop_titles_round_trip_through_the_native_library() {
        check("titles", |lib, dir| {
            let original = Craft::default();
            let replacement = Craft::empty();
            let mut titles = vec![
                "Demo.",
                "Demo..",
                "Demo .v2",
                "CONSOLE",
                "COM01",
                "COM10",
                "LPT10",
                "CONIN",
                "CONOUT",
                "demo.CON",
                "xCON",
                "COM1x",
                "Pilot's #2",
            ];
            let longest = "W".repeat(MAX_NAME_CHARS);
            titles.push(&longest);
            let windows_only = [
                "cOn",
                "PrN.txt",
                "Aux.tar.gz",
                "nul..x",
                "COM1 .v2",
                "lPt9",
                "COM0",
                "LPT0",
                "CoNiN$",
                "conout$.x",
                "Lab<",
                "Lab>",
                "Lab\"",
                "Lab|",
                "Lab?",
                "Lab*",
            ];
            let too_long = "X".repeat(MAX_NAME_CHARS + 1);
            let mut invalid = vec![
                "", " ", ".hidden", " COM", "NUL ", "A/B", "A\\B", "A:B", "A\0B", "A\nB", "COM¹",
                &too_long,
            ];
            if cfg!(windows) {
                invalid.extend(windows_only);
            } else {
                titles.extend(windows_only);
            }
            for name in invalid {
                assert!(
                    matches!(lib.save(name, &original, true), Err(Other(_))),
                    "{name:?}"
                );
                assert!(lib.load(name).is_err(), "{name:?}");
            }
            assert!(!dir.exists());
            for &name in &titles {
                lib.save(name, &original, false).unwrap();
                assert_eq!(lib.save(name, &replacement, false), Err(Exists));
                assert_eq!(lib.load(name).unwrap(), original);
                lib.save(name, &replacement, true).unwrap();
                assert_eq!(
                    fs::read(dir.join(format!("{name}.craft"))).unwrap(),
                    replacement.encode().as_bytes()
                );
            }
            let reopened = Library::at(dir.to_owned());
            titles.sort_by_key(|name| name.to_ascii_lowercase());
            assert_eq!(reopened.names().unwrap(), titles);
            for name in titles {
                assert_eq!(reopened.load(name).unwrap(), replacement);
            }
        });
    }

    #[test]
    fn interrupted_design_save_preserves_the_original_and_foreign_temporary() {
        check("interrupted", |lib, dir| {
            let original = Craft::default();
            let replacement = Craft::empty();
            let dest = dir.join("Flight.craft");
            let tmp = dir.join(format!("Flight.craft.{}.tmp", std::process::id()));
            lib.save("Flight", &original, false).unwrap();
            let before = fs::read(&dest).unwrap();
            fs::write(&tmp, b"partial").unwrap();
            assert_eq!(
                lib.save("Flight", &replacement, true),
                Err(Other("Cannot create craft file"))
            );
            assert_eq!(fs::read(&dest).unwrap(), before);
            assert_eq!(fs::read(&tmp).unwrap(), b"partial");
            assert_eq!(lib.names().unwrap(), ["Flight"]);
            assert_eq!(lib.load("Flight").unwrap(), original);
            fs::remove_file(&tmp).unwrap();
            lib.save("Flight", &replacement, true).unwrap();
            assert!(!tmp.exists());
            assert_eq!(lib.load("Flight").unwrap(), replacement);
        });
    }

    #[cfg(any(target_os = "macos", windows))]
    #[test]
    fn desktop_library_and_scale_survive_relaunch() {
        use crate::ui_scale::UiScale;
        use std::{env, process};

        // Run each launch with its own environment. Changing HOME or LOCALAPPDATA in
        // this process could redirect unrelated tests running at the same time.
        const CHILD: &str = "ASTRAL_TEST_STORAGE_HOME";
        #[cfg(target_os = "macos")]
        const DATA: &str = "Library/Application Support/Astral Explorers";
        #[cfg(windows)]
        const DATA: &str = "Astral Explorers";
        let Some(home) = env::var_os(CHILD).map(PathBuf::from) else {
            let root = env::temp_dir().join(format!("astral-storage-{}", process::id()));
            fs::create_dir(&root).unwrap();
            let name = "editor::files::tests::desktop_library_and_scale_survive_relaunch";
            for expected in ["1 70\n", "1 120\n"] {
                let status = process::Command::new(env::current_exe().unwrap())
                    .args(["--exact", name])
                    .env(CHILD, &root)
                    .env("HOME", &root)
                    .env("LOCALAPPDATA", &root)
                    .env_remove("ASTRAL_EXPLORERS_UI_SCALE")
                    .status()
                    .unwrap();
                assert!(status.success());
                assert_eq!(
                    fs::read_to_string(root.join(DATA).join("ui.settings")).unwrap(),
                    expected
                );
            }
            fs::remove_dir_all(root).unwrap();
            return;
        };
        assert_eq!(home.parent(), Some(env::temp_dir().as_path()));
        let dir = home.join(DATA);
        assert_eq!(crate::platform::data_dir(), Some(dir.clone()));
        let library = Library::default();
        let craft = Craft::default();
        if !dir.exists() {
            assert_eq!(UiScale::startup(true).unwrap(), UiScale::default());
            assert!(library.names().unwrap().is_empty());
            library.save("Kestrel", &craft, false).unwrap();
            UiScale::MIN.persist().unwrap();
        } else {
            assert_eq!(UiScale::startup(true).unwrap(), UiScale::MIN);
            assert_eq!(UiScale::startup(false).unwrap(), UiScale::default());
            assert_eq!(library.names().unwrap(), ["Kestrel"]);
            assert_eq!(library.load("Kestrel").unwrap(), craft);
            if dir.join("kestrel.craft").exists() {
                assert_eq!(library.save("kestrel", &Craft::empty(), false), Err(Exists));
                assert_eq!(library.load("kestrel").unwrap(), craft);
            }
            library.rename("Kestrel", "kestrel").unwrap();
            assert_eq!(library.names().unwrap(), ["kestrel"]);
            UiScale::MAX.persist().unwrap();
            assert_eq!(fs::read(dir.join("ui.settings")).unwrap(), b"1 120\n");
            assert_eq!(library.load("kestrel").unwrap(), craft);
        }
    }

    #[test]
    fn saved_name_order_is_case_folded_with_exact_spelling_ties() {
        let expected = [
            "ALPHA", "Alpha", "alpha", "Aquila 2", "Beta", "beta", "Zulu",
        ];
        fn permutations(remaining: &mut [&str], i: usize, expected: &[&str]) {
            if i == remaining.len() {
                let mut names: Vec<_> = remaining.iter().map(|s| s.to_string()).collect();
                sort_names(&mut names);
                assert_eq!(names, expected);
                return;
            }
            for j in i..remaining.len() {
                remaining.swap(i, j);
                permutations(remaining, i + 1, expected);
                remaining.swap(i, j);
            }
        }
        let mut order = expected;
        permutations(&mut order, 0, &expected);
    }

    #[test]
    fn library_lists_case_distinct_names_without_changing_spelling_or_files() {
        check("case-order", |lib, dir| {
            fs::create_dir(dir).unwrap();
            let all = [
                "beta", "Zulu", "alpha", "Aquila 2", "Beta", "Alpha", "ALPHA",
            ];
            let mut created = Vec::new();
            for name in all {
                let path = dir.join(format!("{name}.craft"));
                match File::create_new(path) {
                    Ok(mut file) => {
                        file.write_all(name.as_bytes()).unwrap();
                        created.push(name);
                    }
                    // Case-insensitive volumes need not permit distinct
                    // case aliases. The pure permutation oracle still
                    // covers every tie without relying on that feature.
                    Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                        assert!(
                            created
                                .iter()
                                .any(|old: &&str| old.eq_ignore_ascii_case(name))
                        );
                    }
                    Err(e) => panic!("cannot create fixture: {e}"),
                }
            }
            let expected: Vec<_> = [
                "ALPHA", "Alpha", "alpha", "Aquila 2", "Beta", "beta", "Zulu",
            ]
            .into_iter()
            .filter(|name| created.contains(name))
            .collect();
            assert_eq!(lib.names().unwrap(), expected);
            assert_eq!(Library::at(dir.to_owned()).names().unwrap(), expected);
            for name in created {
                assert_eq!(
                    fs::read(dir.join(format!("{name}.craft"))).unwrap(),
                    name.as_bytes()
                );
            }
        });
    }

    #[test]
    fn cached_and_small_name_orders_match_exact_spelling_reference() {
        for count in [0, 1, 63, 64, 65, 128] {
            let mut names = Vec::new();
            let aliases = [
                "ALPHA", "Alpha", "alpha", "Alpha 2", "ALPHA 2", "alpha!", "Alpha-2",
            ];
            for i in 0..count {
                names.push(if i < aliases.len() {
                    aliases[i].to_owned()
                } else {
                    // Many names share most of the allowed 48-byte prefix.
                    format!("Astral Workshop Orbital Archive record {i:08}")
                });
            }
            assert!(names.iter().all(|s| validate(s).is_ok()));
            let mut expected = names.clone();
            expected.sort_by(|a, b| {
                a.to_ascii_lowercase()
                    .cmp(&b.to_ascii_lowercase())
                    .then_with(|| a.cmp(b))
            });
            for shift in 0..count.max(1) {
                let mut actual = names.clone();
                if shift % 2 == 1 {
                    actual.reverse();
                }
                if !actual.is_empty() {
                    actual.rotate_left(shift);
                }
                sort_names(&mut actual);
                assert_eq!(actual, expected);
            }
        }
        let mut boundary = ["W".repeat(48), "w".repeat(48), "w".repeat(47)];
        sort_names(&mut boundary);
        assert_eq!(boundary, ["w".repeat(47), "W".repeat(48), "w".repeat(48)]);
    }

    #[test]
    fn owned_filename_scan_preserves_exact_large_directory_listing() {
        check("owned-names", |lib, dir| {
            fs::create_dir(dir).unwrap();
            let mut created = Vec::new();
            let candidates = (0..72)
                .rev()
                .map(|i| format!("Astral Workshop Orbital Archive {i:06}"))
                .chain([
                    "alpha".into(),
                    "ALPHA".into(),
                    "Alpha".into(),
                    "W".repeat(48),
                ]);
            for name in candidates {
                match File::create_new(dir.join(format!("{name}.craft"))) {
                    Ok(mut file) => {
                        file.write_all(name.as_bytes()).unwrap();
                        created.push(name);
                    }
                    Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                        assert!(
                            created
                                .iter()
                                .any(|n: &String| n.eq_ignore_ascii_case(&name))
                        );
                    }
                    Err(e) => panic!("cannot create fixture: {e}"),
                }
            }
            fs::write(dir.join("foreign.txt"), b"ignore").unwrap();
            fs::write(dir.join(".hidden.craft"), b"ignore").unwrap();
            fs::write(dir.join("nonASCIIé.craft"), b"ignore").unwrap();
            fs::create_dir(dir.join("Folder.craft")).unwrap();
            #[cfg(unix)]
            std::os::unix::fs::symlink("Folder.craft", dir.join("Link.craft")).unwrap();
            created.sort_by(|a, b| {
                a.to_ascii_lowercase()
                    .cmp(&b.to_ascii_lowercase())
                    .then_with(|| a.cmp(b))
            });
            assert_eq!(lib.names().unwrap(), created);
            assert_eq!(Library::at(dir.to_owned()).names().unwrap(), created);
            for name in created {
                assert_eq!(
                    fs::read(dir.join(format!("{name}.craft"))).unwrap(),
                    name.as_bytes()
                );
            }
        });
    }

    #[test]
    fn unsafe_names_and_unreadable_designs_fail_closed() {
        check("invalid", |lib, dir| {
            fs::create_dir(dir).unwrap();
            let c = Craft::default();
            for name in [
                "", " ", ".", "..", "a:b", "/tmp", "../x", "x\\y", "x\n", "x\0", ".hide",
            ] {
                assert!(lib.save(name, &c, true).is_err());
                assert!(lib.load(name).is_err());
            }
            assert!(validate(&"A".repeat(48)).is_ok());
            assert!(validate(&"A".repeat(49)).is_err());
            fs::write(dir.join("ui.settings"), "1 100").unwrap();
            fs::write(dir.join("Test.craft.tmp"), "partial").unwrap();
            fs::create_dir(dir.join("Folder.craft")).unwrap();
            #[cfg(unix)]
            std::os::unix::fs::symlink("ui.settings", dir.join("Link.craft")).unwrap();
            assert!(lib.names().unwrap().is_empty());
            assert!(lib.load("Link").is_err());
            #[cfg(unix)]
            {
                assert!(lib.save("Link", &c, true).is_err());
                assert!(lib.rename("Link", "Other").is_err());
            }
            fs::write(dir.join("Old.craft"), "unknown").unwrap();
            assert!(lib.load("Old").is_err());
            fs::write(
                dir.join("Huge.craft"),
                vec![b'x'; Craft::MAX_SAVE_BYTES + 1],
            )
            .unwrap();
            assert_eq!(lib.load("Huge").unwrap_err(), "Design too large");
        });
    }
}

#[cfg(test)]
#[path = "files_name_tests.rs"]
mod name_tests;
