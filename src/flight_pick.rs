//! Flight picking resolves physical slots on the visible assembly. The VAB
//! caches logical IDs, but a flight mesh can move under a stationary ray.
use super::*;

impl Camera {
    /// Use the model-space projection from pilot_scene. Apply the same
    /// hinge motion and structural flex as vehicleVertex in pipeline.metal.
    pub fn pick_flight(&self, g: &Canvas, f: &Flight) -> Option<usize> {
        let model = &g.f.model;
        let (origin, ray) = self.ray(g.mx, g.my);
        let hull = model.posed_hull(None, f.fin_angles())?;
        model
            .nearest_tag(origin, ray, |id| hull.point(id))
            .map(|(v, _)| v.slot as usize)
    }

    /// A pinned readout may still need to know which edge of the screen
    /// its part moved beyond. Reject only the camera near plane.
    pub fn part_anchor(&self, f: &Flight, slot: usize) -> Option<(f32, f32)> {
        let part = f.display_group().instances.get(slot)?;
        let fold = f.part_crush().get(slot).copied().unwrap_or_default();
        let half = 0.5 * (part.height() - fold.axial);
        use astral_explorers::flight::ShellSection;
        let depth = match fold.section {
            ShellSection::Fore => half * 0.5,
            ShellSection::Aft => half * 1.5,
            ShellSection::Whole if part.part.pod() => fold.axial + half,
            ShellSection::Whole => half,
        };
        let p = vector(part.point([fold.inset[0], -depth, fold.inset[1]]));
        let mut pose = f
            .part_poses()
            .get(slot)
            .copied()
            .unwrap_or(flight::PartPose::IDENTITY);
        if part
            .wing
            .is_some_and(|w| w.control == astral_explorers::craft::WingControl::Movable)
            && let Some(c) = f.control_surfaces().find(|c| c.slot == slot)
        {
            pose = c.pose(pose);
        }
        let p = wheel_pose(pose, part, f.part_gear(slot)).point(p);
        let view = self.view_point(p);
        (view.z >= 0.1).then(|| self.screen(view))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{Frame, test_input};
    use astral_explorers::craft::{Craft, Part};

    fn side_view() -> Camera {
        Camera {
            eye: Vec3::new(0., -9., 36.),
            forward: Vec3::Z * -1.,
            right: Vec3::X,
            up: Vec3::Y,
            center: (670., 370.),
            focal: 800.,
            tip: Vec3::ZERO,
        }
    }

    #[test]
    fn physical_copies_are_distinct_and_only_the_front_hull_is_picked() {
        let f = Flight::try_new(&Craft::default()).unwrap();
        let mut frame = Frame::default();
        let input = test_input();
        let mut g = Canvas::new(&mut frame, &input);
        let parts = &f.display_group().instances;
        g.f.model.flight(parts, true, &f);
        let mut camera = side_view();
        let [a, b] = parts
            .iter()
            .enumerate()
            .filter_map(|(i, v)| v.part.booster().then_some(i))
            .collect::<Vec<_>>()[..]
        else {
            panic!("expected twin boosters")
        };
        assert_eq!(parts[a].index, parts[b].index);
        for i in [0, 1, 6, a, b] {
            (g.mx, g.my) = camera.part_anchor(&f, i).unwrap();
            assert_eq!(camera.pick_flight(&g, &f), Some(i));
        }
        assert_eq!(camera.part_anchor(&f, parts.len()), None);
        camera.eye = Vec3::new(36., -9., 0.);
        camera.forward = Vec3::X * -1.;
        camera.right = Vec3::Z * -1.;
        (g.mx, g.my) = camera.part_anchor(&f, 6).unwrap();
        let near = if parts[a].x > parts[b].x { a } else { b };
        assert_eq!(camera.pick_flight(&g, &f), Some(near));
        (g.mx, g.my) = (5., 5.);
        assert_eq!(camera.pick_flight(&g, &f), None);
    }

    #[test]
    fn steering_moves_the_elevon_into_the_ray_without_remeshing() {
        let craft = Craft::decode("KSP10 0 AaBaBaDa 2,0,50,1,0,0,wa[e:240:100:67:0:true]").unwrap();
        let mut f = Flight::try_new(&craft).unwrap();
        f.orbit_test();
        f.set_sas(false);
        let mut frame = Frame::default();
        let input = test_input();
        let mut g = Canvas::new(&mut frame, &input);
        let camera = side_view();
        let parts = &f.display_group().instances;
        g.f.model.flight(parts, false, &f);
        let revision = g.f.model.revision;
        let slot = f.control_surfaces().next().unwrap().slot;
        let trailing = vector(parts[slot].point([0., -0.84, 0.]));
        f.steer(0., 1., 0.);
        f.step(3. / 60.);
        g.f.model.flight(&f.display_group().instances, false, &f);
        let c = f.control_surfaces().next().unwrap();
        assert!(c.angle.abs() > 0.1);
        let mount = f
            .part_poses()
            .get(slot)
            .copied()
            .unwrap_or(flight::PartPose::IDENTITY);
        (g.mx, g.my) = camera.screen(camera.view_point(c.pose(mount).point(trailing)));
        assert_eq!(camera.pick_flight(&g, &f), Some(slot));
        f.steer(0., 0., 0.);
        f.step(3. / 60.);
        g.f.model.flight(&f.display_group().instances, false, &f);
        assert_eq!(f.control_surfaces().next().unwrap().angle, 0.);
        assert_ne!(camera.pick_flight(&g, &f), Some(slot));
        assert_eq!(g.f.model.revision, revision);
    }

    #[test]
    fn separate_rings_move_into_their_own_rays_without_remeshing() {
        use astral_explorers::pilot::{Command, Run};
        let mut craft = Craft::empty();
        for part in [
            Part::Capsule,
            Part::Tank,
            Part::Gear,
            Part::Tank,
            Part::Tank,
            Part::Tank,
            Part::Gear,
            Part::Engine,
        ] {
            craft.insert(part, craft.stack_len()).unwrap();
        }
        let mut run = Run::new(Flight::try_new(&craft).unwrap());
        let mut frame = Frame::default();
        let input = test_input();
        let mut g = Canvas::new(&mut frame, &input);
        let camera = side_view();
        let parts = &run.sim.display_group().instances;
        g.f.model.flight(parts, true, &run.sim);
        let revision = g.f.model.revision;
        let pose = flight::gear::Linkage::for_part(Part::Gear).place(Gear::Deployed.pose());
        let d = pose.radius as f32 * std::f32::consts::FRAC_1_SQRT_2;
        let rings = [2, 6];
        let rays = rings.map(|slot| {
            let p = vector(parts[slot].point([d, -pose.depth as f32, d]));
            camera.screen(camera.view_point(p))
        });
        run.command(Command::Part {
            id: 2,
            action: flight::PartAction::Gear(true),
        });
        for selected in rings {
            run.sim.step(2.4);
            let f = &run.sim;
            assert_eq!(f.part_gear(selected), Gear::Deployed);
            g.f.model.flight(&f.display_group().instances, true, f);
            assert_eq!(g.f.model.revision, revision);
            for (slot, ray) in rings.into_iter().zip(rays) {
                (g.mx, g.my) = ray;
                assert_eq!(
                    camera.pick_flight(&g, f),
                    (slot == selected).then_some(slot)
                );
            }
            run.command(Command::Gear);
        }
    }

    #[test]
    fn wheel_anchors_follow_only_the_selected_symmetry_group() {
        use astral_explorers::pilot::{Command, Run};
        let craft = Craft::decode(include_str!("../examples/sonic-jet.craft")).unwrap();
        let mut run = Run::new(Flight::try_new(&craft).unwrap());
        let camera = side_view();
        let wheels: Vec<_> = run
            .sim
            .display_group()
            .instances
            .iter()
            .enumerate()
            .filter_map(|(i, p)| (p.part == Part::SwiftGear).then_some(i))
            .collect();
        let [nose, left, right] = wheels[..] else {
            panic!("expected tricycle gear")
        };
        let anchors = |f: &Flight| [nose, left, right].map(|i| camera.part_anchor(f, i).unwrap());
        let initial = anchors(&run.sim);
        run.command(Command::Part {
            id: left as u32,
            action: flight::PartAction::Gear(true),
        });
        run.sim.step(2.4);
        let deployed = anchors(&run.sim);
        assert_eq!(initial[0], deployed[0]);
        assert_ne!(initial[1], deployed[1]);
        assert_ne!(initial[2], deployed[2]);
        let mut model = Model::default();
        let parts = &run.sim.display_group().instances;
        model.flight(parts, true, &run.sim);
        for i in wheels {
            let expected = wheel_pose(flight::PartPose::IDENTITY, &parts[i], run.sim.part_gear(i));
            assert_eq!(model.flex[i + 1], expected.packed());
        }
    }

    #[test]
    fn a_deployed_foot_moves_into_the_ray_without_remeshing() {
        for part in [
            Part::Gear,
            Part::SurveyorLandingGear,
            Part::EagleLandingGear,
        ] {
            let mut craft = Craft::empty();
            for part in [Part::Capsule, Part::Tank, Part::Engine, Part::Split, part] {
                craft.insert(part, craft.stack_len()).unwrap();
            }
            let mut f = Flight::try_new(&craft).unwrap();
            let mut frame = Frame::default();
            let input = test_input();
            let mut g = Canvas::new(&mut frame, &input);
            let camera = side_view();
            let parts = &f.display_group().instances;
            g.f.model.flight(parts, true, &f);
            let revision = g.f.model.revision;
            let pose = flight::gear::Linkage::for_part(part).place(Gear::Deployed.pose());
            let d = pose.radius as f32 * std::f32::consts::FRAC_1_SQRT_2;
            let p = vector(parts[4].point([d, -pose.depth as f32, d]));
            (g.mx, g.my) = camera.screen(camera.view_point(p));
            assert_eq!(camera.pick_flight(&g, &f), None);
            f.toggle_gear();
            f.step(2.4);
            g.f.model.flight(&f.display_group().instances, true, &f);
            assert_eq!(g.f.model.revision, revision);
            assert_eq!(camera.pick_flight(&g, &f), Some(4));
        }
    }
}
