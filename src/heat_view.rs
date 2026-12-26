//! Sparse temperature fields for incandescent hardware. A field follows
//! the last animated pose in its draw, so mesh slots and picking stay fixed.
use super::{Instance, PartCrush, Vec3, flight, vector};
use astral_explorers::render::MemberPose;

pub(super) fn append(
    poses: &mut Vec<MemberPose>,
    start: usize,
    instances: &[Instance],
    crush: &[PartCrush],
    read: impl Fn(usize) -> Option<flight::PartHeat>,
) {
    if start == poses.len() {
        return;
    }
    let mut fields = 0;
    for (i, &part) in instances.iter().enumerate() {
        let tag = &mut poses[start + 1 + i][7];
        if *tag % 0.5 == 0. {
            continue;
        }
        let heat = read(i).expect("hot member without thermal state");
        if heat.kelvin - heat.coldest_kelvin() < 0.5 {
            continue;
        }
        fields += 1;
        *tag = (2 * fields) as f32 + (*tag * 2.).floor() * 0.5;
        let fold = crush.get(i).copied().unwrap_or_default();
        poses.extend(material_axes(part, fold));
        poses.push(heat.zones().map(|t| t.min(12_600.) as f32));
    }
}

/// Pack an inverse rest transform. Project the undeformed vertex relative
/// to the remaining section's centre before applying any animated poses.
fn material_axes(part: Instance, fold: PartCrush) -> [MemberPose; 2] {
    use flight::ShellSection;
    let mount = part.transform();
    let height = part.height() - fold.axial;
    let removed = fold.removed_length(part.hardware()) as f32;
    let length = (height - removed).max(1e-5);
    let cut = if fold.section == ShellSection::Aft {
        removed
    } else {
        0.
    };
    let [cx, cy, cz] = mount.point([fold.inset[0], -cut - 0.5 * length, fold.inset[1]]);
    let [xx, xy, xz] = mount.direction([part.width().recip(), 0., 0.]);
    let [yx, yy, yz] = mount.direction([0., length.recip(), 0.]);
    let [zx, zy, zz] = mount.direction([0., 0., part.wall_depth().recip()]);
    let (sweep, taper) = part.wing.map_or((0., 1.), |wing| {
        (
            (wing.sweep_offset() / wing.root()) as f32,
            (wing.tip() / wing.root()) as f32,
        )
    });
    [
        [cx, cy, cz, sweep, xx, xy, xz, taper],
        [yx, yy, yz, 0., zx, zy, zz, 0.],
    ]
}

/// Keep one halo per member. Weight its centre and intensity by the
/// square of the visible temperature excess, including cold quadrants
/// in the average so a single bright corner cannot light the whole hull.
pub(super) fn glow(part: Instance, poses: &[MemberPose], tag: f32) -> Option<(Vec3, Vec3, f32)> {
    let field = (tag as usize) >> 1;
    if field == 0 {
        let heat = (tag % 0.5) * 32768.;
        if heat < 100. {
            return None;
        }
        let mount = part.transform();
        return Some((
            vector(mount.center()),
            vector(mount.direction([0., 0.5 * part.height(), 0.])),
            heat,
        ));
    }
    let at = 1 + poses[0][7] as usize + 3 * (field - 1);
    let [
        [cx, cy, cz, sweep, xx, xy, xz, taper],
        [yx, yy, yz, _, zx, zy, zz, _],
    ] = [poses[at], poses[at + 1]];
    let weights = poses[at + 2].map(|t| (t - 800.).max(0.).powi(2));
    let total = weights.iter().sum::<f32>();
    let heat = (total * 0.125).sqrt();
    if heat < 100. {
        return None;
    }
    let offset = |bit| {
        weights
            .iter()
            .enumerate()
            .map(|(i, &w)| if i & bit != 0 { w } else { -w })
            .sum::<f32>()
            * 0.25
            / total
    };
    let axis = |v| {
        let d = vector(v);
        d * d.dot(d).recip()
    };
    let [x, y, z] = [[xx, xy, xz], [yx, yy, yz], [zx, zy, zz]].map(axis);
    let [a, b, c] = [1usize, 2, 4].map(offset);
    let span = c + 0.5;
    let chord = 1. + (taper - 1.) * span;
    let center = vector([cx, cy, cz])
        + x * f64::from(a * chord.min(1.))
        + y * f64::from(b * chord - span * sweep)
        + z * f64::from(c);
    Some((center, y * f64::from((0.5 - b.abs()) * chord), heat))
}

#[cfg(test)]
mod tests {
    use super::*;
    use astral_explorers::craft::Craft;

    #[test]
    fn swept_wing_glow_tracks_the_hot_cell_on_each_mirrored_panel() {
        let report = Craft::decode(include_str!("../examples/aileron-jet.craft"))
            .unwrap()
            .check();
        let mut checked = 0;
        for &part in report.instances() {
            let Some(mut wing) = part.wing else { continue };
            wing.sweep_deg = 28;
            let part = Instance {
                wing: Some(wing),
                ..part
            };
            let mut block = vec![[0.; 8]; 3];
            block[0][7] = 2.; // Physical wing followed by a hinged aileron.
            block.extend(material_axes(part, PartCrush::default()));
            block.push([288.; 8]);
            for i in 0..8 {
                block[5] = [288.; 8];
                block[5][i] = 1800.;
                let (center, _, brightness) = glow(part, &block, 2.).unwrap();
                let sign = |bit: usize| if i & bit == 0 { -0.25 } else { 0.25 };
                let t = 0.5 + sign(4);
                let chord = wing.root() + t * (wing.tip() - wing.root());
                let local = [
                    sign(1) * wing.width() * (chord / wing.root()).min(1.),
                    sign(2) * chord - 0.5 * wing.root() - t * wing.sweep_offset(),
                    sign(4) * wing.span(),
                ];
                let expected = vector(part.transform().point(local.map(|v| v as f32)));
                assert!((center - expected).len() < 2e-6);
                assert!((brightness - 1000. / 8_f32.sqrt()).abs() < 1e-4);
            }
            checked += 1;
        }
        assert!(checked >= 2);
    }

    #[test]
    fn torn_shells_map_temperatures_to_their_remaining_material() {
        use flight::ShellSection;
        let tank = Craft::decode("KSP7 0 Ba").unwrap().check().instances()[0];
        let length = tank.height() - 0.2;
        for (section, fraction) in [(ShellSection::Fore, 0.25), (ShellSection::Aft, 0.75)] {
            let fold = PartCrush {
                section,
                axial: 0.2,
                inset: [0.1, -0.05],
                ..PartCrush::default()
            };
            let [[x, y, z, ..], [a, b, c, ..]] = material_axes(tank, fold);
            let expected = tank.transform().point([0.1, -fraction * length, -0.05]);
            assert!((vector([x, y, z]) - vector(expected)).len() < 1e-6);
            assert!((vector([a, b, c]).len() * f64::from(length) - 2.).abs() < 1e-6);
        }
    }
}
