//! The green contour and the click use the same complete assembly draft.
use super::*;

type Point = (f32, f32);

fn contour(points: &mut Vec<Point>) -> Vec<Point> {
    points.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    points.dedup();
    let mut hull: Vec<Point> = Vec::new();
    for _ in 0..2 {
        let first = hull.len();
        for &p in points.iter() {
            while hull.len() >= first + 2 {
                let a = hull[hull.len() - 2];
                let b = hull[hull.len() - 1];
                if (b.0 - a.0) * (p.1 - a.1) > (b.1 - a.1) * (p.0 - a.0) {
                    break;
                }
                hull.pop();
            }
            hull.push(p);
        }
        hull.pop();
        points.reverse();
    }
    hull
}

/// Outline each physical piece separately so gaps between copies and
/// branches remain visible. Mesh positions already include the final pose.
pub(in crate::editor) fn outline(g: &mut Canvas, camera: &Camera, held: &craft::Slots, work: Rect) {
    let mut pieces = std::collections::BTreeMap::<_, Vec<Point>>::new();
    for vertex in &g.f.model.mesh.vertices {
        if held.contains(vertex.logical as usize) {
            pieces
                .entry(vertex.slot)
                .or_default()
                .push(project(camera, vertex.pos));
        }
    }
    for points in pieces.values_mut() {
        let hull = contour(points);
        for (&a, &b) in hull.iter().zip(hull.iter().cycle().skip(1)) {
            if work.has(a.0, a.1) && work.has(b.0, b.1) {
                g.line(a, b, 3.4, 0x06251caa);
                g.line(a, b, 1.8, 0x64f69aff);
            }
        }
    }
}

/// Walk both ways along each allowed path, refining the first valid
/// bracket to a single centimetre on hulls or a pixel on picked faces.
/// Keep the search local, including when a large radial group is blocked.
fn nearest<T>(
    directions: usize,
    limit: i16,
    mut probe: impl FnMut(usize, i16) -> Option<T>,
) -> Option<T> {
    let mut last = 0;
    let mut high = 1;
    loop {
        let mut best = None;
        for dir in 0..directions {
            let Some(mut fit) = probe(dir, high) else {
                continue;
            };
            let (mut lo, mut hi) = (last, high);
            while hi - lo > 1 {
                let mid = lo + (hi - lo) / 2;
                if let Some(trial) = probe(dir, mid) {
                    fit = trial;
                    hi = mid;
                } else {
                    lo = mid;
                }
            }
            if best.as_ref().is_none_or(|&(d, _)| hi < d) {
                best = Some((hi, fit));
            }
        }
        if let Some((_, fit)) = best {
            return Some(fit);
        }
        if high >= limit {
            return None;
        }
        last = high;
        high = (high + (high / 2).clamp(1, 12)).min(limit);
    }
}

pub(super) fn nearby<T>(
    target: Placement,
    cursor: Point,
    camera: &Camera,
    grip: &Grip,
    mut test: impl FnMut(Placement) -> Option<T>,
) -> Option<T> {
    use Placement::*;
    let draft = &grip.lifted;
    let parts = draft.report.instances();
    match target {
        Surface { host, offset, .. } | Mirror { host, offset, .. } => {
            let body = parts.iter().find(|v| v.index == host)?;
            let limit = (50. * body.height() - 5.).floor() as i16;
            // Slide along the same generator of the same wall. The actual
            // surface solver follows a tapered radius as depth changes.
            nearest(2, limit.clamp(1, 150), |dir, step| {
                let mut placement = target;
                let pos = offset + if dir == 0 { -step } else { step };
                if pos.abs() > limit {
                    return None;
                }
                match &mut placement {
                    Surface { offset, .. } | Mirror { offset, .. } => *offset = pos,
                    _ => unreachable!(),
                }
                test(placement)
            })
        }
        Skin {
            host,
            copies,
            mirror,
            ..
        } => {
            let mesh = grip.surface_mesh.get()?;
            nearest(4, 48, |dir, step| {
                let ds = f32::from(step);
                let (dx, dy) = [(0., -ds), (0., ds), (-ds, 0.), (ds, 0.)][dir];
                let (slot, point, normal) =
                    mesh.placement_face(camera.ray(cursor.0 + dx, cursor.1 + dy))?;
                let v = *parts.get(slot)?;
                if v.index != host {
                    return None;
                }
                let reflected =
                    draft.craft.mirror_group(host) && parts[..slot].iter().any(|v| v.index == host);
                let socket = craft::Socket::pick(v, point, normal, reflected)?;
                test(Skin {
                    host,
                    copies,
                    mirror,
                    socket,
                })
            })
        }
        // Never break a hard socket constraint to clear an obstruction.
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closest_legal_translation_is_refined_on_both_sides() {
        assert_eq!(
            nearest(2, 120, |d, i| (i >= [29, 28][d]).then_some((d, i))),
            Some((1, 28))
        );
        assert_eq!(nearest(2, 120, |_, i| (i > 120).then_some(i)), None);
        let mut points = vec![(1., 1.), (0., 0.), (1., 0.), (0., 1.), (0.5, 0.4), (1., 0.)];
        assert_eq!(contour(&mut points).len(), 4);
    }
}
