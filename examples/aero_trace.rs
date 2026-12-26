//! Emit one binary stream of physical observations per replay for byte
//! comparisons across builds, independent of the saved airframe caches.
//! Run `aero_trace FLIGHT.kmr > flight.bin` for each build.
use astral_explorers::{flight::AeroProbe, recording::Recording};
use std::{
    env, fs,
    io::{self, BufWriter, Write},
};

fn main() {
    let path = env::args_os().nth(1).expect("supply a flight recording");
    let tape = Recording::decode(&fs::read(path).unwrap()).unwrap();
    let mut player = tape.playback().unwrap();
    let mut probe = AeroProbe::default();
    let mut output = BufWriter::new(io::stdout().lock());
    while player.tick() < tape.ticks() {
        assert!(player.advance().unwrap());
        let f = &player.run().sim;
        let sample = probe.sample(f);
        let air = sample.air.map(|a| {
            [
                a.density,
                a.temperature,
                a.speed,
                a.mach,
                a.pressure,
                a.incidence,
            ]
        });
        let active = f.display_group().instances.len();
        let motion = (
            f.time,
            f.pos,
            f.vel,
            f.direction(),
            f.right(),
            f.angular_velocity(),
        );
        let loads = (
            f.mass(),
            f.fuel_fraction(),
            f.load_g,
            f.drag(),
            f.stress.utilization,
        );
        bincode::serialize_into(
            &mut output,
            &(
                player.tick(),
                motion,
                loads,
                air,
                f.gear(),
                active,
                sample.loads().len(),
            ),
        )
        .unwrap();
        for slot in 0..active {
            bincode::serialize_into(&mut output, &(f.propellants(slot), f.part_heat(slot)))
                .unwrap();
        }
        for part in sample.loads() {
            bincode::serialize_into(
                &mut output,
                &(part.center, part.drag, part.lift, part.couple),
            )
            .unwrap();
        }
    }
    output.flush().unwrap();
    eprintln!("{} ticks", tape.ticks());
}
