//! Fixed and folding aircraft gear. The pivot stations, wheel centers and ground
//! envelope come from the same loaded dimensions as the contact solver.
use super::*;

impl Builder<'_> {
    pub(super) fn undercarriage(&mut self, spec: &Spec, folding: bool) {
        let gear = spec.wheels();
        let r = gear.radius;
        let d = 0.5 * spec.height;
        let half = 0.5 * spec.mount_depth;
        let hub = half - r;
        let strut = gear.strut_half(spec.width);
        let leg = half + hub;
        let mount = leg * 0.08;
        let fork =
            !gear.twin && spec.undercarriage.is_some() && gear.tread < spec.width && leg > 1.3 * r;
        let stop = if fork { hub - 1.12 * r } else { hub };
        let boot = if folding {
            -astral_explorers::flight::gear::WheelLink::new(spec).offset() as f32
        } else {
            -half + mount
        };
        let collar = boot + 0.62 * (stop - boot);

        if folding {
            // The circular trunnion stays seated as the cylinder swings.
            let x = 0.45 * spec.width;
            self.tube([-x, -d, boot], [x, -d, boot], strut, IRON);
            let cap = 0.10 * strut;
            for side in [-x, x] {
                self.box_at([side, -d, boot], [cap, 1.36 * strut, 1.36 * strut], STEEL);
            }
        } else {
            self.block(
                0.,
                d,
                -half + mount * 0.5,
                [spec.width, 0.5 * spec.height, mount],
                IRON,
            );
        }
        self.tube([0., -d, boot], [0., -d, collar], strut, PANEL);
        self.tube([0., -d, collar], [0., -d, stop], 0.62 * strut, STEEL);
        for (z, color) in [(boot + 0.1 * (collar - boot), IRON), (collar, INK)] {
            self.tube(
                [0., -d, z - 0.23 * strut],
                [0., -d, z + 0.23 * strut],
                strut * 1.11,
                color,
            );
        }
        // Torque links connect the two tubes behind the oleo.
        let knee = [0., -d - 1.96 * strut, collar + (stop - collar) * 0.27];
        if folding {
            // Knuckle and paired arms on the trailing side of the oleo.
            let [_, y, z] = knee;
            self.tube(
                [-0.44 * strut, y, z],
                [0.44 * strut, y, z],
                strut * 0.29,
                STEEL,
            );
        }
        for z in [collar - strut, stop - 0.33 * strut] {
            self.tube([0., -d - 0.5 * strut, z], knee, strut * 0.22, IRON);
        }
        if fork {
            let x = 0.25 * (gear.tread + spec.width);
            let rail = 0.21 * (spec.width - gear.tread);
            self.block(
                0.,
                d,
                stop,
                [2. * (x + rail), 2. * strut, 0.53 * strut],
                STEEL,
            );
            for side in [x, -x] {
                self.tube([side, -d, stop], [side, -d, hub], rail, STEEL);
                self.tube(
                    [side, -d, hub],
                    [side, -d - 0.69 * r, stop],
                    rail * 0.74,
                    IRON,
                );
                self.tube(
                    [side, -d, stop],
                    [side, -d - 0.69 * r, stop],
                    rail * 0.74,
                    IRON,
                );
            }
        }
        if fork || gear.twin {
            let x = 0.48 * spec.width;
            self.tube([-x, -d, hub], [x, -d, hub], 0.104 * r, IRON);
        }
        self.sides = 28;
        for x in gear.centers(spec.width) {
            self.tyre([x, -d, hub], r, gear.tread);
        }
    }

    fn tyre(&mut self, center: V, radius: f32, width: f32) {
        let first = self.out.vertices.len();
        let profile = [
            (-0.5, 0., PANEL),
            (-0.5, 0.13, IRON),
            (-0.41, 0.18, STEEL),
            (-0.39, 0.34, HULL),
            (-0.46, 0.40, PANEL),
            (-0.46, 0.47, BLACK),
            (-0.5, 0.68, 0x242831ff),
            (-0.47, 0.83, INK),
            (-0.39, 0.96, BLACK),
            (-0.31, 1., 0x25272cff),
            (-0.15, 1., BLACK),
            (-0.12, 0.974, BLACK),
            (-0.09, 1., 0x25272cff),
            (0.09, 1., BLACK),
            (0.12, 0.974, BLACK),
            (0.15, 1., 0x25272cff),
            (0.31, 1., BLACK),
            (0.39, 0.96, INK),
            (0.47, 0.83, 0x242831ff),
            (0.5, 0.68, BLACK),
            (0.46, 0.47, PANEL),
            (0.46, 0.40, HULL),
            (0.39, 0.34, STEEL),
            (0.41, 0.18, IRON),
            (0.5, 0.13, PANEL),
            (0.5, 0., 0),
        ];
        self.lathe(&profile.map(|(x, r, shade)| (x * width, r * radius, shade)));
        // The lathe axis points down local Y. Turn it onto the axle.
        for v in &mut self.out.vertices[first..] {
            let rotate = |[x, y, z]: V| [-y, x, z];
            v.pos = add(center, rotate(v.pos));
            v.normal = rotate(v.normal);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folding_wheel_damage_removes_the_moving_assembly_only() {
        use astral_explorers::craft::Craft;
        for part in [
            Part::SwiftGear,
            Part::CondorGear,
            Part::CaravanGear,
            Part::Dash8Gear,
        ] {
            let mut craft = Craft::empty();
            craft.insert(Part::Tank, 0).unwrap();
            craft.attach(part, 0, 90, 0, 1).unwrap();
            let report = craft.check();
            let mut mesh = Mesh::default();
            for wear in [0, 50, 100] {
                build_flight(&mut mesh, report.instances(), &[0, wear], &[], None);
                let visible = mesh.vertices.iter().any(|v| v.slot == 1);
                assert_eq!(visible, wear < 100 || !part.retractable_wheel());
                assert!(mesh.vertices.iter().any(|v| v.slot == 0));
            }
        }
    }

    #[test]
    fn sidewalls_close_at_the_axle_and_treads_reach_the_ground() {
        for part in [Part::CaravanGear, Part::Dash8Gear] {
            let spec = part.spec();
            let gear = spec.wheels();
            let mut mesh = Mesh::default();
            Builder {
                out: &mut mesh,
                origin: [0.; 3],
                part: 23,
                sides: 28,
            }
            .undercarriage(spec, false);
            for v in &mesh.vertices {
                assert!(v.pos[0].abs() <= 0.5 * spec.width + 1e-6);
                assert!((-spec.height..=0.).contains(&v.pos[1]));
                assert!(v.pos[2].abs() <= 0.5 * spec.mount_depth + 1e-6);
                assert!(v.normal.iter().all(|x| x.is_finite()));
                assert_eq!(v.part, 23);
            }
            for center in gear.centers(spec.width) {
                let hub = 0.5 * spec.mount_depth - gear.radius;
                for side in [-0.5, 0.5] {
                    let x = center + side * gear.tread;
                    assert!(mesh.indices.iter().any(|&i| {
                        let v = mesh.vertices[i as usize];
                        v.pos == [x, -0.5 * spec.height, hub] && v.normal[0] * side > 0.
                    }));
                }
                assert!(mesh.vertices.iter().any(|v| {
                    (v.pos[0] - center).abs() < 0.5 * gear.tread
                        && (v.pos[2] - 0.5 * spec.mount_depth).abs() < 1e-6
                }));
            }
        }
    }
}
