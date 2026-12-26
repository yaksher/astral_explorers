//! Independent LZ4 blocks on the checkpoint socket. The marker describes
//! the decoded payload. Each block has a four-byte encoded length, so a
//! receiver can skip a superseded block without decompressing it.
use super::{IO_BUDGET, invalid, io};
use lz4_flex::block;

pub(super) const CHUNK: usize = IO_BUDGET - 4;

pub(super) fn pack(raw: &[u8]) -> Vec<u8> {
    debug_assert!((1..=CHUNK).contains(&raw.len()));
    let mut packet = vec![0; 4 + block::get_maximum_output_size(raw.len())];
    let n = match block::compress_into(raw, &mut packet[4..]) {
        Ok(n) if n < raw.len() => n,
        _ => {
            packet[4..4 + raw.len()].copy_from_slice(raw);
            raw.len()
        }
    };
    packet[..4].copy_from_slice(&(n as u32).to_le_bytes());
    packet.truncate(4 + n);
    packet.shrink_to_fit();
    packet
}

/// Read exactly one header and then exactly that body. The next packet
/// may belong to an entirely different checkpoint.
pub(super) fn remaining(packet: &[u8], maximum: usize) -> io::Result<usize> {
    let Some((word, body)) = packet.split_first_chunk::<4>() else {
        return Ok(4 - packet.len());
    };
    let n = u32::from_le_bytes(*word) as usize;
    if !(1..=maximum.min(CHUNK)).contains(&n) {
        return Err(invalid());
    }
    n.checked_sub(body.len()).ok_or_else(invalid)
}

pub(super) fn append(out: &mut Vec<u8>, body: &[u8], expected: usize) -> io::Result<()> {
    // LZ4 match length bytes bound the expansion. Never resize from a
    // marker alone. Require a complete, plausible block first and bound
    // both input and output to one poll.
    if !(1..=CHUNK).contains(&expected)
        || !(expected.div_ceil(256)..=expected).contains(&body.len())
    {
        return Err(invalid());
    }
    let start = out.len();
    let end = start + expected;
    if end > out.capacity() {
        // A full chunk is four bytes short of a power of two. Doubling
        // from that size would nearly double storage for a 256 MiB image
        // just to accommodate its final 1 KiB.
        let capacity = if expected == CHUNK {
            end.next_power_of_two()
        } else {
            end
        };
        out.try_reserve_exact(capacity - start)
            .map_err(|_| io::ErrorKind::OutOfMemory)?;
    }
    if body.len() == expected {
        out.extend_from_slice(body);
    } else {
        out.resize(end, 0);
        let written = block::decompress_into(body, &mut out[start..]);
        if !matches!(written, Ok(n) if n == expected) {
            out.truncate(start);
            return Err(invalid());
        }
    }
    Ok(())
}

#[test]
#[ignore = "allocates a complete 256 MiB checkpoint buffer"]
fn lan_checkpoint_buffer_at_the_transfer_limit() {
    let size = super::checkpoint::MAX_BYTES;
    let data = vec![0; CHUNK];
    let packet = pack(&data);
    let mut out = Vec::new();
    for _ in 0..size / CHUNK {
        append(&mut out, &packet[4..], CHUNK).unwrap();
        assert!(out.capacity() <= size);
    }
    let tail = size % CHUNK;
    if tail != 0 {
        append(&mut out, &pack(&data[..tail])[4..], tail).unwrap();
    }
    assert_eq!(out.len(), size);
    assert_eq!(out.capacity(), size);
    assert!(out.iter().all(|&byte| byte == 0));
}

#[test]
fn t10_bulk_packet_bounds_and_partial_headers() {
    for n in [0, CHUNK as u32 + 1, u32::MAX] {
        assert!(remaining(&n.to_le_bytes(), CHUNK).is_err());
    }
    let bytes = pack(b"abc");
    for i in 0..4 {
        assert_eq!(remaining(&bytes[..i], 3).unwrap(), 4 - i);
    }
    for i in 4..=bytes.len() {
        assert_eq!(remaining(&bytes[..i], 3).unwrap(), bytes.len() - i);
    }
    assert!(remaining(&bytes[..4], 2).is_err());
    let mut overflow = bytes;
    overflow.push(0);
    assert!(remaining(&overflow, 3).is_err());
    assert!(append(&mut Vec::new(), &[0], CHUNK).is_err());
    assert!(append(&mut Vec::new(), &[0], CHUNK + 1).is_err());
}

#[test]
fn t10_bulk_chunks_preserve_prefixes_and_reject_bad_bodies() {
    let repeated = vec![0x5a; CHUNK];
    let prefix = b"previous chunk";
    for (raw, compressed) in [(&[0xc3][..], false), (&repeated[..], true)] {
        let packed = pack(raw);
        let (count, body) = packed.split_first_chunk::<4>().unwrap();
        assert_eq!(*count, (body.len() as u32).to_le_bytes());
        if compressed {
            assert!(!body.is_empty() && body.len() < raw.len() - 1);
            assert!(append(&mut Vec::new(), body, raw.len() - 1).is_err());
        } else {
            assert_eq!(body, raw);
        }
        let mut out = prefix.to_vec();
        append(&mut out, body, raw.len()).unwrap();
        assert_eq!(out.len(), prefix.len() + raw.len());
        assert_eq!(&out[..prefix.len()], prefix);
        assert_eq!(&out[prefix.len()..], raw);
    }

    for (body, expected) in [
        (&[][..], 1),
        (&[1, 2], 1),
        (&[0x10], 3),       // LZ4 token without its literal.
        (&[0x10, 0x5a], 3), // LZ4 block expands to one byte, not three.
    ] {
        let mut out = prefix.to_vec();
        assert!(append(&mut out, body, expected).is_err());
        assert_eq!(out, prefix);
    }
}
