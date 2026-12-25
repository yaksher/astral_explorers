//! Desktop-only fitted exterior. A draw is reserved before either end is
//! flattened so a missing model or a full art budget cannot open a seam.
use super::super::{Instance, PartCrush, Profile, taper_tank};
use super::{
    AssemblyArt, Assets, MAX_ASSEMBLY_ART_INDICES, MAX_ASSEMBLY_ART_VERTICES, TEXTURED, Vertex,
    read,
};
use serde::Deserialize;
use std::path::Path;

#[path = "art_profile.rs"]
mod profile;
use profile::{End, Run};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Rim {
    radius: f32,
    runs: Vec<Run>,
}

impl Rim {
    fn end(&self) -> End<'_> {
        End {
            radius: self.radius,
            runs: &self.runs,
        }
    }

    fn changes(
        &self,
        vertices: &[Vertex],
        upper: bool,
        mut write: impl FnMut(usize, Vertex),
    ) -> Option<()> {
        for &run in &self.runs {
            for i in run.first..run.first + run.count {
                let mut v = vertices[i as usize];
                (v.pos, v.normal) = profile::morph(v.pos, v.normal, &self.end(), run, upper)?;
                write(i as usize, v);
            }
        }
        Some(())
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Seams {
    version: u32,
    lower: Rim,
    upper: Rim,
}

impl Seams {
    pub(super) fn load(path: &Path, art: &AssemblyArt) -> Option<Self> {
        let file = path.with_file_name("seams.json");
        if !file.symlink_metadata().ok()?.is_file() {
            return None;
        }
        Self::parse(&read(&file, 64 << 10).ok()?, art)
    }

    fn parse(bytes: &[u8], art: &AssemblyArt) -> Option<Self> {
        let data: Self = serde_json::from_slice(bytes).ok()?;
        let vertices = &art.model.vertices;
        if data.version != 1 || art.center[0].hypot(art.center[2]) > 1e-5 * art.width {
            return None;
        }
        profile::validate(&data.lower.end(), &data.upper.end(), vertices.len()).ok()?;
        // Only straight circular sources go through this path. A fitted
        // taper is applied afterwards, including its normal gradient.
        for (rim, upper) in [(&data.lower, false), (&data.upper, true)] {
            if (2. * rim.radius - art.width).abs() > 1e-5 * art.width || rim.runs.is_empty() {
                return None;
            }
            // A sidecar from a different mesh must not pull an interior
            // ring through the hull or reshape the opposite end.
            let mut at_face = false;
            let mut opposite = false;
            rim.changes(vertices, upper, |_, v| {
                let y = (v.pos[1] - art.center[1]) / art.size[1];
                let reach = if upper { y } else { -y };
                opposite |= reach < 0.;
                at_face |= reach > 0.49999
                    && (v.pos[0].hypot(v.pos[2]) - rim.radius).abs() <= 1e-5 * rim.radius;
            })?;
            if opposite || !at_face {
                return None;
            }
        }
        Some(data)
    }
}

/// A borrowed source with a single physical slot and independent upper
/// and lower joins. One look ahead suffices for an axial column.
pub(crate) struct Exterior<'a> {
    art: &'a AssemblyArt,
    slot: u32,
    instance: Instance,
    flush_upper: bool,
}

impl Assets {
    pub(crate) fn exterior(
        &self,
        path: &Path,
        slot: u32,
        instance: Instance,
        added: &mut [usize; 2],
    ) -> Option<Exterior<'_>> {
        let art = self.assembly_models.get(path)?;
        let next = [
            added[0] + art.model.vertices.len(),
            added[1] + art.model.indices.len(),
        ];
        if next[0] > MAX_ASSEMBLY_ART_VERTICES
            || next[1] > MAX_ASSEMBLY_ART_INDICES
            || instance.part.radial_module() && art.size.iter().any(|x| *x < 1e-4)
        {
            return None;
        }
        *added = next;
        Some(Exterior {
            art,
            slot,
            instance,
            flush_upper: false,
        })
    }
}

impl Exterior<'_> {
    fn flush_with(&self, next: &Self) -> bool {
        let (a, b) = (self.instance, next.instance);
        self.art.seams.is_some()
            && next.art.seams.is_some()
            && !a.floating
            && !b.floating
            && a.part.axial()
            && a.touching_diameter(b, false)
                .is_some_and(|d| (a.hardware().bottom_width - d).abs() <= 1e-6)
    }

    pub(crate) fn append(
        self,
        next: Option<&mut Self>,
        vertices: &mut Vec<Vertex>,
        indices: &mut Vec<u32>,
    ) {
        let flush_lower = next.is_some_and(|below| {
            below.flush_upper = self.flush_with(below);
            below.flush_upper
        });
        let art = self.art;
        let instance = self.instance;
        let model = &art.model;
        let base = vertices.len();
        vertices.extend_from_slice(&model.vertices);
        let drawn = &mut vertices[base..];

        if let Some(seams) = &art.seams {
            for (rim, active, upper) in [
                (&seams.upper, self.flush_upper, true),
                (&seams.lower, flush_lower, false),
            ] {
                if active {
                    // Validated against the very same immutable source at load.
                    rim.changes(&model.vertices, upper, |i, v| drawn[i] = v)
                        .expect("validated rim");
                }
            }
        }
        // The arrays are authored lying face-up on XZ. Mount them with
        // their long side along the radial +Z and the cell face along +X.
        // A cyclic permutation preserves triangle winding.
        let hardware = instance.hardware();
        let (axes, origin, scale) = if matches!(hardware.profile, Profile::Module { radial: true })
        {
            let [x, y, z] = art.center;
            (
                [1, 2, 0],
                [y, z + 0.5 * art.size[2], x],
                [
                    hardware.width / art.size[1],
                    hardware.height / art.size[2],
                    hardware.mount_depth / art.size[0],
                ],
            )
        } else {
            let width = instance.width() / art.width;
            (
                [0, 1, 2],
                [art.center[0], art.upper, art.center[2]],
                [width, instance.height() / art.size[1], width],
            )
        };
        for v in drawn.iter_mut() {
            v.pos = std::array::from_fn(|i| (v.pos[axes[i]] - origin[i]) * scale[i]);
            let normal: [f32; 3] = std::array::from_fn(|i| v.normal[axes[i]] / scale[i]);
            let length = normal.into_iter().map(|x| x * x).sum::<f32>().sqrt();
            v.normal = normal.map(|x| x / length);
            if v.part != 0 {
                v.part = TEXTURED | (model.layers[v.part as usize - 1] << 8);
            }
        }
        if matches!(hardware.profile, Profile::Tank { .. }) && hardware.tapered() {
            taper_tank(drawn, &hardware, PartCrush::default());
        }
        let transform = instance.transform();
        for vertex in drawn {
            vertex.pos = transform.point(vertex.pos);
            vertex.normal = transform.direction(vertex.normal);
            vertex.slot = self.slot;
            vertex.logical = instance.index as u32;
            vertex.part |= u32::from(instance.floating) << 28;
        }
        indices.extend(model.indices.iter().map(|index| base as u32 + index));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use astral_explorers::craft::{Craft, Part};

    #[test]
    fn stale_or_missing_metadata_and_exhausted_art_budget_keep_the_free_bevel() {
        let source = crate::visual_art::assembly_model(Part::SIC).unwrap();
        let mut assets = Assets::default();
        assets.prepare_with_visuals(std::iter::empty(), std::iter::once(source));
        let art = &assets.assembly_models[source];
        let bytes = std::fs::read(source.with_file_name("seams.json")).unwrap();
        assert!(Seams::parse(&bytes, art).is_some());
        assert!(Seams::load(Path::new("missing/model.aem"), art).is_none());
        for s in [
            ("\"version\": 1", "\"version\": 2"),
            ("\"count\": 147", "\"count\": 4294967295"),
            ("\"weight\": 1.0", "\"weight\": -0.1"),
            ("\"first\": 295", "\"first\": 0"),
            ("\"normal\": \"cap\"", "\"normal\": \"unsupported\""),
        ] {
            let malformed = std::str::from_utf8(&bytes).unwrap().replace(s.0, s.1);
            assert!(Seams::parse(malformed.as_bytes(), art).is_none(), "{}", s.0);
        }

        let report = Craft::decode("KSP7 0 ~0191a~0191a").unwrap().check();
        let entries = report.instances();
        let mut spent = [MAX_ASSEMBLY_ART_VERTICES - art.model.vertices.len(), 0];
        let first = assets.exterior(source, 0, entries[0], &mut spent).unwrap();
        let mut second = assets.exterior(source, 1, entries[1], &mut spent);
        assert!(second.is_none());
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        first.append(second.as_mut(), &mut vertices, &mut indices);
        assert_eq!(indices, art.model.indices);
        let bottom = vertices
            .iter()
            .filter(|v| (v.pos[1] + entries[0].height()).abs() < 1e-4)
            .map(|v| v.pos[0].hypot(v.pos[2]))
            .fold(0., f32::max);
        assert!((bottom - 4.6276).abs() < 1e-4);
    }
}
