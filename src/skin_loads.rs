//! Reference each pick to the edited parent or to the fitted hardware,
//! independently of the frame calculation used in assembly.
use super::*;
use crate::craft::{Placement, Pose, Socket, Source};

fn check(j: &Joint, point: Vec3, normal: Vec3) {
    assert!((j.socket - point).len() < 2e-5, "{j:?}, {point:?}");
    assert!((j.normal - normal).len() < 2e-5, "{j:?}, {normal:?}");
}

#[test]
fn picked_rail_uses_the_sheared_hull_but_carries_its_payload_on_its_outer_face() {
    let mut hull = Craft::empty();
    hull.insert(Part::Spine, 0).unwrap();
    let mut cfg = hull.config(0).unwrap();
    let mut shape = cfg.tank_shape(Part::Spine).unwrap();
    shape.skew_cm = [42, 58];
    cfg.tank = Some(shape);
    hull.set_config(0, cfg).unwrap();
    hull.rotate(0, false).unwrap();
    hull.tilt(0, [17, -22, 9]).unwrap();
    let host = hull.layout()[0];
    let pick = vector(host.point([0.375, -2.3, 0.5]));
    let outward = vector(host.transform().normal([0.6, 0., 0.8]));
    let socket = Socket::pick(host, pick, outward, false).unwrap();
    for (copies, mirror) in [(2, true), (3, false)] {
        let (mut c, rail) = hull
            .placed(
                Source::New(Part::Radial),
                Placement::Skin {
                    host: 0,
                    socket,
                    copies,
                    mirror,
                },
                false,
            )
            .unwrap();
        c.mount(Part::SideChute, rail).unwrap();
        for rotated in [false, true] {
            if rotated {
                c.rotate(rail, false).unwrap();
            }
            let report = c.check();
            let parts = report.instances();
            let order = joints(&c, &report);
            for i in 0..usize::from(copies) {
                let rail = 1 + 2 * i;
                let inside = order.iter().find(|j| j.child == rail).unwrap();
                let outside = order.iter().find(|j| j.child == rail + 1).unwrap();
                assert_eq!((inside.parent, outside.parent), (0, rail));
                if i == 0 && !rotated {
                    check(inside, pick, outward);
                }
                let normal = vector(parts[rail].direction([0., 0., 1.]));
                let seat = vector(parts[rail].wall_seat());
                check(inside, seat, normal);
                check(
                    outside,
                    seat + normal * f64::from(Part::Radial.spec().mount_depth),
                    normal,
                );
            }
        }
    }
}

#[test]
fn reflected_picks_follow_the_physical_host_once_and_ignore_payload_offsets() {
    let c = Craft::decode("KSP18 0 0 Ba 0,90,0,m2,0,0,wa[w:500:240:160:15:aileron]").unwrap();
    let a = c.layout()[1];
    let socket = Socket::pick(
        a,
        vector(a.center()) + vector(a.direction([0.1, -0.56, -0.5])),
        vector(a.direction([1., 0., 0.])),
        false,
    )
    .unwrap();
    let (mut c, id) = c
        .placed(
            Source::New(Part::Battery),
            Placement::Skin {
                host: 1,
                socket,
                copies: 2,
                mirror: true,
            },
            false,
        )
        .unwrap();
    c.set_pose(
        1,
        Pose {
            offset: [10, 15, 20],
            rotation: [25, 0, 14],
        },
    )
    .unwrap();
    for moved in [false, true] {
        if moved {
            c.set_pose(
                id,
                Pose {
                    offset: [10, -20, 12],
                    rotation: [6, 12, -9],
                },
            )
            .unwrap();
        }
        assert_eq!(Craft::decode(&c.encode()).unwrap(), c);
        let report = c.check();
        let parts = report.instances();
        let order = joints(&c, &report);
        for (parent, child, sign) in [(1, 3, 1.), (2, 4, -1.)] {
            let j = order.iter().find(|j| j.child == child).unwrap();
            assert_eq!(j.parent, parent);
            let h = parts[parent];
            let seat = vector(h.center()) + vector(h.direction([sign * 0.1, -0.56, -0.5]));
            check(j, seat, vector(h.direction([sign, 0., 0.])));
            let gap = (vector(parts[child].wall_seat()) - seat).len();
            assert!((gap - if moved { 0.0644_f64.sqrt() } else { 0. }).abs() < 2e-5);
        }
    }
    // A brace takes over after the original wing root is lost. Traversing
    // through the payload must not flip the installed seat or normal.
    let parts = c.layout();
    let c = c
        .with_strut([0, 3], [0, 3].map(|i| vector(parts[i].center())))
        .unwrap();
    let mut frame = Structure::new(&c, &c.check());
    let stack = &mut std::sync::Arc::make_mut(&mut frame.stacks)[0];
    let old = *stack
        .joints
        .iter()
        .find(|j| j.child == 3 && j.parent == 1)
        .unwrap();
    stack.joints.retain(|j| j.child != 1);
    stack.reconnect();
    let new = stack.joints.iter().find(|j| j.id == old.id).unwrap();
    assert!(new.reversed);
    assert_eq!(new.installed_slots(), [1, 3]);
    check(new, old.socket, old.normal);
    let brace = stack.joints.iter().find(|j| j.strut_length > 0.).unwrap();
    for (actual, expected) in brace
        .strut_points()
        .unwrap()
        .into_iter()
        .zip(c.struts()[0].points(&parts))
    {
        assert!((actual - expected).len() < 1e-9);
    }
}

#[test]
fn separate_panel_couple_and_torn_impulses_use_one_common_origin() {
    let c = Craft::decode(include_str!(
        "../benchmarks/spaceplane/panels/wren-panels.craft"
    ))
    .unwrap();
    let report = c.check();
    let fuel = &report.stages().unwrap()[0].loads;
    let mut frame = Structure::new(&c, &report);
    let mut loads = vec![Loads::default(); fuel.len()];
    let mut pending = vec![Impact::default(); fuel.len()];
    let coordinates = |i: usize| vector(report.instances()[i].center());
    for i in [12, 13] {
        loads[i] = Loads {
            force: Vec3::new(175., -1000., 2400.),
            torque: Vec3::new(-30., 60., 19.),
        };
        pending[i].joules = 50000.;
    }
    // Isolate the free couple on each leaf before the sweep sends it
    // through the braced wing. Moving a wrench preserves its moment.
    let mut swept = loads.clone();
    let stack = &frame.stacks[0];
    stack.gather(&mut swept);
    for i in [12, 13] {
        let blade = report.instances()[i];
        let root = vector(blade.wall_seat());
        let at = |point: Vec3| loads[i].torque + (coordinates(i) - point).cross(loads[i].force);
        let host = report.instances()[i - 8];
        let wall = host.hardware().wall_at(0);
        let old = vector(host.transform().point(wall.point(0., 1.)));
        assert!(((old - root).len() - 0.6739).abs() < 0.0001);
        assert!((at(old) - at(root)).len() > 100.);
        assert!((swept[i].torque - at(root)).len() < 0.01);
    }
    let sum = |loads: &[Loads]| {
        let mut total = Loads::default();
        let origin = Vec3::new(1.7, -5.2, 3.4);
        for (slot, p) in loads.iter().enumerate() {
            total.force = total.force + p.force;
            total.torque = total.torque + p.torque + (coordinates(slot) - origin).cross(p.force);
        }
        total
    };
    let mut stress = Stress::default();
    let cuts = frame.absorb_mount_work(0, &mut stress, &[(12, 50000.), (13, 50000.)], &mut pending);
    assert_eq!(cuts.len(), 2);
    let before = sum(&loads);
    frame.split_mount_impulse(0, fuel, &cuts, coordinates, &mut loads, &mut pending);
    let after = sum(&loads);
    assert!(loads[4].force.len() > 100. && loads[5].force.len() > 100.);
    assert!((before.force - after.force).len() < 1e-8);
    assert!((before.torque - after.torque).len() < 1e-8);
    let paid = pending.iter().map(|p| p.joules).sum::<f64>() + stress.pulse_loss;
    assert!((paid - 100000.).abs() < 1e-7);
}
