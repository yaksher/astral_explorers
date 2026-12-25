use std::{fs, hint::black_box, path::Path, time::Instant};
#[path = "../../examples/common/thread_clock.rs"]
mod thread_clock;
const POLY: u32 = 0xedb8_8320;
const fn table<const N: usize>() -> [[u32; 256]; N] {
    let mut t = [[0; 256]; N];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u32;
        let mut b = 0;
        while b < 8 {
            c = (c >> 1) ^ ((c & 1).wrapping_neg() & POLY);
            b += 1;
        }
        t[0][i] = c;
        i += 1;
    }
    let mut j = 1;
    while j < N {
        i = 0;
        while i < 256 {
            let c = t[j - 1][i];
            t[j][i] = (c >> 8) ^ t[0][(c & 255) as usize];
            i += 1;
        }
        j += 1;
    }
    t
}
static T8: [[u32; 256]; 8] = table();
static T16: [[u32; 256]; 16] = table();
#[inline(always)]
fn word8(crc: u32, w: [u8; 8]) -> u32 {
    let [a, b, c, d, e, f, g, h] = (u64::from_le_bytes(w) ^ u64::from(crc)).to_le_bytes();
    T8[7][a as usize]
        ^ T8[6][b as usize]
        ^ T8[5][c as usize]
        ^ T8[4][d as usize]
        ^ T8[3][e as usize]
        ^ T8[2][f as usize]
        ^ T8[1][g as usize]
        ^ T8[0][h as usize]
}
fn scalar8(mut crc: u32, bytes: &[u8]) -> u32 {
    let (words, tail) = bytes.as_chunks::<8>();
    for &w in words {
        crc = word8(crc, w);
    }
    for &b in tail {
        crc = (crc >> 8) ^ T8[0][((crc as u8) ^ b) as usize];
    }
    crc
}
fn scalar16(mut crc: u32, bytes: &[u8]) -> u32 {
    let (words, tail) = bytes.as_chunks::<16>();
    for w in words {
        let [a, b, c, d, e, f, g, h] =
            (u64::from_le_bytes(w[..8].try_into().unwrap()) ^ u64::from(crc)).to_le_bytes();
        let [i, j, k, l, m, n, o, p] = w[8..].try_into().unwrap();
        crc = T16[15][a as usize]
            ^ T16[14][b as usize]
            ^ T16[13][c as usize]
            ^ T16[12][d as usize]
            ^ T16[11][e as usize]
            ^ T16[10][f as usize]
            ^ T16[9][g as usize]
            ^ T16[8][h as usize]
            ^ T16[7][i as usize]
            ^ T16[6][j as usize]
            ^ T16[5][k as usize]
            ^ T16[4][l as usize]
            ^ T16[3][m as usize]
            ^ T16[2][n as usize]
            ^ T16[1][o as usize]
            ^ T16[0][p as usize];
    }
    scalar8(crc, tail)
}
const fn times(matrix: &[u32; 32], mut v: u32) -> u32 {
    let mut x = 0;
    while v != 0 {
        let i = v.trailing_zeros() as usize;
        x ^= matrix[i];
        v &= v - 1;
    }
    x
}
const fn shifts() -> [[u32; 32]; usize::BITS as usize] {
    let mut out = [[0; 32]; usize::BITS as usize];
    let mut i = 0;
    while i < 32 {
        let mut v = 1u32 << i;
        let mut b = 0;
        while b < 8 {
            v = (v >> 1) ^ ((v & 1).wrapping_neg() & POLY);
            b += 1;
        }
        out[0][i] = v;
        i += 1;
    }
    let mut k = 1;
    while k < out.len() {
        i = 0;
        while i < 32 {
            out[k][i] = times(&out[k - 1], out[k - 1][i]);
            i += 1;
        }
        k += 1;
    }
    out
}
static SHIFTS: [[u32; 32]; usize::BITS as usize] = shifts();
fn advance(mut crc: u32, mut n: usize) -> u32 {
    while n != 0 {
        let i = n.trailing_zeros() as usize;
        crc = times(&SHIFTS[i], crc);
        n &= n - 1;
    }
    crc
}
fn lanes4(crc: u32, bytes: &[u8]) -> u32 {
    let n = bytes.len() / 32 * 8;
    if n == 0 {
        return scalar8(crc, bytes);
    }
    let (a, tail) = bytes.split_at(n);
    let (b, tail) = tail.split_at(n);
    let (c, tail) = tail.split_at(n);
    let (d, tail) = tail.split_at(n);
    let mut r0 = crc;
    let mut r1 = 0;
    let mut r2 = 0;
    let mut r3 = 0;
    for (((&a, &b), &c), &d) in a
        .as_chunks::<8>()
        .0
        .iter()
        .zip(b.as_chunks::<8>().0)
        .zip(c.as_chunks::<8>().0)
        .zip(d.as_chunks::<8>().0)
    {
        r0 = word8(r0, a);
        r1 = word8(r1, b);
        r2 = word8(r2, c);
        r3 = word8(r3, d);
    }
    let r = advance(advance(advance(r0, n) ^ r1, n) ^ r2, n) ^ r3;
    scalar8(r, tail)
}
fn reference(mut crc: u32, bytes: &[u8]) -> u32 {
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = (crc >> 1) ^ ((crc & 1).wrapping_neg() & POLY);
        }
    }
    crc
}
type Check = fn(u32, &[u8]) -> u32;
fn verify() {
    let mut x = 0x12345678u32;
    let data: Vec<_> = (0..100_000)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x as u8
        })
        .collect();
    for seed in [0, u32::MAX, 0x89abcdef] {
        for off in 0..16 {
            for n in 0..257 {
                let b = &data[off..off + n];
                let want = reference(seed, b);
                assert_eq!(scalar8(seed, b), want);
                assert_eq!(scalar16(seed, b), want);
                assert_eq!(lanes4(seed, b), want);
            }
        }
        for n in [
            4095, 4096, 4097, 16383, 16384, 16385, 65535, 65536, 65537, 99983,
        ] {
            let b = &data[7..7 + n];
            let want = reference(seed, b);
            assert_eq!(scalar8(seed, b), want);
            assert_eq!(scalar16(seed, b), want);
            assert_eq!(lanes4(seed, b), want);
            for split in [0, 1, n / 2, n] {
                assert_eq!(lanes4(lanes4(seed, &b[..split]), &b[split..]), want);
            }
        }
    }
    assert_eq!(!lanes4(u32::MAX, b"123456789"), 0xcbf43926);
    println!("exact bitwise/seed/alignment/split checks passed");
}
fn sample(f: Check, b: &[u8], count: usize) -> (u64, u64, u128, u128) {
    let mut cpu = [0; 31];
    let mut wall = [0; 31];
    for _ in 0..count {
        black_box(f(u32::MAX, black_box(b)));
    }
    for i in 0..31 {
        let c = thread_clock::thread_ns();
        let t = Instant::now();
        for _ in 0..count {
            black_box(f(u32::MAX, black_box(b)));
        }
        wall[i] = t.elapsed().as_nanos() / count as u128;
        cpu[i] = (thread_clock::thread_ns() - c) / count as u64;
    }
    cpu.sort_unstable();
    wall.sort_unstable();
    (cpu[15], cpu[29], wall[15], wall[29])
}
fn main() {
    verify();
    for arg in std::env::args_os().skip(1) {
        let p = Path::new(&arg);
        let b = fs::read(p).unwrap();
        let want = scalar8(u32::MAX, &b);
        assert_eq!(scalar16(u32::MAX, &b), want);
        assert_eq!(lanes4(u32::MAX, &b), want);
        println!("file {} bytes={} crc={:08x}", p.display(), b.len(), !want);
        for n in [64, 256, 1024, 4096, 16384, 65536, b.len()] {
            if n > b.len() {
                continue;
            }
            let data = &b[..n];
            let count = if n <= 1024 {
                128
            } else if n <= 16384 {
                32
            } else if n <= 100_000 {
                8
            } else {
                1
            };
            for pair in 0..5 {
                let mut a = [(0, 0, 0, 0); 3];
                let variants: [Check; 3] = [scalar8, scalar16, lanes4];
                let order = match pair % 3 {
                    0 => [0, 1, 2],
                    1 => [2, 1, 0],
                    _ => [1, 0, 2],
                };
                for i in order {
                    a[i] = sample(variants[i], data, count);
                }
                println!("{n} {pair} {:?} {:?} {:?}", a[0], a[1], a[2]);
            }
        }
    }
}
