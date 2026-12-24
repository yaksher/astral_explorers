//! Maneuver markers share the trajectory camera. Keep all six controls
//! usable when one of the axes points nearly at the eye.
use super::{Point, Tags, Vec3, map_camera::Projection};
use crate::draw::*;
use astral_explorers::flight::NodeState;

const LENGTH: f64 = 74.;
pub(super) const TRAVEL: f32 = 65.;
const CAP: f64 = 14.5;
const EDGE: Color = 0x06111bff;

pub(super) use handle::Ball;

impl handle::Perspective for Projection {
    fn screen(&self, p: Vec3) -> Point {
        self.screen(p)
    }
    fn view_scale(&self, depth: f64) -> f64 {
        self.view_scale(depth)
    }
}

pub(super) struct Marker<'a> {
    pub map: &'a Projection,
    pub hub: Ball,
    unit: f64,
    axes: [Vec3; 3],
}

// Project each axis parallel to the sight line onto the plane through the
// hub. Keep the clearest directions fixed and fan foreshortened arms into
// the nearest gap. These are only display axes, never the burn vectors.
fn spread(view: Vec3, axes: &mut [Vec3; 3]) {
    let plane = axes.map(|v| v - view * (v.z / view.z));
    let mut order = [0, 1, 2];
    order.sort_by(|&a, &b| plane[b].len().total_cmp(&plane[a].len()));
    let min_length = 0.68;
    let gap = 2. * ((CAP + 2.) / (LENGTH * min_length)).asin();
    let mut placed = [Vec3::ZERO; 3];
    for (n, i) in order.into_iter().enumerate() {
        let length = plane[i].len();
        let preferred = if length < 1e-8 {
            Vec3::Y
        } else {
            plane[i].normalized()
        };
        let previous = &placed[..n];
        let clear = |v: &Vec3| previous.iter().all(|d| d.dot(*v).abs() <= gap.cos() + 1e-9);
        let mut direction = preferred;
        if !clear(&direction) {
            // Each line stands for a pair of opposite handles.
            direction = previous
                .iter()
                .flat_map(|d| {
                    [-gap, gap].map(|angle| {
                        let v = d.rotated(Vec3::Z, angle);
                        if v.dot(preferred) < 0. { v * -1. } else { v }
                    })
                })
                .filter(clear)
                .max_by(|a, b| a.dot(preferred).total_cmp(&b.dot(preferred)))
                .unwrap_or(preferred);
        }
        placed[n] = direction;
        axes[i] = view * (axes[i].z / view.z) + direction * length.max(min_length);
    }
}

impl<'a> Marker<'a> {
    pub fn new(
        map: &'a Projection,
        position: Vec3,
        state: &NodeState,
        selected: bool,
    ) -> Option<Self> {
        map.project(position)?;
        let view = map.view_point(position);
        let scale = map.view_scale(view.z);
        let unit = (scale / map.scale).clamp(0.78, 1.12) / scale;
        let hub = Ball::new(map, view, unit * if selected { 15. } else { 10. });
        // Burn vectors rotate with the plotted node. An impulse has no frame drift.
        let mut axes = [state.prograde, state.normal, state.radial]
            .map(|v| map.view_vector(map.origin.direction(v, state.sample.time)));
        if selected {
            spread(view, &mut axes);
        }
        let axes = axes.map(|v| v * unit);
        Some(Self {
            map,
            hub,
            unit,
            axes,
        })
    }

    pub fn cap(&self, axis: usize, sign: f32, travel: f32) -> Ball {
        let end = self.hub.view + self.axes[axis] * (sign as f64 * (LENGTH + travel as f64));
        Ball::new(self.map, end, self.unit * CAP)
    }

    pub fn reserve(&self, tags: &mut Tags, g: &Canvas) -> bool {
        let mut over = false;
        // Both extrema of a pull project onto the same line through the
        // hub. Keep the swept area clear so labels stay still while editing.
        let (x, y) = self.hub.p;
        for axis in 0..3 {
            for sign in [-1., 1.] {
                let rest = self.cap(axis, sign, 0.);
                if !super::node_controls::clear_of_hud(g, rest.p) {
                    continue;
                }
                over |= rest.contains((g.mx, g.my), 3.);
                let end = self.cap(axis, sign, TRAVEL);
                let pad = end.r.max(self.hub.r) + 4.;
                let (u, v) = end.p;
                tags.reserve(rect(
                    x.min(u) - pad,
                    y.min(v) - pad,
                    (x - u).abs() + 2. * pad,
                    (y - v).abs() + 2. * pad,
                ));
            }
        }
        over
    }

    pub fn shaft(&self, g: &mut Canvas, end: Ball, color: Color) {
        let a = self.hub.view;
        let b = end.view;
        // Offset both edges perpendicular to the plane through the eye
        // and the two endpoints. The near end is wider in projection.
        let n = a.cross(b).normalized() * (self.unit * 3.2);
        let shade = mix(EDGE, color, 0.23);
        for side in [n, n * -1.] {
            g.quad(
                [
                    self.hub.p,
                    end.p,
                    self.map.screen(b + side * 0.68),
                    self.map.screen(a + side),
                ],
                [color, color, shade, shade],
            );
        }
    }
}

#[test]
fn projected_directions_leave_room_for_the_hub_and_all_six_grips() {
    for yaw in (0..360).step_by(10) {
        for pitch in (0..=180).step_by(5) {
            for view in [Vec3::Z, Vec3::new(0.6, -0.2, 1.)] {
                let mut axes = [Vec3::X, Vec3::Y, Vec3::Z].map(|v| {
                    v.rotated(Vec3::Z, f64::from(yaw).to_radians())
                        .rotated(Vec3::X, f64::from(pitch).to_radians())
                });
                spread(view, &mut axes);
                let offsets = axes.map(|v| (v - view * (v.z / view.z)) * LENGTH);
                for (i, a) in offsets.iter().enumerate() {
                    assert!(a.len() > CAP + 15.);
                    for b in &offsets[..i] {
                        assert!((*a - *b).len() > 2. * CAP && (*a + *b).len() > 2. * CAP);
                    }
                }
            }
        }
    }
}
