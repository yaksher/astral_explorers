//! A size tray replaces only the selected slider. The window doesn't jump
//! and even a small display can reach every installed diameter.
use super::*;
use std::collections::BTreeMap;

pub(in crate::editor) fn candidates(parts: &[craft::Instance], range: (i32, i32)) -> Vec<i32> {
    // Count one vote per stock part per distinct circular face. Imported
    // libraries and the order in which the picker is filtered have no vote.
    static STOCK: std::sync::OnceLock<Vec<i32>> = std::sync::OnceLock::new();
    let stock = STOCK.get_or_init(|| {
        let mut counts = BTreeMap::new();
        for &p in craft::parts() {
            if !p.axial() || p.spec().imported {
                continue;
            }
            let h = Config::for_part(p).hardware(p);
            let [a, b] = [h.top_width, h.bottom_width].map(TankShape::micrometres);
            *counts.entry(a).or_insert(0usize) += 1;
            if b != a {
                *counts.entry(b).or_default() += 1;
            }
        }
        let mut sizes: Vec<_> = counts.into_iter().collect();
        sizes.sort_by_key(|&(d, n)| (std::cmp::Reverse(n), d));
        sizes.into_iter().map(|(d, _)| d).collect()
    });
    let valid = |d: &i32| (range.0..=range.1).contains(d);
    let mut result = Vec::new();
    // Custom faces precede fixed-size fittings. Repeated symmetry copies
    // and cylindrical ends contribute just one button.
    for custom in [true, false] {
        for &v in parts {
            if custom && let Some(engine) = v.engine {
                for r in [engine.radius_at(v.part, 0.), engine.exit_radius(v.part)] {
                    let d = (2e6 * r).round() as i32;
                    if valid(&d) && !result.contains(&d) {
                        result.push(d);
                    }
                }
            }
            if !v.part.axial()
                || custom != (v.tank.is_some() || v.separator.is_some() || v.fairing.is_some())
            {
                continue;
            }
            let h = v.hardware();
            let values = if let Some(t) = v.tank {
                [t.top_um, t.bottom_um]
            } else if let Some(r) = v.separator {
                [r.diameter_um; 2]
            } else if let Some(f) = v.fairing {
                [i32::from(f.diameter_cm) * 10_000; 2]
            } else {
                [h.top_width, h.bottom_width].map(TankShape::micrometres)
            };
            for d in values.into_iter().filter(valid) {
                if !result.contains(&d) {
                    result.push(d);
                }
            }
        }
    }
    for &d in stock.iter().filter(|d| valid(d)) {
        if result.len() >= 3 {
            break;
        }
        if !result.contains(&d) {
            result.push(d);
        }
    }
    result
}

pub(in crate::editor) fn label(bar: Rect) -> Rect {
    rect(bar.x - 40., bar.y - 21., 116., 20.)
}
pub(in crate::editor) fn button(bar: Rect, slot: usize) -> Rect {
    rect(
        bar.x + slot as f32 * (bar.w + 4.) / 3.,
        bar.y,
        (bar.w - 8.) / 3.,
        bar.h,
    )
}

impl Field {
    pub(super) fn sizes(self) -> bool {
        matches!(
            self,
            TopDiameter | BottomDiameter | CaseDiameter | RingDiameter | FairDiameter | NoseTip
        )
    }

    pub(super) fn templates(self, parts: &[craft::Instance]) -> Vec<i32> {
        let (lo, hi) = self.range();
        let scale = if self == FairDiameter { 10_000 } else { 1 };
        let mut sizes = candidates(parts, (lo * scale, hi * scale));
        if self == NoseTip {
            // Most stock joints are wider than the permitted tip range.
            for size in [lo, (lo + hi) / 2, hi] {
                if sizes.len() < 3 && !sizes.contains(&size) {
                    sizes.push(size);
                }
            }
        }
        if scale > 1 {
            for d in &mut sizes {
                *d = (*d + scale / 2) / scale;
            }
            let mut seen = std::collections::BTreeSet::new();
            sizes.retain(|d| seen.insert(*d));
        }
        sizes
    }

    pub(super) fn draw_tray(
        self,
        g: &mut Canvas,
        bar: Rect,
        parts: &[craft::Instance],
        page: usize,
        current: i32,
    ) {
        let sizes = self.templates(parts);
        if sizes.len() > 3 {
            key(g, step_key(bar, false), "<", false);
            key(g, step_key(bar, true), ">", false);
        }
        for (slot, &v) in sizes.iter().skip(page * 3).take(3).enumerate() {
            let b = button(bar, slot);
            let um = if self == FairDiameter { v * 10_000 } else { v };
            let label = format!("{:.6}", TankShape::metres(um));
            let label = label.trim_end_matches('0').trim_end_matches('.');
            key(g, b, "", current == v);
            let size = (12. * (b.w - 6.) / crate::platform::measure(label, 12., MONO)).min(12.);
            g.center(
                b.cx(),
                b.cy() - size * 0.63,
                size,
                if current == v { MINT } else { WHITE },
                MONO,
                label,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn templates_fill_with_popular_stock_then_keep_all_ship_sizes() {
        let fallback = CaseDiameter.templates(&[]);
        assert_eq!(fallback.len(), 3);
        assert_eq!(NoseTip.templates(&[]).len(), 3);
        let c = Craft::decode("KSP15 0 Ba[1.112345:1.905:2:M]Ba[2.15:2.45:2:M]").unwrap();
        let r = c.check();
        for field in [TopDiameter, BottomDiameter, CaseDiameter, RingDiameter] {
            assert_eq!(
                field.templates(r.instances()),
                [1_112_345, 1_905_000, 2_150_000, 2_450_000]
            );
        }
        assert_eq!(FairDiameter.templates(r.instances()), [191, 215, 245]);
    }
}
