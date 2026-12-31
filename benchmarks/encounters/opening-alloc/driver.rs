    use std::io::{BufWriter,Write};
    let common = env::var("GRID").unwrap() == "common";
    let file = |name| BufWriter::new(std::fs::File::create_new(name).unwrap());
    let mut sites = file("sites.csv");
    let mut retained = file("retained.csv");
    let mut attempts = file("attempts.csv");
    let mut calls = file("calls.csv");
    writeln!(sites,"tick,call,outer,phase,site,line,lane,status,alloc,grow,bytes,growth_bytes,moved,max_block,at_end,freed,copies,prior,copied,largest").unwrap();
    writeln!(retained,"tick,call,site,line,before,peak,after").unwrap();
    writeln!(attempts,"tick,call,kind,status,n").unwrap();
    writeln!(calls,"tick,call,start,request,end,trials,refinements,casts,batches,candidates,starts,edits,state,ter,requests,bytes,events").unwrap();
    let mut recorder = astral_explorers::opening::Ledger::default();
    let mut request = flight.time;
    for tick in 0..ticks {
        if pitch == Some(tick) { flight.steer(1., 0., 0.); }
        request = if common { request + DT } else { flight.time + DT };
        let mut call = 0;
        loop {
            let start = flight.time;
            recorder.measure(||flight.step_to(request));
            let e = flight.encounters;
            let (n,bytes,events) = recorder.drain(tick,call,e.trials as usize,&mut sites,&mut retained,&mut attempts);
            assert!(start < flight.time && flight.time <= request && !e.limited);
            assert!(flight.ships().all(|s| s.time == flight.time));
            assert!(flight.debris().iter().all(|s| s.time == flight.time));
            writeln!(calls,"{tick},{call},{start},{request},{},{},{},{},{},{},{},{},{:016x},{},{n},{bytes},{events}",
                flight.time,e.trials,e.refinements,e.casts,e.batches,e.candidates,
                flight.collision_starts().len(),flight.terrain().revision(),digest(&flight),
                flight.terrain().encode().len()).unwrap();
            if !common || flight.time == request { break; }
            call+=1;
            assert!(call<32);
        }
    }
    let bytes=flight.terrain().encode();
    assert_eq!(astral_explorers::terrain::Terrain::decode(&bytes).unwrap().encode(),bytes);
    std::fs::write("final.ter",bytes).unwrap();
    for file in [&mut sites,&mut retained,&mut attempts,&mut calls] { file.flush().unwrap(); }
    Ok(())
}
