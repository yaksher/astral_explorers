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
            if let Some(name) = entry
                .file_name()
                .to_str()
                .and_then(|s| s.strip_suffix(".craft"))
                && validate(name).is_ok()
                && entry.file_type().is_ok_and(|ty| ty.is_file())
            {
                names.push(name.to_owned());
            }
        }
        names.sort_by_cached_key(|s| s.to_lowercase());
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
