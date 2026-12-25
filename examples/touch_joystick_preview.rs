//! Neutral shape-only touch widget preview. No app or simulation is constructed.
//! cargo run --locked --no-default-features --example touch_joystick_preview -- target/touch-widget
use astral_explorers::{
    render::{Header, RecordedFrame, Shape},
    touch_joystick::{Corner, Insets, Joystick, Layout, Phase, Point, Primitive},
};
use std::{fmt::Write as _, fs, io, path::Path};

const SEGMENTS: usize = 64;
const BACK: u32 = 0x202d39ff;
const SAFE: u32 = 0xa3b2c340;

struct Sample {
    name: &'static str,
    title: &'static str,
    width: f32,
    height: f32,
    safe: Insets,
    corner: Corner,
    drag: Option<[f32; 2]>,
    cancel: bool,
}

fn samples() -> [Sample; 5] {
    let phone = Insets {
        top: 44.,
        bottom: 34.,
        ..Insets::default()
    };
    [
        Sample {
            name: "phone-idle",
            title: "Portrait · idle",
            width: 390.,
            height: 844.,
            safe: phone,
            corner: Corner::LowerLeft,
            drag: None,
            cancel: false,
        },
        Sample {
            name: "phone-drag",
            title: "Portrait · held",
            width: 390.,
            height: 844.,
            safe: phone,
            corner: Corner::LowerLeft,
            drag: Some([0.80, 0.60]),
            cancel: false,
        },
        Sample {
            name: "phone-cancelled",
            title: "Portrait · cancelled",
            width: 390.,
            height: 844.,
            safe: phone,
            corner: Corner::LowerLeft,
            drag: Some([0.90, -0.90]),
            cancel: true,
        },
        Sample {
            name: "landscape-drag",
            title: "Landscape · held",
            width: 844.,
            height: 390.,
            safe: Insets {
                left: 44.,
                right: 44.,
                bottom: 21.,
                ..Insets::default()
            },
            corner: Corner::LowerLeft,
            drag: Some([-0.60, 0.40]),
            cancel: false,
        },
        Sample {
            name: "tablet-right",
            title: "Tablet · right corner",
            width: 1024.,
            height: 768.,
            safe: Insets {
                top: 24.,
                bottom: 20.,
                ..Insets::default()
            },
            corner: Corner::LowerRight,
            drag: Some([-0.75, -0.55]),
            cancel: false,
        },
    ]
}

fn joystick(s: &Sample) -> Joystick {
    let mut j = Joystick::default();
    let l = Layout::in_viewport(s.width, s.height, s.safe, s.corner).unwrap();
    j.set_layout(Some(l));
    if let Some([x, y]) = s.drag {
        let at = l.center();
        assert!(j.handle(23, at, Phase::Down));
        assert!(j.handle(
            23,
            Point::new(at.x + x * l.travel(), at.y - y * l.travel()),
            Phase::Move,
        ));
    }
    if s.cancel {
        assert_eq!(j.cancel(), Some(23));
    }
    j
}

fn triangle(out: &mut Vec<Shape>, points: [Point; 3], color: u32) {
    out.extend(points.map(|p| Shape {
        x: p.x,
        y: p.y,
        color,
    }));
}

fn quad(out: &mut Vec<Shape>, p: [Point; 4], color: u32) {
    triangle(out, [p[0], p[1], p[2]], color);
    triangle(out, [p[0], p[2], p[3]], color);
}

fn circle_point(p: Point, r: f32, i: usize) -> Point {
    let a = i as f32 / SEGMENTS as f32 * std::f32::consts::TAU;
    let (sin, cos) = a.sin_cos();
    Point::new(p.x + r * cos, p.y + r * sin)
}

fn shape(out: &mut Vec<Shape>, primitive: Primitive) {
    match primitive {
        Primitive::Disk { at, radius, color } => {
            for i in 0..SEGMENTS {
                triangle(
                    out,
                    [
                        at,
                        circle_point(at, radius, i),
                        circle_point(at, radius, (i + 1) % SEGMENTS),
                    ],
                    color,
                );
            }
        }
        Primitive::Ring {
            at,
            radius,
            width,
            color,
        } => {
            let inner = (radius - width * 0.5).max(0.);
            let outer = radius + width * 0.5;
            for i in 0..SEGMENTS {
                let next = (i + 1) % SEGMENTS;
                quad(
                    out,
                    [
                        circle_point(at, inner, i),
                        circle_point(at, outer, i),
                        circle_point(at, outer, next),
                        circle_point(at, inner, next),
                    ],
                    color,
                );
            }
        }
        Primitive::Line {
            from,
            to,
            width,
            color,
        } => {
            let dx = to.x - from.x;
            let dy = to.y - from.y;
            let len = dx.hypot(dy);
            if len == 0. {
                return;
            }
            let x = -dy / len * width * 0.5;
            let y = dx / len * width * 0.5;
            quad(
                out,
                [
                    Point::new(from.x + x, from.y + y),
                    Point::new(to.x + x, to.y + y),
                    Point::new(to.x - x, to.y - y),
                    Point::new(from.x - x, from.y - y),
                ],
                color,
            )
        }
    }
}

fn frame(s: &Sample, j: &Joystick) -> RecordedFrame {
    let mut scene = [0.; 92];
    scene[0] = s.width;
    scene[1] = s.height;
    // Scene mode zero: ordinary neutral HUD shapes, no world/vehicle data.
    let mut out = RecordedFrame {
        header: Header {
            pixels: [2 * s.width as u32, 2 * s.height as u32],
            viewport: [s.width, s.height],
            revision: 1,
            active_count: 0,
            active_flex: 0,
            scene,
        },
        shapes: Vec::with_capacity(2600),
        glyphs: vec![],
        vertices: vec![],
        indices: vec![],
        draws: vec![],
        poses: vec![],
        terrain: vec![],
        trees: vec![],
        sprites: vec![],
        effects: vec![],
        albedo: vec![],
        thumbnails: vec![],
        thumbnail_pixels: vec![],
        portraits: vec![],
        portrait_draws: vec![],
    };
    quad(
        &mut out.shapes,
        [
            Point::new(0., 0.),
            Point::new(s.width, 0.),
            Point::new(s.width, s.height),
            Point::new(0., s.height),
        ],
        BACK,
    );
    let a = Point::new(s.safe.left + 0.5, s.safe.top + 0.5);
    let c = Point::new(s.width - s.safe.right - 0.5, s.height - s.safe.bottom - 0.5);
    let b = Point::new(c.x, a.y);
    let d = Point::new(a.x, c.y);
    for (from, to) in [(a, b), (b, c), (c, d), (d, a)] {
        shape(
            &mut out.shapes,
            Primitive::Line {
                from,
                to,
                width: 1.,
                color: SAFE,
            },
        );
    }
    j.paint(|p| shape(&mut out.shapes, p));
    out
}

fn rgb(c: u32) -> u32 {
    c >> 8
}

fn opacity(c: u32) -> f32 {
    (c & 255) as f32 / 255.
}

fn svg_primitive(svg: &mut String, p: Primitive) {
    match p {
        Primitive::Disk { at, radius, color } => write!(
            svg,
            r##"<circle cx="{:.3}" cy="{:.3}" r="{radius:.3}" fill="#{:06x}" fill-opacity="{:.3}"/>"##,
            at.x,
            at.y,
            rgb(color),
            opacity(color)
        )
        .unwrap(),
        Primitive::Ring {
            at,
            radius,
            width,
            color,
        } => write!(
            svg,
            r##"<circle cx="{:.3}" cy="{:.3}" r="{radius:.3}" fill="none" stroke="#{:06x}" stroke-width="{width:.3}" stroke-opacity="{:.3}"/>"##,
            at.x,
            at.y,
            rgb(color),
            opacity(color)
        )
        .unwrap(),
        Primitive::Line {
            from,
            to,
            width,
            color,
        } => write!(
            svg,
            r##"<line x1="{:.3}" y1="{:.3}" x2="{:.3}" y2="{:.3}" stroke="#{:06x}" stroke-width="{width:.3}" stroke-opacity="{:.3}"/>"##,
            from.x,
            from.y,
            to.x,
            to.y,
            rgb(color),
            opacity(color)
        )
        .unwrap(),
    }
}

/// A contact sheet of the same callback primitives as the replay records.
/// The labels describe only neutral touch state, not gameplay commands.
fn svg(samples: &[Sample]) -> String {
    let mut out = String::from(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="1250" height="730" viewBox="0 0 1250 730">
<rect width="1250" height="730" fill="#10161c"/>
<text x="28" y="39" font-family="sans-serif" font-size="23" font-weight="bold" fill="#eff4f8">TOUCH JOYSTICK · neutral preview</text>
<text x="28" y="65" font-family="sans-serif" font-size="13" fill="#a3b2c3">Logical points / safe-area boundaries / fixed circular range</text>"##,
    );
    let panels = [
        (24., 99., 0.42),
        (218., 99., 0.42),
        (412., 99., 0.42),
        (28., 493., 0.39),
        (652., 99., 0.55),
    ];
    for (s, (x, y, scale)) in samples.iter().zip(panels) {
        let j = joystick(s);
        let [axis_x, axis_y] = j.axes();
        write!(
            out,
            r##"<text x="{x}" y="{}" font-family="sans-serif" font-size="12" fill="#eff4f8">{}</text>
<g transform="translate({x},{y}) scale({scale})">
<rect width="{}" height="{}" rx="12" fill="#{:06x}"/>
<rect x="{}" y="{}" width="{}" height="{}" fill="none" stroke="#a3b2c3" stroke-opacity="0.3" stroke-width="1.5" stroke-dasharray="8 8"/>"##,
            y - 8.,
            s.title,
            s.width,
            s.height,
            rgb(BACK),
            s.safe.left,
            s.safe.top,
            s.width - s.safe.left - s.safe.right,
            s.height - s.safe.top - s.safe.bottom,
        ).unwrap();
        j.paint(|primitive| svg_primitive(&mut out, primitive));
        write!(
            out,
            r##"</g><text x="{x}" y="{}" font-family="monospace" font-size="11" fill="#74cbff">X {axis_x:+.2}   Y {axis_y:+.2}</text>"##,
            y + scale * s.height + 17.,
        )
        .unwrap();
    }
    out.push_str("</svg>");
    out
}

fn write_previews(dir: &Path) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let s = samples();
    let mut idle = None;
    for sample in &s {
        let j = joystick(sample);
        let image = frame(sample, &j);
        let encoded = image.encode()?;
        assert_eq!(RecordedFrame::decode(&encoded)?, image);
        if sample.name == "phone-idle" {
            idle = Some(encoded.clone());
        }
        if sample.cancel {
            assert_eq!(Some(&encoded), idle.as_ref());
        }
        fs::write(dir.join(format!("{}.kfr", sample.name)), encoded)?;
    }
    fs::write(dir.join("joystick.svg"), svg(&s))?;
    Ok(())
}

fn main() -> io::Result<()> {
    let dest = std::env::args_os()
        .nth(1)
        .unwrap_or_else(|| "target/touch-widget".into());
    write_previews(Path::new(&dest))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shape_only_preview_codec_and_cancel_restore() {
        let items = samples();
        for s in &items {
            let j = joystick(s);
            let f = frame(s, &j);
            assert!(!f.shapes.is_empty());
            assert!(f.vertices.is_empty() && f.indices.is_empty() && f.terrain.is_empty());
            assert_eq!(RecordedFrame::decode(&f.encode().unwrap()).unwrap(), f);
        }
        let a = frame(&items[0], &joystick(&items[0])).encode().unwrap();
        let b = frame(&items[1], &joystick(&items[1])).encode().unwrap();
        let c = frame(&items[2], &joystick(&items[2])).encode().unwrap();
        assert_ne!(a, b);
        assert_eq!(a, c);
    }
}
