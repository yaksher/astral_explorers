//! The root owns a flat fleet, a possible supported suit and one terrain
//! journal. Keeping them outside the per-ship record prevents recursive
//! decoding and preserves shared terrain without disturbing sleeping hulls.
use super::{Companion, Flight, TargetSlot, Terrain, astronaut::Motion};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de, ser};

pub(crate) fn serialize<S: Serializer>(f: &Flight, out: S) -> Result<S::Ok, S::Error> {
    for ship in f
        .companions
        .iter()
        .map(|s| &**s)
        .chain(f.crew.supported.as_deref())
    {
        if !ship.companions.is_empty()
            || ship.crew.supported.is_some()
            || !ship.terrain.same_snapshot(&f.terrain)
        {
            return Err(ser::Error::custom(
                "expected a flat fleet on shared terrain",
            ));
        }
    }
    (f, &f.companions, &f.crew.supported, f.terrain.encode()).serialize(out)
}

pub(crate) fn deserialize<'de, D: Deserializer<'de>>(input: D) -> Result<Flight, D::Error> {
    let (mut f, mut companions, mut supported, terrain): (
        Flight,
        Vec<Companion>,
        Option<Box<Flight>>,
        &[u8],
    ) = Deserialize::deserialize(input)?;
    let terrain = Terrain::decode(terrain).map_err(de::Error::custom)?;
    let time = f.time;
    if !time.is_finite()
        || time < 0.
        || match f.target {
            Some(TargetSlot::Debris(i)) => i >= f.debris.len(),
            Some(TargetSlot::Station) => companions.len() != 1 || f.eva().is_some(),
            None => false,
        }
        || companions.iter().any(|s| s.target.is_some())
        || f.debris.iter().any(|d| {
            d.instances().is_empty() || !d.pos.len().is_finite() || !d.vel.len().is_finite()
        })
    {
        return Err(de::Error::custom("invalid fleet state"));
    }
    for ship in std::iter::once(&mut f)
        .chain(companions.iter_mut().map(|s| &mut **s))
        .chain(supported.as_deref_mut())
    {
        if ship.stages.is_empty()
            || ship.stages.len() > ship.layout.groups.len()
            || ship.time != time
            || !ship.valid_survey()
            || !ship.pos.len().is_finite()
            || !ship.vel.len().is_finite()
        {
            return Err(de::Error::custom("invalid ship state"));
        }
        ship.terrain = terrain.clone();
    }
    f.companions = companions;
    if !f.valid_docks() {
        return Err(de::Error::custom("invalid docking link"));
    }
    f.crew.supported = supported;
    match f.eva().map(|e| e.motion) {
        None if f.crew.supported.is_none() => {}
        Some(Motion::Jetpack) if f.crew.supported.is_none() && f.companions.len() == 1 => {}
        Some(motion) if motion != Motion::Jetpack && f.crew.supported.is_some() => {}
        _ => return Err(de::Error::custom("invalid suit slot")),
    }
    Ok(f)
}

impl Flight {
    /// Include spent groups still present in the baked layout. They too
    /// reference catalogue entries when the snapshot is read.
    pub(crate) fn uses_imported_parts(&self) -> bool {
        self.ships().any(|ship| {
            ship.layout
                .pad
                .iter()
                .chain(ship.layout.groups.iter())
                .flat_map(|group| &group.instances)
                .chain(ship.debris.iter().flat_map(|d| d.instances()))
                .any(|p| p.part.spec().imported)
        })
    }
}
