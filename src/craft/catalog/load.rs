//! One immutable snapshot per process. Parse and check both manifests before
//! publishing any handles. Models and textures remain on-demand renderer data.
use super::{PRESETS, Part, Spec};
use crate::checkpoint::checksum;
use serde::Deserialize;
use std::{
    collections::{HashMap, HashSet},
    env, fs,
    path::{Component, Path, PathBuf},
    sync::LazyLock,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    parts: Vec<Spec>,
    #[serde(default)]
    test_parts: Vec<Spec>,
    #[serde(default)]
    scenario_parts: Vec<Spec>,
}

pub(super) struct Catalogue {
    pub(super) specs: Box<[Spec]>,
    pub(super) by_code: Box<[Option<Part>]>,
    tiles: Box<[Part]>,
    stock_crc: u32,
    local_crc: u32,
}

fn override_path(key: &str) -> Option<PathBuf> {
    env::var_os(key)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
}

fn stock_path() -> PathBuf {
    if let Some(path) = override_path("ASTRAL_STOCK_PARTS") {
        return path;
    }
    if let Ok(exe) = env::current_exe()
        && let Some(dir) = exe.parent()
    {
        // iOS places the executable and Resources alongside each other
        // at the app bundle root, not in the macOS Contents hierarchy.
        if cfg!(target_os = "ios") {
            return dir.join("content/parts.toml");
        }
        if dir.ends_with("Contents/MacOS") {
            return dir.with_file_name("Resources").join("parts.toml");
        }
        let adjacent = dir.join("content/parts.toml");
        if adjacent.is_file() {
            return adjacent;
        }
    }
    // This is the desktop source-checkout fallback only. A missing bundle
    // executable path on iOS fails the ordinary file read, rather than
    // reaching into a developer machine's checkout.
    if cfg!(target_os = "ios") {
        return PathBuf::from("content/parts.toml");
    }
    Path::new(env!("CARGO_MANIFEST_DIR")).join("content/parts.toml")
}

/// Directory selected for stock content. The desktop may read optional
/// artwork here without changing the loaded catalogue or its identity.
pub fn stock_content_dir() -> PathBuf {
    stock_path()
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .to_owned()
}

fn read(path: &Path) -> Result<(Manifest, u32), String> {
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let file: Manifest = toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    if file.parts.is_empty() {
        return Err(format!(
            "{}: expected at least one playable part",
            path.display()
        ));
    }
    Ok((file, checksum(text.as_bytes())))
}

// Repeatedly walking every ancestor of the same models directory can
// cost more than decoding the entire manifest. Resolve each parent once,
// then check each leaf without following a link outside the catalogue.
fn resolve_models(root: &Path, parts: &mut [Spec], imported: bool) -> Result<(), String> {
    let mut dirs = HashMap::<PathBuf, PathBuf>::new();
    for part in parts {
        if !imported && part.model.is_empty() {
            continue;
        }
        if imported && part.code <= 255 {
            return Err(format!("{}: local part codes must be above 255", part.name));
        }
        let path = Path::new(&*part.model);
        if path.as_os_str().is_empty()
            || !path.components().all(|c| matches!(c, Component::Normal(_)))
        {
            return Err(format!("{}: expected a relative model path", part.name));
        }
        let context = |e| format!("{}: {}: {e}", part.name, path.display());
        let parent = path.parent().unwrap();
        let dir = if let Some(dir) = dirs.get(parent) {
            dir
        } else {
            let dir = root.join(parent).canonicalize().map_err(context)?;
            dirs.entry(parent.to_owned()).or_insert(dir)
        };
        if !dir.starts_with(root) {
            return Err(format!("{}: model directory outside catalogue", part.name));
        }
        // Artwork is optional. Resolve the name here and let the editor
        // check the file on first use so headless runs never read icons.
        if !part.thumbnail.is_empty() {
            let icon = Path::new(&*part.thumbnail);
            if icon.parent() != Some(parent) || icon.extension().is_none_or(|ext| ext != "thumb") {
                return Err(format!("{}: expected a .thumb beside the model", part.name));
            }
            part.thumbnail = dir
                .join(icon.file_name().unwrap())
                .to_str()
                .ok_or("non-UTF8 thumbnail path")?
                .into();
        }
        let mut model = dir.join(path.file_name().unwrap());
        let meta = model.symlink_metadata().map_err(context)?;
        if meta.is_symlink() {
            model = model.canonicalize().map_err(context)?;
            if !model.starts_with(root) || !model.is_file() {
                return Err(format!("{}: invalid model link", part.name));
            }
        } else if !meta.is_file() {
            return Err(format!("{}: expected a model file", part.name));
        }
        part.model = model.to_str().ok_or("non-UTF8 model path")?.into();
        part.imported = imported;
    }
    Ok(())
}

impl Catalogue {
    fn read(stock: &Path, local: Option<&Path>) -> Result<Self, String> {
        let (mut base, stock_crc) = read(stock)?;
        if cfg!(test) {
            base.scenario_parts.append(&mut base.test_parts);
        }
        for group in [&mut base.parts, &mut base.scenario_parts] {
            if group.iter().any(|s| !s.model.is_empty()) {
                let path = stock
                    .canonicalize()
                    .map_err(|e| format!("{}: {e}", stock.display()))?;
                resolve_models(path.parent().unwrap(), group, false)?;
            }
        }
        let mut local_crc = 0;
        if let Some(path) = local {
            let path = path
                .canonicalize()
                .map_err(|e| format!("ASTRAL_KSP_PARTS {}: {e}", path.display()))?;
            let (mut extra, crc) = read(&path)?;
            if !extra.test_parts.is_empty() || !extra.scenario_parts.is_empty() {
                return Err("expected playable parts only in ASTRAL_KSP_PARTS".into());
            }
            resolve_models(path.parent().unwrap(), &mut extra.parts, true)?;
            base.parts.append(&mut extra.parts);
            local_crc = crc;
        }
        let visible = base.parts.len();
        base.parts.append(&mut base.scenario_parts);
        Self::index(base.parts, visible, stock_crc, local_crc)
    }

    fn index(
        specs: Vec<Spec>,
        visible: usize,
        stock_crc: u32,
        local_crc: u32,
    ) -> Result<Self, String> {
        if specs.len() + Part::ROCKS >= u16::MAX as usize {
            return Err("too many parts to assign internal handles".into());
        }
        let mut specs = specs
            .into_iter()
            .map(Spec::checked)
            .collect::<Result<Vec<_>, _>>()?;
        let mut names = HashSet::with_capacity(specs.len());
        let mut order = Vec::with_capacity(specs.len());
        for part in &specs {
            let name = &*part.name;
            if !name.starts_with(|c: char| c.is_ascii_uppercase())
                || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                || matches!(name, "Self" | "Part")
            {
                return Err(format!("invalid part name {name:?}"));
            }
            if !names.insert(name) {
                return Err(format!("duplicate part name {name}"));
            }
            order.push(part.code as usize);
        }
        // Resolve preset slots by permanent code even when the file is
        // reordered. Keep the original order separately for the picker.
        for (slot, &(code, name)) in PRESETS.iter().enumerate() {
            let index = specs
                .iter()
                .position(|s| s.code == code && &*s.name == name)
                .ok_or_else(|| format!("missing preset {name} with code 0x{code:04X}"))?;
            specs.swap(slot, index);
        }
        let mut by_code = vec![None; order.iter().max().copied().unwrap_or(0) + 1];
        for (slot, spec) in specs.iter().enumerate() {
            if by_code[spec.code as usize]
                .replace(Part::at(slot))
                .is_some()
            {
                return Err(format!(
                    "{}: duplicate part code 0x{:04X}",
                    spec.name, spec.code
                ));
            }
        }
        // Reference vehicles use the same physical handles and checks as
        // the playable stock. Only the picker omits the scenario suffix.
        let tiles = order
            .into_iter()
            .take(visible)
            .map(|code| by_code[code].unwrap())
            .collect();
        let rocks: Manifest = toml::from_str(include_str!("../../../content/rocks.toml"))
            .map_err(|e| e.to_string())?;
        if rocks.parts.len() != Part::ROCKS {
            return Err("unexpected natural body catalogue".into());
        }
        for rock in rocks.parts {
            specs.push(rock.checked()?);
        }
        // The suit participates in ordinary single-part vehicle physics.
        // Keep it outside both editor tiles and saved-design lookup.
        let suit: Spec = toml::from_str(include_str!("../../../content/suit.toml"))
            .map_err(|e| e.to_string())?;
        specs.push(suit.checked()?);
        Ok(Self {
            specs: specs.into(),
            by_code: by_code.into(),
            tiles,
            stock_crc,
            local_crc,
        })
    }
}

static LOADED: LazyLock<Result<Catalogue, String>> =
    LazyLock::new(|| Catalogue::read(&stock_path(), override_path("ASTRAL_KSP_PARTS").as_deref()));

/// Validate the complete catalogue before creating a game or worker.
pub fn load_parts() -> Result<(), &'static str> {
    LOADED.as_ref().map(|_| ()).map_err(String::as_str)
}

#[inline]
pub(super) fn catalogue() -> &'static Catalogue {
    LOADED.as_ref().expect("invalid part catalogue")
}

pub fn parts() -> &'static [Part] {
    &catalogue().tiles
}

pub(crate) fn catalogue_stamp(imported: bool) -> u32 {
    let data = catalogue();
    data.stock_crc ^ if imported { data.local_crc } else { 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> Vec<Spec> {
        let (mut file, _) = read(&stock_path()).unwrap();
        file.parts.append(&mut file.scenario_parts);
        file.parts.append(&mut file.test_parts);
        file.parts
    }

    #[test]
    fn reorder_preserves_handles_and_additions_get_new_slots() {
        let mut rows = base();
        rows.reverse();
        let mut custom = base().remove(0);
        custom.code = u16::MAX;
        custom.name = "Custom".into();
        rows.insert(0, custom);
        let expected: Vec<_> = rows.iter().map(|s| s.code).collect();
        let data = Catalogue::index(rows, expected.len(), 0, 0).unwrap();
        for (&id, &code) in data.tiles.iter().zip(&expected) {
            assert_eq!(data.specs[id.0.get() as usize - 1].code, code);
            assert_eq!(data.by_code[code as usize], Some(id));
        }
        assert_eq!(data.by_code[b'A' as usize], Some(Part::Capsule));
        assert_eq!(data.by_code[b'B' as usize], Some(Part::Tank));
        assert_eq!(data.tiles.len(), expected.len());
    }

    #[test]
    fn the_picker_exposes_the_playable_manifest_and_hides_reference_fixtures() {
        let (manifest, _) = read(&stock_path()).unwrap();
        let data = Catalogue::read(&stock_path(), None).unwrap();
        assert_eq!(manifest.parts.len(), data.tiles.len());
        let id = |s: &Spec| data.by_code[usize::from(s.code)].unwrap();
        assert!(data.tiles.iter().copied().eq(manifest.parts.iter().map(id)));
        for fixture in manifest.scenario_parts.iter().chain(&manifest.test_parts) {
            assert!(!data.tiles.contains(&id(fixture)));
        }
        assert_eq!(data.tiles[0], Part::FriendshipCommand);
    }

    #[test]
    fn sea_level_ratings_require_a_motor_and_positive_finite_seconds() {
        for invalid in [0., -1., f64::NAN, f64::INFINITY] {
            let mut motor = base().into_iter().find(|s| s.thrust > 0.).unwrap();
            motor.isp_sea_level = Some(invalid);
            assert!(motor.checked().unwrap_err().contains("isp_sea_level"));
        }
        let mut tank = base().into_iter().find(|s| s.thrust == 0.).unwrap();
        tank.isp_sea_level = Some(240.);
        assert!(tank.checked().unwrap_err().contains("isp_sea_level"));
    }

    #[test]
    fn invalid_bindings_do_not_publish_a_catalogue() {
        let check = |rows, message| {
            let err = Catalogue::index(rows, 1, 0, 0).err().unwrap();
            assert!(err.contains(message), "{err}");
        };
        let mut rows = base();
        rows.retain(|s| s.code != b'B' as u16);
        check(rows, "missing preset Tank");
        let mut rows = base();
        rows.push(base().remove(0));
        check(rows, "duplicate part name");
        let mut rows = base();
        let mut duplicate = base().remove(0);
        duplicate.name = "Duplicate".into();
        rows.push(duplicate);
        check(rows, "duplicate part code");
    }

    #[test]
    fn manifest_edits_are_isolated_to_the_next_load() {
        let dir = env::temp_dir().join(format!("astral-parts-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let extra = dir.join("parts.toml");
        let source = r#"
[[parts]]
name = "Example"
code = 65535
profile = { shape = "module" }
model = "sample.aem"
dry = 1
impact = 1000
width = 1
height = 1
label = "Test"
title = "Test module"
kind = "Structure"
"#;
        let load = || Catalogue::read(&stock_path(), Some(&extra));
        fs::write(&extra, source).unwrap();
        assert!(load().err().unwrap().contains("sample.aem"));
        fs::write(dir.join("sample.aem"), b"renderer reads geometry later").unwrap();
        fs::write(&extra, format!("{source}thumbnail = \"example.thumb\"\n")).unwrap();
        let first = load().unwrap();
        let expected = dir.canonicalize().unwrap().join("example.thumb");
        assert_eq!(
            first.specs[first.by_code[65535].unwrap().0.get() as usize - 1]
                .thumbnail
                .as_ref(),
            expected.to_str().unwrap()
        );
        for bad in ["../outside.thumb", "/tmp/outside.thumb", "sample.aem"] {
            fs::write(&extra, format!("{source}thumbnail = \"{bad}\"\n")).unwrap();
            assert!(load().err().unwrap().contains("beside the model"));
        }
        fs::write(&extra, source.replace("dry = 1", "dry = 5")).unwrap();
        let second = load().unwrap();
        assert_eq!(first.stock_crc, second.stock_crc);
        assert_ne!(first.local_crc, second.local_crc);
        let dry =
            |data: &Catalogue| data.specs[data.by_code[65535].unwrap().0.get() as usize - 1].dry;
        assert_eq!((dry(&first), dry(&second)), (1., 5.));
        fs::write(&extra, source.replace("sample.aem", "../sample.aem")).unwrap();
        assert!(load().err().unwrap().contains("relative model"));
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(
                stock_path().canonicalize().unwrap(),
                dir.join("escaped.aem"),
            )
            .unwrap();
            fs::write(&extra, source.replace("sample.aem", "escaped.aem")).unwrap();
            assert!(load().err().unwrap().contains("invalid model link"));
        }
        fs::remove_dir_all(dir).unwrap();
    }
}
