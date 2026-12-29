use super::*;

fn wall(copies: u8) -> Placement {
    Placement::Surface {
        host: 0,
        degrees: 90,
        offset: 0,
        copies,
    }
}

fn mirror() -> Placement {
    Placement::Mirror {
        host: 0,
        degrees: 90,
        offset: 0,
    }
}

fn brace(c: &Craft, pair: [usize; 2], x: i32) -> Craft {
    let parts = c.layout();
    let points = [
        parts[pair[0]].anchor_point([x, 150, 0]),
        parts[pair[1]].anchor_point([x, -250, 0]),
    ];
    c.with_strut(pair, points).unwrap()
}

fn drop_group(c: &Craft, id: usize, target: Placement) -> Craft {
    let (mut next, _, held) = c
        .preview_group(Source::Existing(id), target, false, 0, [0; 3])
        .unwrap();
    next.weld_placement(&held);
    next
}

#[test]
fn mounted_links_follow_each_copy_through_lift_park_reload_and_drop() {
    for (design, target) in [
        ("KSP7 0 Fa 0,90,0,2,0,0,BaBa", wall(2)),
        ("KSP8 0 Fa 0,90,0,m2,0,0,BaBa", mirror()),
    ] {
        for links in [vec![[1, 2], [3, 4]], vec![[3, 4]], vec![[1, 2]], vec![]] {
            let mut c = Craft::decode(design)
                .unwrap()
                .with_welds(links.clone())
                .unwrap();
            for &pair in &links {
                c = brace(&c, pair, if pair == [3, 4] { -500 } else { 625 });
            }
            let (lift, id) = c.lift_assembly(1).unwrap();
            let (park, id) = lift.parked(id, [200, 500, -10], 0).unwrap();
            let loaded = Craft::decode(&park.encode()).unwrap();
            let restored = drop_group(&loaded, id, target);
            assert_eq!(restored.struts(), c.struts());
            let internal: Vec<_> = restored
                .welds()
                .iter()
                .copied()
                .filter(|p| p[0] != 0)
                .collect();
            assert_eq!(internal, links);
            assert_eq!(loaded.design_links(), c.design_links());
            assert_eq!(loaded.floating_count(), 4);
            let visible = loaded.floating_instances(0.);
            assert_eq!(visible.len(), 2);
            assert_eq!(
                loaded.floating_struts(&visible).count(),
                usize::from(links.contains(&[1, 2]))
            );
            assert_eq!(loaded, park);
        }
    }
}

#[test]
fn nested_mount_keeps_anchors_and_stages_but_releases_cut_links() {
    // Picking the middle ring leaves its parent in place. In the hidden
    // parent ring, even the second copy must stay outside the carried set.
    let c = Craft::decode("KSP8 0 Fa 0,65,0,m2,0,0,Ba 1,0,0,m2,0,0,BaBa 3,0,0,m2,0,0,BaDa")
        .unwrap()
        .insert_stage(0)
        .unwrap()
        .assign_stage(5, 0)
        .unwrap();
    let c = c
        .with_welds(vec![[1, 3], [2, 5], [3, 4], [5, 6], [9, 10]])
        .unwrap();
    let c = brace(&brace(&brace(&c, [2, 5], 625), [4, 7], 400), [6, 9], -475);
    let (p, id) = c.lift_assembly(2).unwrap();
    assert_eq!(p.design_links(), (3, 2));
    let p = Craft::decode(&p.insert_stage(0).unwrap().encode()).unwrap();
    let visible = p.floating_instances(0.);
    assert_eq!(visible.len(), 4);
    assert_eq!(p.floating_struts(&visible).next().unwrap().slots, [1, 2]);
    let target = Placement::Mirror {
        host: 1,
        degrees: 0,
        offset: 0,
    };
    let (restored, _) = p.reattach(id, target, false, 0).unwrap();
    assert_eq!(restored.struts(), &c.struts()[1..]);
    assert_eq!(restored.welds(), &c.welds()[2..]);
    assert_eq!(restored.action_stage(5), Some(1));
    assert_eq!(Craft::decode(&restored.encode()).unwrap(), restored);
}

#[test]
fn duplicate_and_parked_duplicate_rebase_only_their_own_links() {
    let c = Craft::decode("KSP7 0 Fa 0,90,0,2,0,0,BaBa|3,4").unwrap();
    let c = brace(&brace(&c, [0, 1], 100), [3, 4], -590);
    let (d, first) = c.duplicated(1, [0; 3]).unwrap();
    let (d, second) = d.duplicated(first, [100, 250, 0]).unwrap();
    let d = Craft::decode(&d.encode()).unwrap();
    let d = d.discard_floating(second).unwrap();
    let target = Placement::Surface {
        host: 0,
        degrees: 0,
        offset: 0,
        copies: 2,
    };
    let (built, _) = d.reattach(first, target, false, 0).unwrap();
    assert_eq!(built.welds(), [[3, 4], [7, 8]]);
    assert_eq!(&built.struts()[..2], c.struts());
    assert_eq!(
        built.struts()[2],
        Strut {
            slots: [7, 8],
            ..c.struts()[1]
        }
    );
    assert_eq!(d.discard_floating(first).unwrap(), c);
}

#[test]
fn axial_slice_transfers_mirror_feet_and_rejects_lossy_cuts() {
    let c = Craft::decode("KSP8 0 Fa 0,65,0,m2,0,0,BaBaBa|2,3 5,6").unwrap();
    let half = brace(&c, [5, 6], -590);
    let c = brace(&half, [2, 3], 590);
    let (p, id) = c.lift_assembly(2).unwrap();
    assert_eq!(p.design_links(), c.design_links());
    let p = Craft::decode(&p.encode()).unwrap();
    let node = Placement::Node {
        index: 1,
        top: false,
    };
    assert_eq!(p.reattach(id, node, false, 0).unwrap().0, c);
    for c in [
        half,
        c.with_welds(vec![[5, 6]]).unwrap(),
        brace(&c, [2, 5], 450),
    ] {
        let before = c.encode();
        assert!(c.lift_assembly(2).unwrap_err().contains("Split"));
        assert!(c.duplicated(2, [0; 3]).unwrap_err().contains("Split"));
        assert_eq!(c.encode(), before);
    }
}

#[test]
fn expanding_and_reducing_groups_checks_every_link_and_the_final_strut_limit() {
    let c = Craft::decode("KSP7 0 Fa 0,90,0,1,0,0,BaBa|1,2").unwrap();
    let mut c = brace(&c, [1, 2], 600);
    let (p, id) = c.lift_assembly(1).unwrap();
    let mirrored = p.reattach(id, mirror(), false, 0).unwrap().0;
    assert_eq!(mirrored.welds(), [[1, 2], [3, 4]]);
    assert_eq!(
        mirrored.struts()[1].anchors,
        [[-600, 150, 0], [-600, -250, 0]]
    );
    let (p, id) = mirrored.lift_assembly(1).unwrap();
    assert_eq!(p.reattach(id, wall(1), false, 0).unwrap().0, c);
    let (p, id) = mirrored.without_strut(1).unwrap().lift_assembly(1).unwrap();
    assert!(
        p.reattach(id, wall(1), false, 0)
            .unwrap_err()
            .contains("Split")
    );
    for x in 0..31 {
        c = brace(&c, [1, 2], x);
    }
    let (p, id) = c.lift_assembly(1).unwrap();
    assert_eq!(
        p.reattach(id, wall(2), false, 0).unwrap().0.struts().len(),
        64
    );
    let c = brace(&c, [1, 2], 31);
    let (p, id) = c.lift_assembly(1).unwrap();
    let before = p.encode();
    assert_eq!(
        p.reattach(id, wall(2), false, 0),
        Err("Strut limit reached")
    );
    assert_eq!(p.encode(), before);
    assert_eq!(p.reattach(id, wall(1), false, 0).unwrap().0, c);
}

#[test]
fn single_axial_pick_keeps_the_braced_nested_mates_with_ctrl() {
    let c = Craft::decode("KSP7 0 Fa 0,90,0,2,0,0,BaBa 2,0,0,2,0,0,Ba").unwrap();
    let c = c.with_welds(vec![[2, 5], [4, 6]]).unwrap();
    let c = brace(&brace(&c, [2, 5], 600), [4, 6], 600);
    let (p, id) = c.park_selection(2, [0; 3], 0, true).unwrap();
    assert_eq!(p.design_links(), (2, 2));
    let p = Craft::decode(&p.encode()).unwrap();
    let node = Placement::Node {
        index: 1,
        top: false,
    };
    assert_eq!(p.reattach(id, node, true, 0).unwrap().0, c);
}

#[test]
fn unchanged_ring_keeps_a_removed_intercopy_seam_off() {
    let c = Craft::decode("KSP7 0 Fa 0,90,0,8,0,0,Fa").unwrap();
    let c = brace(&c.with_welds(vec![[2, 3]]).unwrap(), [1, 3], 100);
    let (p, id) = c.lift_assembly(1).unwrap();
    let p = Craft::decode(&p.encode()).unwrap();
    assert_eq!(p.design_links(), (1, 1));
    assert_eq!(p.floating_struts(&p.floating_instances(0.)).count(), 0);
    let back = drop_group(&p, id, wall(8));
    assert_eq!(back.struts(), c.struts());
    assert_eq!(
        back.welds()
            .iter()
            .filter(|p| p[0] != 0)
            .copied()
            .collect::<Vec<_>>(),
        [[2, 3]]
    );
    assert!(back.welds().contains(&[0, 1]));
    assert_eq!(back.check().tank_welds.len(), 8);
}

#[test]
fn parked_copies_show_only_the_empty_rail_after_a_nested_lift() {
    let mut c = Craft::decode("KSP7 0 Fa 0,0,0,2,0,0,Ba").unwrap();
    let inner = c.attach(Radial, 1, 15, 0, 2).unwrap();
    let booster = c.mount(Booster, inner).unwrap();
    c.attach(Radial, booster, 0, 100, 2).unwrap();
    let (p, id) = c.lift_assembly(inner).unwrap();
    let p = Craft::decode(&p.encode()).unwrap();
    assert_eq!(p.floating_count(), 6);
    let visible = p.floating_instances(0.);
    assert_eq!(visible.len(), 3);
    assert!(visible.iter().all(|v| v.index == id));
    assert_eq!([visible[0].part, visible[2].part], [Radial; 2]);
    assert!(!visible[0].exposed);
    assert!(visible[2].exposed);
}

#[test]
fn parked_ring_rejects_a_single_representative_for_two_copies() {
    let single = "KSP7 0 -\n0,0,0,2,1,KSP7 0 Fa 0,90,0,1,0,0,Ba";
    assert_eq!(Craft::decode(single), Err(INVALID));
}

#[test]
fn detached_records_cannot_link_to_a_hidden_parent_copy() {
    let base = "KSP7 0 -\n0,0,0,2,2,KSP7 0 Fa 0,90,0,2,0,0,Ba 1,0,0,2,0,0,BaBa";
    assert!(Craft::decode(base).is_ok());
    assert_eq!(Craft::decode(&format!("{base}|2,5")), Err(INVALID));
    let with_strut = base.replace("KSP7 0 Fa", "KSP9 0 Fa");
    assert_eq!(
        Craft::decode(&format!("{with_strut}@2,5,0,0,0,0,0,0")),
        Err(INVALID)
    );
    assert_eq!(
        Craft::decode(&base.replace(",2,2,KSP7", ",1,2,KSP7")),
        Err(INVALID)
    );
}

#[test]
fn expanded_ring_gets_new_seams_but_never_across_a_rail() {
    let c = Craft::decode("KSP7 0 Fa 0,90,0,1,0,0,Fa").unwrap();
    let (p, id) = c.lift_assembly(1).unwrap();
    let (mut next, _, held) = p
        .preview_group(Source::Existing(id), wall(8), false, 0, [0; 3])
        .unwrap();
    assert!(next.weld_expanded_placement(&held) > 0);
    assert!(next.welds().contains(&[1, 2]));
    assert!(next.welds().contains(&[0, 1]));
    let mut p = Craft::decode("KSP7 0 Fa").unwrap();
    let rail = p.attach(Radial, 0, 90, 0, 2).unwrap();
    let payload = p.mount(Tank, rail).unwrap();
    p.weld_expanded_placement(&Slots::one(payload));
    assert!(p.welds().is_empty());
}

#[test]
fn side_stacks_keep_their_internal_seams_but_cannot_bridge_a_release_plane() {
    let c = Craft::decode("KSP7 0 BaEaBaDa 0,90,0,2,0,0,BaBa|4,5 6,7").unwrap();
    let (p, id) = c.lift_assembly(4).unwrap();
    let back = drop_group(&p, id, wall(2));
    let blocked: Vec<_> = back
        .weld_sites()
        .into_iter()
        .filter(|s| s.blocked)
        .map(|s| s.slots)
        .collect();
    assert_eq!(blocked, [[2, 5], [2, 7]]);
    for pair in blocked {
        assert!(!back.welds().contains(&pair));
        assert_eq!(
            back.with_welds(vec![pair]),
            Err("Weld would prevent separation")
        );
    }
    assert!(back.welds().contains(&[4, 5]) && back.welds().contains(&[6, 7]));
    assert_eq!(back.stage_rows(), c.stage_rows());
}

#[test]
fn turning_mirror_copies_apart_cannot_save_an_invalid_seam() {
    let c = Craft::decode("KSP8 0 Fa 0,25,0,m2,0,0,Fa|1,2").unwrap();
    let (p, id) = c.lift_assembly(1).unwrap();
    assert!(p.parked(id, [0; 3], 1).unwrap_err().contains("Split"));
    assert_eq!(Craft::decode(&p.encode()).unwrap(), p);
}
