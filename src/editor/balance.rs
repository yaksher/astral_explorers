//! Wet mass for the assembled vehicle and the thrust line on first ignition.
//! The pad can include hardware that separates on the first activation.
use super::*;
use astral_explorers::flight::Vec3;
use std::f32::consts::PI;

#[derive(Default)]
pub(super) struct Balance {
    mass: bool,
    thrust: bool,
    pub(super) loads: bool,
}

fn vector([x, y, z]: [f32; 3]) -> Vec3 {
    Vec3::new(x.into(), y.into(), z.into())
}

fn mass_center(report: &Report) -> Option<Vec3> {
    if report.mass <= 0. {
        return None;
    }
    let mut sum = Vec3::ZERO;
    let group = report.pad.as_ref().or_else(|| report.groups.last())?;
    for (slot, part) in group.instances.iter().enumerate() {
        sum = sum + vector(part.center()) * (part.dry() + group.stage.propellant_mass(slot));
    }
    Some(sum * report.mass.recip())
}

fn thrust_line(report: &Report) -> Option<(Vec3, Vec3)> {
    let mut center = Vec3::ZERO;
    let mut direction = Vec3::ZERO;
    let group = report.groups.last()?;
    if group.stage.available_thrust() <= 0. {
        return None;
    }
    for (slot, part) in group.instances.iter().enumerate() {
        let force = group.stage.engine_output(slot, 1.);
        center = center + vector(part.center()) * force;
        direction = direction + vector(part.direction([0., 1., 0.])) * force;
    }
    Some((
        center * group.stage.thrust.recip(),
        direction * group.stage.thrust.recip(),
    ))
}

pub(super) fn mass_icon(g: &mut Canvas, (x, y): (f32, f32), r: f32) {
    g.circle(x, y, r + 2., BLACK);
    g.ring(x, y, r, 1.75, GOLD);
    for a in [0., PI] {
        let point = |t: f32| (x + r * t.cos(), y + r * t.sin());
        let mut prev = point(a);
        for i in 1..=12 {
            let next = point(a + PI * i as f32 / 24.);
            g.triangle((x, y), prev, next, GOLD);
            prev = next;
        }
    }
}
fn arrow(g: &mut Canvas, (x, y): (f32, f32), (u, v): (f32, f32), r: f32) {
    let (dx, dy) = (u - x, v - y);
    let length = dx.hypot(dy);
    if length > r {
        let (nx, ny) = (dx / length, dy / length);
        let point = |a: f32, b: f32| (u - nx * a - ny * b, v - ny * a + nx * b);
        g.line((x, y), point(3., 0.), 5., BLACK);
        g.line((x, y), point(3., 0.), 2.5, BLUE);
        g.triangle(
            (u, v),
            point(r * 1.5, r * 0.78),
            point(r * 1.5, -r * 0.78),
            BLUE,
        );
    }
    g.circle(x, y, r + 1.5, BLACK);
    g.ring(x, y, r, 2., BLUE);
    g.circle(x, y, r * 0.45, BLUE);
}
impl Balance {
    pub(super) fn bounds(h: f32) -> Rect {
        rect(0., h - DIAL_HEIGHT - 57., LEFT, 57.)
    }
    fn button(h: f32, index: usize) -> Rect {
        let r = Self::bounds(h);
        let pitch = (r.w - 9.) / 5.;
        rect(
            r.x + 6. + pitch * index as f32,
            r.y + 6.,
            pitch - 3.,
            r.h - 12.,
        )
    }
    pub(super) fn wind_button(h: f32) -> Rect {
        Self::button(h, 3)
    }
    pub(super) fn leg_button(h: f32) -> Rect {
        Self::button(h, 4)
    }
    pub(super) fn hint(&self, g: &Canvas, report: &Report) -> Option<&'static str> {
        let i = (0..5).find(|&i| g.over(Self::button(g.h, i)))?;
        Some(match i {
            0 => "M   Wet center of mass",
            1 if thrust_line(report).is_none() => "J   No thrust at ignition",
            1 => "J   Thrust at ignition",
            2 => "U   Fitting and wall loads",
            3 => "N   Wind tunnel",
            _ => "H   Landing gear clearance",
        })
    }
    pub(super) fn switches(&mut self, g: &mut Canvas) {
        let r = Self::bounds(g.h);
        g.gradient(r, 0x424b52ff, 0x2b333aff);
        for (i, (label, shortcut, active)) in [
            ("Mass", b'M', &mut self.mass),
            ("Thrust", b'J', &mut self.thrust),
            ("Loads", b'U', &mut self.loads),
        ]
        .into_iter()
        .enumerate()
        {
            let b = Self::button(g.h, i);
            if g.hit(shortcut) || g.clicked(b) {
                *active = !*active;
            }
            Self::switch(g, b, label, *active);
        }
        Self::switch(g, Self::wind_button(g.h), "Wind", false);
        Self::switch(g, Self::leg_button(g.h), "Legs", false);
        let h = g.h;
        let center = |i| Self::button(h, i).cx();
        let y = r.y + 21.;
        mass_icon(g, (center(0), y), 9.);
        arrow(g, (center(1), y + 5.), (center(1), y - 10.), 5.);
        g.line((center(2), y - 11.), (center(2), y + 11.), 4., BLACK);
        g.circle(center(2), y, 9., BLACK);
        g.ring(center(2), y, 6., 2., MINT);
        for (dy, pad) in [(-5., 3.), (0., 0.), (5., 3.)] {
            g.line(
                (center(3) - 10. + pad, y + dy),
                (center(3) + 10. - pad, y + dy),
                2.,
                BLUE,
            );
        }
        super::legs::icon(g, center(4), y, 11.);
    }
    fn switch(g: &mut Canvas, b: Rect, label: &str, active: bool) {
        key(g, b, "", active);
        g.center(
            b.cx(),
            b.bottom() - 16.,
            10.,
            if active { MINT } else { WHITE },
            BOLD,
            label,
        );
    }

    pub(super) fn markers(&self, g: &mut Canvas, camera: &spatial::Camera, report: &Report) {
        let point = |v: Vec3| camera.project(v.x as f32, -v.y as f32, v.z as f32);
        if self.thrust
            && let Some((center, axis)) = thrust_line(report)
        {
            let start = point(center);
            let end = point(center + axis * f64::from((report.size.height() * 0.42).max(2.)));
            arrow(g, start, end, 9.);
        }
        if self.mass
            && let Some(c) = mass_center(report)
        {
            mass_icon(g, point(c), 11.);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use astral_explorers::craft::{Part, Pose};

    #[test]
    fn balance_uses_wet_mass_and_only_mounted_firing_engines() {
        assert!(mass_center(&Craft::empty().check()).is_none());
        let mut c = Craft::empty();
        c.insert(Part::Core, 0).unwrap();
        assert!(thrust_line(&c.check()).is_none());
        c.insert(Part::Main, 1).unwrap();
        c.set_pose(
            1,
            Pose {
                offset: [100, 0, 0],
                rotation: [0, 0, 90],
            },
        )
        .unwrap();
        let report = c.check();
        let p = mass_center(&report).unwrap();
        let motor = Part::Main.spec().dry;
        let dry = motor + Part::Core.spec().dry;
        // Its top socket is one metre out, and the motor extends along +X.
        let x = 1. + f64::from(Part::Main.spec().height) * 0.5;
        assert!((p.x - x * motor / (dry + Part::Core.spec().fuel)).abs() < 1e-7);
        let (center, axis) = thrust_line(&report).unwrap();
        assert!((center.x - x).abs() < 1e-7);
        assert!((axis + Vec3::X).len() < 1e-6);
        let mut drained = c.clone();
        drained
            .set_config(
                0,
                astral_explorers::craft::Config {
                    fuel: 0,
                    oxidizer: 0,
                    ..Default::default()
                },
            )
            .unwrap();
        let empty = drained.check();
        assert!((mass_center(&empty).unwrap().x - x * motor / dry).abs() < 1e-7);
        assert!(thrust_line(&empty).is_none());
        let (copy, _) = c.duplicated(0, [100, 350, 500]).unwrap();
        assert_eq!(mass_center(&copy.check()), Some(p));
        assert!(thrust_line(&copy.insert_stage(1).unwrap().check()).is_none());
    }
}
