//! Failures must leave both the callable code and the accepted frame intact.
use super::*;
use std::{sync::Barrier, thread};

fn unchanged(host: &Resident, saved: &Frame) -> Result<()> {
    let _lease = host.gate.enter(saved.generation)?;
    assert_eq!(host.scene.frame.bytes(), saved.bytes());
    let next = saved.direct(saved.generation, absorption(saved.generation));
    assert_eq!(host.scene.image.step(saved)?.bytes(), next.bytes());
    Ok(())
}

pub fn exercise(dir: &Path, host: &mut Resident) -> Result<()> {
    let initial = host.scene.frame.clone();
    let mut bad = initial.bytes();
    bad[7] ^= 1;
    assert!(Frame::read(&bad[..]).is_err());
    assert!(Frame::read(&bad[..bad.len() - 1]).is_err());
    for (variant, reason) in [
        ("missing_symbol", "missing symbol"),
        ("missing_function", "missing function"),
        ("wrong_units", "incompatible contract"),
        ("wrong_layout", "incompatible contract"),
        ("wrong_schema", "incompatible contract"),
        ("stale_generation", "wrong generation"),
        ("wrong_result", "wrong probe result"),
        ("invalid_output", "invalid batch result"),
        ("retained_image", "image retained after close"),
    ] {
        let file = compile(dir, 1, true, variant)?;
        let failure = probe(&file, 1).unwrap_err().to_string();
        assert!(failure.contains(reason), "{variant}: {failure}");
        unchanged(host, &initial)?;
        println!("{variant} rejected, previous generation intact");
    }

    let edit = Edit::new(dir, &initial);
    let file = compile(dir, 1, true, "valid")?;
    let timeout = build::probe_with_limit(&file, 1, std::time::Duration::ZERO).unwrap_err();
    assert_eq!(timeout.to_string(), "probe timed out");
    unchanged(host, &initial)?;
    probe(&file, 1)?;
    let wrong_reference = initial.bytes();
    let bad = Scene::prepare(&initial, Image::open(&file, 1)?, &wrong_reference);
    assert_eq!(bad.err(), Some("wrong shadow result"));
    unchanged(host, &initial)?;

    // Hold a real worker lease while the supervisor attempts publication.
    let gate = host.gate.clone();
    let ready = Barrier::new(2);
    let done = Barrier::new(2);
    let fresh = edit.prepare(&file)?;
    thread::scope(|s| {
        s.spawn(|| {
            let _lease = gate.enter(0).unwrap();
            ready.wait();
            done.wait();
        });
        ready.wait();
        let result = host.publish(fresh);
        done.wait();
        assert_eq!(result, Err("busy"));
    });
    unchanged(host, &initial)?;
    let callback = gate.enter(0)?;
    assert_eq!(host.publish(edit.prepare(&file)?), Err("busy"));
    drop(callback);
    unchanged(host, &initial)?;

    // A shadow made at a different boundary cannot be used after a clock move.
    let mut stale = edit.prepare(&file)?;
    Arc::make_mut(&mut stale.frame).tick += 1;
    assert_eq!(host.publish(stale), Err("stale shadow"));
    unchanged(host, &initial)?;
    host.publish(edit.prepare(&file)?)?;
    assert_eq!(gate.enter(0).err(), Some("stale request"));
    println!(
        "probe timeout, wrong answer, worker, active and late callbacks and wrong tick rejected"
    );

    // Keep three old frame values in flight across successful changes.
    let mut pending = Vec::new();
    for _ in 0..3 {
        let f = host.scene.frame.clone();
        pending.push((f.clone(), f.bytes()));
        let e = Edit::new(dir, &f);
        e.swap(host)?;
        e.restart()?;
    }
    for (frame, expected) in pending {
        assert_eq!(frame.bytes(), expected);
        assert!(gate.enter(frame.generation).is_err());
    }
    assert_eq!(host.scene.frame.tick, 4);
    println!(
        "3 outstanding thermal frames intact across publication, 20 follow-up frames matched per restart"
    );
    Ok(())
}
