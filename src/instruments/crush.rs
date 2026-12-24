//! Permanent deformation of the retained vehicle, only in the Loads view.
use super::*;

// Leave the upper left orbit readout clear with both overlays on.
pub(super) fn panel(bottom: f32) -> Rect {
    let y = bottom - 82.;
    if y >= 290. {
        rect(0., y, WIDTH, 79.)
    } else {
        rect(WIDTH + 4., bottom, WIDTH, 79.)
    }
}

// Use the same folded centreline and physical slot transform as the mesh.
// Symmetric copies share an editor index but can have different damage.
fn crush_marker(cam: &Camera, group: &Group, f: &Flight, slot: usize) -> Option<Point> {
    let draft = group.instances[slot];
    let fold = f.part_crush()[slot];
    let half = 0.5 * (draft.part.spec().height - fold.axial);
    let [x, y, z] = draft
        .point([fold.inset[0], -half, fold.inset[1]])
        .map(f64::from);
    let pose = f
        .part_poses()
        .get(slot)
        .copied()
        .unwrap_or(PartPose::IDENTITY);
    project(cam, pose.point(Vec3::new(x, y, z)))
}

impl Overlays {
    pub(super) fn crush(
        &mut self,
        g: &mut Canvas,
        cam: Option<&Camera>,
        group: &Group,
        f: &Flight,
        panel: Rect,
    ) {
        let folds = f.part_crush();
        let mut mask = 0_u64;
        let mut largest = 0.;
        let mut worst = 0;
        let mut hover = None;
        let mut nearest = 15_f32.powi(2);
        for (i, fold) in folds.iter().enumerate() {
            if *fold == flight::PartCrush::default() {
                continue;
            }
            let depth = fold.axial.max(2. * fold.radial());
            if mask == 0 || depth > largest {
                largest = depth;
                worst = i;
            }
            mask |= 1 << i;
            if let Some((x, y)) = cam.and_then(|cam| crush_marker(cam, group, f, i)) {
                g.circle(x, y, 6., NIGHT);
                g.fill(rect(x - 3., y - 3., 6., 6.), AMBER);
                let d = (x - g.mx).powi(2) + (y - g.my).powi(2);
                if d < nearest && !g.over(panel) {
                    hover = Some(i);
                    nearest = d;
                }
            }
        }
        if mask == 0 {
            self.inspected = None;
            return;
        }
        let mut slot = self
            .inspected
            .filter(|(revision, i)| *revision == f.topology_revision() && mask & (1 << i) != 0)
            .map(|(_, i)| i)
            .unwrap_or(worst);
        let (x, y) = (panel.x + 12., panel.y);
        g.rounded(panel, 4., BACK);
        if mask.count_ones() > 1 && key(g, rect(x + 181., y + 6., 52., 23.), "NEXT", false) {
            let following = mask & ((u64::MAX << slot) << 1);
            slot = if following == 0 { mask } else { following }.trailing_zeros() as usize;
            self.inspected = Some((f.topology_revision(), slot));
        }
        let slot = hover.unwrap_or(slot);
        if let Some((x, y)) = cam.and_then(|cam| crush_marker(cam, group, f, slot)) {
            // A square bracket distinguishes this part from the joint ring.
            for dx in [-1., 1.] {
                for dy in [-1., 1.] {
                    let corner = (x + dx * 10., y + dy * 10.);
                    stroke(g, corner, (x + dx * 4., corner.1), AMBER, 2.);
                    stroke(g, corner, (corner.0, y + dy * 4.), AMBER, 2.);
                }
            }
        }
        let label = &group.instances[slot].part.spec().label;
        g.txt(
            x,
            y + 10.,
            12.,
            AMBER,
            BOLD,
            format_args!("CRUSH  {:02}", slot + 1),
        );
        g.txt(
            x + 78.,
            y + 10.,
            12.,
            WHITE,
            BOLD,
            format_args!("{label:.13}"),
        );
        let fold = folds[slot];
        let mut folded = 0;
        let mut bent = 0;
        for loss in fold.fins {
            match loss {
                u8::MAX => folded += 1,
                0 => (),
                _ => bent += 1,
            }
        }
        well(g, rect(x - 4., y + 33., 240., 39.));
        for (dx, heading, depth) in [
            (32., "SHORTER", fold.axial),
            (111., "NARROWER", 2. * fold.radial()),
        ] {
            g.center(x + dx, y + 36., 10., SILVER, BOLD, heading);
            if depth == 0. {
                g.center(x + dx, y + 51., 13., DIM, MONO, "0 mm");
            } else if depth < 0.001 {
                g.center(x + dx, y + 51., 13., WHITE, MONO, "<1 mm");
            } else {
                g.center(
                    x + dx,
                    y + 51.,
                    13.,
                    WHITE,
                    MONO,
                    format_args!("{:.0} mm", depth * 1000.),
                );
            }
        }
        let cx = x + 194.;
        let heading = if folded > 0 && bent > 0 {
            "FOLD / BEND"
        } else {
            "FINS"
        };
        g.center(cx, y + 36., 10., SILVER, BOLD, heading);
        let cy = y + 51.;
        match (folded, bent) {
            (0, 0) => g.center(cx, cy, 13., DIM, MONO, "--"),
            (0, n) => g.center(cx, cy, 12., AMBER, BOLD, format_args!("{n} BENT")),
            (n, 0) => g.center(cx, cy, 12., AMBER, BOLD, format_args!("{n} FOLDED")),
            (m, n) => g.center(cx, cy, 13., AMBER, MONO, format_args!("{m} / {n}")),
        }
    }
}
