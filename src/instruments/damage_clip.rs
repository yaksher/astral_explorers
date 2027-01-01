//! Clip just the instrument's flat-colored hull and site triangles. Canvas
//! has already expanded strokes, glows and circles into pixel-space vertices.
use super::{Canvas, Rect, Vertex};

pub(super) fn triangles(g: &mut Canvas, start: usize, glass: Rect, output: &mut Vec<Vertex>) {
    let left = glass.x * g.scale;
    let top = glass.y * g.scale;
    let right = glass.right() * g.scale;
    let bottom = glass.bottom() * g.scale;
    let vertices = &mut g.f.vertices;
    if left >= right || top >= bottom {
        vertices.truncate(start);
        return;
    }
    let outside = |p: Vertex| {
        u8::from(p.x < left)
            | u8::from(p.x > right) << 1
            | u8::from(p.y < top) << 2
            | u8::from(p.y > bottom) << 3
    };
    // The usual fitted view needs neither scratch space nor a copy.
    let Some(first) = vertices[start..].iter().position(|&p| outside(p) != 0) else {
        return;
    };
    let start = start + first / 3 * 3;
    output.clear();
    for &tri in vertices[start..].as_chunks::<3>().0 {
        let [a, b, c] = tri.map(outside);
        if a | b | c == 0 {
            output.extend(tri);
        } else if a & b & c == 0 {
            intersect(tri, [left, right, top, bottom], output);
        }
    }
    vertices.truncate(start);
    vertices.extend_from_slice(output);
}

// Each half-plane can add at most one corner to a convex polygon. Split
// the surviving polygon into a fan in place in the original paint order.
fn intersect(tri: [Vertex; 3], edges: [f32; 4], output: &mut Vec<Vertex>) {
    let mut polygon = [tri[0]; 7];
    polygon[..3].copy_from_slice(&tri);
    let mut count = 3;
    for (edge, bound) in edges.into_iter().enumerate() {
        let previous = polygon;
        let points = &previous[..count];
        let coordinate = |p: Vertex| if edge < 2 { p.x } else { p.y };
        let mut a = points[count - 1];
        count = 0;
        for &b in points {
            let (u, v) = (coordinate(a), coordinate(b));
            if (u < bound && v > bound) || (u > bound && v < bound) {
                // Adjacent triangles traverse a shared edge in opposite
                // directions. Always intersect it from its lower coordinate.
                let (lo, hi) = if u < v { (a, b) } else { (b, a) };
                let t = (bound - coordinate(lo)) / (coordinate(hi) - coordinate(lo));
                let mut p = lo;
                if edge < 2 {
                    p.x = bound;
                    p.y += t * (hi.y - lo.y);
                } else {
                    p.y = bound;
                    p.x += t * (hi.x - lo.x);
                }
                polygon[count] = p;
                count += 1;
            }
            if (edge % 2 == 0 && v >= bound) || (edge % 2 == 1 && v <= bound) {
                polygon[count] = b;
                count += 1;
            }
            a = b;
        }
        if count < 3 {
            return;
        }
    }
    for i in 2..count {
        output.extend([polygon[0], polygon[i - 1], polygon[i]]);
    }
}
