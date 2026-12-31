//! Hangar test of a complete stroke. The camera, timer, selected
//! layout and collision result are private to this inspection.
use super::*;
use astral_explorers::{
    craft::{Group, Instance, StackSize},
    flight::{
        Gear, Vec3,
        gear::{Clearance, Linkage, SECONDS, Travel},
    },
};
mod stance;

pub(super) fn icon(g: &mut Canvas, x: f32, y: f32, r: f32) {
    for sign in [-1., 1.] {
        let foot = x + 0.73 * r * sign;
        g.line(
            (x + 0.3 * r * sign, y - 0.5 * r),
            (foot, y + 0.6 * r),
            0.22 * r,
            STEEL,
        );
        g.line(
            (foot - r * 0.26, y + 0.6 * r),
            (foot + r * 0.26, y + 0.6 * r),
            0.27 * r,
            GOLD,
        );
    }
    g.line(
        (x - r * 0.54, y - r * 0.55),
        (x + r * 0.54, y - r * 0.55),
        r * 0.32,
        GOLD,
    );
}

#[derive(Clone, Copy, PartialEq)]
enum Motion {
    Out,
    In,
}

// Samples only drive the dotted overlay. The actual stopping time
// comes from the continuous sweep, even between two adjacent dots.
const DOTS: usize = 21;
struct Path {
    radial: Vec3,
    points: [Vec3; DOTS],
}

impl Path {
    fn append(paths: &mut Vec<Self>, v: Instance) {
        let transform = v.transform();
        let vec = |[x, y, z]: [f32; 3]| Vec3::new(x.into(), y.into(), z.into());
        if v.part.retractable_wheel() {
            let spec = v.part.spec();
            // Work from the installed centre just like the hinge. Adding
            // the half-height to a distant f32 socket twice offsets the overlay.
            let radial = vec(transform.direction([0., 0., 1.])).normalized();
            let axle = vec(transform.center())
                + radial * f64::from(0.5 * spec.mount_depth - spec.wheels().radius);
            let points = std::array::from_fn(|k| {
                let gear = Gear::preview(SECONDS * k as f64 / (DOTS - 1) as f64);
                spatial::wheel_pose(astral_explorers::flight::PartPose::IDENTITY, &v, gear)
                    .point(axle)
            });
            paths.push(Self { radial, points });
            return;
        }
        let top = vec(transform.point([0.; 3]));
        let down = vec(transform.direction([0., -1., 0.]));
        let dims = Linkage::for_part(v.part);
        let samples: [_; DOTS] = std::array::from_fn(|k| {
            dims.place(Gear::preview(SECONDS * k as f64 / (DOTS - 1) as f64).pose())
        });
        for (x, z) in [(1., 1.), (1., -1.), (-1., 1.), (-1., -1.)] {
            let radial = vec(transform.direction([x, 0., z])) * std::f64::consts::FRAC_1_SQRT_2;
            let points = samples.map(|p| top + radial * p.radius + down * p.depth);
            paths.push(Self { radial, points });
        }
    }
    fn draw(&self, g: &mut Canvas, c: &spatial::Camera, bay: Rect, panel: Rect, limit: f64) {
        if c.view_vector(self.radial).z > 0. {
            return;
        }
        let mut prev = (f32::INFINITY, 0.);
        for (k, &p) in self.points.iter().enumerate() {
            if c.view_point(p).z < 0.1 {
                continue;
            }
            let (x, y) = c.project(p.x as f32, -p.y as f32, p.z as f32);
            if !bay.has(x, y) || panel.has(x, y) || (prev.0 - x).abs() + (prev.1 - y).abs() < 6. {
                continue;
            }
            prev = (x, y);
            let past = SECONDS * k as f64 > limit * (DOTS - 1) as f64;
            g.circle(x, y, 2.5, alpha(BLACK, 175));
            g.circle(x, y, 1.45, if past { AMBER } else { 0x83d9f4ff });
        }
    }
}

pub(super) struct Preview {
    paths: Vec<Path>,
    show_paths: bool,
    stage: usize,
    orbit: spatial::Orbit,
    instances: Vec<Instance>,
    size: StackSize,
    check: Option<Clearance>,
    fixed: bool,
    footprint: Option<stance::Stance>,
    dry: bool,
    seconds: f64,
    motion: Motion,
    playing: bool,
    scrubbing: bool,
}

impl Editor {
    pub(crate) fn open_legs(&mut self) -> Result<(), &'static str> {
        if !self
            .report
            .instances()
            .iter()
            .any(|v| v.part.gear() || v.part.spec().runway_wheel)
        {
            return Err("Fit a landing gear ring or wheels to inspect support");
        }
        self.legs = Some(Box::new(Preview::new(
            &self.craft,
            &self.report,
            self.orbit,
        )));
        Ok(())
    }

    pub(super) fn draw_legs(&mut self, g: &mut Canvas, time: f32, open: bool) {
        let view = self.legs.as_mut().expect("gear inspection");
        let action = view.draw(g, time, open, &self.craft, &self.report);
        match action {
            Action::Stay => return,
            Action::Close => {}
            Action::Edit(slot) => {
                let group = view.layout(&self.report);
                let index = group.instances[slot].index;
                self.copy = group.instances[..slot]
                    .iter()
                    .filter(|v| v.index == index)
                    .count();
                self.selected = Some(index);
                self.tools.tool = Tool::Translate;
            }
        }
        self.legs = None;
    }

    pub(crate) fn capture_legs(&mut self, seconds: f64) -> Result<(), &'static str> {
        self.open_legs()?;
        let preview = self.legs.as_mut().unwrap();
        preview.seconds = seconds.min(preview.limit());
        preview.playing = false;
        Ok(())
    }
}

enum Action {
    Stay,
    Close,
    Edit(usize),
}

impl Preview {
    fn new(craft: &Craft, report: &Report, orbit: spatial::Orbit) -> Self {
        let mut view = Self {
            stage: Self::last(report),
            paths: Vec::new(),
            show_paths: true,
            orbit,
            instances: Vec::new(),
            size: StackSize::default(),
            check: None,
            fixed: false,
            footprint: None,
            dry: false,
            seconds: 0.,
            motion: Motion::Out,
            playing: false,
            scrubbing: false,
        };
        view.load(craft, report);
        view
    }
    fn last(report: &Report) -> usize {
        report.groups.len() - usize::from(report.pad.is_none())
    }
    fn layout<'a>(&self, report: &'a Report) -> &'a Group {
        report
            .groups
            .get(self.stage)
            .or(report.pad.as_ref())
            .unwrap()
    }
    fn load(&mut self, craft: &Craft, report: &Report) {
        let group = self.layout(report);
        self.check = Clearance::check(craft, report, self.stage);
        self.fixed =
            self.check.is_none() && group.instances.iter().any(|v| v.part.spec().runway_wheel);
        self.footprint = None;
        self.instances.clone_from(&group.instances);
        self.size = group.size;
        self.paths.clear();
        for (slot, v) in self.instances.iter_mut().enumerate() {
            // The hangar tint can identify just the obstructed copy.
            v.index = slot;
            if v.part.deployable_gear() {
                Path::append(&mut self.paths, *v);
            }
            if v.part.gear() {
                // Suspend short landers above the stand. Do not change
                // camera height or refit the view as the feet move.
                let axis = v.direction([0., 1., 0.]);
                let tilt = axis[0].hypot(axis[2]);
                let dims = Linkage::for_part(v.part);
                let deployed = dims.foot_depth() as f32 - 0.5 * v.part.spec().height;
                let below = if axis[1] < 0. {
                    dims.swing_radius as f32
                } else {
                    deployed * axis[1] + dims.swing_radius as f32 * tilt
                };
                self.size.axial = self.size.axial.max(-v.center()[1] + below);
            }
        }
        self.seconds = 0.;
        self.motion = Motion::Out;
        self.playing = self.limit() > 0.;
        self.scrubbing = false;
    }
    fn limit(&self) -> f64 {
        self.check.map_or(0., |c| c.travel.until())
    }
    fn advance(&mut self, dt: f64) {
        let end = self.limit();
        match self.motion {
            Motion::Out => self.seconds = (self.seconds + dt).min(end),
            Motion::In => self.seconds = (self.seconds - dt).max(0.),
        }
        if self.seconds >= end || self.seconds <= 0. {
            self.playing = false;
        }
    }
    fn header(&mut self, g: &mut Canvas, craft: &Craft, report: &Report) -> bool {
        rails(g);
        icon(g, 39., 32., 23.);
        g.txt(74., 10., 18., WHITE, BOLD, "LANDING GEAR");
        g.txt(75., 34., 12., STEEL, MONO, "ASSEMBLY   /   GEAR TEST");
        let x = g.w * 0.5;
        let prev = rect(x - 114., 13., 37., 37.);
        let next = rect(x + 77., 13., 37., 37.);
        let old = self.stage;
        if key(g, prev, "-", false) || g.hit(b'[') {
            self.stage = self.stage.saturating_sub(1);
        }
        if key(g, next, "+", false) || g.hit(b']') {
            self.stage = (self.stage + 1).min(Self::last(report));
        }
        if self.stage != old {
            self.load(craft, report);
        }
        well(g, rect(x - 71., 12., 142., 39.));
        if self.stage == report.groups.len() {
            g.center(x, 21., 16., AMBER, MONO, "PAD");
        } else {
            g.center(
                x,
                21.,
                16.,
                AMBER,
                MONO,
                format_args!("STAGE {:02}", self.stage),
            );
        }
        g.txt(
            next.right() + 16.,
            23.,
            13.,
            STEEL,
            MONO,
            format_args!("{} PARTS", self.instances.len()),
        );
        if self.check.is_some()
            && (key(
                g,
                rect(g.w - 295., 11., 95., 41.),
                "P   Paths",
                self.show_paths,
            ) || g.hit(b'P'))
        {
            self.show_paths = !self.show_paths;
        }
        let y = g.h - FOOT + 14.;
        g.txt(
            20.,
            y,
            12.,
            STEEL,
            MONO,
            "RMB   Orbit     Scroll   Zoom     Shift + scroll   Pan     C   Center",
        );
        g.right(
            g.w - 20.,
            y,
            12.,
            STEEL,
            MONO,
            if self.fixed {
                "F   Dry tanks     [ ]   Stage"
            } else {
                "Space   Play / pause     G   Reverse     [ ]   Stage"
            },
        );
        key(
            g,
            rect(g.w - 190., 11., 174., 41.),
            "Esc    Back to assembly",
            false,
        )
    }

    fn controls(&mut self, g: &mut Canvas, r: Rect) -> Action {
        panel(g, r);
        let left = r.x + 15.;
        let right = r.right() - 15.;
        let y = r.y;
        if self.fixed {
            g.txt(left, y + 14., 16., WHITE, BOLD, "Fixed wheels");
            g.txt(left, y + 40., 13., STEEL, NORMAL, "No extension needed");
            return Action::Stay;
        }
        let Some(check) = self.check else {
            g.txt(
                left,
                y + 16.,
                15.,
                WHITE,
                BOLD,
                "No landing gear on this stage",
            );
            g.txt(
                left,
                y + 42.,
                13.,
                MUTED,
                NORMAL,
                "Choose another stage with [ or ]",
            );
            return Action::Stay;
        };
        let limit = check.travel.until();
        let (status, color) = match check.travel {
            Travel::Clear => ("Full travel clear", MINT),
            Travel::Contact { seconds: 0., .. } => ("Contact while folded", RED),
            Travel::Contact { .. } => ("Travel obstructed", AMBER),
            Travel::Unresolved { .. } => ("Clearance uncertain", AMBER),
        };
        lamp(g, left + 5., y + 24., color);
        g.txt(left + 18., y + 14., 16., color, BOLD, status);
        g.right(
            right,
            y + 16.,
            12.,
            MUTED,
            MONO,
            format_args!(
                "{} {}{}",
                check.rings + check.wheels,
                if check.wheels == 0 {
                    "RING"
                } else if check.rings == 0 {
                    "WHEEL"
                } else {
                    "UNIT"
                },
                if check.rings + check.wheels == 1 {
                    ""
                } else {
                    "S"
                }
            ),
        );
        let rail = rect(left, y + 96., right - left, 24.);
        if g.clicked(rail) {
            self.scrubbing = true;
            self.playing = false;
        }
        if self.scrubbing {
            self.seconds = (SECONDS * f64::from((g.mx - rail.x) / rail.w)).clamp(0., limit);
            if !g.i.down || g.i.released {
                self.scrubbing = false;
            }
        }
        let toggle = g.hit(b'G');
        let row = y + 149.;
        if key(
            g,
            rect(left, row, 82., 34.),
            "Retract",
            self.playing && self.motion == Motion::In,
        ) {
            self.motion = Motion::In;
            self.playing = true;
        }
        let play = if self.playing { "Pause" } else { "Play" };
        if key(g, rect(left + 87., row, 84., 34.), play, false) || g.hit(b' ') {
            self.playing = !self.playing;
            if self.seconds >= limit {
                self.motion = Motion::In;
            } else if self.seconds <= 0. {
                self.motion = Motion::Out;
            }
        }
        if key(
            g,
            rect(left + 176., row, 82., 34.),
            "Extend",
            self.playing && self.motion == Motion::Out,
        ) {
            self.motion = Motion::Out;
            self.playing = true;
        }
        if toggle {
            self.motion =
                if self.seconds >= limit || self.seconds > 0. && self.motion == Motion::Out {
                    Motion::In
                } else {
                    Motion::Out
                };
            self.playing = true;
        }
        self.playing &= match self.motion {
            Motion::Out => self.seconds < limit,
            Motion::In => self.seconds > 0.,
        };
        let gear = Gear::preview(self.seconds);
        let glass = rect(left, y + 44., right - left, 43.);
        well(g, glass);
        g.txt(
            left + 10.,
            y + 53.,
            19.,
            WHITE,
            MONO,
            format_args!("{:.2} s", self.seconds),
        );
        g.right(
            right - 11.,
            y + 53.,
            19.,
            MINT,
            MONO,
            format_args!("{:.0}%", gear.fraction() * 100.),
        );
        let mark = |time: f64| rail.x + rail.w * (time / SECONDS) as f32;
        let x = mark(self.seconds);
        let cy = rail.cy();
        g.line((left, cy), (right, cy), 7., BLACK);
        g.line((left, cy), (x, cy), 3., MINT);
        for i in 0..=12 {
            let px = mark(SECONDS * i as f64 / 12.);
            g.line((px, cy - 3.), (px, cy + 3.), 1., alpha(STEEL, 130));
        }
        if limit < SECONDS {
            g.line((mark(limit), cy), (right, cy), 4., alpha(color, 146));
            g.line((mark(limit), cy - 9.), (mark(limit), cy + 9.), 2., color);
        }
        g.circle(x, cy, 7., BLACK);
        g.circle(
            x,
            cy,
            5.,
            if g.over(rail) || self.scrubbing {
                WHITE
            } else {
                MINT
            },
        );
        g.txt(left, y + 122., 11., STEEL, MONO, "STOWED");
        g.right(right, y + 122., 11., STEEL, MONO, "2.4 s");
        if !matches!(check.travel, Travel::Clear) {
            g.center(r.cx(), y + 122., 11., color, MONO, "NO FOOTPRINT");
        } else if self.seconds < SECONDS {
            g.center(r.cx(), y + 122., 11., STEEL, MONO, "EXTEND FOR BALANCE");
        }
        if check.wheels > 0 && matches!(check.travel, Travel::Clear) {
            g.txt(
                left,
                y + 205.,
                13.,
                STEEL,
                NORMAL,
                "Internal bays assumed clear",
            );
        }
        if let Travel::Contact { slots, .. } | Travel::Unresolved { slots, .. } = check.travel {
            g.fill(rect(left, y + 199., right - left, 1.), 0x54606aff);
            g.txt(
                left,
                y + 213.,
                12.,
                STEEL,
                MONO,
                if matches!(check.travel, Travel::Contact { .. }) {
                    "FIRST CONTACT"
                } else {
                    "CHECKED TO"
                },
            );
            g.right(
                right,
                y + 213.,
                13.,
                color,
                MONO,
                format_args!("{limit:.3} s"),
            );
            let label = &self.instances[slots[1]].part.spec().title;
            g.txt(left, y + 236., 15., WHITE, BOLD, label);
            g.right(
                right,
                y + 237.,
                12.,
                STEEL,
                MONO,
                format_args!("#{:02}", slots[1] + 1),
            );
            if key(g, rect(left, y + 265., 108., 34.), "Show limit", false) {
                self.seconds = limit;
                self.playing = false;
            }
            if key(
                g,
                rect(left + 114., y + 265., 144., 34.),
                "Edit part",
                false,
            ) {
                return Action::Edit(slots[1]);
            }
        }
        Action::Stay
    }

    fn marker(&self, g: &mut Canvas, camera: &spatial::Camera, bay: Rect, r: Rect) {
        let Some(check) = self.check else {
            return;
        };
        let Travel::Contact { slots, point, .. } = check.travel else {
            return;
        };
        spatial::highlight(g, Some(slots[1]), Some(slots[0]));
        contact_marker(g, camera, bay, r, point);
    }

    fn draw(
        &mut self,
        g: &mut Canvas,
        time: f32,
        open: bool,
        craft: &Craft,
        report: &Report,
    ) -> Action {
        let close = self.header(g, craft, report);
        if g.hit(b'C') {
            self.orbit = spatial::Orbit::assembly(self.orbit.horizontal);
        }
        let bay = rect(0., TOP, g.w, g.h - TOP - FOOT);
        let height = match self.check {
            None => 76.,
            Some(Clearance {
                wheels: 1..,
                travel: Travel::Clear,
                ..
            }) => 236.,
            Some(Clearance {
                travel: Travel::Clear,
                ..
            }) => 200.,
            _ => 315.,
        };
        let panel = rect(16., bay.bottom() - height - 16., 288., height);
        if open && self.playing && g.i.dt > 0. {
            self.advance(f64::from(g.i.dt.min(0.1)));
        }
        let action = self.controls(g, panel);
        let mut mask = panel;
        if self.fixed
            || (self.seconds == SECONDS
                && matches!(self.check.map(|c| c.travel), Some(Travel::Clear)))
        {
            let card = rect(
                panel.x,
                panel.y - stance::HEIGHT - 8.,
                panel.w,
                stance::HEIGHT,
            );
            if g.clicked(stance::fuel_button(card)) || g.hit(b'F') {
                self.dry = !self.dry;
                self.footprint = None;
            }
            // Bake once per layout and loading, independent of the camera
            // and the number of times the player reverses the stroke.
            if self.footprint.is_none() {
                self.footprint =
                    stance::Stance::new(self.layout(report), self.orbit.horizontal, self.dry);
            }
            if let Some(footprint) = &self.footprint {
                footprint.draw(g, card, self.dry);
                mask = rect(panel.x, card.y, panel.w, panel.bottom() - card.y);
            }
        }
        if !g.over(mask) && !self.scrubbing {
            self.orbit.update_bay(g, bay, false);
        }
        g.scene(0, bay, time);
        let gear = if self.check.is_some() {
            Gear::preview(self.seconds)
        } else {
            Gear::Missing
        };
        let struts = spatial::design_struts(craft, report, &self.layout(report).instances);
        let camera = spatial::bay_gear(
            g,
            bay,
            &self.orbit,
            &self.instances,
            struts,
            self.size,
            gear,
        );
        if self.show_paths {
            let inset = bay.inset(5.);
            let mask = mask.inset(-4.);
            for path in &self.paths {
                path.draw(g, &camera, inset, mask, self.limit());
            }
        }
        self.marker(g, &camera, bay, panel);
        if close || g.hit(27) || (open && g.hit(b'H')) {
            Action::Close
        } else {
            action
        }
    }
}

#[test]
fn swift_gear_preview_tracks_three_wheel_centers() {
    let mut editor = Editor::plane_bench();
    editor.replace(Craft::decode(include_str!("../../examples/sonic-jet.craft")).unwrap());
    editor.capture_legs(SECONDS * 0.5).unwrap();
    let view = editor.legs.as_ref().unwrap();
    let check = view.check.unwrap();
    assert_eq!((check.rings, check.wheels), (0, 3));
    assert_eq!(view.limit(), SECONDS);
    assert_eq!(view.seconds, SECONDS * 0.5);
    assert_eq!(view.paths.len(), 3);
    // One aft-folding nose and two forward-folding mains.
    let mut aft = 0;
    for path in &view.paths {
        let stroke = path.points[DOTS - 1] - path.points[0];
        let arc = 103_f64.to_radians();
        assert!((stroke.dot(path.radial) - 0.995 * (1. - arc.cos())).abs() < 1e-6);
        assert!(
            (stroke.y.abs() - 0.995 * arc.sin()).abs() < 1e-6,
            "{stroke:?}"
        );
        aft += usize::from(stroke.y > 0.);
        assert!(
            path.points
                .windows(2)
                .all(|p| (p[1] - p[0]).dot(path.radial) > 0.)
        );
    }
    assert_eq!(aft, 1);
}

#[test]
fn swift_wheel_inspection_selects_the_obstructing_copy() {
    use crate::platform::{Frame, Input, test_input};
    // Put the first copy of the obstacle on the far side. Only the
    // second one crosses the path of the inspected tyre.
    let sample =
        include_str!("../../examples/wheel-fit.craft").replace("1,65,55,1,", "1,245,55,2,");
    let craft = Craft::decode(&sample).unwrap();
    let original = craft.encode();
    let mut e = Editor {
        report: craft.check(),
        craft,
        ..Editor::default()
    };
    e.capture_legs(SECONDS).unwrap();
    let mut frame = Frame::default();
    let input = test_input();
    e.draw_legs(&mut Canvas::new(&mut frame, &input), 0., true);
    for label in [
        "Travel obstructed",
        "1 WHEEL",
        "0.659 s",
        "T-22 tank",
        "#06",
    ] {
        assert!(frame.texts.iter().any(|t| t.text == label), "{label}");
    }
    let tap = Input {
        mx: 219.,
        my: input.height - FOOT - 16. - 315. + 282.,
        pressed: true,
        released: true,
        ..input
    };
    e.draw_legs(&mut Canvas::new(&mut frame, &tap), 0., true);
    assert!(e.legs.is_none() && e.tools.tool == Tool::Translate);
    assert_eq!((e.selected, e.copy), (Some(4), 1));
    assert_eq!(e.craft.encode(), original);
    assert!(e.undo.is_empty());
}

#[test]
fn inspect_gear_until_contact_reverse_and_edit_the_blocker() {
    use crate::platform::{Frame, Input, test_input};
    let craft = Craft::decode(include_str!("../../examples/gear-fit.craft")).unwrap();
    let original = craft.encode();
    let mut e = Editor {
        report: craft.check(),
        craft,
        ..Editor::default()
    };
    let mut f = Frame::default();
    let press = |e: &mut Editor, f: &mut Frame, k: u8| {
        let mut i = Input {
            dt: 0.1,
            ..test_input()
        };
        i.hits[k as usize] = 1;
        assert!(e.draw(&mut Canvas::new(f, &i), 0.).is_none());
    };
    let time = |e: &Editor| e.legs.as_ref().unwrap().seconds;
    press(&mut e, &mut f, b'H');
    let rev = f.model.revision;
    for _ in 0..16 {
        press(&mut e, &mut f, 0);
    }
    assert!((time(&e) - 1.42142147).abs() < 1e-6);
    let Travel::Contact {
        seconds: blocked_at,
        slots: blocker,
        ..
    } = e.legs.as_ref().unwrap().check.unwrap().travel
    else {
        panic!("fixture must have a certified contact")
    };
    assert_eq!(rev, f.model.revision);
    assert_eq!(f.model.active_flex, 7);
    press(&mut e, &mut f, b'G');
    press(&mut e, &mut f, b' ');
    let paused = time(&e);
    press(&mut e, &mut f, 0);
    assert_eq!(paused, time(&e));
    press(&mut e, &mut f, b' ');
    press(&mut e, &mut f, 0);
    assert!(time(&e) < paused);
    let click = |e: &mut Editor, f: &mut Frame, mx, my| {
        let i = Input {
            mx,
            my,
            pressed: true,
            released: true,
            ..test_input()
        };
        assert!(e.draw(&mut Canvas::new(f, &i), 0.).is_none());
    };
    let top = test_input().height - FOOT - 16. - 315.;
    click(&mut e, &mut f, 31. + 258. * 0.25, top + 108.);
    assert!((time(&e) - 0.6).abs() < 1e-6);
    press(&mut e, &mut f, b'[');
    assert_eq!(e.legs.as_ref().unwrap().limit(), SECONDS);
    press(&mut e, &mut f, b']');
    click(&mut e, &mut f, 219., top + 282.);
    assert!(e.legs.is_none() && e.tools.tool == Tool::Translate);
    assert_eq!(e.selected, Some(5));
    assert_eq!(original, e.craft.encode());
    assert!(e.undo.is_empty());

    // Delete exactly the part selected by Edit blocker, then reopen the
    // real preview and let its free-travel animation run to completion.
    press(&mut e, &mut f, 127);
    assert_ne!(original, e.craft.encode());
    assert_eq!(e.undo.len(), 1);
    press(&mut e, &mut f, b'H');
    assert!(matches!(
        e.legs.as_ref().unwrap().check.unwrap().travel,
        Travel::Clear
    ));
    for _ in 0..25 {
        press(&mut e, &mut f, 0);
    }
    assert_eq!(time(&e), SECONDS);
    press(&mut e, &mut f, 27);
    assert_eq!(e.undo.len(), 1);
    press(&mut e, &mut f, b'Z');
    assert_eq!(original, e.craft.encode());
    assert!(e.undo.is_empty());
    assert_eq!(e.redo.len(), 1);
    press(&mut e, &mut f, b'H');
    let Travel::Contact { seconds, slots, .. } = e.legs.as_ref().unwrap().check.unwrap().travel
    else {
        panic!("undo must recover the original certified contact")
    };
    assert_eq!(seconds, blocked_at);
    assert_eq!(slots, blocker);
    for _ in 0..16 {
        press(&mut e, &mut f, 0);
    }
    assert_eq!(time(&e), blocked_at);
    click(&mut e, &mut f, 219., top + 282.);
    assert_eq!(e.selected, Some(5));
    assert!(e.legs.is_none() && e.undo.is_empty());
    assert_eq!(e.redo.len(), 1);
    assert_eq!(original, e.craft.encode());
}
