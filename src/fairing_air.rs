//! Bake a closed fairing as one pressure site. Internal parts retain their
//! mass, heat stores and joints but see no external flow until jettison.
use super::*;
use crate::craft::Fairing;

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct Shell {
    pub slot: usize,
    shape: [f64; 3],
    axial: f64,
    reverse: f64,
    side: f64,
    arm: f64,
    transfer: f64,
}

impl Shell {
    pub fn bake(parts: &[Instance], sites: &mut [Site]) -> Option<Box<Self>> {
        let slot = parts.iter().position(|v| v.fairing.is_some())?;
        let shell = parts[slot].fairing?;
        let payload = Fairing::payload(parts, slot).ok()?;
        for i in payload.iter() {
            sites[i].covered = true;
        }
        let base = &mut sites[slot];
        base.covered = true;
        let r = f64::from(shell.radius());
        let b = f64::from(shell.barrel());
        let n = f64::from(shell.nose());
        let disk = PI * r * r;
        // Gameplay closure for a rounded nose. Steep tips approach bluff
        // drag. A long fairing pays for its wetted surface in skin drag.
        let axial = disk * (0.055 + 0.46 * r * r / (n * n + r * r)) + 0.004 * shell.skin_area();
        let reverse = (disk - PI * f64::from(base.radius).powi(2)).max(0.) * BASE_DRAG;
        // Integrate the projected width about the ring. The cubic
        // shoulder removes a strip with centroid 3/10 of its height
        // above the socket. A narrower barrel adds that strip instead.
        let shoulder = f64::from(shell.collar());
        let base_radius = f64::from(base.radius);
        let strip = shoulder * (r - base_radius);
        let barrel_area = 2. * r * b;
        let nose_area = 4. * r * n / 3.;
        let area = barrel_area + nose_area - strip;
        let side = 0.8 * (area + 4. * base.half * base_radius);
        let moment = barrel_area * b * 0.5 + nose_area * (b + 0.375 * n) - strip * 0.3 * shoulder;
        let arm = base.half + moment / area;
        let bay = Box::new(Self {
            slot,
            shape: shell.mass_shape(),
            axial,
            reverse,
            side,
            arm,
            transfer: 0.021 / r.sqrt(),
        });
        (base.mass_center, base.tensor) = bay.mass_frame(base.center, base.axis);
        Some(bay)
    }
    pub fn mass_frame(&self, center: Vec3, axis: Vec3) -> (Vec3, Tensor) {
        let [offset, r, h] = self.shape;
        let at = center + axis * offset;
        let mut tensor = Tensor::cylinder(axis, r, h);
        tensor.accumulate(Tensor::shift(at), 1.);
        (at, tensor)
    }
    pub fn bound(&self) -> f64 {
        self.axial + self.reverse + self.side
    }

    pub fn apply(
        &self,
        base: &Site,
        center: Vec3,
        flow: Flow,
        loads: &mut Loads,
        parts: Option<&mut Readings<'_>>,
    ) {
        let at = base.center + base.axis * self.arm;
        let arm = at - center;
        let v = flow.velocity + flow.omega.cross(arm);
        let u = v.dot(base.axis);
        let lateral = v - base.axis * u;
        let area = if u >= 0. {
            self.axial
        } else {
            self.reverse + base.aft
        };
        let v2 = v.dot(v);
        let wave = wave_drag(v2.sqrt() * flow.inverse_sound);
        let force = (base.axis * (area * u * u.abs()) + lateral * (self.side * lateral.len()))
            * (-0.5 * flow.density * wave);
        loads.apply(arm, force);
        if let Some(out) = parts {
            out.sites[self.slot].apply(at - base.mass_center, force);
            out.absorb(self.slot, v2, -force.dot(v), self.transfer, || {
                windward(Vec3::new(
                    v.dot(base.right),
                    u,
                    v.dot(base.right.cross(base.axis)),
                ))
            });
        }
    }
}

impl Airframe {
    pub(crate) fn has_shell(&self, row: usize) -> bool {
        self.stacks[row].shell.is_some()
    }
    pub(crate) fn uncover(&mut self, row: usize, group: &[Instance]) {
        let stack = &mut self.stacks[row];
        let Some(shell) = stack.shell.take() else {
            return;
        };
        let base = &mut stack.sites[shell.slot];
        (base.mass_center, base.tensor) = site_tensor(
            base.center,
            base.axis,
            [f64::from(base.radius); 2],
            2. * base.half,
            base.part,
            (None, Vec3::ZERO),
            None,
        );
        for site in &mut stack.sites {
            site.covered = false;
        }
        // A single flag holds the union of fairing and closed-bay cover.
        // Removing the fairing must leave every surviving bay in force.
        Self::cover_bays(&mut stack.sites, group);
    }
}
