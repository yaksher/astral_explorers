//! Exterior pressure doors. The hatch mount is shared with the EVA controller.
use super::*;
use astral_explorers::craft::HatchMount;

pub(crate) fn append_hatches(
    out: &mut Mesh,
    instances: &[Instance],
    damage: &[u8],
    folds: &[PartCrush],
    open: Option<usize>,
    glazed: Option<usize>,
) {
    for (slot, &instance) in instances.iter().enumerate() {
        let Some(hatch) = instance.boarding_hatch() else {
            continue;
        };
        if glazed == Some(slot) || damage.get(slot) == Some(&100) {
            continue;
        }
        let first = out.vertices.len();
        let fold = folds.get(slot).copied().unwrap_or_default();
        let mut b = Builder {
            out,
            origin: [0.; 3],
            part: u32::from(instance.floating) << 28,
            sides: 8,
        };
        if instance.part == Part::WrenCabin {
            b.wren_door(instance, open == Some(slot));
        } else {
            b.pressure_door(instance, hatch, fold, open == Some(slot));
        }
        for v in &mut b.out.vertices[first..] {
            v.slot = slot as u32;
            v.logical = instance.index as u32;
        }
    }
}

impl Builder<'_> {
    fn pressure_door(
        &mut self,
        instance: Instance,
        hatch: HatchMount,
        fold: PartCrush,
        open: bool,
    ) {
        let panel = hatch.panel;
        let (w, h) = (panel.width, panel.height);
        let threshold = hatch.deformed_threshold(fold);
        let mount = instance.transform();
        let point = |[x, y]: [f32; 2], depth: f32| {
            let z = depth + panel.depth(y);
            mount.point(std::array::from_fn(|i| {
                threshold[i] + hatch.right[i] * x + hatch.up[i] * y + hatch.out[i] * z
            }))
        };
        let edge = w * 0.5;
        let bevel = 0.115 * w.min(h);
        let outline = [
            [-edge + bevel, 0.],
            [edge - bevel, 0.],
            [edge, bevel],
            [edge, h * 0.25],
            [edge, h * 0.5],
            [edge, h * 0.75],
            [edge, h - bevel],
            [edge - bevel, h],
            [-edge + bevel, h],
            [-edge, h - bevel],
            [-edge, h * 0.75],
            [-edge, h * 0.5],
            [-edge, h * 0.25],
            [-edge, bevel],
        ];
        let inset = |[x, y]: [f32; 2], factor: f32| [x * factor, (y - h * 0.5) * factor + h * 0.5];
        let skirt = outline.map(|p| point(p, -0.12));
        let rim = outline.map(|p| point(p, 0.093));
        let lip = outline.map(|p| point(inset(p, 0.88), 0.093));
        let recess = outline.map(|p| point(inset(p, 0.84), 0.044));
        let center = [0., h * 0.5];
        let (sin, cos) = if open { 2.48_f32.sin_cos() } else { (0., 1.) };
        let hinge = -0.43 * w;
        let leaf_point = |[x, y]: [f32; 2], depth: f32| {
            let wing = x - hinge;
            point(
                [hinge + wing * cos - depth * sin, y],
                0.105 + wing * sin + depth * cos,
            )
        };
        let leaf = outline.map(|p| leaf_point(inset(p, 0.83), 0.017));
        let back = outline.map(|p| leaf_point(inset(p, 0.83), -0.018));
        for i in 0..outline.len() {
            let j = (i + 1) % outline.len();
            self.face([skirt[i], skirt[j], rim[j], rim[i]], IRON);
            self.face([rim[i], rim[j], lip[j], lip[i]], STEEL);
            self.face([lip[i], lip[j], recess[j], recess[i]], INK);
            self.facet([point(center, 0.044), recess[i], recess[j]], BLACK);
            self.face([back[i], back[j], leaf[j], leaf[i]], IRON);
            self.facet([leaf_point(center, 0.017), leaf[i], leaf[j]], PANEL);
            if open {
                self.facet([leaf_point(center, -0.018), back[j], back[i]], STEEL);
            }
        }
        let fitting = w.min(h);
        for y in [0.25 * h, 0.75 * h] {
            let end = 0.075 * h;
            self.tube(
                point([hinge, y - end], 0.118),
                point([hinge, y + end], 0.118),
                0.033 * fitting,
                IRON,
            );
        }
        let handle = |x, z| leaf_point([x * w, 0.46 * h], z);
        self.tube(
            handle(0.14, 0.054),
            handle(0.32, 0.054),
            0.022 * fitting,
            GOLD,
        );
        for x in [0.14, 0.32] {
            self.tube(handle(x, 0.015), handle(x, 0.054), 0.023 * fitting, IRON);
        }
        if matches!(instance.part, Part::Capsule | Part::FriendshipCommand) {
            let glass = |x, y| leaf_point([x * w, y * h], 0.023);
            self.face(
                [
                    glass(-0.28, 0.57),
                    glass(0.28, 0.57),
                    glass(0.25, 0.80),
                    glass(-0.25, 0.80),
                ],
                0x1d3850ff,
            );
        }
    }
}
