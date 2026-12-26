use super::*;

fn load_color(fraction: f64) -> Color {
    if fraction >= 1. {
        RED
    } else if fraction >= 0.75 {
        GOLD
    } else {
        MINT
    }
}

impl Preview {
    fn structure(&self) -> &FrameTest {
        self.frame.as_deref().expect("sampled frame")
    }

    pub(super) fn displacement(&self, i: usize) -> Vec3 {
        self.structure()
            .deflection(i)
            .expect("visible slot")
            .translation
    }

    pub(super) fn frame_plot(&self, g: &mut Canvas, r: Rect) {
        let x = r.x + PAD;
        let end = r.right() - PAD;
        let test = self.structure();
        let s = test.stress();
        g.txt(x, r.y + 52., 15., WHITE, BOLD, "PEAK LOAD");
        g.right(
            end,
            r.y + 49.,
            18.,
            load_color(s.utilization),
            MONO,
            format_args!("{:.1}%", s.utilization * 100.),
        );
        g.txt(x, r.y + 82., 13., STEEL, NORMAL, "Peak center flex");
        g.right(
            end,
            r.y + 80.,
            15.,
            CYAN,
            MONO,
            format_args!("{:.3} mm", s.flex * 1000.),
        );
        g.txt(x, r.y + 107., 13., STEEL, NORMAL, "Elastic energy");
        quantity(g, end, r.y + 106., s.elastic_energy, "J", GOLD);

        let b = rect(x - 4., r.y + 140., end - x + 8., 182.);
        well(g, b);
        g.txt(x + 6., b.y + 12., 12., WHITE, BOLD, "HIGHEST LOAD");
        if let Some(link) = test.worst() {
            let [a, c] = link.slots;
            g.right(
                end - 6.,
                b.y + 11.,
                14.,
                CYAN,
                MONO,
                format_args!("#{:02} / #{:02}", a + 1, c + 1),
            );
            for (i, (label, value)) in [("Fitting", link.fitting_ratio), ("Wall", link.wall_ratio)]
                .into_iter()
                .enumerate()
            {
                let y = b.y + 42. + i as f32 * 43.;
                let tint = load_color(value);
                g.txt(x + 6., y, 13., STEEL, NORMAL, label);
                g.right(
                    end - 6.,
                    y,
                    14.,
                    tint,
                    MONO,
                    format_args!("{:.1}%", value * 100.),
                );
                let bar = rect(x + 6., y + 21., end - x - 12., 6.);
                g.fill(bar, 0x354752ff);
                g.fill(
                    rect(bar.x, bar.y, bar.w * value.clamp(0., 1.) as f32, bar.h),
                    tint,
                );
            }
            for (i, (label, value, unit)) in [
                ("Joint force", link.force.len(), "N"),
                ("Joint couple", link.torque.len(), "Nm"),
            ]
            .into_iter()
            .enumerate()
            {
                let y = b.y + 128. + i as f32 * 23.;
                g.txt(x + 6., y, 13., STEEL, NORMAL, label);
                quantity(g, end - 6., y, value, unit, WHITE);
            }
        } else {
            g.txt(
                x + 6.,
                b.y + 52.,
                14.,
                STEEL,
                NORMAL,
                "No connections on this stage",
            );
        }
        let (status, tint) = if s.utilization >= 1. {
            ("Yield reached", RED)
        } else {
            ("Below yield", MINT)
        };
        g.txt(x, r.y + 335., 14., tint, BOLD, status);
        g.right(end, r.y + 336., 12., STEEL, NORMAL, "100% = first yield");
        g.txt(
            x,
            r.y + 361.,
            12.,
            STEEL,
            NORMAL,
            "Static air loads in free flight",
        );
        g.txt(
            x,
            r.y + 380.,
            12.,
            STEEL,
            NORMAL,
            "No thrust, vibration or damage",
        );
    }

    pub(super) fn part_flex(&self, g: &mut Canvas, block: Rect, slot: usize) {
        let instance = self.instances[slot];
        let flex = self.structure().deflection(slot).expect("selected slot");
        let x = block.x + 12.;
        let end = block.right() - 12.;
        let dry = instance
            .wing
            .map_or_else(|| instance.hardware().dry, |w| w.dry());
        let y = block.y + 78.;
        for (i, (label, v, unit, digits)) in [
            ("Displacement", flex.translation.len() * 1000., "mm", 3),
            ("Rotation", flex.rotation.len().to_degrees(), "deg", 3),
            ("Dry mass", dry, "kg", 1),
        ]
        .into_iter()
        .enumerate()
        {
            let line = y + i as f32 * 26.;
            g.txt(x, line, 13., STEEL, NORMAL, label);
            g.right(
                end,
                line - 1.,
                14.,
                CYAN,
                MONO,
                format_args!("{v:.digits$} {unit}"),
            );
        }
        g.txt(x, y + 78., 13., STEEL, NORMAL, "Frame");
        if let Some(shape) = instance
            .tank
            .or_else(|| craft::TankShape::for_part(instance.part))
            && !instance.part.booster()
        {
            g.right(
                end,
                y + 77.,
                14.,
                GOLD,
                MONO,
                format_args!("{}%", shape.frame_pct),
            );
        } else {
            g.right(end, y + 77., 14., STEEL, MONO, "Fixed");
        }
        g.fill(rect(x, block.y + 187., end - x, 1.), 0x47565fff);
        g.center(
            block.cx(),
            block.y + 198.,
            12.,
            STEEL,
            NORMAL,
            "Displacement excludes bulk motion",
        );
    }
}
