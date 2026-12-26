//! Fixed-size little-endian test checkpoint. The host owns every store,
//! the accepted tick and the ordered threshold crossings.
use crate::model::{self, Store};
use std::io::{self, Read};

pub const N: usize = 512;
pub const FOLLOW: usize = 20;
const MAGIC: u64 = u64::from_le_bytes(*b"HEAT0001");
pub const BYTES: usize = (3 + N + N / 64) * 8;

#[derive(Clone)]
pub struct Frame {
    pub generation: u64,
    pub tick: u64,
    pub kelvin: [f64; N],
    pub crossings: [u64; N / 64],
}

impl Frame {
    pub fn inputs(&self) -> [Store; N] {
        std::array::from_fn(|i| Store {
            kelvin: self.kelvin[i],
            incident_w: 840_000. + 4_000. * ((self.tick + i as u64) % 41) as f64,
            area_m2: 0.9 + (i % 5) as f64 * 0.1,
            convection: 18.,
            capacity: 11_000. + 500. * (i % 13) as f64,
            seconds: 1. / 30.,
        })
    }

    pub fn next(&self, generation: u64, kelvin: [f64; N]) -> Self {
        let mut crossings = [0; N / 64];
        for (i, (&before, &after)) in self.kelvin.iter().zip(&kelvin).enumerate() {
            if before < 950. && after >= 950. {
                crossings[i / 64] |= 1 << (i % 64);
            }
        }
        Self {
            tick: self.tick + 1,
            generation,
            kelvin,
            crossings,
        }
    }

    pub fn direct(&self, generation: u64, absorption: f64) -> Self {
        let mut next = [0.; N];
        model::evaluate(&self.inputs(), &mut next, absorption);
        self.next(generation, next)
    }

    pub fn bytes(&self) -> Vec<u8> {
        [MAGIC, self.generation, self.tick]
            .into_iter()
            .chain(self.kelvin.map(f64::to_bits))
            .chain(self.crossings)
            .flat_map(u64::to_le_bytes)
            .collect()
    }

    pub fn read(mut reader: impl Read) -> io::Result<Self> {
        let mut data = [0; BYTES];
        reader.read_exact(&mut data)?;
        let mut words = data
            .chunks_exact(8)
            .map(|w| u64::from_le_bytes(w.try_into().unwrap()));
        if words.next() != Some(MAGIC) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "checkpoint version",
            ));
        }
        let generation = words.next().unwrap();
        let tick = words.next().unwrap();
        let kelvin = std::array::from_fn(|_| f64::from_bits(words.next().unwrap()));
        let crossings = std::array::from_fn(|_| words.next().unwrap());
        if tick > u64::MAX - FOLLOW as u64 - 1 || !kelvin.iter().all(|t| t.is_finite() && *t > 0.) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "checkpoint values",
            ));
        }
        Ok(Self {
            generation,
            tick,
            kelvin,
            crossings,
        })
    }
}
