//! Compare the same crash with different solver implementations.
//! One fresh digest per tick locates a first difference. This depends on
//! the Rust toolchain and is deliberately independent of timing counters.
use astral_explorers::flight::{Flight, PartHeat, Vec3};
use std::hash::{DefaultHasher, Hash, Hasher};

fn vectors(h: &mut DefaultHasher, values: impl IntoIterator<Item = Vec3>) {
    for v in values {
        [v.x, v.y, v.z].map(f64::to_bits).hash(h);
    }
}

fn stores(h: &mut DefaultHasher, heat: Option<PartHeat>, resources: Option<[f64; 3]>) {
    heat.map(|p| (p.zones().map(f64::to_bits), p.damage.to_bits()))
        .hash(h);
    resources.map(|a| a.map(f64::to_bits)).hash(h);
}

pub(super) fn digest(f: &Flight) -> u64 {
    let h = &mut DefaultHasher::new();
    (
        f.time.to_bits(),
        f.body as u8,
        f.status as u8,
        f.stages().len(),
        f.collision_count,
    )
        .hash(h);
    [
        f.mass(),
        f.cut_energy,
        f.gear().fraction(),
        f.stress.damage,
        f.stress.elastic_energy,
        f.stress.vibration_energy,
    ]
    .map(f64::to_bits)
    .hash(h);
    vectors(
        h,
        [f.pos, f.vel, f.direction(), f.right(), f.angular_momentum()],
    );
    f.impact_damage().hash(h);
    for depth in f.part_crush() {
        depth.axial.to_bits().hash(h);
        if depth.fins != [0; 4] {
            depth.fins.hash(h);
        }
        if depth.inset != [0.; 2] {
            depth.inset.map(f32::to_bits).hash(h);
        }
    }
    for (i, member) in f.group(f.stages().len() - 1).instances.iter().enumerate() {
        (member.index, member.part).hash(h);
        stores(h, f.part_heat(i), f.propellants(i));
        if let Some(p) = f.deflection(i) {
            vectors(h, [p.translation, p.rotation]);
        }
    }
    f.debris().len().hash(h);
    for d in f.debris() {
        (d.time.to_bits(), d.body as u8, d.parked()).hash(h);
        [d.mass(), d.gear().fraction(), d.pending_work()]
            .map(f64::to_bits)
            .hash(h);
        d.stress()
            .map(|s| [s.damage, s.elastic_energy, s.vibration_energy].map(f64::to_bits))
            .hash(h);
        vectors(h, [d.pos, d.vel, d.angular_momentum()]);
        vectors(h, d.basis());
        d.impact_damage().hash(h);
        for depth in d.part_crush() {
            depth.axial.to_bits().hash(h);
            if depth.fins != [0; 4] {
                depth.fins.hash(h);
            }
            if depth.inset != [0.; 2] {
                depth.inset.map(f32::to_bits).hash(h);
            }
        }
        for (i, member) in d.instances().iter().enumerate() {
            (member.index, member.part).hash(h);
            stores(h, d.part_heat(i), d.propellants(i));
        }
    }
    f.collision_starts().len().hash(h);
    for c in f.collision_starts() {
        c.bodies.hash(h);
        c.parts.hash(h);
        [c.time, c.closing_speed, c.dissipated]
            .map(f64::to_bits)
            .hash(h);
        vectors(h, [c.position, c.impulse]);
    }
    h.finish()
}
