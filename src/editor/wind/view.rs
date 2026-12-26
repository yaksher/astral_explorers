use super::*;

type Point = (f32, f32);

fn position(camera: &spatial::Camera, p: Vec3, r: Rect) -> Option<Point> {
    let v = camera.view_point(p);
    let (x, y) = camera.screen(v);
    (v.z > 0.1 && r.has(x, y)).then_some((x, y))
}

fn arrow(g: &mut Canvas, (x, y): Point, delta: Vec3, r: Rect, color: Color) {
    let dx = delta.x as f32;
    let dy = -delta.y as f32;
    let length = dx.hypot(dy);
    if length < 4. {
        return;
    }
    let along = (dx / length, dy / length);
    let mut span = length;
    for (p, d, min, max) in [(x, along.0, r.x, r.right()), (y, along.1, r.y, r.bottom())] {
        if d > 0. {
            span = span.min((max - p) / d);
        }
        if d < 0. {
            span = span.min((min - p) / d);
        }
    }
    if span < 10. {
        return;
    }
    let at = |s: f32, t: f32| (x + s * along.0 - t * along.1, y + s * along.1 + t * along.0);
    let head = (span * 0.4).min(14.);
    let tip = at(span, 0.);
    for (pad, tint) in [(1.8, BLACK), (0., color)] {
        let w = head * 0.43 + pad;
        g.line((x, y), at(span - head * 0.75, 0.), 3. + 2. * pad, tint);
        g.triangle(
            tip,
            at(span - head - pad, w),
            at(span - head - pad, -w),
            tint,
        );
    }
}

// Free-stream markers show direction only. Motion is slowed so it
// remains readable across the full Mach range.
fn stream(g: &mut Canvas, r: Rect, v: Vec3, time: f32, mach: f64) {
    let (dx, dy) = (v.x as f32, -v.y as f32);
    let len = dx.hypot(dy);
    if len < 0.12 || mach == 0. {
        return;
    }
    let (dx, dy) = (dx / len, dy / len);
    let phase = (time * (0.55 + (mach as f32).sqrt()) * len).fract();
    let spacing = r.h / 6.;
    for i in [-2, -1, 1, 2] {
        let x = r.cx() + r.w * 0.15 * i as f32;
        let y = r.cy();
        for j in -3..=2 {
            let pos = spacing * (j as f32 + phase);
            let point = |s: f32, t: f32| (x + (s + pos) * dx - t * dy, y + (s + pos) * dy + t * dx);
            let (u, w) = point(0., 0.);
            if !r.inset(34.).has(u, w) {
                continue;
            }
            let color = alpha(CYAN, if i == 1 || i == -1 { 178 } else { 95 });
            g.line(point(-27., 0.), (u, w), 1.6, color);
            for sign in [-1., 1.] {
                g.line(point(-7., sign * 4.), (u, w), 1.6, color);
            }
        }
    }
}

impl Preview {
    pub(super) fn view(
        &mut self,
        g: &mut Canvas,
        cam: &spatial::Camera,
        work: Rect,
        time: f32,
        open: bool,
    ) -> usize {
        let buttons = rect(work.cx() - 194., work.y + 14., 388., 46.);
        let area = rect(
            work.x + 6.,
            buttons.bottom() + 12.,
            work.w - 12.,
            work.h - 144.,
        );
        let open = open && !self.comparison.as_ref().is_some_and(|c| c.covers(g, work));
        let hover = if open && self.drag.is_none() && !g.i.right_down && g.over(area) {
            cam.pick(g)
        } else {
            None
        };
        if open && self.drag.is_none() && g.clicked(area) {
            self.pinned = hover.filter(|&slot| Some(slot) != self.pinned);
        }
        let [along, up, _] = self.wind.axes();
        stream(g, area, cam.view_vector(along * -1.), time, self.wind.mach);
        if self.page == Page::Mach {
            mach_guide(g, cam, area, self.wind);
        }
        panel(g, buttons);
        let frame = self.page == Page::Frame;
        if frame {
            g.center(
                buttons.cx(),
                buttons.y + 14.,
                14.,
                WHITE,
                BOLD,
                "Frame deflection   /   Enlarged arrows",
            );
        } else {
            for (i, (mode, title)) in [
                (Overlay::Total, "Lift + drag"),
                (Overlay::Parts, "Part forces"),
                (Overlay::Heat, "Heating"),
            ]
            .into_iter()
            .enumerate()
            {
                let b = rect(buttons.x + 7. + i as f32 * 125., buttons.y + 7., 123., 32.);
                if key(g, b, title, mode == self.overlay) {
                    self.overlay = mode;
                }
            }
        }
        // Normalize only the display. Signed values always use the
        // unmodified physical samples, even for asymmetric copies.
        let weight = |s: Site| match self.overlay {
            Overlay::Heat => s.watts,
            _ => s.force.len(),
        };
        let (mut best, mut peak) = (0, 0.);
        for (i, site) in self.tunnel.sites().enumerate() {
            let size = if frame {
                self.displacement(i).len()
            } else {
                weight(site)
            };
            if size > peak {
                best = i;
                peak = size;
            }
        }
        let selected = self.pinned.or(hover).unwrap_or(best);
        spatial::highlight(g, self.pinned, hover);
        let v = &self.current;
        let at = |i: usize| {
            let [x, y, z] = self.instances[i].center();
            let center = Vec3::new(x.into(), y.into(), z.into());
            let point = if self.wind.gear_down {
                center
            } else {
                center
                    + spatial::wheel_offset(
                        &self.instances[i],
                        astral_explorers::flight::Gear::Stowed,
                    )
            };
            position(cam, point, area)
        };
        if frame {
            let scale = 116. / peak.max(1e-9);
            for i in 0..self.instances.len() {
                if let Some(p) = at(i) {
                    let tint = if i == selected { GOLD } else { CYAN };
                    arrow(
                        g,
                        p,
                        cam.view_vector(self.displacement(i)) * scale,
                        area,
                        tint,
                    );
                    g.circle(p.0, p.1, 4., BLACK);
                    g.circle(p.0, p.1, 2.5, tint);
                }
            }
        } else if self.overlay == Overlay::Total {
            if let Some(p) = position(cam, v.center, area) {
                let scale = f64::from((area.h * 0.29).min(area.w * 0.25))
                    / v.drag.abs().max(v.lift.abs()).max(1e-6);
                arrow(g, p, cam.view_vector(along) * (-v.drag * scale), area, CYAN);
                arrow(g, p, cam.view_vector(up) * (v.lift * scale), area, LIFT);
                balance::mass_icon(g, p, 11.);
            }
        } else {
            let scale = peak.max(1e-8).recip();
            for (i, site) in self.tunnel.sites().enumerate() {
                let Some((x, y)) = at(i) else {
                    continue;
                };
                let size = weight(site) * scale;
                if self.overlay == Overlay::Heat {
                    let factor = size.sqrt() as f32;
                    let radius = 4. + factor * 16.;
                    let color = mix(0x486b7dff, HEAT, factor);
                    g.circle(x, y, radius + 1., BLACK);
                    g.circle(x, y, radius, color);
                    g.circle(x, y, radius * 0.6, mix(color, GOLD, factor));
                } else {
                    let d = cam.view_vector(site.force) * (142. * scale);
                    arrow(g, (x, y), d, area, if selected == i { GOLD } else { CYAN });
                    g.circle(x, y, 5., BLACK);
                    g.circle(x, y, 3., CYAN);
                }
            }
        }
        if let Some((x, y)) = at(selected)
            && (frame || hover.is_some() || self.pinned.is_some() || self.overlay != Overlay::Total)
        {
            let d = if x < area.cx() { -1. } else { 1. };
            let tag_x = (x + 90. * d).clamp(area.x + 27., area.right() - 27.);
            g.ring(x, y, 11., 2., WHITE);
            g.line((x + 11. * d, y), (tag_x, y), 1.5, WHITE);
            g.rounded(rect(tag_x - 22., y - 12., 44., 24.), 3., BLACK);
            g.center(
                tag_x,
                y - 8.,
                13.,
                CYAN,
                MONO,
                format_args!("#{:02}", selected + 1),
            );
        }
        let y = work.bottom() - 40.;
        let strip = rect(work.cx() - 210., y - 19., 420., 38.);
        g.rounded(strip, 5., 0x0a161ff1);
        let legend = match self.overlay {
            Overlay::Total => "",
            Overlay::Parts => "Arrows scale with force on each part",
            Overlay::Heat => "Larger markers mean higher heat input",
        };
        if frame {
            g.center(
                strip.cx(),
                y - 9.,
                14.,
                GOLD,
                BOLD,
                format_args!(
                    "Selected   #{:02}    /    {:.3} mm at part center",
                    selected + 1,
                    self.displacement(selected).len() * 1000.
                ),
            );
        } else if self.overlay == Overlay::Total {
            balance::mass_icon(g, (strip.x + 57., y), 7.);
            g.txt(strip.x + 72., y - 9., 14., WHITE, BOLD, "Mass center");
            for (dx, label, color) in [(201., "Lift", LIFT), (301., "Drag", CYAN)] {
                arrow(g, (strip.x + dx, y), Vec3::X * 23., strip, color);
                g.txt(strip.x + dx + 31., y - 9., 14., color, BOLD, label);
            }
        } else {
            g.center(work.cx(), y - 9., 14., WHITE, NORMAL, legend);
        }
        selected
    }
}

// Two generators of the small-disturbance Mach cone. Show the slice
// through the test flow and the pitch axis (spanwise in the hangar).
// These are geometric references. Actual shocks depend on the vehicle.
fn rays(w: Wind) -> Option<[Vec3; 2]> {
    if w.mach <= 1. {
        return None;
    }
    let [along, _, span] = w.axes();
    let sin = w.mach.recip();
    let down = along * -(1. - sin * sin).sqrt();
    Some([down + span * sin, down - span * sin])
}

fn mach_guide(g: &mut Canvas, cam: &spatial::Camera, area: Rect, w: Wind) {
    let Some(rays) = rays(w) else { return };
    let origin = cam.view_point(Vec3::ZERO);
    let (x, y) = cam.screen(origin);
    if origin.z <= 0.2 || !area.has(x, y) {
        return;
    }
    for ray in rays {
        let d = cam.view_vector(ray);
        // Terminate rays at the near plane or their perspective limit.
        // Projected straight lines have a constant screen direction.
        let t = (origin.z - 0.1) / (-d.z).max(0.001);
        let (u, v) = cam.screen(origin + d * t);
        let len = (u - x).hypot(v - y);
        if len < 1. {
            continue;
        }
        let point = |s: f32| (x + (u - x) / len * s, y + (v - y) / len * s);
        let mut s = 4.;
        while s + 10. < len {
            let b = point(s + 10.);
            if !area.has(b.0, b.1) {
                break;
            }
            g.line(point(s), b, 3., alpha(BLACK, 145));
            g.line(point(s), b, 1.5, GOLD);
            s += 17.;
        }
    }
    g.circle(x, y, 3., GOLD);
    let box_area = rect(area.cx() - 122., area.y, 244., 27.);
    g.rounded(box_area, 4., 0x0a161ff1);
    g.center(
        box_area.cx(),
        area.y + 5.,
        13.,
        GOLD,
        MONO,
        format_args!(
            "Mach angle guide   {:.1} deg",
            w.mach.recip().asin().to_degrees()
        ),
    );
}

#[test]
fn guide_tracks_mach_and_the_test_plane() {
    for mach in [0., 0.99, 1., 1.0001, 2., 10.] {
        let w = Wind {
            mach,
            incidence: 0.24,
            roll: 1.2,
            ..Wind::default()
        };
        let [along, lift, span] = w.axes();
        if mach <= 1. {
            assert!(rays(w).is_none());
        } else {
            let [a, b] = rays(w).unwrap();
            for ray in [a, b] {
                assert!(ray.dot(along) < 0.);
                assert!(ray.dot(lift).abs() < 1e-12);
                assert!((ray.len() - 1.).abs() < 1e-12);
                assert!((ray.dot(span).abs() * mach - 1.).abs() < 1e-12);
            }
            assert!(a.dot(span) * b.dot(span) < 0.);
        }
    }
}
