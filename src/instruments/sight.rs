//! Project the target face into the local ring plane. The dot and the
//! estimate can be much farther from centre than the display can show.
use super::target::VIOLET;
use super::*;
use flight::PortAlignment;

const RADIUS: f32 = 38.;
const LIMIT: f32 = 14.;

fn marker(origin: (f32, f32), [x, y]: [f64; 2]) -> (f32, f32) {
    let scale =
        (f64::from(LIMIT) / PortAlignment::GAP_LIMIT).min(f64::from(RADIUS - 5.) / x.hypot(y));
    (origin.0 + (x * scale) as f32, origin.1 - (y * scale) as f32)
}

fn diamond(g: &mut Canvas, (x, y): (f32, f32), color: Color) {
    for a in [-1., 1.] {
        for b in [-1., 1.] {
            g.line((x + a * 6., y), (x, y + b * 6.), 1.8, color);
        }
    }
}

fn value(
    g: &mut Canvas,
    r: Rect,
    y: f32,
    label: &str,
    reading: impl std::fmt::Display,
    ink: Color,
) {
    g.txt(r.x + 115., r.y + y + 1., 10., SILVER, BOLD, label);
    g.right(r.right() - 10., r.y + y, 12., ink, MONO, reading);
}

pub(super) fn draw(g: &mut Canvas, f: &flight::Flight, p: PortAlignment, left: f32, top: f32) {
    if f.docked() || p.gap > PortAlignment::SIGHT_RANGE || left < 495. {
        return;
    }
    let r = rect(left - 234., top, 229., 116.);
    panel(g, r);
    well(g, rect(r.x + 5., r.y + 5., r.w - 10., r.h - 10.));
    let center = (r.x + 57., r.cy());
    let (x, y) = center;
    g.circle(x, y, RADIUS, NIGHT);
    g.ring(x, y, RADIUS, 1., METAL);
    g.ring(x, y, LIMIT, 1.2, 0x6accacdd);
    for (dx, dy, key) in [(-1., 0., "J"), (1., 0., "L"), (0., -1., "U"), (0., 1., "O")] {
        let at = |d| (x + d * dx, y + d * dy);
        g.line(at(3.), at(RADIUS), 1., METAL);
        g.line(at(RADIUS - 4.), at(RADIUS), 1.5, SILVER);
        if p.forward && f.has_rcs() {
            let (kx, ky) = at(46.);
            g.center(
                kx,
                ky - 5.,
                10.,
                if f.rcs() { MINT } else { MUTED },
                MONO,
                key,
            );
        }
    }
    let now = marker(center, p.offset);
    let ok = |ready| if ready { MINT } else { AMBER };
    if let Some((eta, miss)) = p.intercept() {
        g.txt(r.x + 115., r.y + 11., 10., SILVER, BOLD, "PORT ETA");
        let arrival = marker(center, miss);
        let distance = miss[0].hypot(miss[1]);
        let ink = ok(distance <= PortAlignment::GAP_LIMIT);
        if (arrival.0 - now.0).hypot(arrival.1 - now.1) > 6. {
            g.line(now, arrival, 1., ink);
        }
        diamond(g, arrival, ink);
        g.right(
            r.right() - 10.,
            r.y + 10.,
            12.,
            VIOLET,
            MONO,
            format_args!("{eta:.1} s"),
        );
        if distance < 1. {
            value(
                g,
                r,
                32.,
                "MISS",
                format_args!("{:.1} cm", distance * 100.),
                ink,
            );
        } else {
            value(g, r, 32., "MISS", format_args!("{distance:.1} m"), ink);
        }
    } else {
        g.txt(r.x + 115., r.y + 11., 10., SILVER, BOLD, "PORT");
        let (status, ink) = if p.behind() {
            ("BEHIND", AMBER)
        } else {
            ("NO ETA", SILVER)
        };
        g.right(r.right() - 10., r.y + 10., 11., ink, MONO, status);
        value(g, r, 32., "MISS", "--", MUTED);
    }
    g.line(
        (r.x + 115., r.y + 26.),
        (r.right() - 10., r.y + 26.),
        1.,
        METAL,
    );
    value(
        g,
        r,
        51.,
        "DRIFT",
        format_args!("{:.2} m/s", p.drift),
        ok(p.drift <= PortAlignment::DRIFT_LIMIT),
    );
    value(
        g,
        r,
        70.,
        "TILT",
        format_args!("{:.1} deg", p.tilt().to_degrees()),
        ok(p.facing()),
    );
    value(
        g,
        r,
        89.,
        "SPIN",
        format_args!("{:.2} rad/s", p.spin),
        ok(p.spin <= PortAlignment::SPIN_LIMIT),
    );
    g.circle(now.0, now.1, 4., NIGHT);
    g.circle(now.0, now.1, 3., VIOLET);
}

#[test]
fn plotted_offset_uses_the_capture_ring_and_keeps_large_misses_in_the_sight() {
    let center = (100., 200.);
    let limit = PortAlignment::GAP_LIMIT;
    assert_eq!(marker(center, [0., 0.]), center);
    assert_eq!(marker(center, [limit, 0.]), (100. + LIMIT, 200.));
    assert_eq!(marker(center, [0., limit]), (100., 200. - LIMIT));
    let (x, y) = marker(center, [-3., -4.]);
    assert!((x - 100.).hypot(y - 200.) <= RADIUS - 4.99);
    assert!(((x - 100.) / (y - 200.) + 0.75).abs() < 1e-5);
}
