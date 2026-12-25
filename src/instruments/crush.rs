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
        let mut mask = astral_explorers::craft::Slots::new();
        let mut largest = 0.;
        let mut worst = 0;
        let mut hover = None;
        let mut nearest = 15_f32.powi(2);
        for (i, fold) in folds.iter().enumerate() {
            if *fold == flight::PartCrush::default() {
                continue;
            }
            let depth = (fold.axial + fold.removed_length(group.instances[i].hardware()) as f32)
                .max(2. * fold.radial());
            if mask.is_empty() || depth > largest {
                largest = depth;
                worst = i;
            }
            mask.insert(i);
            if let Some((x, y)) = cam.and_then(|cam| cam.part_anchor(f, i)) {
                g.circle(x, y, 6., NIGHT);
                g.fill(rect(x - 3., y - 3., 6., 6.), AMBER);
                let d = (x - g.mx).powi(2) + (y - g.my).powi(2);
                if d < nearest && !g.over(panel) {
                    hover = Some(i);
                    nearest = d;
                }
            }
        }
        if mask.is_empty() {
            self.inspected = None;
            return;
        }
        let mut slot = self
            .inspected
            .filter(|(revision, i)| *revision == f.topology_revision() && mask.contains(*i))
            .map(|(_, i)| i)
            .unwrap_or(worst);
        let (x, y) = (panel.x + 12., panel.y);
        g.rounded(panel, 4., BACK);
        if mask.len() > 1 && key(g, rect(x + 181., y + 6., 52., 23.), "NEXT", false) {
            slot = mask
                .iter()
                .find(|&i| i > slot)
                .or_else(|| mask.first())
                .unwrap();
            self.inspected = Some((f.topology_revision(), slot));
        }
        let slot = hover.unwrap_or(slot);
        if let Some((x, y)) = cam.and_then(|cam| cam.part_anchor(f, slot)) {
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
            (
                32.,
                "SHORTER",
                fold.axial + fold.removed_length(group.instances[slot].hardware()) as f32,
            ),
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
        if fold.section != flight::ShellSection::Whole {
            g.center(cx, y + 36., 10., SILVER, BOLD, "WALL");
            g.center(cx, y + 51., 13., RED, BOLD, "TORN");
            return;
        }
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
