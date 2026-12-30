//! Part geometry is authored Y-up with the top socket at the origin. The
//! incoming socket is fixed under rotation. Offsets are expressed in the
//! mount frame so both edits follow each symmetry copy.
use super::{Craft, Instance, Part, assembly::Location};

type V = [f32; 3];
const UNIT: [V; 3] = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Pose {
    /// Centimetres along the attachment's X, Y and Z axes.
    pub offset: [i16; 3],
    /// Degrees about X, then Y, then Z, before the attachment yaw.
    pub rotation: [i16; 3],
}

impl Pose {
    /// Orthonormal columns of the rotation in attachment coordinates,
    /// before any mesh-specific axis convention.
    pub fn axes(self) -> [V; 3] {
        let [(sx, cx), (sy, cy), (sz, cz)] =
            self.rotation.map(|d| f32::from(d).to_radians().sin_cos());
        UNIT.map(|[x, y, z]| {
            let [x, y, z] = yaw([x, cx * y - sx * z, sx * y + cx * z], (sy, cy));
            [cz * x - sz * y, sz * x + cz * y, z]
        })
    }

    // Reflect a right-handed part frame by conjugating its transform with
    // diag(-1,1,1): polar X offsets and axial Y/Z rotations change sign.
    pub fn for_copy(mut self, reflected: bool) -> Self {
        if reflected {
            self.offset[0] = -self.offset[0];
            self.rotation[1] = -self.rotation[1];
            self.rotation[2] = -self.rotation[2];
        }
        self
    }

    pub fn valid(self) -> bool {
        self.offset.iter().all(|v| (-1000..=1000).contains(v))
            && self.rotation.iter().all(|v| (-180..=180).contains(v))
    }
}

impl Craft {
    /// Editor pivot in vehicle coordinates for the chosen physical copy.
    /// A free root has no incoming joint. Parked wall mounts retain theirs.
    pub fn attachment_point(&self, part: Instance) -> V {
        use std::cmp::Ordering::*;
        let side = match self.locate(part.index) {
            Some(Location::Center(i)) => i.cmp(&self.root),
            Some(Location::Side(b, i)) => i.cmp(&self.rings[b].anchor),
            Some(Location::Rail(_)) => Equal,
            None if self.is_mount(part.index) => Equal,
            None => return part.center(),
        };
        match side {
            Less => part.point([0., -part.height(), 0.]),
            Greater => part.point([0.; 3]),
            Equal if part.index == self.root => part.center(),
            Equal => part.wall_seat(),
        }
    }

    pub fn pose(&self, index: usize) -> Option<Pose> {
        if self.is_floating(index) {
            return self.floating_pose(index);
        }
        Some(match self.locate(index)? {
            Location::Center(i) => self.stack[i].pose,
            Location::Rail(b) => self.rings[b].rail_pose,
            Location::Side(b, i) => self.rings[b].stack[i].pose,
        })
    }

    pub fn tilt(&mut self, index: usize, tilt: [i16; 3]) -> Result<(), &'static str> {
        if tilt == [0; 3] {
            return Ok(());
        }
        let mut pose = self.pose(index).ok_or("Missing part")?;
        for (angle, delta) in pose.rotation.iter_mut().zip(tilt) {
            *angle = ((i32::from(*angle) + i32::from(delta) + 180).rem_euclid(360) - 180) as i16;
        }
        self.set_pose(index, pose)
    }

    pub fn set_pose(&mut self, index: usize, pose: Pose) -> Result<(), &'static str> {
        if !pose.valid() {
            return Err("Part transform out of range");
        }
        if self.is_floating(index) {
            return self.set_floating_pose(index, pose);
        }
        let old = self.install_pose(index, pose)?;
        // The transform tool allows deliberate overlap of static skins.
        // A propeller still has to turn through a full revolution.
        if std::iter::once(&self.stack)
            .chain(self.rings.iter().map(|r| &r.stack))
            .any(|column| column.first().is_some_and(|p| p.part.tractor()))
            && let Err(err) = super::clearance::rotor::check(&self.layout())
        {
            self.install_pose(index, old)?;
            return Err(err);
        }
        self.refit_links();
        Ok(())
    }

    // Decode restores all poses before checking the assembled geometry.
    pub(super) fn install_pose(&mut self, index: usize, pose: Pose) -> Result<Pose, &'static str> {
        let slot = match self.locate(index).ok_or("Missing part")? {
            Location::Center(i) => &mut self.stack[i].pose,
            Location::Rail(b) => &mut self.rings[b].rail_pose,
            Location::Side(b, i) => &mut self.rings[b].stack[i].pose,
        };
        Ok(std::mem::replace(slot, pose))
    }
}

/// The attachment's axes and the inherited shift from its nominal socket.
/// Relative shifts let a whole assembly move without rebaking its mounts.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Mount {
    axes: [V; 3],
    shift: V,
}

impl Mount {
    pub(super) fn radial(angle: (f32, f32)) -> Self {
        Self {
            axes: UNIT.map(|v| yaw(v, angle)),
            shift: [0.; 3],
        }
    }
}

fn rotate(axes: [V; 3], [x, y, z]: V) -> V {
    std::array::from_fn(|i| axes[0][i] * x + axes[1][i] * y + axes[2][i] * z)
}

/// Part-to-vehicle transform, baked once per instance for mesh generation.
#[derive(Clone, Copy)]
pub struct PartTransform {
    axes: [V; 3],
    top: V,
    center: V,
    skew: [f32; 2],
    height: f32,
}

impl PartTransform {
    pub fn direction(self, v: V) -> V {
        rotate(self.axes, v)
    }

    /// A skew moves the section center linearly between the two sockets
    /// without tilting the end faces. Beyond either socket descendants
    /// follow a rigid extension of that end, never the extrapolated slope.
    pub fn point(self, mut local: V) -> V {
        if self.skew != [0.; 2] {
            let t = (-local[1] / self.height).clamp(0., 1.) - 0.5;
            local[0] += self.skew[0] * t;
            local[2] += self.skew[1] * t;
        }
        let d = self.direction(local);
        std::array::from_fn(|i| self.top[i] + d[i])
    }

    pub fn normal(self, mut n: V) -> V {
        if self.skew != [0.; 2] {
            n[1] += (n[0] * self.skew[0] + n[2] * self.skew[1]) / self.height;
            let len = n[0].hypot(n[1]).hypot(n[2]);
            if len > 0. {
                n = n.map(|x| x / len);
            }
        }
        self.direction(n)
    }

    pub fn center(self) -> V {
        self.center
    }
}

fn yaw([x, y, z]: V, (s, c): (f32, f32)) -> V {
    [c * x + s * z, y, c * z - s * x]
}

/// Propagate each pose away from the root or wall attachment in both directions.
pub(super) fn mount_column(parts: &mut [Instance], anchor: usize) {
    let mut from = parts[anchor];
    for child in parts[..anchor].iter_mut().rev() {
        child.follow(from);
        child.pivot_at([0., -0.5 * child.height(), 0.]);
        from = *child;
    }
    from = parts[anchor];
    for child in &mut parts[anchor + 1..] {
        child.follow(from);
        child.pivot_at([0., 0.5 * child.height(), 0.]);
        from = *child;
    }
}

impl Instance {
    /// Equality of assembly geometry inputs, including signed zero in the
    /// floating attachment coordinates. Ordinary Instance equality is
    /// intentionally left unchanged for simulation and editor state.
    pub fn same_assembly_geometry(self, other: Self) -> bool {
        let bits = |v: Self| [v.x, v.z, v.depth, v.angle].map(f32::to_bits);
        let mount_bits = |m: Mount| {
            (
                m.axes.map(|a| a.map(f32::to_bits)),
                m.shift.map(f32::to_bits),
            )
        };
        self == other
            && bits(self) == bits(other)
            && self.mount.map(mount_bits) == other.mount.map(mount_bits)
    }

    // Shift the geometry by the difference between the neutral and turned
    // socket vectors. This leaves the complete offset range available for
    // translation and keeps the pivot exact even on long stages.
    fn pivot_at(&mut self, arm: V) {
        let skew = self.skew();
        if self.pose.rotation == [0; 3] && skew == [0.; 2] {
            return;
        }
        let original = self.mount_direction(arm);
        let mut local = self.mesh_arm(arm);
        if skew != [0.; 2] {
            let t = local[1] / self.height();
            local[0] -= t * skew[0];
            local[2] -= t * skew[1];
        }
        let turned = self.direction(local);
        let mount = self
            .mount
            .get_or_insert_with(|| Mount::radial(self.angle.sin_cos()));
        for i in 0..3 {
            mount.shift[i] += original[i] - turned[i];
        }
    }

    // Jet hardware is authored with +Y pointing into the mount.
    fn mesh_arm(self, [x, y, z]: V) -> V {
        if self.part.jet() {
            [x, -z, y]
        } else {
            [x, y, z]
        }
    }

    fn top_mount(self) -> bool {
        (self.part.motor() && !self.part.tractor()) || self.part == Part::TailSpike
    }

    fn wall_arm(self) -> V {
        if !self.part.surface() {
            return [
                0.,
                if self.top_mount() { 0.5 } else { -0.5 } * self.height(),
                0.,
            ];
        }
        [0., 0., -0.5 * self.wall_depth()]
    }

    pub(super) fn pivot_at_wall(&mut self) {
        self.pivot_at(self.wall_arm());
    }

    /// Position of the surface mount on this physical copy, in vehicle coordinates.
    pub fn wall_seat(self) -> V {
        let t = self.transform();
        let d = t.direction(self.mesh_arm(self.wall_arm()));
        std::array::from_fn(|i| t.center[i] + d[i])
    }

    pub(super) fn follow_socket(&mut self, point: V, [x, y, z]: [V; 3]) {
        // Axial equipment seats by its base (a motor by its thrust plate).
        // Wall equipment uses its back face, including the wing root.
        let axes = if self.part.surface() {
            [x, y, z]
        } else if self.top_mount() {
            [x, z.map(|v| -v), y]
        } else {
            [x, z, y.map(|v| -v)]
        };
        let arm = rotate(axes, self.wall_arm());
        let center = [self.x, -self.depth - self.height() * 0.5, self.z];
        self.mount = Some(Mount {
            axes,
            shift: std::array::from_fn(|i| point[i] - arm[i] - center[i]),
        });
    }

    /// Roll the mount onto the tangent plane about its back face. The nominal
    /// layout stays in socket coordinates for clearance and descendant offsets.
    pub(super) fn follow_wall(&mut self, parent: Instance, wall: super::catalog::Wall, angle: f32) {
        let skew = parent.skew();
        if wall.slope == 0. && skew == [0.; 2] {
            self.follow(parent);
            return;
        }
        let shape = parent.transform();
        let (s, c) = (angle - parent.angle).sin_cos();
        let mut tangent = wall;
        tangent.slope += (s * skew[0] + c * skew[1]) / parent.height();
        let frame = tangent.axes(s, c).map(|axis| shape.direction(axis));
        let socket = shape.point(wall.point(s, c));
        let gap = if self.part.rail() {
            0.
        } else {
            wall.clearance(parent.width())
        };
        let half = 0.5 * self.wall_depth() + gap;
        let center = [self.x, -self.depth - 0.5 * self.height(), self.z];
        let turn = (self.angle - angle).sin_cos();
        self.mount = Some(Mount {
            axes: UNIT.map(|axis| rotate(frame, yaw(axis, turn))),
            shift: std::array::from_fn(|i| socket[i] + half * frame[2][i] - center[i]),
        });
    }

    /// Keep the existing relative joint when the parent is edited.
    pub(super) fn follow(&mut self, parent: Instance) {
        if parent.mount.is_none() && parent.pose == Pose::default() && parent.skew() == [0.; 2] {
            return;
        }
        let shape = parent.transform();
        // Measure inherited motion at the nominal center before the child turns.
        let center_depth = self.depth + self.height() * 0.5;
        let local = yaw(
            [
                self.x - parent.x,
                parent.depth - center_depth,
                self.z - parent.z,
            ],
            (-parent.angle).sin_cos(),
        );
        let [x, y, z] = shape.point(local);
        let relative = (self.angle - parent.angle).sin_cos();
        self.mount = Some(Mount {
            axes: UNIT.map(|v| shape.direction(yaw(v, relative))),
            shift: [x - self.x, y + center_depth, z - self.z],
        });
    }

    /// Recover a nominal wall socket from a physical copy. Flight stages
    /// and broken assemblies can renumber slots, so check both the original
    /// mount and the transformed seat before attaching any draw fittings.
    pub fn jet_seat(self, jet: Instance) -> Option<V> {
        if !jet.part.jet()
            || !self.part.radial_host()
            || self.column == jet.column
            || self.floating
            || jet.floating
            || jet.pose.offset != [0; 3]
        {
            return None;
        }
        let depth = jet.depth + 0.5 * jet.height() - self.depth;
        let cm = ((depth - self.height() * 0.5) * 100.).round() as i16;
        let station = self.height() * 0.5 + f32::from(cm) * 0.01;
        if station <= 0. || station >= self.height() || (station - depth).abs() > 0.002 {
            return None;
        }
        let spec = self.hardware();
        let wall = spec.wall_at(cm);
        let x = jet.x - self.x;
        let z = jet.z - self.z;
        let reach = x.hypot(z);
        let half = 0.5 * jet.height();
        let gap = wall.clearance(spec.width);
        if reach == 0. || (reach - wall.radius - gap - half).abs() > 0.002 {
            return None;
        }
        let [s, _, c] = yaw([x / reach, 0., z / reach], (-self.angle).sin_cos());
        let seat = self.point(wall.point(s, c));
        let outward = self.transform().normal(wall.axes(s, c)[2]);
        let socket = jet.wall_seat();
        (0..3)
            .all(|i| (seat[i] + outward[i] * gap - socket[i]).abs() < 0.002)
            .then_some(seat)
    }

    pub fn mount_direction(self, v: V) -> V {
        match self.mount {
            Some(m) => rotate(m.axes, v),
            None => yaw(v, self.angle.sin_cos()),
        }
    }

    /// Convert a vehicle-space drag to metres along the offset tool's axes.
    pub fn local_offset(self, [x, y, z]: V) -> V {
        match self.mount {
            Some(m) => m.axes.map(|[a, b, c]| a * x + b * y + c * z),
            None => yaw([x, y, z], (-self.angle).sin_cos()),
        }
    }

    pub fn skew(self) -> [f32; 2] {
        self.tank.map_or([0.; 2], |t| t.skew())
    }

    pub fn transform(self) -> PartTransform {
        let mount = self
            .mount
            .unwrap_or_else(|| Mount::radial(self.angle.sin_cos()));
        let axes = self.pose.axes().map(|axis| rotate(mount.axes, axis));
        // A wall jet exhausts along the socket's outward normal. Its
        // thrust is -Z before the ordinary offset/rotate tools. Snap
        // cardinal axes lost to f32 angle conversion so the allocator
        // does not see a fictitious lever arm on a radial nozzle.
        let axes = if self.part.jet() {
            let [x, y, z] = axes;
            [x, z.map(|v| -v), y].map(|axis| axis.map(|v| if v.abs() < 6e-7 { 0. } else { v }))
        } else {
            axes
        };
        let moved = rotate(mount.axes, self.pose.offset.map(|cm| f32::from(cm) * 0.01));
        let [dx, dy, dz] = std::array::from_fn(|i| mount.shift[i] + moved[i]);
        let half = self.height() * 0.5;
        let center = [self.x + dx, -self.depth + dy - half, self.z + dz];
        let top = [
            center[0] + axes[1][0] * half,
            -self.depth + dy + (axes[1][1] - 1.) * half,
            center[2] + axes[1][2] * half,
        ];
        PartTransform {
            axes,
            top,
            center,
            skew: self.skew(),
            height: self.height(),
        }
    }

    pub fn point(self, local: V) -> V {
        self.transform().point(local)
    }

    pub fn direction(self, local: V) -> V {
        self.transform().direction(local)
    }

    pub fn center(self) -> V {
        self.transform().center()
    }

    /// Upper and lower limits of the transformed hull, positive toward the
    /// tail. Use the projected cylinder, or a box for the radial decoupler.
    pub fn depth_bounds(self) -> (f32, f32) {
        let spec = self.hardware();
        if let Some(wing) = self.wing {
            let t = self.transform();
            let [x, y, z] = t.axes.map(|axis| axis[1]);
            let mid = -t.center[1];
            let half_span = 0.5 * z * self.wall_depth();
            let root = mid + half_span;
            let tip = mid - half_span + y * wing.sweep_offset() as f32;
            let root_half = y.abs() * self.height() * 0.5;
            let tip_half = y.abs() * wing.tip() as f32 * 0.5;
            let skin = x.abs() * self.width() * 0.5;
            return (
                (root - root_half).min(tip - tip_half) - skin,
                (root + root_half).max(tip + tip_half) + skin,
            );
        }
        if !self.part.jet()
            && self.mount.is_none()
            && self.pose.rotation[0] == 0
            && self.pose.rotation[2] == 0
        {
            let top = self.depth - f32::from(self.pose.offset[1]) * 0.01;
            return (top, top + spec.height);
        }
        let transform = self.transform();
        let [x, y, z] = transform.axes.map(|axis| axis[1].abs());
        let diameter = if self.part.wall_box() {
            x * spec.width + z * spec.mount_depth
        } else {
            x.hypot(z) * spec.width
        };
        let mut span = y * spec.height;
        if self.skew() != [0.; 2] {
            let [dx, dz] = self.skew();
            span = transform.direction([dx, -spec.height, dz])[1].abs();
        }
        let half = 0.5 * (span + diameter);
        let d = -transform.center[1];
        (d - half, d + half)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft::Part;
    use crate::craft::RAIL_DEPTH;

    fn near(a: V, b: V) {
        assert!(
            a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-5),
            "{a:?} vs {b:?}"
        );
    }

    #[test]
    fn skewed_fuselage_seats_the_engine_and_survives_launch_and_reload() {
        let mut craft = Craft::decode("KSP7 0 AaBa~031DaDa").unwrap();
        let mut cfg = craft.config(2).unwrap();
        let mut shape = cfg.tank_shape(Part::Spine).unwrap();
        let dry = cfg.hardware(Part::Spine).dry;
        let volume = shape.volume();
        shape.skew_cm = [80, -45];
        cfg.tank = Some(shape);
        craft.set_config(2, cfg).unwrap();
        assert_eq!(volume, shape.volume());
        assert!(cfg.hardware(Part::Spine).dry > dry);
        let report = craft.check();
        let parts = report.instances();
        let inlet = parts[1].point([0., -parts[1].height(), 0.]);
        let outlet = parts[3].point([0.; 3]);
        near(inlet, parts[2].point([0.; 3]));
        near(outlet, parts[2].point([0., -shape.height(), 0.]));
        near(
            outlet,
            [inlet[0] + 0.8, inlet[1] - shape.height(), inlet[2] - 0.45],
        );
        let save = craft.encode();
        assert!(save.starts_with("KSP24 "));
        assert_eq!(Craft::decode(&save).unwrap(), craft);
        assert!(Craft::decode(&save.replace(":80:-45]", ":501:-45]")).is_err());
        let flight = crate::flight::Flight::try_new(&craft).unwrap();
        assert!((flight.mass() - report.mass).abs() < 1e-5);
    }

    #[test]
    fn jet_seat_follows_a_tapered_rotated_tank_and_only_attached_jets() {
        let mut craft = Craft::decode("KSP15 0 AaBa[1.25:2.5:3.4:M]Da").unwrap();
        let index = craft.attach(Part::R4D, 1, 37, 30, 1).unwrap();
        craft
            .set_pose(
                1,
                Pose {
                    offset: [17, -8, 27],
                    rotation: [5, 21, -8],
                },
            )
            .unwrap();
        craft
            .set_pose(
                index,
                Pose {
                    rotation: [90, 0, 0],
                    ..Pose::default()
                },
            )
            .unwrap();

        let parts = craft.layout();
        let tank = parts[1];
        let mut jet = parts[index];
        let (s, c) = 37_f32.to_radians().sin_cos();
        near(
            tank.jet_seat(jet).unwrap(),
            tank.point(tank.hardware().wall_at(30).point(s, c)),
        );
        assert_eq!(parts[0].jet_seat(jet), None);
        assert_eq!(tank.jet_seat(parts[2]), None);
        jet.pose.offset = [1, 0, 0];
        assert_eq!(tank.jet_seat(jet), None);
        jet.pose.offset = [0; 3];
        jet.floating = true;
        assert_eq!(tank.jet_seat(jet), None);
    }

    #[test]
    fn wall_pivot_and_offset_follow_each_copy() {
        let mut craft = Craft::empty();
        craft.insert(Part::Core, 0).unwrap();
        let ring = craft.attach(Part::Booster, 0, 90, 0, 2).unwrap();
        let pose = Pose {
            offset: [75, 30, 125],
            rotation: [90, 0, 0],
        };
        craft.set_pose(ring, pose).unwrap();
        let boosters: Vec<_> = craft
            .layout()
            .into_iter()
            .filter(|v| v.index == ring)
            .collect();
        assert_eq!(boosters.len(), 2);
        let booster = Part::Booster.spec();
        let radius = 0.5 * booster.width;
        let reach = 0.5 * Part::Core.spec().width + 0.01 + 1.25;
        let depth = 0.5 * Part::Core.spec().height - 0.30 + radius;
        for (v, sign) in boosters.iter().zip([1., -1.]) {
            near(v.center(), [sign * reach, -depth, -sign * 0.75]);
            near(v.direction([0., 1., 0.]), [sign, 0., 0.]);
            near(
                v.point([0.; 3]),
                [sign * (reach + 0.5 * booster.height), -depth, -sign * 0.75],
            );
            near(
                v.local_offset([sign * 1.25, 0.30, -sign * 0.75]),
                [0.75, 0.30, 1.25],
            );
            let (top, bottom) = v.depth_bounds();
            assert!((top - (depth - radius)).abs() < 1e-5);
            assert!((bottom - (depth + radius)).abs() < 1e-5);
        }
    }

    #[test]
    fn upper_and_lower_nodes_keep_their_socket_on_a_turned_parent() {
        let mut c = Craft::decode("KSP16 0 1 AaBaDa").unwrap();
        c.tilt(1, [13, -24, 37]).unwrap();
        let tank = c.layout()[1];
        for (id, top) in [(0, false), (2, true)] {
            let before = c.layout()[id];
            let socket = tank.point([0., if top { -tank.height() } else { 0. }, 0.]);
            near(c.attachment_point(before), socket);
            c.tilt(id, [90, -15, 25]).unwrap();
            let after = c.layout()[id];
            near(c.attachment_point(after), socket);
            near(c.layout()[1].center(), tank.center());
            assert_ne!(after.center(), before.center());
            assert_eq!(after.pose.offset, [0; 3]);
        }
    }

    #[test]
    fn offsets_stay_separate_from_rail_and_payload_rotation_on_both_copies() {
        let mut c = Craft::decode("KSP7 0 Fb 0,45,0,2,1,1,AaBaDb").unwrap();
        c.tilt(0, [17, 14, -35]).unwrap();
        for index in [1, 3, 2, 4] {
            let mut pose = c.pose(index).unwrap();
            pose.offset = [110, -29, 13];
            c.set_pose(index, pose).unwrap();
            let before = c.layout();
            c.tilt(index, [-40, 56, 78]).unwrap();
            let after = c.layout();
            for slot in [index, index + 4] {
                near(
                    c.attachment_point(before[slot]),
                    c.attachment_point(after[slot]),
                );
                assert_ne!(before[slot].center(), after[slot].center());
                assert_eq!(after[slot].pose.offset, pose.offset);
            }
        }
    }

    #[test]
    fn transform_limits_are_atomic_and_rail_is_independent() {
        let mut craft = Craft::empty();
        craft.insert(Part::Core, 0).unwrap();
        let rail = craft.attach(Part::Radial, 0, 0, 0, 2).unwrap();
        let tank = craft.mount(Part::Tank, rail).unwrap();
        let pose = Pose {
            offset: [1000, -1000, 35],
            rotation: [-180, 180, 35],
        };
        craft.set_pose(rail, pose).unwrap();
        assert!(
            craft
                .set_pose(
                    rail,
                    Pose {
                        offset: [0, i16::MIN, 0],
                        ..pose
                    }
                )
                .is_err()
        );
        assert!(
            craft
                .set_pose(
                    rail,
                    Pose {
                        rotation: [0, 0, 181],
                        ..pose
                    }
                )
                .is_err()
        );
        assert_eq!(craft.pose(rail), Some(pose));
        assert_eq!(craft.pose(tank), Some(Pose::default()));
        assert_eq!(craft.pose(0), Some(Pose::default()));
    }

    #[test]
    fn tilted_rail_keeps_both_ends_of_side_stack_connected() {
        let mut craft = Craft::decode("KSP7 0 Fb 0,45,0,2,1,1,AaBaDb").unwrap();
        let pose = Pose {
            offset: [20, -30, 40],
            rotation: [15, -30, 10],
        };
        craft.set_pose(0, pose).unwrap();
        craft.set_pose(1, pose).unwrap();
        let out = craft.layout();
        for branch in out[1..].chunks_exact(4) {
            let [rail, pod, tank, engine] = branch else {
                unreachable!()
            };
            let socket = rail.point([0., -0.8, RAIL_DEPTH * 0.5]);
            let spec = tank.part.spec();
            near(
                socket,
                tank.point([0., -0.5 * spec.height, -0.5 * spec.width]),
            );
            near(
                pod.point([0., -pod.part.spec().height, 0.]),
                tank.point([0.; 3]),
            );
            near(tank.point([0., -spec.height, 0.]), engine.point([0.; 3]));
            let drag = [0.7, -0.3, 0.4];
            near(engine.mount_direction(engine.local_offset(drag)), drag);
        }
    }

    #[test]
    fn stack_sockets_and_transforms_survive_save_and_insertion() {
        let mut craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
        let pose = Pose {
            offset: [-125, 40, 0],
            rotation: [-20, 35, 15],
        };
        craft.set_pose(1, pose).unwrap();
        let (craft, _) = craft
            .placed(
                super::super::Source::New(Part::Gear),
                super::super::Placement::Node {
                    index: 2,
                    top: true,
                },
                true,
            )
            .unwrap();
        let loaded = Craft::decode(&craft.encode()).unwrap();
        assert_eq!(craft, loaded);
        let out = loaded.layout();
        for i in [1, 2] {
            near(
                out[i].point([0., -out[i].part.spec().height, 0.]),
                out[i + 1].point([0.; 3]),
            );
        }
        assert!(Craft::decode("KSP7 0 Fa;0,-1,1001,0,0,0,0,0").is_err());
        assert!(Craft::decode("KSP7 0 Fa;0,-1,0,0,0,181,0,0").is_err());
    }
}

#[cfg(test)]
mod mirror_tests {
    use super::*;
    use crate::craft::{Part, Placement, Source};

    #[test]
    fn mirror_is_a_reflection_not_a_half_turn_and_survives_branch_edits() {
        let mut c = Craft::empty();
        c.insert(Part::Core, 0).unwrap();
        let (mut c, tank) = c
            .placed(
                Source::New(Part::Tank),
                Placement::Mirror {
                    host: 0,
                    degrees: 65,
                    offset: 0,
                },
                false,
            )
            .unwrap();
        let rail = c.attach(Part::Radial, tank, 30, 0, 4).unwrap();
        let booster = c.mount(Part::Booster, rail).unwrap();
        c.set_pose(
            tank,
            Pose {
                offset: [17, 8, 27],
                rotation: [7, 16, -9],
            },
        )
        .unwrap();
        for index in [tank, rail, booster] {
            let pair: Vec<_> = c
                .layout()
                .into_iter()
                .filter(|p| p.index == index)
                .collect();
            assert!(c.mirror_group(index));
            for local in [[0., 0., 0.], [0.3, -0.7, 1.1]] {
                let [x, y, z] = pair[0].point(local);
                let q = pair[1].point([-local[0], local[1], local[2]]);
                for (v, w) in q.into_iter().zip([-x, y, z]) {
                    assert!((v - w).abs() < 2e-5, "{q:?} vs {:?}", [-x, y, z]);
                }
            }
        }
        assert_eq!(Craft::decode(&c.encode()).unwrap(), c);
        let (parked, floating) = c.parked(tank, [50, 0, 0], 0).unwrap();
        assert!(parked.mirror_group(floating));
        assert_eq!(Craft::decode(&parked.encode()).unwrap(), parked);
        let (split, _) = c.split_ring(rail).unwrap();
        assert!(split.encode().starts_with("KSP7 "));
        for part in c.layout() {
            assert!(split.layout().iter().any(|p| {
                p.part == part.part
                    && [p.center(), p.direction([0.3, -0.7, 1.1])]
                        .into_iter()
                        .flatten()
                        .zip(
                            [part.center(), part.direction([0.3, -0.7, 1.1])]
                                .into_iter()
                                .flatten(),
                        )
                        .all(|(a, b)| (a - b).abs() < 2e-5)
            }));
        }
    }

    #[test]
    fn mirror_centerline_deduplicates_and_close_pair_rejects_atomically() {
        let c = Craft::decode("KSP7 0 Fa").unwrap();
        for degrees in [0, 180] {
            let (p, id) = c
                .placed(
                    Source::New(Part::Booster),
                    Placement::Mirror {
                        host: 0,
                        degrees,
                        offset: 0,
                    },
                    false,
                )
                .unwrap();
            assert_eq!((p.count(), p.copies(id)), (2, 1));
        }
        assert!(matches!(
            c.preview_placement(
                Source::New(Part::Booster),
                Placement::Mirror {
                    host: 0,
                    degrees: 1,
                    offset: 0
                },
                false,
                0,
                [0; 3]
            ),
            Err(crate::craft::PlacementError::Overlap(_))
        ));
        assert_eq!(c.encode(), "KSP7 0 Fa");
        assert!(Craft::decode("KSP8 0 Fa 0,65,0,m8,1,0,-").is_err());
        assert!(Craft::decode("KSP7 0 Fa 0,65,0,m2,1,0,-").is_err());
    }
}
