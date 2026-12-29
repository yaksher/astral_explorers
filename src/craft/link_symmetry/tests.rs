use super::*;
use crate::craft::{Part, Pose};

fn seed(c: &Craft, parts: &[Instance], slots: Pair) -> Strut {
    let [a, b] = slots;
    c.preview_strut(
        parts,
        slots,
        [
            parts[a].anchor_point([375, 140, 500]),
            parts[b].anchor_point([-375, -250, 500]),
        ],
    )
    .unwrap()
}

#[test]
fn turns_about_a_posed_host_keep_the_picked_phase_and_round_trip() {
    for n in [2, 3, 4, 6, 8] {
        let mut craft = Craft::decode(&format!("KSP7 0 Fa 0,23,0,{n},0,0,Ba")).unwrap();
        craft
            .set_pose(
                0,
                Pose {
                    rotation: [-22, 53, 25],
                    offset: [25, 10, 120],
                },
            )
            .unwrap();
        let parts = craft.layout();
        let source = seed(&craft, &parts, [0, n]);
        let copies = craft.strut_copies(&parts, source).unwrap();
        assert_eq!(copies.len(), n);
        let [pivot, axis] = [parts[0].center(), parts[0].direction([0., 1., 0.])].map(vec);
        for (k, brace) in copies.iter().enumerate() {
            assert_eq!(brace.slots, [0, 1 + (n - 1 + k) % n]);
            for (p, q) in source.points(&parts).into_iter().zip(brace.points(&parts)) {
                let target =
                    pivot + (p - pivot).rotated(axis.normalized(), TAU * k as f64 / n as f64);
                assert!((q - target).len() < 0.001, "{n} {k} {p:?} {q:?} {target:?}");
            }
        }
        let installed = craft.with_struts(&copies).unwrap();
        let saved = Craft::decode(&installed.encode()).unwrap();
        assert_eq!(installed, saved);
        for &copy in &copies {
            let removals = saved.strut_copies(&parts, copy).unwrap();
            assert_eq!(saved.without_struts(&removals), craft);
        }
    }
}

#[test]
fn paired_and_nested_branches_keep_phase_and_reflect_local_feet() {
    let mut c = Craft::decode("KSP8 0 Fa 0,65,0,m2,0,0,Ba").unwrap();
    let outer = c.attach(Part::Tank, 1, 25, 0, 4).unwrap();
    assert!(c.mirror_group(outer));
    c.set_pose(
        1,
        Pose {
            rotation: [4, 13, -11],
            offset: [23, 11, 45],
        },
    )
    .unwrap();
    let parts = c.layout();
    for pair in [[0, 4], [1, 3], [2, 3]] {
        let from = seed(&c, &parts, pair);
        let copies = c.strut_copies(&parts, from).unwrap();
        assert_eq!(copies.len(), 2);
        for (p, q) in from
            .points(&parts)
            .into_iter()
            .zip(copies[1].points(&parts))
        {
            assert!((q - Vec3::new(-p.x, p.y, p.z)).len() < 2e-5);
        }
    }
    let c = Craft::decode("KSP7 0 FaFa 0,15,0,4,0,0,Ba 1,45,0,4,0,0,Ba").unwrap();
    let parts = c.layout();
    let wanted = [[3, 9], [4, 6], [5, 7], [2, 8]];
    assert_eq!(c.link_copies(&parts, [9, 3]).unwrap(), wanted);
    let copies = c.strut_copies(&parts, seed(&c, &parts, [9, 3])).unwrap();
    assert_eq!(copies.iter().map(|s| s.slots).collect::<Vec<_>>(), wanted);
}

#[test]
fn axes_cross_links_and_independent_parts_do_not_duplicate_or_fan_out() {
    let c = Craft::decode("KSP7 0 FaFa 0,0,0,4,0,0,Ba 1,20,0,1,0,0,Ba").unwrap();
    let p = c.layout();
    let from = Strut {
        slots: [2, 4],
        anchors: [[0, 100, 625]; 2],
    };
    assert_eq!(c.strut_copies(&p, from).unwrap().len(), 2);
    assert_eq!(c.link_copies(&p, from.slots).unwrap(), [[2, 4], [3, 5]]);
    assert_eq!(
        c.link_copies(&p, [2, 3]).unwrap(),
        [[2, 3], [3, 4], [4, 5], [2, 5]]
    );
    assert_eq!(c.link_copies(&p, [0, 1]).unwrap(), [[0, 1]]);
    assert_eq!(c.link_copies(&p, [2, 6]), Err(UNPAIRED));
    assert_eq!(c.link_copies(&p[..6], [2, 4]), Err(MISSING));
    let axial = Strut {
        slots: [0, 2],
        anchors: [[0, 0, 0], [0, 0, 625]],
    };
    assert!(
        c.strut_copies(&p, axial)
            .unwrap()
            .iter()
            .all(|s| s.anchors[0] == [0; 3])
    );
    let m = Craft::decode("KSP8 0 Fa 0,90,0,m2,0,0,Ba").unwrap();
    let between = Strut {
        slots: [1, 2],
        anchors: [[375, 0, 500], [-375, 0, 500]],
    };
    assert_eq!(m.strut_copies(&m.layout(), between).unwrap(), [between]);
}

#[test]
fn additions_fill_missing_copies_and_removal_preserves_other_braces() {
    let c = Craft::decode("KSP7 0 Fa 0,55,0,4,0,0,Ba").unwrap();
    let p = c.layout();
    let first = seed(&c, &p, [0, 2]);
    let mut other = first;
    other.anchors[1][1] += 20;
    let initial = c.with_struts(&[first, other]).unwrap();
    let copies = c.strut_copies(&p, first).unwrap();
    let missing = initial.strut_copies(&p, copies[2]).unwrap();
    assert_eq!(missing.len(), 3);
    let all = initial.with_struts(&missing).unwrap();
    let remove = all.strut_copies(&p, copies[1]).unwrap();
    assert_eq!(all.without_struts(&remove).struts(), [other]);
    let crowded: Vec<_> = (0..63)
        .map(|i| {
            let mut extra = first;
            extra.anchors[0][1] += i + 1;
            extra
        })
        .collect();
    let full = c.with_struts(&crowded).unwrap();
    assert_eq!(
        full.strut_copies(&p, first).unwrap_err(),
        "Strut limit reached"
    );
    assert!(full.with_struts(&copies).is_err());
    assert_eq!(full.struts().len(), 63);
}

#[test]
fn unequal_branches_only_share_common_turns() {
    let c = Craft::decode("KSP7 0 FaFa 0,15,0,4,0,0,Ba 1,45,0,2,0,0,Ba").unwrap();
    let parts = c.layout();
    let expected = [[3, 7], [5, 6]];
    assert_eq!(c.link_copies(&parts, [3, 7]).unwrap(), expected);
    let braces = c.strut_copies(&parts, seed(&c, &parts, [3, 7])).unwrap();
    assert_eq!(braces.iter().map(|s| s.slots).collect::<Vec<_>>(), expected);
    for design in [
        "KSP7 0 FaFa 0,15,0,4,0,0,Ba 1,45,0,3,0,0,Ba",
        "KSP8 0 FaFa 0,15,0,4,0,0,Ba 1,45,0,m2,0,0,Ba",
    ] {
        let c = Craft::decode(design).unwrap();
        assert_eq!(c.link_copies(&c.layout(), [3, 7]), Err(UNPAIRED));
    }
}

#[test]
fn competing_rounded_fittings_require_an_explicit_single_removal() {
    let c = Craft::decode("KSP7 0 Fa 0,55,0,3,0,0,Ba").unwrap();
    let parts = c.layout();
    let first = seed(&c, &parts, [0, 1]);
    let second = c.strut_copies(&parts, first).unwrap()[1];
    let mut nearby = second;
    nearby.anchors[0][0] += 1;
    let crowded = c.with_struts(&[first, second, nearby]).unwrap();
    assert_eq!(
        crowded.strut_copies(&parts, first).unwrap_err(),
        "Ambiguous fittings. Try Single copy"
    );
    assert_eq!(crowded.without_struts(&[first]).struts(), [second, nearby]);
}
