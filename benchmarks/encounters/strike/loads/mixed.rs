// Append only in an untimed test export, after the owned-vs-borrowed helper.
#[test]
fn mixed_assemblies_reject_then_recover() {
    let mut storage = FragmentTrials::default();
    for craft in [
        Craft::lunar(),
        Craft::decode("KSP7 0 BaBaDa 0,90,0,1,0,0,BaBa").unwrap(),
        Craft::decode("KSP15 0 BaIa[1.25:0.2:1.7:M]").unwrap(),
    ] {
        let report = craft.check();
        let mut t = Thermal::new(&report, &Structure::new(&craft, &report));
        t.rebuild(&report, &Structure::new(&craft, &report), |i| {
            if i == 0 {
                ShellSection::Aft
            } else {
                ShellSection::Whole
            }
        });
        let n = t.stacks[0].stores.len();
        assert!(n >= 2 && !t.stacks[0].links.is_empty());
        let fuel: Vec<_> = (0..n).map(|i| (19 * i % 11) as f64 * 0.125).collect();
        let power: Vec<Zones> = (0..n)
            .map(|i| std::array::from_fn(|k| (i * 8 + k) as f64 * 0.625))
            .collect();
        let wind = Exposure::air(0.55, &power);
        for (slot, &mass) in fuel.iter().enumerate() {
            t.deposit(0, slot, mass, power[slot].map(|w| w * 100.));
        }
        t.illuminate(t.stacks[0].stores[n - 1].id, [123.; 8]);
        compare(&mut t, &mut storage, &fuel, wind, 91. ..92., false);
        compare(&mut t, &mut storage, &fuel, wind, 91. ..91.01, false);
        compare(&mut t, &mut storage, &fuel, wind, 91. ..91.001, true);
        t.clear_light();
        compare(
            &mut t,
            &mut storage,
            &fuel,
            Exposure::air(0., &[]),
            91.001..111.001,
            true,
        );
        eprintln!("matched {} cells and {} links", n, t.stacks[0].links.len());
    }
}
