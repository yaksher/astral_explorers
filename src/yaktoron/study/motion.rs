//! Metres in the support frame. Travel is along +Z, nominal contact at y=0.
//! A wall or overhang only changes the orientation of the whole frame.
use astral_explorers::flight::{Vec3, astronaut::Canopy};
use std::f64::consts::TAU;

#[path = "footing.rs"]
mod footing;

pub(super) type Surface<'a> = dyn Fn(f64, f64) -> Option<(f64, Vec3)> + 'a;

const P: fn(f64, f64, f64) -> Vec3 = Vec3::new;
const PAD_YAW: f64 = 0.169;
pub(super) const PELVIS: usize = 0;
pub(super) const CHEST: usize = 1;
pub(super) const HEAD: usize = 2;
pub(super) const FEELER: usize = 3;
pub(super) const LIMBS: usize = 5;
pub(super) const DIGITS: usize = LIMBS + 18;

#[derive(Clone, Copy)]
pub(crate) struct Joint {
    #[cfg_attr(not(test), allow(dead_code))]
    pub name: &'static str,
    #[cfg_attr(not(test), allow(dead_code))]
    pub parent: Option<usize>,
    pub origin: Vec3,
    pub x: Vec3,
    pub y: Vec3,
    pub z: Vec3,
}

impl Joint {
    fn new(name: &'static str, parent: Option<usize>, origin: Vec3) -> Self {
        Self {
            name,
            parent,
            origin,
            x: Vec3::X,
            y: Vec3::Y,
            z: Vec3::Z,
        }
    }

    pub(super) fn turn(self, axis: Vec3, angle: f64) -> Self {
        Self {
            x: self.x.rotated(axis, angle),
            y: self.y.rotated(axis, angle),
            z: self.z.rotated(axis, angle),
            ..self
        }
    }

    pub fn at(self, p: Vec3) -> Vec3 {
        self.origin + self.x * p.x + self.y * p.y + self.z * p.z
    }
}

pub(super) struct Pose {
    pub joints: Vec<Joint>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Pair {
    Hind,
    Brace,
    Reach,
}
use Pair::*;
impl Pair {
    pub fn scale(self) -> f64 {
        if self == Reach { 0.75 } else { 1. }
    }

    pub fn height(self) -> f64 {
        self.scale() * if self == Hind { 0.063 } else { 0.072 }
    }

    fn splay(self) -> f64 {
        if self == Hind { -0.012 } else { 0.035 }
    }

    pub fn lengths(self) -> [f64; 2] {
        match self {
            Hind => [0.175, 0.161],
            Brace => [0.248, 0.274],
            Reach => [0.221, 0.247],
        }
    }
}

pub(super) const PAIRS: [Pair; 3] = [Hind, Brace, Reach];

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Gait {
    Idle,
    Walk,
    Trot,
    Gallop,
    Climb,
}
use Gait::*;

/// The six limbs retain their lengths on a plane, a narrow ladder or
/// in free flight. Only the placement of the IK goals changes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Support {
    Plane,
    Rail,
    /// Airborne, from steady flight (0) to frantic recovery (1).
    Free(f64),
    Harness(Canopy),
}

/// The two steering toggles arc out around the visor and down to the
/// waist. Keep the full stroke inside the upper pair's reach.
pub(crate) fn toggle(side: f64, canopy: Canopy) -> Vec3 {
    let [left, right] = canopy.pulls();
    let pull = if side > 0. { left } else { right };
    P(
        side * (0.423 + 0.20 * pull * (1. - pull) - 0.023 * pull),
        0.464 - 0.435 * pull,
        -0.027 + 0.148 * pull,
    )
}

#[cfg(test)]
pub(super) const CLIPS: [(Gait, &str, f64); 5] = [
    (Idle, "Idle", 4.),
    (Walk, "Walk", 0.86),
    (Trot, "Trot", 0.96 / 1.85),
    (Gallop, "Gallop", 0.39),
    (Climb, "Climb", 1.18),
];

#[derive(Clone, Copy)]
struct Step {
    distance: f64,
    phase: f64,
    stance: f64,
    clearance: f64,
}

impl Step {
    // Fraction of a stride advanced during swing, and normalized lift.
    fn swing(self) -> (f64, f64) {
        if self.distance == 0. {
            return (0., 0.);
        }
        let t = ((self.phase - self.stance) / (1. - self.stance)).max(0.);
        let advance = t * t * (3. - 2. * t);
        let lift = (4. * t * (1. - t)).powi(2);
        (advance, lift)
    }

    // Constant world position during support. Match its velocity at both
    // ends of swing, so the fingers don't skate at touchdown or toe-off.
    fn path(self) -> (f64, f64) {
        let (advance, lift) = self.swing();
        (
            self.distance * (self.stance * 0.5 - self.phase + advance),
            lift,
        )
    }
}

#[derive(Clone, Copy)]
struct Limb {
    root: Joint,
    goal: Joint,
    pole: Vec3,
    pair: Pair,
    mid: &'static str,
    step: Option<Step>,
}

fn step(gait: Gait, pair: Pair, right: bool, time: f64) -> Option<Step> {
    let opposite = if right { 0.5 } else { 0. };
    let (distance, contact, stance, clearance) = match (gait, pair) {
        (Idle, Reach) | (Walk | Trot, Reach) => return None,
        (Idle, _) => (0., 0., 1., 0.),
        (Walk, Hind) => (0.66, opposite, 0.62, 0.067),
        (Walk, Brace) => (0.66, opposite + 0.59, 0.44, 0.084),
        (Trot, Hind) => (0.96, opposite, 0.435, 0.093),
        (Trot, Brace) => (0.96, opposite + 0.5, 0.435, 0.151),
        // A trailing and a leading contact in each pair, with a gathered
        // suspension between front release and the next hind strike.
        (Gallop, _) => {
            let beat = match pair {
                Hind => 0.,
                Brace => 0.22,
                Reach => 0.46,
            };
            (
                1.39,
                beat + opposite * 0.24,
                0.245,
                if pair == Hind { 0.102 } else { 0.139 },
            )
        }
        // One limb reaches at a time. Five pads can stay on the rock.
        (Climb, _) => {
            let beat = match pair {
                Hind => 0.,
                Brace => 2. / 3.,
                Reach => 1. / 3.,
            };
            (0.39, beat + opposite, 5. / 6., 0.076)
        }
    };
    Some(Step {
        distance,
        phase: (time - contact).rem_euclid(1.),
        stance,
        clearance,
    })
}

// The flexion plane fixes twist as well as the elbow or knee location.
// The two links keep their lengths even at maximum extension.
fn solve(joints: &mut Vec<Joint>, limb: Limb) {
    let Limb {
        root,
        goal: end,
        pole,
        pair,
        mid: mid_name,
        ..
    } = limb;
    let [a, b] = pair.lengths();
    let span = end.origin - root.origin;
    let along = span.normalized();
    let d = span.len().clamp((a - b).abs() + 1e-6, a + b - 1e-6);
    let f = (a * a + d * d - b * b) / (2. * d);
    let x = along.cross(pole).normalized();
    let bend = x.cross(along);
    let mid = root.origin + along * f + bend * (a * a - f * f).sqrt();
    let link = |joint: Joint, to: Vec3| {
        let y = (to - joint.origin).normalized();
        Joint {
            x,
            y,
            z: x.cross(y),
            ..joint
        }
    };
    let tip = root.origin + along * d;
    let index = joints.len();
    joints.push(link(root, mid));
    joints.push(link(Joint::new(mid_name, Some(index), mid), tip));
    joints.push(Joint { origin: tip, ..end });
}

const NAMES: [[[&str; 3]; 3]; 2] = [
    [
        ["Thigh.L", "Shin.L", "Foot.L"],
        ["Brace.L", "Forearm.L", "Palm.L"],
        ["Reach.L", "Radius.L", "Hand.L"],
    ],
    [
        ["Thigh.R", "Shin.R", "Foot.R"],
        ["Brace.R", "Forearm.R", "Palm.R"],
        ["Reach.R", "Radius.R", "Hand.R"],
    ],
];

// Keep the fingers unfolded in the bind mesh. Each clip can oppose the
// thumb, curl the fingers independently and spread them flat for support.
pub(super) fn bind() -> Pose {
    skeleton(Idle, 0., false, Support::Plane)
}

#[cfg(test)]
pub(super) fn pose(gait: Gait, time: f64) -> Pose {
    skeleton(gait, time, true, Support::Plane)
}
pub(super) fn skeleton(gait: Gait, time: f64, articulate: bool, support: Support) -> Pose {
    sample(gait, time, articulate, support, None)
}

pub(super) fn sample(
    gait: Gait,
    time: f64,
    articulate: bool,
    support: Support,
    surface: Option<&Surface<'_>>,
) -> Pose {
    let t = TAU * time;
    let breath = t.sin();
    let twice = (2. * t).cos();
    let flail = match support {
        Support::Free(amount) => amount,
        _ => 0.,
    };
    // Fold through both girdles, keeping the skull free to look ahead.
    let (height, back, lean, pitch, sway, twist) = match (gait, support) {
        (Idle, Support::Harness(c)) => (
            0.301 + 0.003 * breath,
            -0.045,
            0.06 + 0.16 * c.pitch - 0.12 * c.flare,
            0.04 + 0.08 * c.pitch - 0.09 * c.flare + 0.02 * breath,
            0.008 * breath - 0.036 * c.turn,
            0.025 * breath - 0.07 * c.turn,
        ),
        (Idle, _) => (
            0.301 + 0.003 * breath,
            -0.045,
            0.11 + 0.10 * flail * (6. * t).sin(),
            0.09 + 0.026 * breath - 0.08 * flail * (6. * t - 0.6).sin(),
            0.011 * breath,
            0.045 * breath + 0.16 * flail * (7. * t).cos(),
        ),
        (Walk, _) => (
            0.291 - 0.012 * twice,
            -0.060,
            0.19,
            0.22,
            0.026 * breath,
            0.092 * t.cos(),
        ),
        (Trot, _) => (
            0.251 + 0.020 * twice,
            -0.119,
            0.71,
            0.87 + 0.048 * twice,
            0.015 * breath,
            0.125 * t.cos(),
        ),
        (Gallop, _) => (
            0.223 + 0.045 * (t + 1.83).cos(),
            -0.175 + 0.02 * breath,
            1.14 - 0.13 * breath,
            1.23 - 0.15 * (t - 0.4).sin(),
            0.012 * breath,
            0.057 * t.cos(),
        ),
        (Climb, _) => (
            0.185,
            -0.197,
            1.25,
            1.34 + 0.045 * twice,
            0.033 * breath,
            0.125 * t.cos(),
        ),
    };
    let hip = Joint::new("Pelvis", None, P(sway, height, back))
        .turn(Vec3::X, lean)
        .turn(Vec3::Y, -twist);
    let chest = Joint::new("Thorax", Some(PELVIS), hip.at(P(0., 0.203, 0.)))
        .turn(Vec3::X, pitch)
        .turn(Vec3::Y, twist);
    let neck = chest.at(P(0., 0.244, 0.003));
    let gaze = if let Support::Harness(c) = support {
        -0.38 * c.turn + 0.09 * (t - 0.4).sin()
    } else if gait == Idle {
        0.23 * (t - 0.4).sin() + 0.19 * flail * (5. * t - 0.3).sin()
    } else {
        -0.035 * breath
    };
    let nod = match gait {
        Idle => -0.046 + 0.034 * twice,
        Walk => 0.025 * twice,
        Trot => 0.085 + 0.03 * twice,
        Gallop => 0.09 + 0.05 * breath,
        Climb => 0.105,
    };
    let head = Joint::new(
        "Head",
        Some(CHEST),
        neck + Vec3::Y * 0.205 + Vec3::Z * 0.058,
    )
    .turn(Vec3::X, nod)
    .turn(Vec3::Y, gaze)
    .turn(
        Vec3::Z,
        if gait == Idle {
            0.067 * (t + 0.38).cos()
        } else {
            -sway * 1.6
        },
    );
    let mut joints = Vec::with_capacity(DIGITS + 24);
    joints.extend([hip, chest, head]);
    for (i, side) in [-1., 1.].into_iter().enumerate() {
        let stream = match gait {
            Idle => 0.,
            Walk => 0.16,
            Trot => 0.43,
            Gallop => 0.87,
            Climb => 0.3,
        };
        let lag = if gait == Idle {
            0.11 * (t + side).sin()
        } else {
            0.15 * (2. * t - 0.8 + side * 0.42).sin()
        };
        let stem = Joint {
            origin: head.at(P(side * 0.142, 0.198, -0.009)),
            parent: Some(HEAD),
            name: ["Feeler.L", "Feeler.R"][i],
            ..head
        };
        joints.push(
            stem.turn(head.x, -stream + lag)
                .turn(head.z, -side * (0.21 + 0.09 * (t + side).cos())),
        );
    }
    // Knees open out and back once the trunk folds. Otherwise the tucked
    // hind legs would pass through the rear shoulder sockets. The hands
    // pass in separate lanes, with the balancing pair outboard.
    let mut limbs = [0, 1].map(|i| {
        let side = [-1., 1.][i];
        [0, 1, 2].map(|k| {
            let pair = PAIRS[k];
            let [name, mid, tip] = NAMES[i][k];
            let n = i * 3 + k;
            let step = step(gait, pair, i == 1, time);
            let (parent, base, pole) = match pair {
                Hind => (
                    PELVIS,
                    hip.at(P(0.092 * side, 0., 0.)),
                    match gait {
                        Idle | Walk => P(0.44 * side, 0.18, 1.),
                        Trot => P(side, 0.27, -0.99),
                        _ => P(side, 0.38, -0.87),
                    },
                ),
                Brace => (
                    PELVIS,
                    hip.at(P(0.156 * side, 0.156, -0.006)),
                    if matches!(gait, Idle | Walk) {
                        P(0.96 * side, 0.23 - 0.70 * flail, -0.88)
                    } else {
                        P(1.13 * side, 0.13, -0.35)
                    },
                ),
                Reach => (
                    CHEST,
                    chest.at(P(0.161 * side, 0.133, 0.016)),
                    if matches!(gait, Gallop | Climb) {
                        P(1.13 * side, -0.05, 0.16)
                    } else if gait == Trot {
                        P(1.05 * side, -0.12, -0.53)
                    } else {
                        P(1.05 * side, -0.26, -0.87)
                    },
                ),
            };
            let root = Joint::new(name, Some(parent), base);
            let end = Joint::new(tip, Some(LIMBS + 3 * n + 1), Vec3::ZERO);
            let goal = if let Support::Harness(c) = support {
                // Raise the outside balancing arm in a turn. A flare
                // brings both boots below the hips for first contact.
                let origin = match pair {
                    Hind => P(
                        (0.117 + 0.024 * c.flare) * side,
                        0.131 - 0.068 * c.flare,
                        0.146 - 0.08 * c.flare + 0.035 * side * breath * (1. - c.flare),
                    ),
                    Brace => P(
                        side * (0.335 + 0.096 * c.turn.abs() + 0.053 * c.flare) + 0.05 * c.turn,
                        0.227 + 0.126 * side * c.turn + 0.053 * c.flare,
                        0.181 - 0.048 * c.pitch + 0.041 * c.flare - 0.019 * side * breath,
                    ),
                    Reach => chest.at(toggle(side, c)),
                };
                Joint { origin, ..end }
                    .turn(Vec3::Z, if pair == Hind { 0. } else { -side * 1.32 })
                    .turn(Vec3::X, if pair == Reach { -1.42 } else { 0.31 })
            } else if let Support::Free(amount) = support {
                // Draw up the feet and use the balancing arms to steady
                // the suit. The upper gloves stay clear of the visor.
                let origin = match pair {
                    Hind => P(0.142 * side, 0.112, 0.059 + 0.062 * side),
                    Brace => P(0.425 * side, 0.224 + 0.04 * side * breath, 0.198),
                    Reach => P(0.446 * side, 0.63 + 0.05 * side, 0.231 + 0.04 * breath),
                };
                let mut palm = Joint { origin, ..end }
                    .turn(Vec3::Z, if pair == Hind { 0. } else { -side * 0.96 })
                    .turn(Vec3::X, if pair == Reach { -0.57 } else { 0.22 });
                if amount > 0. {
                    // Separate the kicks, low sculls and overhead reaches.
                    // Uneven beats vary each stroke but loop on the same
                    // four-second clock as the breathing animation.
                    let beats = match pair {
                        Hind => 11.,
                        Brace => 7.,
                        Reach => 9.,
                    };
                    let angle = beats * t + side * 1.26 + 0.58 * (3. * t + side).sin();
                    let (up, across) = angle.sin_cos();
                    let sweep = match pair {
                        Hind => P(side * 0.109, -0.20 + 0.096 * up, 0.037 + 0.221 * across),
                        Brace => P(
                            side * (0.35 + 0.10 * across),
                            -0.20 + 0.16 * up,
                            0.12 - 0.21 * across,
                        ),
                        Reach => P(
                            side * (0.34 + 0.075 * across),
                            0.12 + 0.175 * up,
                            0.088 - 0.15 * across,
                        ),
                    };
                    palm.origin = origin + (base + sweep - origin) * amount;
                    palm = palm
                        .turn(Vec3::X, amount * (0.61 * up - 0.34 * across))
                        .turn(Vec3::Z, side * amount * 0.46 * across);
                }
                palm
            } else if let Some(step) = step {
                let (travel, lift) = step.path();
                let (spread, z) = match pair {
                    Hind => match gait {
                        Idle => (0.126, -0.041),
                        Walk => (0.125, -0.066),
                        Trot => (0.128, -0.152),
                        Gallop => (0.128, -0.253),
                        Climb => (0.171, -0.303),
                    },
                    Brace => match gait {
                        Idle => (0.345, 0.19 + side * 0.044),
                        Walk => (0.309, 0.081),
                        Trot => (0.306, 0.149),
                        Gallop => (0.404, 0.032),
                        Climb => (0.414, 0.039),
                    },
                    Reach => {
                        if gait == Climb {
                            (0.267, 0.329)
                        } else {
                            (0.212, 0.301)
                        }
                    }
                };
                let spread = if support == Support::Rail {
                    // Reach in separate lanes on either side of the
                    // centreline of the 64 cm-wide handrails.
                    match pair {
                        Hind => 0.257,
                        Brace => 0.345,
                        Reach => 0.304,
                    }
                } else {
                    spread
                };
                let y = pair.height();
                let point = P(
                    side * (spread + lift * pair.splay()),
                    y + lift * step.clearance,
                    z + travel,
                );
                Joint {
                    origin: point,
                    ..end
                }
                .turn(Vec3::Y, side * PAD_YAW)
                .turn(
                    Vec3::X,
                    lift * step.clearance * (1.28 - 1.19 * (step.phase * TAU).cos()),
                )
            } else {
                // Small hands stay available for work until the sprint.
                let sweep = match gait {
                    Idle => P(
                        side * 0.282,
                        0.571 + 0.024 * breath + 0.069 * side,
                        0.251 + 0.039 * side,
                    ),
                    Walk => P(
                        side * 0.339,
                        0.521 + 0.043 * side * breath,
                        0.206 + side * 0.107 * t.cos(),
                    ),
                    _ => P(
                        side * 0.324,
                        0.482 + 0.039 * side * breath,
                        0.314 + side * 0.086 * t.cos(),
                    ),
                };
                Joint {
                    origin: sweep,
                    ..end
                }
                .turn(Vec3::Z, -side * 1.12)
                .turn(Vec3::X, -0.52 - 0.17 * side * breath)
                .turn(Vec3::Y, -side * 0.43)
            };
            Limb {
                root,
                goal,
                pole,
                pair,
                mid,
                step,
            }
        })
    });
    let limbs = limbs.as_flattened_mut();
    if let Some(surface) = surface
        && support == Support::Plane
    {
        footing::place(gait, &mut joints, limbs, surface);
    }
    for &limb in limbs.iter() {
        solve(&mut joints, limb);
    }
    for (n, names) in [
        ["Inner toe.L", "Toe.L", "Outer toe.L", "Hallux.L"],
        ["Inner pad.L", "Pad.L", "Outer pad.L", "Hook.L"],
        ["Index.L", "Middle.L", "Little.L", "Thumb.L"],
        ["Inner toe.R", "Toe.R", "Outer toe.R", "Hallux.R"],
        ["Inner pad.R", "Pad.R", "Outer pad.R", "Hook.R"],
        ["Index.R", "Middle.R", "Little.R", "Thumb.R"],
    ]
    .into_iter()
    .enumerate()
    {
        let pair = PAIRS[n % 3];
        let side = if n >= 3 { 1. } else { -1. };
        let index = LIMBS + n * 3 + 2;
        let palm = joints[index];
        let contact = limbs[n].step;
        for (d, name) in names.into_iter().enumerate() {
            let thumb = d == 3;
            let local = if thumb {
                P(-side * 0.067, 0.041, 0.026)
            } else {
                P(side * 0.053 * (d as f64 - 1.), 0.041, 0.089)
            };
            let origin = palm.at(local * pair.scale() - Vec3::Y * pair.height());
            let base = Joint {
                name,
                parent: Some(index),
                origin,
                ..palm
            };
            let amount = if !articulate {
                0.
            } else if matches!(support, Support::Harness(_)) && pair == Reach {
                if thumb { 1.10 } else { 1.33 }
            } else if matches!(support, Support::Free(_) | Support::Harness(_)) {
                if pair == Hind {
                    0.14
                } else {
                    0.29 + 0.06 * breath
                }
            } else if let Some(s) = contact {
                s.path().1 * if gait == Climb { -0.26 } else { 0.23 }
            } else {
                let curl = match gait {
                    Idle => 0.59 + 0.18 * (t + side).sin() + side * 0.08,
                    Walk => 0.69 + side * breath * 0.13,
                    _ => 0.98 + side * breath * 0.17,
                };
                curl * [0.68, 1.13, 1.49, 1.26][d]
            };
            let joint = if thumb {
                base.turn(palm.z, side * amount)
                    .turn(palm.y, side * amount * 0.48)
            } else {
                base.turn(palm.x, amount)
            };
            joints.push(joint);
        }
    }
    Pose { joints }
}

#[test]
fn flailing_sweeps_all_six_limbs_without_stretching_or_flipping() {
    let pose = |t| skeleton(Idle, t, true, Support::Free(1.));
    let first = pose(0.);
    let mut last = pose(0.);
    let mut excursion = [0_f64; 6];
    for tick in 1..=240 {
        let sample = pose(tick as f64 / 240.);
        for (new, old) in sample.joints.iter().zip(&last.joints) {
            assert!(
                new.x.dot(old.x) > 0.5 && new.y.dot(old.y) > 0.5,
                "{}",
                new.name
            );
        }
        for (n, distance) in excursion.iter_mut().enumerate() {
            let i = LIMBS + n * 3;
            let [a, b] = PAIRS[n % 3].lengths();
            let p = |k: usize| sample.joints[i + k].origin;
            assert!(((p(0) - p(1)).len() - a).abs() < 1e-9);
            assert!(((p(1) - p(2)).len() - b).abs() < 1e-9);
            if PAIRS[n % 3] == Reach {
                assert!((p(1) - sample.joints[i - 2].origin).len() > 0.16);
                assert!((p(2) - sample.joints[i - 1].origin).len() > 0.15);
            }
            *distance = distance.max((p(2) - first.joints[i + 2].origin).len());
        }
        last = sample;
    }
    assert!(excursion.iter().all(|&d| d > 0.25), "{excursion:?}");
    for (a, b) in first.joints.iter().zip(&last.joints) {
        assert!((a.origin - b.origin).len() < 1e-9);
    }
}

#[test]
fn parachute_toggles_stay_in_both_upper_hands() {
    let mut c = Canopy::default();
    for frame in 0..=60 {
        let phase = frame as f64 / 60.;
        c.turn = 2. * phase - 1.;
        c.pitch = (TAU * phase).sin();
        c.flare = (TAU * phase).cos().max(0.);
        let pose = skeleton(Idle, phase, true, Support::Harness(c));
        for (side, hand) in [(-1., "Hand.L"), (1., "Hand.R")] {
            let glove = pose.joints.iter().find(|j| j.name == hand).unwrap();
            assert!((glove.origin - pose.joints[CHEST].at(toggle(side, c))).len() < 1e-9);
        }
    }
}

#[test]
fn parachute_turn_raises_the_outside_palm_and_flare_lowers_both_boots() {
    let mut c = Canopy::default();
    c.turn = 1.;
    let pose = skeleton(Idle, 0., true, Support::Harness(c));
    let [right, left] = [0, 1]
        .map(|side| [0, 1, 2].map(|pair| pose.joints[LIMBS + 9 * side + 3 * pair + 2].origin));
    assert!(left[2].y > right[2].y + 0.32);
    assert!(left[1].y > right[1].y + 0.20);
    c.turn = 0.;
    c.pitch = -1.;
    c.flare = 1.;
    let pose = skeleton(Idle, 0., true, Support::Harness(c));
    for side in 0..2 {
        let foot = pose.joints[LIMBS + 9 * side + 2];
        assert!((foot.origin.y - Hind.height()).abs() < 1e-6);
    }
}

#[test]
fn gait_contacts_do_not_skate_or_stretch() {
    // Compare successive support points after restoring the travel removed
    // from the in-place clips. Include wrapping contacts and loop closure.
    const N: usize = 240;
    for (gait, _, _) in CLIPS {
        let mut previous = [None::<Vec3>; 6];
        let mut used = [false; 6];
        let mut suspended = false;
        let mut last = pose(gait, 0.);
        for frame in 0..=N {
            let time = frame as f64 / N as f64;
            let sampled = pose(gait, time);
            for (a, b) in sampled.joints.iter().zip(&last.joints) {
                assert!((a.x.cross(a.y) - a.z).len() < 1e-9);
                assert!((a.z.len() - 1.).abs() < 1e-9);
                assert!(
                    a.x.dot(b.x) > 0.95 && a.y.dot(b.y) > 0.95,
                    "{gait:?} {} flipped",
                    a.name
                );
            }
            let mut planted = [false; 6];
            for n in 0..6 {
                let pair = PAIRS[n % 3];
                let i = LIMBS + n * 3;
                let [a, b] = pair.lengths();
                let p = |k: usize| sampled.joints[i + k].origin;
                assert!(((p(1) - p(0)).len() - a).abs() < 1e-9);
                assert!(((p(2) - p(1)).len() - b).abs() < 1e-9);
                if let Some(step) = step(gait, pair, n >= 3, time)
                    && step.phase < step.stance
                {
                    let point = p(2) - Vec3::Y * pair.height() + Vec3::Z * (step.distance * time);
                    assert!(point.y.abs() < 1e-9, "{gait:?} {pair:?} lifted at {time}");
                    if let Some(old) = previous[n] {
                        assert!(
                            (point - old).len() < 1e-9,
                            "{gait:?} {pair:?} slid at {time}"
                        );
                    }
                    previous[n] = Some(point);
                    used[n] = true;
                    planted[n] = true;
                } else {
                    previous[n] = None;
                }
            }
            let count = planted.iter().filter(|&&p| p).count();
            match gait {
                Trot => {
                    assert_eq!(planted[0], planted[4]);
                    assert_eq!(planted[1], planted[3]);
                    assert!(count == 0 || count == 2);
                }
                Gallop => suspended |= count == 0,
                Climb => assert!(count >= 5),
                Walk | Idle => assert!(count >= 2),
            }
            last = sampled;
        }
        assert!(gait != Gallop || suspended);
        let reaches = matches!(gait, Gallop | Climb);
        assert_eq!(used, [true, true, reaches, true, true, reaches]);
        for (a, b) in last.joints.iter().zip(pose(gait, 0.).joints) {
            assert!((a.origin - b.origin).len() < 1e-9);
            assert!((a.x - b.x).len() < 1e-9 && (a.y - b.y).len() < 1e-9);
        }
    }
}
