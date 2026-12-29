//! Desktop-only fitted exterior. A draw is reserved before either end is
//! flattened so a missing model or a full art budget cannot open a seam.
use super::super::{
    Collar, Instance, PartCrush, Profile, TankBands, add, folded_art, taper_tank, unit,
};
use super::{
    AssemblyArt, Assets, MAX_ASSEMBLY_ART_INDICES, MAX_ASSEMBLY_ART_VERTICES, TEXTURED, Vertex,
    read,
};
use astral_explorers::craft::{Hardware, Part};
use serde::Deserialize;
use std::path::Path;

#[path = "art_profile.rs"]
mod profile;
use profile::{End, Run};

#[path = "flush_fit.rs"]
mod flush_fit;
use flush_fit::FaceFit;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Rim {
    radius: f32,
    runs: Vec<Run>,
    #[serde(skip)]
    shoulder: f32,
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
        full_collar: bool,
        mut write: impl FnMut(usize, Vertex),
    ) -> Option<()> {
        for mut run in self.runs.iter().copied() {
            // The fitted adapter wall begins at the very next row.
            // A matched collar stays cylindrical all the way to that row.
            if full_collar {
                run.weight = 1.;
            }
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
    #[serde(skip)]
    can_adapt: bool,
}

impl Seams {
    pub(super) fn load(path: &Path, art: &AssemblyArt) -> Option<Self> {
        let file = path.with_file_name("seams.toml");
        if !file.symlink_metadata().ok()?.is_file() {
            return None;
        }
        Self::parse(&read(&file, 64 << 10).ok()?, art)
    }

    fn parse(bytes: &[u8], art: &AssemblyArt) -> Option<Self> {
        let mut data: Self = toml::from_str(std::str::from_utf8(bytes).ok()?).ok()?;
        let vertices = &art.model.vertices;
        if data.version != 1 || art.center[0].hypot(art.center[2]) > 1e-5 * art.width {
            return None;
        }
        profile::validate(&data.lower.end(), &data.upper.end(), vertices.len()).ok()?;
        let unequal = data.lower.radius != data.upper.radius;
        for (rim, upper) in [(&mut data.lower, false), (&mut data.upper, true)] {
            // A closed nose or a recovery pack can have a single mating end.
            if rim.runs.is_empty() {
                continue;
            }
            if !unequal && (2. * rim.radius - art.width).abs() > 1e-5 * art.width {
                return None;
            }
            // A sidecar from a different mesh must not pull an interior
            // ring through the hull or reshape the opposite end.
            let mut at_face = false;
            let mut opposite = false;
            let mut shoulder = 0_f32;
            let mut outer = 0_f32;
            if unequal {
                // Validate the full-band transform as well as the free
                // profile before dispatching either one from a draw.
                rim.changes(vertices, upper, true, |_, _| {})?;
            }
            rim.changes(vertices, upper, false, |_, v| {
                let y = (v.pos[1] - art.center[1]) / art.size[1];
                let reach = if upper { y } else { -y };
                opposite |= reach < 0.;
                let depth = art.upper - v.pos[1];
                shoulder = shoulder.max(if upper { depth } else { art.size[1] - depth });
                outer = outer.max(v.pos[0].hypot(v.pos[2]));
                at_face |= reach > 0.49999
                    && (v.pos[0].hypot(v.pos[2]) - rim.radius).abs() <= 1e-5 * rim.radius;
            })?;
            if opposite || !at_face {
                return None;
            }
            if unequal {
                if (outer - rim.radius).abs() > 0.05 * rim.radius
                    || rim.radius * 2. > 1.05 * art.width
                {
                    return None;
                }
                rim.shoulder = shoulder;
            }
        }
        data.can_adapt = unequal
            && [data.upper.shoulder, data.lower.shoulder]
                .into_iter()
                .all(|s| (0.0001..0.25).contains(&(s / art.size[1])))
            && !vertices.iter().any(|v| {
                let [x, y, z] = v.pos;
                let depth = art.upper - y;
                depth >= data.upper.shoulder
                    && art.size[1] - depth >= data.lower.shoulder
                    && x.hypot(z) <= 1e-6 * art.width
            });
        Some(data)
    }

    /// The rolled bands end at the physical collar planes. Fit the wall
    /// in radius/depth space, including reversed tapers and a 1 cm wall
    /// between two 12 cm bands at minimum length.
    fn fit_adapter(&self, art: &AssemblyArt, shape: &Hardware, v: &mut Vertex) {
        let [x, y, z] = v.pos;
        let depth = (art.upper - y).clamp(0., art.size[1]);
        let bottom = art.size[1] - depth;
        let [_, [a, top], [b, base], _] = shape.adapter_shell();
        let band = if depth < self.upper.shoulder {
            Some((&self.upper, top, depth, true))
        } else if bottom < self.lower.shoulder {
            Some((&self.lower, base, bottom, false))
        } else {
            None
        };
        if let Some((rim, target, distance, upper)) = band {
            let scale = target / rim.radius;
            let axial = a / rim.shoulder;
            let end = distance * axial;
            v.pos = [
                x * scale,
                if upper { -end } else { end - shape.height },
                z * scale,
            ];
            v.normal[1] *= scale / axial;
        } else {
            let span = art.size[1] - self.lower.shoulder - self.upper.shoulder;
            let t = ((depth - self.upper.shoulder) / span).clamp(0., 1.);
            let r = top + (base - top) * t;
            let d = a + (b - a) * t;
            let length = x.hypot(z);
            let (u, w) = (x / length, z / length);
            v.pos = [u * r, -d, w * r];
            v.normal = [u, (base - top) / (b - a), w];
        }
    }
}

/// A borrowed source with a single physical slot and independent upper
/// and lower joins. One look ahead suffices for an axial column.
pub(crate) struct Exterior<'a> {
    art: &'a AssemblyArt,
    slot: u32,
    instance: Instance,
    fit: [Option<FaceFit>; 2],
    fold: PartCrush,
    collars: [Option<Collar>; 2],
    wear: u8,
}

impl Assets {
    /// Count the same exterior work even when another draw can address
    /// an existing span. A failed reservation leaves the budget untouched.
    pub(crate) fn reserve_exterior(&self, added: &mut [usize; 2], cost: [usize; 2]) -> bool {
        let next = [added[0] + cost[0], added[1] + cost[1]];
        if next[0] > MAX_ASSEMBLY_ART_VERTICES || next[1] > MAX_ASSEMBLY_ART_INDICES {
            return false;
        }
        *added = next;
        true
    }

    pub(crate) fn exterior(
        &self,
        path: &Path,
        slot: u32,
        instance: Instance,
        added: &mut [usize; 2],
    ) -> Option<Exterior<'_>> {
        let art = self.assembly_models.get(path)?;
        let extra = if instance.part.spec().hub_nm > 0. {
            super::super::ROVER_MOUNT_COST
        } else {
            [0; 2]
        };
        let cost = [
            art.model.vertices.len() + extra[0],
            art.model.indices.len() + extra[1],
        ];
        if instance.part.adapter() && !art.seams.as_ref().is_some_and(|s| s.can_adapt)
            || instance.part.radial_module() && art.size.iter().any(|x| *x < 1e-4)
            || !self.reserve_exterior(added, cost)
        {
            return None;
        }
        Some(Exterior {
            art,
            slot,
            instance,
            fit: [None; 2],
            fold: PartCrush::default(),
            collars: [None; 2],
            wear: 0,
        })
    }
}

impl Exterior<'_> {
    pub(crate) fn fit_damage(&mut self, parts: &[Instance], folds: &[PartCrush], wear: &[u8]) {
        let slot = self.slot as usize;
        self.fold = folds.get(slot).copied().unwrap_or_default();
        self.collars = Collar::pair(parts, folds, slot);
        self.wear = wear.get(slot).copied().unwrap_or(0);
    }

    fn rim(&self, upper: bool) -> bool {
        let Some(s) = &self.art.seams else {
            return false;
        };
        let rim = if upper { &s.upper } else { &s.lower };
        if rim.runs.is_empty() {
            return false;
        }
        let spec = self.instance.part.spec();
        if let Profile::Nose { .. } = spec.profile {
            let width = if upper {
                self.instance.hardware().top_width
            } else {
                spec.width
            };
            return (2. * rim.radius * spec.width / self.art.width - width).abs() < 1e-5;
        }
        self.instance.part.adapter() || s.lower.radius == s.upper.radius
    }

    /// These procedural skins already reach the socket radius. An authored
    /// skin requires a successful reservation for both sides of its join.
    pub(crate) fn join_procedural(&mut self, other: Instance, upper: bool) {
        if !(other.part.motor()
            || other.part.booster()
            || other.part.cone()
            || matches!(
                other.part,
                Part::StackSeparator
                    | Part::SwiftCockpit
                    | Part::WrenCabin
                    | Part::Tandem
                    | Part::Fairing
                    | Part::SparFuselage
                    | Part::Spine
            ))
            || crate::visual_art::assembly_model(other.part).is_some()
            || self.fold != PartCrush::default()
            || !self.rim(upper)
        {
            return;
        }
        self.fit[usize::from(!upper)] = FaceFit::between(self.instance, other, upper);
    }

    fn crumple(
        &self,
        hardware: &Hardware,
        drawn: &mut [Vertex],
        added: &mut [usize; 2],
    ) -> Option<Vec<Vertex>> {
        let Profile::Tank { banded } = hardware.profile else {
            return None;
        };
        if self.fold == PartCrush::default() {
            return None;
        }
        let model = &self.art.model;
        let h = hardware.height - self.fold.axial;
        let r = hardware.width * 0.5 - self.fold.radial();
        let bands = TankBands::new(banded, r, h, self.fold.axial);
        let wall =
            folded_art::Wall::new(&bands, r, self.fold, 2.399963 * self.instance.index as f32);
        let axial = h / hardware.height;
        let radial = r / (hardware.width * 0.5);
        let [ox, oz] = self.fold.inset;
        for v in &mut *drawn {
            let [x, y, z] = v.pos;
            v.pos = [ox + x * radial, y * axial, oz + z * radial];
            v.normal[1] *= radial / axial;
            v.normal = unit(v.normal);
        }
        // Charge extra facets to the same frame budget as the original
        // exterior. At the limit keep the fitted, textured source mesh.
        let limit = (MAX_ASSEMBLY_ART_VERTICES - added[0] + drawn.len())
            .min(MAX_ASSEMBLY_ART_INDICES - added[1] + model.indices.len());
        let Some(facets) = wall.facets(drawn, &model.indices, limit) else {
            for v in drawn {
                wall.bend(v);
            }
            return None;
        };
        added[0] = added[0] - drawn.len() + facets.len();
        added[1] = added[1] - model.indices.len() + facets.len();
        Some(facets)
    }

    pub(crate) fn append(
        self,
        next: Option<&mut Self>,
        vertices: &mut Vec<Vertex>,
        indices: &mut Vec<u32>,
        added: &mut [usize; 2],
    ) {
        let flush_lower = self.fit[1].is_some()
            || next.is_some_and(|below| {
                if below.slot != self.slot + 1
                    || self.fold != PartCrush::default()
                    || below.fold != PartCrush::default()
                    || !self.rim(false)
                    || !below.rim(true)
                {
                    return false;
                }
                // Keep the upper member fixed. Both draws use the same
                // decision, and the lower member fits to the upper circle.
                below.fit[0] = FaceFit::between(below.instance, self.instance, true);
                below.fit[0].is_some()
            });
        let art = self.art;
        let instance = self.instance;
        let model = &art.model;
        let base = vertices.len();
        vertices.extend_from_slice(&model.vertices);
        let drawn = &mut vertices[base..];

        if let Some(seams) = &art.seams {
            for (rim, active, upper) in [
                (&seams.upper, self.fit[0].is_some(), true),
                (&seams.lower, flush_lower, false),
            ] {
                if active {
                    // Validated against the very same immutable source at load.
                    rim.changes(&model.vertices, upper, instance.part.adapter(), |i, v| {
                        drawn[i] = v
                    })
                    .expect("validated rim");
                }
            }
        }
        // The arrays are authored lying face-up on XZ. Mount them with
        // their long side along the radial +Z and the cell face along +X.
        // A cyclic permutation preserves triangle winding.
        let hardware = instance.hardware();
        let (axes, origin, scale) = if hardware.hub_nm > 0. {
            // Wheel art rotates about +X. Seat its axle exactly one
            // tread radius inward from the suspension's contact plane.
            let dims = [hardware.width, hardware.height, hardware.height];
            let scale = std::array::from_fn(|i| dims[i] / art.size[i]);
            let mut origin = art.center;
            origin[1] += 0.5 * art.size[1];
            origin[2] -= 0.5 * (hardware.mount_depth - hardware.height) / scale[2];
            ([0, 1, 2], origin, scale)
        } else if matches!(hardware.profile, Profile::Module { radial: true }) {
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
        let adapter = art.seams.as_ref().filter(|_| instance.part.adapter());
        let soot = (u32::from(self.wear.min(100)) * 3 + 50) / 100;
        for v in drawn.iter_mut() {
            if let Some(cone) = adapter {
                cone.fit_adapter(art, &hardware, v);
            } else {
                v.pos = std::array::from_fn(|i| (v.pos[axes[i]] - origin[i]) * scale[i]);
                v.normal = std::array::from_fn(|i| v.normal[axes[i]] / scale[i]);
            }
            let length = v.normal.into_iter().map(|x| x * x).sum::<f32>().sqrt();
            v.normal = v.normal.map(|x| x / length);
            if v.part != 0 {
                v.part = TEXTURED | (model.layers[v.part as usize - 1] << 8) | (soot << 25);
            }
        }
        if let Some(facets) = self.crumple(&hardware, drawn, added) {
            vertices.truncate(base);
            vertices.extend(facets);
            indices.extend(base as u32..vertices.len() as u32);
        } else {
            indices.extend(model.indices.iter().map(|index| base as u32 + index));
        }
        let drawn = &mut vertices[base..];
        if matches!(hardware.profile, Profile::Tank { .. }) && hardware.tapered() {
            taper_tank(drawn, &hardware, self.fold);
        }
        Collar::fit(self.collars, drawn, hardware.height - self.fold.axial);
        let transform = instance.transform();
        let fits = self.fit.map(|end| end.filter(FaceFit::displaced));
        for vertex in drawn {
            let pos = transform.point(vertex.pos);
            let end = usize::from(vertex.pos[1] < -0.5 * hardware.height);
            if let Some((offset, normal)) = fits[end].and_then(|fit| fit.adjust(vertex)) {
                vertex.pos = add(pos, transform.direction(offset));
                vertex.normal = transform.direction(normal);
            } else {
                vertex.pos = pos;
                vertex.normal = transform.normal(vertex.normal);
            }
            vertex.slot = self.slot;
            vertex.logical = instance.index as u32;
            vertex.part |= u32::from(instance.floating) << 28;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use astral_explorers::craft::{Craft, Part};

    #[test]
    fn stock_flush_faces_agree_with_the_actual_joinable_rims() {
        // Assembly decisions should not depend on optional asset loading or
        // on how many other meshes used the draw budget in the current frame.
        // Check the authored ends against each intact stock skin in isolation.
        let mut assets = Assets::default();
        for &part in astral_explorers::craft::parts() {
            if !part.axial() || part.motor() || part.booster() {
                continue;
            }
            let mut craft = Craft::empty();
            craft.insert(part, 0).unwrap();
            let instance = craft.check().instances()[0];
            let path = crate::visual_art::assembly_model(part);
            assets.prepare_with_visuals(std::iter::empty(), path.into_iter());
            let skin = path.and_then(|p| assets.exterior(p, 0, instance, &mut [0; 2]));
            for upper in [true, false] {
                // The procedural cones have one circular socket at the wide end.
                let rim = if part.cone() {
                    let shape = instance.hardware();
                    let mut scratch = [[0.; 2]; 9];
                    let rings = shape.contour(&mut scratch);
                    rings[if upper { 0 } else { 8 }][1] == 0.5 * shape.width
                } else if matches!(
                    part,
                    Part::SparFuselage
                        | Part::SwiftCockpit
                        | Part::WrenCabin
                        | Part::Fairing
                        | Part::StackSeparator
                        | Part::Lattice
                        | Part::Spine
                        | Part::DrumCell
                        | Part::CellBank
                        | Part::GyroMini
                        | Part::GyroHeavy
                        | Part::Tandem
                        | Part::CupolaCab
                        | Part::ServiceBay
                        | Part::CargoBay
                ) {
                    // These procedural barrels and rings have two circular ends.
                    instance.hardware().top_width == instance.hardware().bottom_width
                } else if part == Part::HeatShield {
                    upper
                } else {
                    skin.as_ref().is_some_and(|s| s.rim(upper))
                };
                assert_eq!(
                    instance.flush_face(upper),
                    rim,
                    "{} upper={upper}",
                    part.spec().label
                );
            }
        }
    }

    #[test]
    fn crumpling_tank_at_art_budget_keeps_its_texture_and_shortened_profile() {
        let path = crate::visual_art::assembly_model(Part::SIC).unwrap();
        let mut assets = Assets::default();
        assets.prepare_with_visuals(std::iter::empty(), [path].into_iter());
        let model = &assets.assembly_models[path].model;
        let report = Craft::decode("KSP7 0 ~0191a").unwrap().check();
        let parts = report.instances();
        let mut spent = [MAX_ASSEMBLY_ART_VERTICES - model.vertices.len(), 0];
        let mut skin = assets.exterior(path, 0, parts[0], &mut spent).unwrap();
        let fold = PartCrush {
            axial: 3.,
            ..Default::default()
        };
        skin.fit_damage(parts, &[fold], &[0]);
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        skin.append(None, &mut vertices, &mut indices, &mut spent);
        assert_eq!(spent, [MAX_ASSEMBLY_ART_VERTICES, model.indices.len()]);
        assert_eq!(indices, model.indices);
        assert_eq!(vertices.len(), model.vertices.len());
        assert!(
            vertices
                .iter()
                .zip(&model.vertices)
                .all(|(v, source)| v.part & TEXTURED != 0 && v.color == source.color)
        );
        let height = vertices.iter().map(|v| -v.pos[1]).fold(0., f32::max);
        assert!((height - parts[0].height() + fold.axial).abs() < 1e-4);
    }

    #[test]
    fn every_stock_seam_fits_its_authored_mesh() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("content/art");
        let mut count = 0;
        for dir in [root.clone(), root.join("catalogue")] {
            for child in std::fs::read_dir(dir).unwrap() {
                let folder = child.unwrap().path();
                if !folder.join("seams.toml").is_file() {
                    continue;
                }
                let model = folder.join("model.aem");
                let mut assets = Assets::default();
                assets.prepare_with_visuals(std::iter::empty(), std::iter::once(model.as_path()));
                assert!(
                    assets.assembly_models[&model].seams.is_some(),
                    "{}",
                    model.display()
                );
                count += 1;
            }
        }
        assert_eq!(count, 29);
    }

    #[test]
    fn seam_sidecar_must_be_a_bounded_regular_toml_file() {
        use std::fs;
        let source = crate::visual_art::assembly_model(Part::SIC).unwrap();
        let mut assets = Assets::default();
        assets.prepare_with_visuals(std::iter::empty(), std::iter::once(source));
        let art = &assets.assembly_models[source];
        let dir = std::env::temp_dir().join(format!("astral-seam-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("model.aem");
        let file = dir.join("seams.toml");
        let mut bytes = fs::read(source.with_file_name("seams.toml")).unwrap();
        bytes.resize(64 << 10, b' ');
        fs::write(&file, &bytes).unwrap();
        assert!(Seams::load(&path, art).is_some());
        bytes.push(b' ');
        fs::write(&file, bytes).unwrap();
        assert!(Seams::load(&path, art).is_none());
        fs::remove_file(&file).unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(source.with_file_name("seams.toml"), &file).unwrap();
            assert!(Seams::load(&path, art).is_none());
        }
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn stale_or_missing_metadata_and_exhausted_art_budget_keep_the_free_bevel() {
        let source = crate::visual_art::assembly_model(Part::SIC).unwrap();
        let mut assets = Assets::default();
        assets.prepare_with_visuals(std::iter::empty(), std::iter::once(source));
        let art = &assets.assembly_models[source];
        let bytes = std::fs::read(source.with_file_name("seams.toml")).unwrap();
        assert!(Seams::parse(&bytes, art).is_some());
        assert!(Seams::load(Path::new("missing/model.aem"), art).is_none());
        let text = std::str::from_utf8(&bytes).unwrap();
        for (before, after) in [
            ("version = 1", "version = 2"),
            ("version = 1", "version = true"),
            ("version = 1", "version = 1\nversion = 1"),
            ("version = 1", "version = 1\nextra = 0"),
            ("[lower]", "[lower]\nshoulder = 1.0"),
            ("[upper]", "[unused]"),
            ("radius = 5.03000020980835", "radius = nan"),
            ("radius = 5.03000020980835", "radius = 1.0"),
            ("count = 147", "count = 4294967295"),
            ("count = 147", "count = 0"),
            ("count = 147", "count = 147.0"),
            ("count = 147", "count = 147, unknown = 0"),
            ("weight = 1.0", "weight = -0.1"),
            ("weight = 1.0", "weight = inf"),
            ("first = 295", "first = 0"),
            ("first = 147", "first = 146"),
            ("first = 0", "first = -1"),
            ("normal = \"cap\"", "normal = \"unsupported\""),
        ] {
            let malformed = text.replace(before, after);
            assert_ne!(text, malformed);
            assert!(Seams::parse(malformed.as_bytes(), art).is_none(), "{after}");
        }
        assert!(Seams::parse(b"\xff", art).is_none());
        assert!(Seams::parse(&bytes[..bytes.len() - 2], art).is_none());

        let report = Craft::decode("KSP7 0 ~0191a~0191a").unwrap().check();
        let entries = report.instances();
        let mut spent = [MAX_ASSEMBLY_ART_VERTICES - art.model.vertices.len(), 0];
        let first = assets.exterior(source, 0, entries[0], &mut spent).unwrap();
        let mut second = assets.exterior(source, 1, entries[1], &mut spent);
        assert!(second.is_none());
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        first.append(second.as_mut(), &mut vertices, &mut indices, &mut spent);
        assert_eq!(indices, art.model.indices);
        let bottom = vertices
            .iter()
            .filter(|v| (v.pos[1] + entries[0].height()).abs() < 1e-4)
            .map(|v| v.pos[0].hypot(v.pos[2]))
            .fold(0., f32::max);
        assert!((bottom - 0.46 * entries[0].width()).abs() < 1e-4);
    }
}
