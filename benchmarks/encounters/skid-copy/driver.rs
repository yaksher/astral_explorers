// Appended to the existing example in the private instrumented source copy.
    use astral_explorers::terrain::probe;
    let common = env::var("GRID").unwrap() == "common";
    let hold = env::var_os("HOLD").is_some();
    let mut views = hold.then(|| [flight.clone(), flight.clone(), flight.clone()]);
    println!("tick,call,start,request,end,trials,refinements,casts,batches,candidates,starts,edits,state,ter,publish_handles,publish_deep,{}",probe::header());
    let mut target = flight.time;
    let mut index = 0;
    for tick in 0..ticks {
        if pitch == Some(tick) { flight.steer(1., 0., 0.); }
        target = if common { target + DT } else { flight.time + DT };
        let mut call = 0;
        loop {
            let start = flight.time;
            probe::reset();
            flight.step_to(target);
            let row = probe::read();
            assert!(start < flight.time && flight.time <= target && !flight.encounters.limited);
            assert!(flight.ships().all(|s| s.time == flight.time));
            assert!(flight.debris().iter().all(|p| p.time == flight.time));
            probe::reset();
            if let Some(v) = views.as_mut() {
                v[index % 3].clone_from(&flight);
                index += 1;
            }
            let (published, copied) = probe::published();
            let e = flight.encounters;
            let bytes = flight.terrain().encode();
            println!("{tick},{call},{start},{target},{},{},{},{},{},{},{},{},{:016x},{},{published},{copied},{row}",
                flight.time,e.trials,e.refinements,e.casts,e.batches,e.candidates,
                flight.collision_starts().len(),flight.terrain().revision(),digest(&flight),bytes.len());
            if !common || flight.time == target { break; }
            call += 1;
            assert!(call < 32);
        }
    }
    let end = flight.terrain().encode();
    let restored = astral_explorers::terrain::Terrain::decode(&end).unwrap();
    assert_eq!(end, restored.encode());
    std::fs::write(env::var_os("SAVE").unwrap(), end).unwrap();
    Ok(())
}
