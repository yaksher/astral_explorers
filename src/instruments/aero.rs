//! Resolve the per-part air loads along the airspeed axis and across it.
//! Vector lengths share a square-root scale to keep small fin loads visible.
use super::*;

pub(super) const HEIGHT: f32 = 140.;
pub(super) const DRAG: Color = 0xff745aff;
pub(super) const LIFT: Color = 0x59d8ffff;

fn arrow(g: &mut Canvas, p: Point, v: Vec3, force: Vec3, peak: f64, color: Color, offset: bool) {
    let magnitude = force.len();
    if magnitude < 0.01 {
        return;
    }
    // Differentiate the perspective divide at the part center. Off-axis
    // arrows converge on the same vanishing point as the craft.
    let dx = force.x - force.z * v.x / v.z;
    let dy = -force.y + force.z * v.y / v.z;
    let length = dx.hypot(dy);
    let (x, y) = p;
    if length < magnitude * 0.07 {
        // Vector nearly parallel to the line of sight.
        g.circle(x, y, 6., NIGHT);
        g.ring(x, y, 5., 1.6, color);
        if force.z < 0. {
            g.circle(x, y, 1.8, color);
        } else {
            for sign in [-1., 1.] {
                g.line((x - 2., y - 2. * sign), (x + 2., y + 2. * sign), 1.4, color);
            }
        }
        return;
    }
    let (dx, dy) = ((dx / length) as f32, (dy / length) as f32);
    // On an axial climb the drag arrows otherwise lie directly under
    // the structural graph. Keep a leader to the actual part center.
    let start = if offset {
        let origin = (x + 13. * dy, y - 13. * dx);
        g.line(p, origin, 1.2, alpha(color, 200));
        origin
    } else {
        p
    };
    let size = 10. + 68. * (magnitude / peak).sqrt() as f32 * (length / magnitude).min(1.) as f32;
    let tip = (start.0 + size * dx, start.1 + size * dy);
    stroke(g, start, tip, color, 2.);
    for s in [-1., 1.] {
        let wing = (tip.0 - dx * 7. - s * dy * 4., tip.1 - dy * 7. + s * dx * 4.);
        stroke(g, wing, tip, color, 2.);
    }
}

pub(super) fn draw(
    g: &mut Canvas,
    cam: Option<&Camera>,
    group: &Group,
    f: &Flight,
    sample: flight::AeroSample<'_>,
    bottom: f32,
    show_joints: bool,
) {
    let r = rect(-5., bottom - HEIGHT, WIDTH + 5., HEIGHT - 3.);
    let (x, y, end) = (13., r.y + 9., r.right() - 12.);
    let mut peak = 0_f64;
    let mut drag = Vec3::ZERO;
    let mut lift = Vec3::ZERO;
    let mut hovered = None;
    let mut closest = 13_f32.powi(2);
    // Both passes borrow the same load buffer, including after staging.
    for load in sample.loads() {
        drag = drag + load.drag;
        lift = lift + load.lift;
        peak = peak.max(load.drag.len()).max(load.lift.len());
    }
    if let Some(cam) = cam {
        if let Some(air) = sample.air
            && air.mach > 1.
            && peak > 0.
        {
            let tip = f
                .part_poses()
                .first()
                .map_or(Vec3::ZERO, |pose| pose.point(Vec3::ZERO));
            let origin = cam.view_point(tip);
            let along = cam.view_vector(sample.along);
            if let Some(rays) = mach_guide::silhouette(origin, along, air.mach) {
                // Leave the surrounding instruments and navigation ball clear.
                let area = rect(WIDTH, 112., g.w - 2. * WIDTH, g.h - 372.);
                mach_guide::draw(g, cam, area, origin, rays);
            }
        }
        for (slot, load) in sample.loads().enumerate() {
            let part = &group.instances[slot];
            let center = if part.part.retractable_wheel() {
                let base = f
                    .part_poses()
                    .get(slot)
                    .copied()
                    .unwrap_or(PartPose::IDENTITY);
                let [x, y, z] = part.center();
                crate::spatial::wheel_pose(base, part, f.part_gear(slot)).point(Vec3::new(
                    x.into(),
                    y.into(),
                    z.into(),
                ))
            } else {
                load.center
            };
            let Some(p) = project(cam, center) else {
                continue;
            };
            let d = (g.mx - p.0).powi(2) + (g.my - p.1).powi(2);
            if d < closest && !g.over(r) {
                closest = d;
                hovered = Some((slot, load, p));
            }
            let v = cam.view_point(center);
            arrow(g, p, v, cam.view_vector(load.drag), peak, DRAG, show_joints);
            arrow(g, p, v, cam.view_vector(load.lift), peak, LIFT, false);
            g.circle(p.0, p.1, 3., NIGHT);
            g.circle(p.0, p.1, 1.5, WHITE);
        }
    }
    if let Some((_, load, (px, py))) = hovered {
        g.ring(px, py, 7., 3.5, NIGHT);
        g.ring(px, py, 7., 1.6, WHITE);
        drag = load.drag;
        lift = load.lift;
    }
    g.rounded(r, 5., BACK);
    g.txt(x, y, 12., WHITE, BOLD, "AIR FORCES");
    let title = if let Some((slot, _, _)) = hovered {
        group.instances[slot].part.spec().label.as_ref()
    } else if sample.air.is_none() {
        "VACUUM"
    } else if peak == 0. {
        "NO AIR LOAD"
    } else {
        "TOTAL"
    };
    g.right(end, y, 12., MUTED, MONO, title);
    for (i, (name, force, hue)) in [("Drag", drag, DRAG), ("Lift", lift, LIFT)]
        .into_iter()
        .enumerate()
    {
        let top = y + 26. + 24. * i as f32;
        let value = force.len();
        let (amount, unit) = if value >= 1e6 {
            (value * 1e-6, "MN")
        } else if value >= 1000. {
            (value * 0.001, "kN")
        } else {
            (value, "N")
        };
        g.line((x, top + 8.), (x + 16., top + 8.), 2., hue);
        g.triangle(
            (x + 21., top + 8.),
            (x + 14., top + 4.),
            (x + 14., top + 12.),
            hue,
        );
        g.txt(x + 31., top, 13., hue, BOLD, name);
        g.right(
            end,
            top,
            13.,
            WHITE,
            MONO,
            format_args!("{amount:.2} {unit}"),
        );
    }
    let drag = drag.len();
    g.txt(x, y + 74., 13., MUTED, BOLD, "Drag area");
    if let Some(air) = sample.air
        && air.pressure > 1e-6
        && peak > 0.
    {
        g.right(
            end,
            y + 74.,
            13.,
            WHITE,
            MONO,
            format_args!("{:.3} m^2", drag / air.pressure),
        );
    } else {
        g.right(end, y + 74., 13., MUTED, MONO, "--");
    }
    g.fill(rect(x, y + 95., end - x, 1.), 0x43505bff);
    if drag > 1e-6 {
        g.txt(
            x,
            y + 102.,
            13.,
            WHITE,
            MONO,
            format_args!("L/D {:.2}", lift.len() / drag),
        );
    } else {
        g.txt(x, y + 102., 13., MUTED, MONO, "L/D --");
    }
    if let Some(air) = sample.air {
        if air.mach > 1. {
            g.right(
                end,
                y + 102.,
                13.,
                GOLD,
                MONO,
                format_args!("Cone {:.1} deg", air.mach.recip().asin().to_degrees()),
            );
        } else {
            g.right(
                end,
                y + 102.,
                13.,
                MUTED,
                MONO,
                format_args!("Mach {:.2}", air.mach),
            );
        }
    }
}
