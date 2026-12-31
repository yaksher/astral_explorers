// Add a read-only KSS comparison mode to the previous flight observer.
fn main() {
    let mut args = env::args().skip(1);
    if args.next().as_deref() != Some("--compare") {
        observe();
        return;
    }
    let tape = Recording::decode(&fs::read(args.next().unwrap()).unwrap()).unwrap();
    let mut replay = tape.playback().unwrap();
    let out = args.next().unwrap();
    let out = Path::new(&out);
    fs::create_dir(out).unwrap();
    for tick in args.map(|s| s.parse::<u32>().unwrap()) {
        assert!(replay.tick() <= tick);
        while replay.tick() < tick {
            assert!(replay.advance().unwrap());
        }
        // Same post-command boundary as --save-flight on a recording.
        let mut branch = replay.branch();
        branch.command(Command::Suspend(true));
        let bytes = branch.snapshot().unwrap();
        assert!(Session::from_snapshot(&bytes).unwrap().snapshot().unwrap() == bytes);
        fs::write(out.join(format!("{tick}.kss")), &bytes).unwrap();
        let reference = out.with_file_name(format!("old-{tick}.kss"));
        if !reference.exists() {
            continue;
        }
        let old = fs::read(reference).unwrap();
        let state = Session::from_snapshot(&old).unwrap();
        assert!(state.snapshot().unwrap() == old);
        let angles = |s: &Session| {
            s.run()
                .sim
                .control_surfaces()
                .map(|v| (v.slot, v.angle.to_degrees()))
                .collect::<Vec<_>>()
        };
        println!(
            "{tick} equal={} 281eab45={:?} ef21a49a={:?}",
            bytes == old,
            angles(&state),
            angles(&branch)
        );
    }
}
