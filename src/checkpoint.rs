//! Single-writer checkpoint storage for one scene family per directory.
//! Keep the newest valid slot untouched until a replacement is complete.
use crate::flight::{
    OrbitalState,
    mechanism::{FrameKey, Mechanism, MotionError},
};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

#[cfg(test)]
#[path = "checkpoint_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../benchmarks/mission/support_cpu.rs"]
mod support_cpu;

// KMS version 1 wraps exactly one versioned record. Little-endian generation
// followed by the record and a CRC-32 of all preceding bytes.
const TAG: &[u8; 4] = b"KMS\x01";
const HEADER: usize = TAG.len() + 8;
const TRAILER: usize = 4;

// Reflected IEEE CRC-32 (not CRC32C). Each additional slice advances
// a byte's contribution by one zero byte. Keep the table immutable and
// out of the hot path's allocation budget.
#[cfg(not(all(target_arch = "aarch64", target_feature = "crc")))]
const fn crc_table() -> [[u32; 256]; 8] {
    let mut table = [[0; 256]; 8];
    let mut i = 0;
    while i < 256 {
        let mut crc = i as u32;
        let mut bit = 0;
        while bit < 8 {
            crc = (crc >> 1) ^ ((crc & 1).wrapping_neg() & 0xedb8_8320);
            bit += 1;
        }
        table[0][i] = crc;
        i += 1;
    }
    let mut slice = 1;
    while slice < 8 {
        i = 0;
        while i < 256 {
            let crc = table[slice - 1][i];
            table[slice][i] = (crc >> 8) ^ table[0][(crc & 255) as usize];
            i += 1;
        }
        slice += 1;
    }
    table
}

#[cfg(not(all(target_arch = "aarch64", target_feature = "crc")))]
static CRC: [[u32; 256]; 8] = crc_table();

pub(crate) fn checksum(bytes: &[u8]) -> u32 {
    let mut crc = u32::MAX;
    let (words, tail) = bytes.as_chunks::<8>();
    #[cfg(all(target_arch = "aarch64", target_feature = "crc"))]
    {
        for &word in words {
            // SAFETY: CRC support is required by this compile target.
            // Use IEEE CRC-32 in stream order, including unaligned input.
            crc = unsafe { std::arch::aarch64::__crc32d(crc, u64::from_le_bytes(word)) };
        }
        for &b in tail {
            crc ^= u32::from(b);
            for _ in 0..8 {
                crc = (crc >> 1) ^ ((crc & 1).wrapping_neg() & 0xedb8_8320);
            }
        }
    }
    #[cfg(not(all(target_arch = "aarch64", target_feature = "crc")))]
    {
        for &word in words {
            let [a, b, c, d, e, f, g, h] =
                (u64::from_le_bytes(word) ^ u64::from(crc)).to_le_bytes();
            crc = CRC[7][a as usize]
                ^ CRC[6][b as usize]
                ^ CRC[5][c as usize]
                ^ CRC[4][d as usize]
                ^ CRC[3][e as usize]
                ^ CRC[2][f as usize]
                ^ CRC[1][g as usize]
                ^ CRC[0][h as usize];
        }
        for &b in tail {
            crc = (crc >> 8) ^ CRC[0][((crc as u8) ^ b) as usize];
        }
    }
    !crc
}

fn invalid(e: MotionError) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, format!("checkpoint: {e:?}"))
}

/// Two rotating slots. The caller supplies the record decoder and a
/// byte limit independent of the declared sizes in the saved data.
pub struct CheckpointStore {
    dir: PathBuf,
    _lock: File,
}

impl CheckpointStore {
    /// Hold an exclusive advisory lock until this store is dropped.
    pub fn open(dir: &Path) -> io::Result<Self> {
        fs::create_dir_all(dir)?;
        Self::open_existing(dir)
    }

    /// Take the same writer lock, but do not create a missing save directory
    /// just because a load was requested.
    pub fn open_existing(dir: &Path) -> io::Result<Self> {
        let dir = fs::canonicalize(dir)?;
        let lock = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(dir.join("writer.lock"))?;
        lock.try_lock()?;
        Ok(Self { dir, _lock: lock })
    }

    fn slot(&self, generation: u64) -> PathBuf {
        self.dir.join(if generation & 1 == 0 {
            "0.kms"
        } else {
            "1.kms"
        })
    }

    /// A cache can be discarded independently of its slot. It is never
    /// consulted by latest() or included in a save's durability guarantee.
    pub(crate) fn read_cache(&self, generation: u64, limit: usize) -> Option<Vec<u8>> {
        let file = File::open(self.slot(generation).with_extension("kmc")).ok()?;
        let len = usize::try_from(file.metadata().ok()?.len()).ok()?;
        if len > limit {
            return None;
        }
        let mut bytes = Vec::with_capacity(len);
        file.take(len as u64).read_to_end(&mut bytes).ok()?;
        Some(bytes)
    }

    pub(crate) fn write_cache(&self, generation: u64, bytes: &[u8]) -> io::Result<()> {
        let temp = self.dir.join("pending.kmc");
        self.stage(&temp, bytes)?;
        fs::rename(temp, self.slot(generation).with_extension("kmc"))
    }

    // Only the lock holder may stage a write. Never follow a stale
    // temporary path left by an interrupted publication.
    fn stage(&self, temp: &Path, bytes: &[u8]) -> io::Result<File> {
        match fs::remove_file(temp) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        let mut file = File::create_new(temp)?;
        file.write_all(bytes)?;
        Ok(file)
    }

    // A short write or bad checksum can fall back. Propagate I/O errors
    // so a temporarily unreadable slot can never become the write target.
    fn latest(&self, limit: usize) -> io::Result<Option<(u64, Vec<u8>)>> {
        let cap = limit
            .checked_add(HEADER + TRAILER + 1)
            .ok_or_else(|| invalid(MotionError::Capacity))?;
        let mut latest = None;
        let mut present = false;
        for slot in 0..=1 {
            let file = match File::open(self.slot(slot)) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                other => other?,
            };
            present = true;
            let mut bytes = Vec::new();
            file.take(cap as u64).read_to_end(&mut bytes)?;
            let size = bytes.len();
            if size == cap {
                // A larger record may belong to a different schema.
                // Never silently overwrite that generation.
                return Err(invalid(MotionError::Capacity));
            }
            if size < HEADER + TRAILER {
                continue;
            }
            let (data, trailer) = bytes.split_at(size - TRAILER);
            if checksum(data).to_le_bytes() != trailer {
                continue;
            }
            let Some(record) = data.strip_prefix(TAG) else {
                return Err(invalid(MotionError::Format));
            };
            let generation = u64::from_le_bytes(record[..8].try_into().unwrap());
            if generation == 0 || generation & 1 != slot {
                return Err(invalid(MotionError::Format));
            }
            if latest.as_ref().is_none_or(|(n, _)| generation > *n) {
                bytes.truncate(size - TRAILER);
                latest = Some((generation, bytes));
            }
        }
        if present && latest.is_none() {
            return Err(invalid(MotionError::Format));
        }
        Ok(latest)
    }

    /// Return the generation actually restored. It may be the previous
    /// generation if the newer file was damaged. Never merge two records.
    pub fn restore<T>(
        &self,
        limit: usize,
        decode: impl FnOnce(&[u8]) -> io::Result<T>,
    ) -> io::Result<(u64, T)> {
        let (generation, record) = self.latest(limit)?.ok_or(io::ErrorKind::NotFound)?;
        Ok((generation, decode(&record[HEADER..])?))
    }

    /// Validate both the existing generation and its replacement before
    /// touching either slot. A valid checksum with incompatible content
    /// is an error, even if the previous generation would have loaded.
    pub fn publish(
        &mut self,
        limit: usize,
        payload: &[u8],
        mut validate: impl FnMut(&[u8]) -> io::Result<()>,
    ) -> io::Result<u64> {
        if payload.len() > limit {
            return Err(invalid(MotionError::Capacity));
        }
        let generation = match self.latest(limit)? {
            Some((n, previous)) => {
                validate(&previous[HEADER..])?;
                n.checked_add(1)
                    .ok_or_else(|| invalid(MotionError::Capacity))?
            }
            None => 1,
        };
        validate(payload)?;
        let mut bytes = Vec::with_capacity(HEADER + payload.len() + TRAILER);
        bytes.extend_from_slice(TAG);
        bytes.extend_from_slice(&generation.to_le_bytes());
        bytes.extend_from_slice(payload);
        bytes.extend_from_slice(&checksum(&bytes).to_le_bytes());

        let temp = self.dir.join("pending.kms");
        self.stage(&temp, &bytes)?.sync_all()?;
        let mut readback = Vec::new();
        File::open(&temp)?
            .take(bytes.len() as u64 + 1)
            .read_to_end(&mut readback)?;
        if readback != bytes {
            return Err(invalid(MotionError::Format));
        }
        fs::rename(temp, self.slot(generation))?;
        Ok(generation)
    }
}

/// A rigid scene has one fixed record length and frame key.
pub struct MotionStore {
    store: CheckpointStore,
    key: FrameKey,
}

impl MotionStore {
    pub fn open(dir: &Path, key: FrameKey) -> io::Result<Self> {
        Ok(Self {
            store: CheckpointStore::open(dir)?,
            key,
        })
    }

    pub fn restore(&self, scene: &mut Mechanism) -> io::Result<(u64, OrbitalState)> {
        self.store
            .restore(scene.motion_record_size().map_err(invalid)?, |bytes| {
                scene.restore_motion(self.key, bytes).map_err(invalid)
            })
    }

    pub fn publish(&mut self, scene: &Mechanism, frame: OrbitalState) -> io::Result<u64> {
        let record = scene.save_motion(self.key, frame).map_err(invalid)?;
        let mut check = scene.clone();
        self.store.publish(record.len(), &record, |bytes| {
            check
                .restore_motion(self.key, bytes)
                .map(|_| ())
                .map_err(invalid)
        })
    }
}
