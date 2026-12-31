use crate::craft::{Craft, Part, Pose, TankShape};

// A battery on either neighbouring tank reaches across the clamshell's
// radius. Only its axial overhang and the door position determine the fit.
fn stack(bay: Part, rotated: bool) -> Craft {
    let mut craft = Craft::empty();
    for part in [Part::Tank, bay, Part::Tank] {
        craft.insert(part, craft.stack_len()).unwrap();
    }
    let bore = TankShape::micrometres(bay.spec().width) - 150_000;
    for i in [0, 2] {
        let mut cfg = craft.config(i).unwrap();
        cfg.tank = Some(TankShape {
            top_um: bore,
            bottom_um: bore,
            ..TankShape::for_part(Part::Tank).unwrap()
        });
        craft.set_config(i, cfg).unwrap();
    }
    if rotated {
        craft
            .set_pose(
                0,
                Pose {
                    rotation: [27, -19, 33],
                    offset: [40, 25, -80],
                },
            )
            .unwrap();
        assert!(craft.check().instances()[1].direction([0., 1., 0.])[0].abs() > 0.2);
    }
    craft
}

#[test]
fn bay_clearance_checks_both_ends_of_each_door_and_fixed_wall() {
    for bay in [Part::ServiceBay, Part::CargoBay] {
        for rotated in [false, true] {
            let stack = stack(bay, rotated);
            for (host, sign) in [(0, 1), (2, -1)] {
                for angle in [0, 180] {
                    let mut craft = stack.clone();
                    // The 53 cm pack crosses the socket plane by 11.5 cm.
                    assert_eq!(
                        craft.attach(Part::BrickCell, host, angle, sign * 70, 1),
                        Err("Parts overlap")
                    );
                    assert_eq!(craft, stack);
                }
                let closed = stack.config(1).unwrap();
                let mut open = closed;
                open.deployed = true;
                let mut craft = stack.reconfigured(1, open).unwrap();
                assert_eq!(
                    craft.attach(Part::BrickCell, host, 180, sign * 70, 1),
                    Err("Parts overlap")
                );
                craft
                    .attach(Part::BrickCell, host, 0, sign * 70, 1)
                    .unwrap();
                let saved = craft.encode();
                assert_eq!(craft.set_config(1, closed), Err("Parts overlap"));
                assert_eq!(craft.encode(), saved);
                assert_eq!(Craft::decode(&saved).unwrap(), craft);
            }
        }
    }
}

#[test]
fn bay_clearance_leaves_the_next_tank_clear_beyond_either_end() {
    for bay in [Part::ServiceBay, Part::CargoBay] {
        for rotated in [false, true] {
            let mut craft = stack(bay, rotated);
            for (host, sign) in [(0, 1), (2, -1)] {
                for angle in [0, 180] {
                    // A 13.5 cm gap remains between pack and socket plane.
                    craft
                        .attach(Part::BrickCell, host, angle, sign * 45, 1)
                        .unwrap();
                }
            }
            for deployed in [true, false] {
                let mut cfg = craft.config(1).unwrap();
                cfg.deployed = deployed;
                craft.set_config(1, cfg).unwrap();
                assert_eq!(Craft::decode(&craft.encode()).unwrap(), craft);
            }
        }
    }
}
