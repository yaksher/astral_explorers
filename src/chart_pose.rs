//! Save the path flown and the pilot's plan. Predicted curves, picks,
//! occlusion, program hints and independent workers start clean.
use super::*;
use crate::view_bytes::{Input, Output};
// Five focus tags are reserved before the serialized body IDs.
const _: () = assert!(Body::ALL.len() <= 251);
impl Chart {
    pub(crate) fn save_pose(&self, out: &mut Output) {
        out.byte(u8::from(self.rotate_parent));
        self.camera.save_pose(out);
        self.planner.save_plan(out);
        out.byte(match self.focus {
            Focus::Craft => 0,
            Focus::Path => 1,
            Focus::System => 2,
            Focus::Node(_) => 3,
            Focus::Target => 4,
            Focus::Body(body) => 5 + body as u8,
        });
        if let Focus::Node(i) = self.focus {
            out.count(i);
        }
        out.number(self.spacing);
        out.count(self.flown.len());
        for &(s, epoch) in &self.flown {
            out.body(s.body);
            out.number(s.time);
            out.vector(s.pos);
            out.vector(s.vel);
            out.optional(epoch, Output::number);
        }
    }
    pub(crate) fn load_pose(input: &mut Input<'_>, now: f64) -> Option<Self> {
        let rotate_parent = match input.byte()? {
            0 => false,
            1 => true,
            _ => return None,
        };
        let camera = MapCamera::load_pose(input)?;
        let planner = Planner::load_plan(input)?;
        let focus = match input.byte()? {
            0 => Focus::Craft,
            1 => Focus::Path,
            2 => Focus::System,
            3 => Focus::Node(input.count(planner.selection().0.checked_sub(1)?)?),
            4 => Focus::Target,
            tag => Focus::Body(Body::from_id(tag - 5)?),
        };
        let spacing = input.number(10., 1e23)?;
        let mut chart = Self {
            camera,
            planner,
            focus,
            rotate_parent,
            spacing,
            ..Self::default()
        };
        let mut time = 0.;
        for _ in 0..input.count(1024)? {
            let body = input.body()?;
            time = input.number(time, now)?;
            let pos = input.vector(1e23)?;
            let vel = input.vector(1e12)?;
            let epoch = input.optional(|v| v.number(0., time))?;
            chart.flown.push((
                Sample {
                    body,
                    time,
                    pos,
                    vel,
                },
                epoch,
            ));
        }
        Some(chart)
    }
}

#[test]
fn map_pose_preserves_parent_frame_and_rejects_unknown_modes() {
    for rotate_parent in [false, true] {
        let chart = Chart {
            focus: Focus::Body(Body::Moon),
            rotate_parent,
            ..Chart::default()
        };
        let mut bytes = Output::default();
        chart.save_pose(&mut bytes);
        let mut input = Input(&bytes.0);
        let restored = Chart::load_pose(&mut input, 0.).unwrap();
        assert!(input.0.is_empty() && restored.focus == chart.focus);
        assert_eq!(restored.rotate_parent, rotate_parent);

        bytes.0[0] = 2;
        assert!(Chart::load_pose(&mut Input(&bytes.0), 0.).is_none());
    }
}
