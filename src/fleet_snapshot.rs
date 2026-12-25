//! The root owns a flat fleet, a possible supported suit and one terrain
//! journal. Keeping them outside the per-ship record prevents recursive
//! decoding and preserves shared terrain without disturbing sleeping hulls.
use super::{Flight, Terrain};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de, ser};

pub(crate) fn serialize<S: Serializer>(f: &Flight, out: S) -> Result<S::Ok, S::Error> {
    for ship in f.companions.iter().chain(f.crew.supported.as_deref()) {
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
        Vec<Flight>,
        Option<Box<Flight>>,
        &[u8],
    ) = Deserialize::deserialize(input)?;
    let terrain = Terrain::decode(terrain).map_err(de::Error::custom)?;
    let time = f.time;
    if !time.is_finite()
        || time < 0.
        || f.target.is_some_and(|i| i >= f.debris.len())
        || f.debris.iter().any(|d| {
            d.instances().is_empty() || !d.pos.len().is_finite() || !d.vel.len().is_finite()
        })
    {
        return Err(de::Error::custom("invalid fleet state"));
    }
    for ship in std::iter::once(&mut f)
        .chain(&mut companions)
        .chain(supported.as_deref_mut())
    {
        if ship.stages.is_empty()
            || ship.stages.len() > ship.layout.groups.len()
            || ship.time != time
            || !ship.pos.len().is_finite()
            || !ship.vel.len().is_finite()
        {
            return Err(de::Error::custom("invalid ship state"));
        }
        ship.terrain = terrain.clone();
    }
    f.companions = companions;
    f.crew.supported = supported;
    if f.eva().is_some() && f.suit().is_none() {
        return Err(de::Error::custom("missing suit"));
    }
    Ok(f)
}
