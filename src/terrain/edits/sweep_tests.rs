use super::{Body, Terrain, Vec3};

fn fixed(body: Body, x: f64, z: f64) -> Vec3 {
    Vec3::new(x, body.radius(), z).normalized()
}

#[test]
fn fast_contact_keeps_craters_and_cuts_across_extensions_and_reload() {
    let body = Body::Earth;
    let at = |x| fixed(body, x, 30.);
    let mut t = Terrain::default();
    t.excavate(body, at(30.), 5., 0.5).unwrap();
    let mut expected = t.clone();
    t.trough(body, at(24.), at(30.), 0.75, 0.12).unwrap();
    let first = t.clone();
    t.trough(body, at(30.), at(36.), 0.75, 0.12).unwrap();
    assert!(t.for_contact(true).same_snapshot(first.for_contact(true)));
    assert!(t.sample(body, at(35.), 0.).scar > 0.);
    for surface in [&mut t, &mut expected] {
        surface.crater(body, at(36.), 2.).unwrap();
    }
    for terrain in [&t, &Terrain::decode(&t.encode()).unwrap()] {
        assert_eq!(terrain.for_contact(true).encode(), expected.encode());
        assert_eq!(terrain.for_contact(false).encode(), t.encode());
        assert!(terrain.for_contact(true).sweep_slope(body, at(36.), 0.) > 0.);
        assert!(terrain.for_contact(false).fixed_levels(body, at(30.)).floor < -0.6);
    }
    assert_eq!(first.for_contact(true).revision(), 1);
}

#[test]
fn cached_depth_matches_relief_across_snapshot_eviction_and_in_place_edits() {
    use std::sync::Arc;

    let body = Body::Earth;
    let at = |x| fixed(body, x, 8.);
    let mut t = Terrain::default();
    t.excavate(body, at(68.), 5., 0.25).unwrap();
    t.trough(body, at(56.), at(60.), 0.5, 0.08).unwrap();
    let before = t.edited_floor(body, at(76.), 0.);
    let revision = t.revision();
    let weak = Arc::downgrade(t.0.as_ref().unwrap());
    // No second owner. make_mut dissociates all outstanding weak handles.
    t.trough(body, at(60.), at(78.), 0.5, 0.08).unwrap();
    assert!(weak.upgrade().is_none());
    assert_eq!(t.revision(), revision);
    assert!(t.edited_floor(body, at(76.), 0.) < before);

    let mut other = Terrain::default();
    other.excavate(body, at(76.), 4., 0.5).unwrap();
    let loaded = Terrain::decode(&t.encode()).unwrap();
    let fast = t.for_contact(true);
    // More directions than slots. Alternate both surface views with
    // unrelated histories, including the same direction on another body.
    for i in 0..513 {
        let p = at(56. + f64::from(i) / 24.);
        for terrain in [&t, fast, &t, &other, &loaded, fast] {
            for b in [body, Body::Moon, body] {
                let depth = terrain.relief(b, p, 0.).lowering();
                for base in [0., 31., -1e6] {
                    assert_eq!(
                        terrain.edited_floor(b, p, base).to_bits(),
                        b.limit_height(base - depth).to_bits()
                    );
                }
            }
        }
    }
    for i in 0..512 {
        let p = at(56. + f64::from(i) / 24.);
        for terrain in [&t, fast] {
            terrain.edited_floor(body, p, 0.);
        }
    }
    for terrain in [&t, fast] {
        let journal = terrain.0.as_ref().unwrap();
        assert_eq!(Arc::strong_count(journal), 1);
        assert_eq!(Arc::weak_count(journal), 1);
    }
}

#[test]
fn edited_contact_levels_and_normals_match_the_full_surface() {
    let body = Body::Earth;
    let mut terrain = Terrain::default();
    for x in [35., 300., 6453., 104_120.] {
        let site = |dx| fixed(body, x + dx, 15.);
        terrain.crater(body, site(0.), 5.).unwrap();
        terrain
            .trough(body, site(-10.), site(5.), 1., 0.14)
            .unwrap();
        for i in -48..=48 {
            let time = 123.5;
            let up = body.rotation().carry(site(f64::from(i) * 0.25), time);
            let sample = |u| terrain.surface(body, u, time);
            let levels = terrain.levels(body, up, time);
            assert_eq!(levels.height, sample(up).height);
            assert_eq!(levels.floor, sample(up).floor(body));
            let ground = up * (body.radius() + levels.floor);
            let east = up.clockwise().normalized();
            let north = up.cross(east);
            let floor = |p: Vec3| sample(p.normalized()).floor(body);
            let slope = |d| (floor(ground + d) - floor(ground - d)) * 0.5;
            assert_eq!(
                terrain.normal(body, up, ground, time),
                (up - east * slope(east) - north * slope(north)).normalized()
            );
        }
    }
}

#[test]
fn sweep_bend_requires_a_consistent_bed_and_water_surface() {
    let body = Body::Earth;
    let at = |x, z| fixed(body, 25. + x, 8. + z);
    let mut left = Terrain::default();
    let mut right = Terrain::default();
    let mut both = Terrain::default();
    for (single, z) in [(&mut left, -0.15), (&mut right, 0.15)] {
        for terrain in [single, &mut both] {
            terrain
                .trough(body, at(-3., z), at(3., z), 0.5, 0.08)
                .unwrap();
        }
    }
    let travel = 0.001;
    let floor = |t: &Terrain, z| t.fixed_levels(body, at(0., z)).floor;
    let bend = |t: &Terrain, z, solid| {
        let p = at(0., z);
        t.sweep_bend(body, p, travel, 10. + t.sweep_slope(body, p, travel), solid)
    };
    // Each bed is smooth alone. Their maximum depth changes owners
    // inside the same two-millimetre interval.
    for (single, z) in [(&left, -travel), (&right, travel)] {
        assert!(bend(single, 0., true).is_some_and(|k| k.is_finite() && k > 0.));
        assert_eq!(floor(&both, z), floor(single, z));
        assert!(floor(&both, z) < floor(&both, 0.));
    }
    assert_eq!(bend(&both, 0., true), None);
    assert!(bend(&both, 0.01, true).is_some());

    // A dry groove retains its smooth shoulder through the datum.
    // The same groove connected to a pool needs the waterline guard.
    let lip = 0.15 + 0.305;
    assert!(floor(&right, lip - travel) < 0. && floor(&right, lip + travel) > 0.);
    assert!(bend(&right, lip, true).is_some());
    assert_eq!(bend(&right, lip, false), bend(&right, lip, true));
    assert_eq!(bend(&both, 0., false), None);
    for t in [&mut right, &mut both] {
        t.excavate(body, at(-4.5, 0.), 2., 0.1).unwrap();
    }
    assert_eq!(bend(&right, lip, false), None);
    // Outside the bed, crossing the edge of a raised bank cannot
    // create water. Deep inside, only the flat water surface matters.
    assert!(bend(&right, 0.65, false).is_some());
    assert_eq!(bend(&both, 0., false), Some(0.));
}

#[test]
fn sweep_bend_rejects_a_crater_crossing_the_floor_clamp() {
    let body = Body::Earth;
    let (low, _) = body.terrain_bounds();
    let radius = 60_000.;
    // Solve the bowl profile for the chord distance to the lower clamp.
    let d = radius * (1. - (-low / (0.22 * radius)).sqrt()).sqrt();
    let center = Vec3::Y.rotated(Vec3::Z, 2. * (d / (2. * body.radius())).asin());
    let mut terrain = Terrain::default();
    terrain.crater(body, center, radius).unwrap();
    let travel = 0.001;
    let floor = |x| terrain.fixed_levels(body, fixed(body, x, 0.)).floor;
    assert_eq!(floor(-travel), low);
    assert!(floor(travel) > low);
    let slope = 10. + terrain.sweep_slope(body, Vec3::Y, travel);
    assert_eq!(terrain.sweep_bend(body, Vec3::Y, travel, slope, true), None);
}

#[test]
fn sweep_keeps_each_normal_sample_but_skips_a_steeper_cut_between_samples() {
    let body = Body::Earth;
    let at = |x, z| fixed(body, 30. + x, 8. + z);
    let p = at(0., 0.);
    let mut terrain = Terrain::default();
    terrain
        .trough(body, at(0.4, 0.5), at(0.6, 0.5), 0.25, 0.04)
        .unwrap();
    assert_eq!(terrain.sweep_slope(body, p, 0.1), 0.);
    assert!(terrain.sweep_slope(body, p, 0.5) > 0.);

    for (x, z) in [(1., 0.), (-1., 0.), (0., 1.), (0., -1.)] {
        let mut edited = terrain.clone();
        edited
            .trough(body, at(x - 0.1, z), at(x + 0.1, z), 0.25, 0.02)
            .unwrap();
        assert_eq!(edited.sample(body, p, 0.).scar, 0.);
        assert!(edited.sample(body, at(x, z), 0.).scar > 0.);
        assert_eq!(edited.local_slope(body, p, 2.), 0.64);
        assert_eq!(edited.sweep_slope(body, p, 0.1), 0.32);
    }
}

#[test]
fn sweep_reaches_an_outer_rim_across_a_cell_boundary() {
    let body = Body::Earth;
    let at = |x| fixed(body, x, 5.);
    let mut terrain = Terrain::default();
    terrain.crater(body, at(77.), 8.).unwrap();

    // The rim starts at x = 65, in the next cell. Its outer flank
    // at x = 66 is three metres beyond the nominal crater radius.
    assert!(terrain.sample(body, at(66.), 0.).height > 0.);
    assert!(terrain.sweep_slope(body, at(66.), 0.) > 0.);
    assert!(terrain.sweep_slope(body, at(61.), 5.1) > 0.);

    // Same cell as the impact, but outside its entire raised rim.
    assert!(terrain.local_slope(body, at(100.), 3.) > 0.);
    assert_eq!(terrain.sweep_slope(body, at(100.), 1.), 0.);
}

#[test]
fn sweep_keeps_the_rotated_polar_probe_but_excludes_a_distant_large_rim() {
    let body = Body::Pluto;
    let radius = body.radius();
    let at = |z: f64| {
        let x = ((1. - z * z) * 0.5).sqrt();
        Vec3::new(x, x, z)
    };
    let start = at(0.9 - 1e-8);
    let end = at(0.9 + 1e-8);
    let travel = (end - start).len() * radius;
    assert!(travel < 0.06);

    // The normal's east axis switches from clockwise to up × X.
    // Put a small impact under just the new probe in the rotating frame.
    let mut terrain = Terrain::default();
    let time = 300.;
    let up = body.rotation().carry(end, time);
    let before = terrain.survey(body, up, time);
    let ground = up * (radius + before.surface.floor(body));
    let probe = (ground + up.cross(Vec3::X).normalized()).normalized();
    let site = body.rotation().carry(probe, -time);
    terrain.crater(body, site, 0.1).unwrap();
    let after = terrain.survey(body, up, time);
    assert_eq!(before.surface.height, after.surface.height);
    assert_ne!(before.normal, after.normal);

    // The coarse grid includes this impact diagonally across the same
    // cell, but its 1536 m outer rim cannot reach either sample.
    let far = start * radius + start.clockwise().normalized() * 1800.;
    terrain.crater(body, far, 1024.).unwrap();
    assert!(terrain.local_slope(body, start, travel + 2.) > 1.);
    assert!((terrain.sweep_slope(body, start, travel) - 0.88).abs() < 1e-12);
}

#[test]
fn sweep_covers_the_curved_middle_and_caps_of_a_long_trough() {
    let body = Body::Deimos;
    let at = |x, z| fixed(body, x, z);
    let mut terrain = Terrain::default();
    terrain
        .trough(body, at(-32., 0.), at(32., 0.), 0.25, 0.04)
        .unwrap();
    // The chord dips 8 cm. This middle sample is within 25 cm of
    // the surface arc but more than 25 cm from the straight chord.
    for p in [at(0., 0.244), at(-32.15, 0.), at(32.15, 0.)] {
        assert!(terrain.sample(body, p, 0.).scar > 0.);
        assert!(terrain.sweep_slope(body, p, 0.) > 0.);
    }
}

#[test]
fn sweep_follows_a_merged_trough_into_the_next_cell_and_after_reload() {
    let body = Body::Earth;
    let at = |x| fixed(body, x, 8.);
    let mut terrain = Terrain::default();
    terrain.trough(body, at(56.), at(60.), 0.5, 0.08).unwrap();
    let old = terrain.clone();
    terrain.trough(body, at(60.), at(78.), 0.5, 0.08).unwrap();
    assert_eq!(terrain.revision(), old.revision());

    // The original index reserved space for the extension. Only the
    // new snapshot actually reaches the far endpoint.
    assert!(old.local_slope(body, at(78.), 2.) > 0.);
    assert_eq!(old.sweep_slope(body, at(78.), 0.), 0.);
    let loaded = Terrain::decode(&terrain.encode()).unwrap();
    for t in [&terrain, &loaded] {
        assert!(t.sweep_slope(body, at(78.), 0.) > 0.);
    }
}

#[test]
fn sweep_combines_overlapping_edits_once_across_cells_and_grid_scales() {
    let body = Body::Earth;
    let at = |x, z| fixed(body, x, z);
    let p = at(64., 64.);
    let mut terrain = Terrain::default();
    terrain.excavate(body, p, 4., 0.25).unwrap();
    terrain.crater(body, p, 3.).unwrap();
    terrain.crater(body, p, 96.).unwrap();
    terrain
        .trough(body, at(60., 64.), at(68., 64.), 1., 0.1)
        .unwrap();
    terrain
        .trough(body, at(64., 60.), at(64., 68.), 1., 0.15)
        .unwrap();

    // The two craters and the manual cut add. The two intersecting
    // troughs contribute only the larger of their slope bounds.
    let expected = 4. * (0.25 / 4. + 0.22 + 0.22 + 0.15);
    assert!((terrain.sweep_slope(body, p, 1.) - expected).abs() < 1e-12);
    assert_eq!(terrain.sweep_slope(Body::Moon, p, 1.), 0.);
}

#[test]
fn dense_cells_match_full_scans_even_after_a_late_extension() {
    for body in [Body::Earth, Body::Deimos] {
        let at = |x, z| fixed(body, x, z);
        let mut terrain = Terrain::default();
        // Interleave many overlapping grooves and additive edits close
        // to a cell boundary. Extend one across it at the last chance.
        for i in 0..128 {
            if i == 32 {
                terrain
                    .trough(body, at(58., 8.), at(62., 8.), 0.5, 0.08)
                    .unwrap();
                continue;
            }
            if i == 48 {
                let old = terrain.clone();
                terrain
                    .trough(body, at(62., 8.), at(78., 8.), 0.5, 0.08)
                    .unwrap();
                assert_eq!(old.revision(), terrain.revision());
                assert_eq!(old.sample(body, at(78., 8.), 0.).scar, 0.);
                assert!(terrain.sample(body, at(78., 8.), 0.).scar > 0.);
            }
            let x = 63. + f64::from(i % 7) * 0.3;
            let z = 12. + f64::from(i % 11) * 0.15;
            match i % 5 {
                0 => terrain.crater(body, at(x, z), 1.5),
                1 => terrain.excavate(body, at(x, z), 2., 0.05),
                _ => terrain.trough(body, at(x - 1., z), at(x + 1., z), 0.4, 0.05),
            }
            .unwrap();
        }
        let mut full = Terrain::decode(&terrain.encode()).unwrap();
        // Keep the same grid, order and sweep logic, bypassing just the
        // intra-cell index so every cut in a queried cell gets visited.
        for grid in &mut std::sync::Arc::make_mut(full.0.as_mut().unwrap()).grids {
            for bucket in grid.cells.values_mut() {
                bucket.blocks.clear();
            }
        }
        let count = |t: &Terrain| {
            t.0.as_ref()
                .unwrap()
                .nearby(body, at(78., 8.) * body.radius())
                .count()
        };
        assert!(count(&terrain) < count(&full));
        for x in [56., 60., 63.99, 64.01, 65., 66., 78.] {
            for z in [8., 10.75, 11., 12., 13., 14., 15.5] {
                let p = at(x, z);
                for travel in [0., 0.001, 0.4, 3.] {
                    let check = |t: &Terrain| {
                        let s = t.sample(body, p, travel);
                        let slope = t.sweep_slope(body, p, travel);
                        let bend = t.sweep_bend(body, p, travel, 10. + slope, true);
                        (
                            [s.height, s.material, s.biome, s.scar, slope].map(f64::to_bits),
                            bend.map(f64::to_bits),
                        )
                    };
                    assert_eq!(check(&terrain), check(&full));
                }
            }
        }
    }
}

#[test]
fn repeated_contact_samples_follow_extensions_and_different_edit_branches() {
    let body = Body::Earth;
    let at = |x| fixed(body, x, 20.);
    let floor = |t: &Terrain| t.fixed_levels(body, at(16.)).floor;
    let mut terrain = Terrain::default();
    terrain.trough(body, at(10.), at(12.), 1., 0.1).unwrap();
    // Even with a single strong owner, extending changes the answer
    // while retaining the record count and every query coordinate.
    assert_eq!(floor(&terrain), 0.);
    terrain.trough(body, at(12.), at(18.), 1., 0.1).unwrap();
    assert_eq!(terrain.revision(), 1);
    let depth = floor(&terrain);
    assert!(depth < 0.);
    let mut branch = terrain.clone();
    branch.crater(body, at(16.), 1.).unwrap();
    terrain.crater(body, at(20.), 1.).unwrap();
    assert_eq!(branch.revision(), terrain.revision());
    for _ in 0..2 {
        assert!(floor(&branch) < depth);
        assert_eq!(floor(&terrain), depth);
    }
}
