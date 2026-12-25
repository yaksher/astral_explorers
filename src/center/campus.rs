//! Facility labels follow the same camera as the building meshes. Both
//! the tag and the visible triangles accept a click.
use super::*;
use crate::spatial::Camera;

pub(super) fn select(g: &mut Canvas, camera: &Camera) -> Option<usize> {
    use crate::draw::handle::Perspective;
    use astral_explorers::facilities::{HALL_HEIGHT, TOWER, TOWER_HEIGHT};
    use astral_explorers::flight::Vec3;
    let sites = [
        (
            "VAB",
            b'V',
            Vec3::new(-85., f64::from(HALL_HEIGHT) + 7., -56.),
        ),
        (
            "Launch Pad",
            b'L',
            Vec3::new(
                TOWER[0].into(),
                f64::from(TOWER_HEIGHT) + 6.,
                TOWER[2].into(),
            ),
        ),
        ("Tracking Station", b'T', Vec3::new(85., 39., -56.)),
        ("Plane Hangar", b'H', Vec3::new(-100., 15., 20.)),
    ];
    let mut tags = [Rect::default(); 4];
    for (i, &(name, _, point)) in sites.iter().enumerate() {
        let view = camera.view_point(point);
        if view.z < 0.1 {
            continue;
        }
        let (x, y) = camera.screen(view);
        let width = measure(name, 16., BOLD) + 68.;
        if x < 0. || x > g.w || y < 75. || y > g.h {
            continue;
        }
        let mut r = rect(
            (x - width * 0.5).clamp(8., g.w - width - 8.),
            (y - 77.).max(85.),
            width,
            39.,
        );
        for prev in &tags[..i] {
            if prev.w > 0.
                && r.x < prev.right() + 5.
                && r.right() > prev.x - 5.
                && r.bottom() > prev.y - 5.
                && r.y < prev.bottom() + 5.
            {
                r.y = prev.bottom() + 6.;
            }
        }
        tags[i] = r;
        if y > r.bottom() {
            g.line((r.cx(), r.bottom()), (x, y), 1.4, 0xe1efffdd);
            g.circle(x, y, 4., INK);
            g.circle(x, y, 2.8, GOLD);
        }
    }
    let hovered = tags
        .iter()
        .position(|r| r.w > 0. && g.over(*r))
        .or_else(|| {
            if g.my > 74. {
                camera.pick(g)?.checked_sub(1)
            } else {
                None
            }
        });
    let mut choice = None;
    for (i, (name, key, _)) in sites.into_iter().enumerate() {
        let hot = hovered == Some(i);
        if g.hit(key) || hot && g.i.pressed {
            choice = Some(i);
        }
        let r = tags[i];
        if r.w == 0. {
            continue;
        }
        let border = if hot { GOLD } else { 0xb7d6e5dd };
        bevel(g, r, 4., border, INK);
        bevel(
            g,
            r.inset(1.4),
            3.,
            if hot { 0x364a59ff } else { 0x122130f8 },
            INK,
        );
        g.txt(
            r.x + 13.,
            r.y + 9.,
            16.,
            if hot { GOLD } else { WHITE },
            BOLD,
            name,
        );
        let k = rect(r.right() - 37., r.y + 7., 25., 25.);
        well(g, k);
        g.center(k.cx(), k.y + 4., 14., GOLD, MONO, key as char);
    }
    choice
}
