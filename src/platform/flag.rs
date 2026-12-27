//! The chest and pack patches use one square material page. Its UVs restore the
//! original 2:1 aspect. Decode once, even when the vehicle mesh is rebuilt.
use std::{fs::File, io::Read, sync::LazyLock};

unsafe extern "C" {
    fn kl_flag_png(bytes: *const u8, length: usize, out: *mut u8, width: u32, height: u32) -> bool;
}

fn decode(bytes: &[u8]) -> Option<Vec<u8>> {
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR") {
        return None;
    }
    let w = u32::from_be_bytes(bytes.get(16..20)?.try_into().ok()?);
    let h = u32::from_be_bytes(bytes.get(20..24)?.try_into().ok()?);
    if !(1..=2048).contains(&h) || w != 2 * h {
        return None;
    }
    let mut raw = vec![0; (w * h * 4) as usize];
    // SAFETY: both adapters verify the decoded dimensions before writing
    // exactly width * height * 4 bytes. Neither retains a pointer.
    if !unsafe { kl_flag_png(bytes.as_ptr(), bytes.len(), raw.as_mut_ptr(), w, h) } {
        return None;
    }
    let mut page = Vec::with_capacity(512 * 512 * 4);
    for y in 0..512 {
        for x in 0..512 {
            let i = ((y * h / 512) * w + x * w / 512) as usize * 4;
            page.extend_from_slice(&raw[i..i + 4]);
        }
    }
    Some(page)
}

pub(crate) fn yex_flag() -> Option<&'static [u8]> {
    static PAGE: LazyLock<Option<Vec<u8>>> = LazyLock::new(|| {
        let path = astral_explorers::craft::stock_content_dir().join("art/yex-flag.png");
        let replacement = || {
            const LIMIT: u64 = 16 << 20;
            if !path.symlink_metadata().ok()?.is_file() {
                return None;
            }
            let mut bytes = Vec::new();
            File::open(path)
                .ok()?
                .take(LIMIT + 1)
                .read_to_end(&mut bytes)
                .ok()?;
            if bytes.len() as u64 > LIMIT {
                return None;
            }
            decode(&bytes)
        };
        replacement().or_else(|| decode(include_bytes!("../../content/art/yex-flag.png")))
    });
    PAGE.as_deref()
}

#[test]
fn yex_flag_uses_the_upright_two_to_one_png() {
    let mut bytes = include_bytes!("../../content/art/yex-flag.png").to_vec();
    let page = decode(&bytes).unwrap();
    assert_eq!(page.len(), 512 * 512 * 4);
    // Orange outbound trajectory below the three stars.
    let pixel = |x: usize, y: usize| &page[(y * 512 + x) * 4..][..4];
    assert!(pixel(99, 329)[0] > 230);
    assert!(pixel(99, 183)[0] < 100);
    bytes[19] ^= 1;
    assert!(decode(&bytes).is_none());
    assert!(decode(&bytes[..19]).is_none());
}
