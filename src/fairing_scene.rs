//! The same skin used in the assembly mesh, now in one draw per piece.
//! A replay seek can enter the interval without observing the staging event.
use super::*;
use astral_explorers::craft::Fairing;
use std::ops::Range;

#[derive(Default)]
pub(super) struct Panels {
    design: Option<Fairing>,
    pieces: Vec<Range<u32>>,
}

impl Panels {
    pub fn clear(&mut self) {
        self.design = None;
        self.pieces.clear();
    }
}

pub(super) fn draw(model: &mut Model, cam: &Camera, f: &Flight, local: impl Fn(Vec3) -> Vec3) {
    let Some(event) = f.fairing_release() else {
        return;
    };
    let shell = event.shell;
    if model.petals.design != Some(shell) {
        model.petals.clear();
        model.petals.design = Some(shell);
        for i in 0..event.pieces() {
            let first = model.mesh.indices.len() as u32;
            vehicle::fairing_panel(
                &mut model.mesh,
                shell,
                i % shell.sides,
                (!shell.clamshell).then_some(i / shell.sides),
            );
            model
                .petals
                .pieces
                .push(first..model.mesh.indices.len() as u32);
        }
        model.revision += 1;
    }
    for (i, span) in model.petals.pieces.iter().enumerate() {
        let (origin, axes) = event.pose(i as u8, f.time);
        let mut pose = [0.; 12];
        put(&mut pose, 0, local(origin - f.pos) - cam.eye);
        for (k, axis) in axes.into_iter().enumerate() {
            put(&mut pose, 3 + 3 * k, local(axis));
        }
        model.draws.push(DebrisDraw {
            first: span.start,
            count: span.end - span.start,
            pose,
            flex_start: 0,
            flex_count: 0,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        draw::rect,
        platform::{Frame, test_input},
    };
    use astral_explorers::craft::Craft;

    #[test]
    fn fairing_petals_reuse_geometry_until_they_leave_the_view() {
        let craft = Craft::decode(include_str!("../examples/payload-fairing.craft")).unwrap();
        let mut f = Flight::try_new(&craft).unwrap();
        f.orbit_test();
        assert!(f.stage());
        let mut frame = Frame::default();
        let mut draw = |f: &Flight| {
            let input = test_input();
            let mut g = Canvas::new(&mut frame, &input);
            let area = rect(0., 77., g.w, g.h - 330.);
            g.scene(1, area, 0.);
            pilot(
                &mut g,
                area,
                &mut FlightCamera::default(),
                f.display_group(),
                f,
            );
            let m = &frame.model;
            let poses = m
                .draws
                .iter()
                .filter(|d| m.petals.pieces.iter().any(|r| r.start == d.first))
                .map(|d| {
                    assert!(d.count > 0 && d.first as usize >= m.active_count);
                    assert!((d.first + d.count) as usize <= m.mesh.indices.len());
                    assert!(d.pose.iter().all(|x| x.is_finite()));
                    d.pose
                })
                .collect::<Vec<_>>();
            (m.revision, poses)
        };
        let (revision, initial) = draw(&f);
        assert_eq!(initial.len(), 2);
        f.step(0.6);
        let (next, poses) = draw(&f);
        assert_eq!(revision, next);
        assert_ne!(poses, initial);
        assert_ne!(poses[0], poses[1]);
        f.step(12.);
        assert!(draw(&f).1.is_empty());
    }
}
