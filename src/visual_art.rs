//! Optional desktop-only artwork. This sidecar is not a stock part manifest:
//! it does not affect part identity, selection, physical geometry or behavior.
use astral_explorers::craft::{Part, stock_content_dir};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    fs::File,
    io::Read,
    path::{Component, Path, PathBuf},
    sync::LazyLock,
};

const LIMIT: u64 = 256 << 10;
const MAX_ENTRIES: usize = 4096;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    parts: Vec<Entry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    code: u16,
    model: PathBuf,
    #[serde(default)]
    assembly: bool,
    #[serde(default)]
    seams: bool,
}

struct Art {
    path: PathBuf,
    assembly: bool,
    seams: bool,
}

fn resolve(root: &Path, name: &Path) -> Option<PathBuf> {
    if name.as_os_str().is_empty()
        || !name.components().all(|c| matches!(c, Component::Normal(_)))
        || name.extension().is_none_or(|e| e != "aem")
    {
        return None;
    }
    let path = root.join(name);
    // The art directory and the selected file must be ordinary contained
    // paths. The actual asset loader checks bounded mesh and sibling pages.
    if !path.symlink_metadata().ok()?.is_file() {
        return None;
    }
    let path = path.canonicalize().ok()?;
    path.starts_with(root).then_some(path)
}

fn load(root: &Path) -> Option<BTreeMap<u16, Art>> {
    let root = root.canonicalize().ok()?;
    let manifest = root.join("visuals.toml");
    if !manifest.symlink_metadata().ok()?.is_file() {
        return None;
    }
    let mut text = String::new();
    File::open(&manifest)
        .ok()?
        .take(LIMIT + 1)
        .read_to_string(&mut text)
        .ok()?;
    if text.len() as u64 > LIMIT {
        return None;
    }
    let parsed: Manifest = toml::from_str(&text).ok()?;
    if parsed.parts.len() > MAX_ENTRIES {
        return None;
    }
    let mut result = BTreeMap::new();
    let mut codes = std::collections::BTreeSet::new();
    for row in parsed.parts {
        if !codes.insert(row.code) {
            return None;
        }
        if let Some(model) = resolve(&root, &row.model) {
            result.insert(
                row.code,
                Art {
                    path: model,
                    assembly: row.assembly,
                    seams: row.seams,
                },
            );
        }
    }
    Some(result)
}

static ART: LazyLock<BTreeMap<u16, Art>> =
    LazyLock::new(|| load(&stock_content_dir().join("art")).unwrap_or_default());

fn art(part: Part) -> Option<&'static Art> {
    let spec = part.spec();
    // Never route external imported parts or excluded previews through this
    // optional stock-art mapping. Keep the existing preview gate unchanged.
    if !spec.model.is_empty() || !crate::part_preview::civilian(part) {
        return None;
    }
    ART.get(&spec.code)
}

pub(crate) fn model(part: Part) -> Option<&'static Path> {
    art(part).map(|entry| entry.path.as_path())
}

pub(crate) fn assembly_model(part: Part) -> Option<&'static Path> {
    art(part)
        .filter(|entry| entry.assembly)
        .map(|entry| entry.path.as_path())
}

/// Explicit appearance opt-in only. A metadata file on an unrelated art
/// asset does not automatically enable deformation on a stock part.
pub(crate) fn assembly_seams(part: Part) -> bool {
    art(part).is_some_and(|entry| entry.assembly && entry.seams)
}

pub(crate) fn strut_model() -> Option<PathBuf> {
    let root = stock_content_dir().join("art").canonicalize().ok()?;
    resolve(&root, Path::new("catalogue/21-strut/model.aem"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    fn temporary() -> PathBuf {
        let path = std::env::temp_dir().join(format!("astral-art-map-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(path.join("art")).unwrap();
        path
    }

    #[test]
    fn sidecar_rejects_escapes_duplicates_and_missing_files() {
        let root = temporary();
        let d = root.join("art");
        let path = d.join("visuals.toml");
        assert!(load(&d).is_none());
        fs::write(d.join("ok.aem"), b"AEM1").unwrap();
        fs::write(root.join("outside.aem"), b"AEM1").unwrap();
        fs::write(
            &path,
            r#"
[[parts]]
code=7
model="ok.aem"
[[parts]]
code=8
model="../outside.aem"
[[parts]]
code=9
model="missing.aem"
"#,
        )
        .unwrap();
        let map = load(&d).unwrap();
        assert_eq!(map.len(), 1);
        assert_eq!(map[&7].path, d.join("ok.aem").canonicalize().unwrap());
        assert!(!map[&7].assembly);
        fs::write(&path, " [[parts]]\ncode=7\nmodel='ok.aem'\nassembly=true\n").unwrap();
        assert!(load(&d).unwrap()[&7].assembly);
        fs::write(
            &path,
            r#"
[[parts]]
code=7
model="ok.aem"
[[parts]]
code=7
model="ok.aem"
"#,
        )
        .unwrap();
        assert!(load(&d).is_none());
        fs::write(&path, "not valid toml").unwrap();
        assert!(load(&d).is_none());
        fs::write(&path, vec![b' '; LIMIT as usize + 1]).unwrap();
        assert!(load(&d).is_none());
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(root.join("outside.aem"), d.join("link.aem")).unwrap();
            assert!(resolve(&d.canonicalize().unwrap(), Path::new("link.aem")).is_none());
        }
        fs::remove_dir_all(root).unwrap();
    }
}
