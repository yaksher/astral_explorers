//! Axial sockets belong to the two outer faces of each physical column.
//! The root of a lifted group can sit anywhere between those faces.
use super::*;

pub(super) fn has_face(part: Part, top: bool) -> bool {
    if top {
        !part.tractor()
            && !part.docking_port()
            && !matches!(part.spec().profile, Profile::Nose { socket: false })
    } else {
        part != Part::TailSpike
    }
}

pub(super) fn face(v: Instance, top: bool) -> [f32; 3] {
    v.point([0., if top { 0. } else { -v.height() }, 0.])
}

pub(super) fn rail_face(v: Instance) -> [f32; 3] {
    v.point([0., -v.height() * 0.5, v.part.spec().mount_depth * 0.5])
}

fn blue(g: &mut Canvas, camera: &Camera, point: [f32; 3]) {
    let (x, y) = project(camera, point);
    if x >= LEFT && x < g.w - RIGHT && y >= TOP && y < g.h - FOOT {
        marker(g, x, y, BLUE, false);
    }
}

// A parked group shares an ID and puts the selected representative first,
// even if other pieces extend above it. An overlap contains only the proposed
// parts. Neither has a complete installed layout to query for adjacent parts.
pub(in crate::editor) fn ghost_nodes(g: &mut Canvas, camera: &Camera, parts: &[Instance]) {
    let mut columns = std::collections::BTreeMap::new();
    for &v in parts {
        if v.part.rail() && v.exposed {
            blue(g, camera, rail_face(v));
        }
        if v.part.axial() {
            let [first, last] = columns.entry(v.column).or_insert([v, v]);
            if v.depth < first.depth {
                *first = v;
            }
            if v.bottom() > last.bottom() {
                *last = v;
            }
        }
    }
    for [first, last] in columns.into_values() {
        for (v, top) in [(first, true), (last, false)] {
            if has_face(v.part, top) {
                blue(g, camera, face(v, top));
            }
        }
    }
    if let Some(root) = parts.first()
        && root.part.surface()
    {
        blue(g, camera, root.wall_seat());
    }
}

pub(in crate::editor) fn held_nodes(g: &mut Canvas, camera: &Camera, edit: &Candidate) {
    if edit.craft.is_floating(edit.index) {
        let mut parts = edit.view.parked(&edit.craft);
        parts.retain(|v| v.index == edit.index);
        ghost_nodes(g, camera, &parts);
        return;
    }
    // Draw the remaining exposed faces on every fitted copy. Leave the
    // selected joint clear for the two concentric rings.
    let parts = edit.report.instances();
    for (slot, &v) in parts.iter().enumerate() {
        if !edit.held.contains(v.index) {
            continue;
        }
        if v.part.rail() && edit.craft.open_rail(v.index) {
            blue(g, camera, rail_face(v));
        }
        if v.part.axial() {
            if (slot == 0 || parts[slot - 1].column != v.column) && has_face(v.part, true) {
                blue(g, camera, face(v, true));
            }
            if Instance::last_in_column(parts, slot) && has_face(v.part, false) {
                blue(g, camera, face(v, false));
            }
        }
    }
}

type Point = (f32, f32);

/// A direct click on a marker wins even when a different socket is exactly
/// under a carried endpoint. Outside the marker, match only the mating end.
pub(super) fn rank(cursor: Point, socket: Point, end: Option<Point>) -> Option<(u8, f32)> {
    let miss = |p: Point| (socket.0 - p.0).hypot(socket.1 - p.1);
    let direct = miss(cursor);
    if direct <= 11. {
        return Some((0, direct));
    }
    let d = end.map_or(direct, miss);
    (d < 28.).then_some((1, d))
}

#[derive(Clone, Copy)]
pub(super) struct Pick {
    pub at: Point,
    pub placement: Placement,
    pub end: Option<Point>,
    pub compatible: bool,
    pub color: Color,
}

impl Pick {
    pub fn highlight(self, g: &mut Canvas, valid: bool) {
        let tint = if valid { self.color } else { RED };
        let (x, y) = self.at;
        marker(g, x, y, tint, true);
        if let Some(p) = self.end {
            g.ring(x, y, 14., 2., if valid { BLUE } else { RED });
            if !valid {
                g.line(p, self.at, 1.5, RED);
                g.ring(p.0, p.1, 11., 2., RED);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wren_only_offers_the_aft_socket() {
        for p in [Part::WrenProp, Part::WrenProp180] {
            assert!(!has_face(p, true) && has_face(p, false));
        }
        assert!(has_face(Part::WrenCabin, true) && has_face(Part::WrenCabin, false));
        assert!(has_face(Part::CaravanTurboprop, true));
    }

    #[test]
    fn direct_target_beats_a_perfect_projected_match() {
        let cursor = (250., 400.);
        let end = Some((250., 500.));
        let direct = rank(cursor, (250., 409.), end).unwrap();
        let exact = rank(cursor, (250., 500.), end).unwrap();
        assert!(direct < exact);
        assert!(rank(cursor, (250., 530.), end).is_none());
    }
}
