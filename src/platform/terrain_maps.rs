//! Static display resources. Frame replay uses the same textures without
//! putting the image payload into the recorded frame.
use astral_explorers::flight::Body;
use std::ffi::c_char;
mod slopes;

#[repr(C)]
struct Image {
    pixels: *const u8,
    body: u32,
    width: u32,
    channels: u32,
    bytes: u32,
}

const fn unpack(data: &[u8], channels: u32) -> (u32, &[u8]) {
    let (header, pixels) = data.split_at(8);
    assert!(matches!(header, [b'A', b'L', b'B', 1, _, _, 1 | 2 | 4, 0]));
    let width = u16::from_le_bytes([header[4], header[5]]) as u32;
    assert!(width.is_power_of_two() && width >= 8 && width <= 8192);
    assert!(header[6] as u32 == channels);
    let bytes = 2 * (width * width - 16) / 3 * channels;
    assert!(pixels.len() == bytes as usize);
    (width, pixels)
}

impl Image {
    const fn read(body: Body, data: &'static [u8]) -> Self {
        let channels = match body {
            Body::Io | Body::Ganymede | Body::Pluto | Body::Charon | Body::Triton => 4,
            Body::Earth | Body::Venus | Body::Deimos | Body::Miranda | Body::Titania => 2,
            _ => 1,
        };
        let (width, pixels) = unpack(data, channels);
        if let Body::Earth = body {
            assert!(width as usize == 2 * slopes::EARTH_WIDTH);
        }
        Self {
            pixels: pixels.as_ptr(),
            body: body as u32,
            width,
            channels,
            bytes: pixels.len() as u32,
        }
    }
}

macro_rules! images {
    ($($body:ident => $name:literal),+ $(,)?) => {
        &[$(Image::read(Body::$body, include_bytes!(concat!("../../content/terrain/", $name, ".alb")))),+]
    };
}

const IMAGES: &[Image] = images! {
    Earth => "earth",
    Moon => "moon",
    Mercury => "mercury",
    Venus => "venus",
    Mars => "mars",
    Phobos => "phobos",
    Deimos => "deimos",
    Enceladus => "enceladus",
    Ceres => "ceres",
    Vesta => "vesta",
    Iapetus => "iapetus",
    Io => "io",
    Europa => "europa",
    Ganymede => "ganymede",
    Callisto => "callisto",
    Titan => "titan",
    Miranda => "miranda",
    Titania => "titania",
    Triton => "triton",
    Pluto => "pluto",
    Charon => "charon",
};

// The layout is shared with native/terrain_maps.h. kl_run_with_assets borrows the
// shader string and each immutable image for the duration of the call.
#[repr(C)]
pub(super) struct Assets {
    shader: *const c_char,
    images: *const Image,
    count: usize,
    slopes: unsafe extern "C" fn(u32, *mut u8, usize) -> slopes::Layout,
}

impl Assets {
    pub(super) fn new(shader: *const c_char) -> Self {
        Self {
            shader,
            images: IMAGES.as_ptr(),
            count: IMAGES.len(),
            slopes: slopes::write,
        }
    }
}

const _: () = {
    // The named material slots in native/terrain.metal use stable
    // Body IDs, independent of the shared procedural palettes.
    assert!(Body::Europa as u8 == 12 && Body::Ganymede as u8 == 13);
    assert!(Body::Callisto as u8 == 14 && Body::Io as u8 == 15);
    assert!(Body::Miranda as u8 == 22 && Body::Titania as u8 == 23);
    assert!(Body::Triton as u8 == 24 && Body::Charon as u8 == 25);
    assert!(std::mem::offset_of!(Image, body) == size_of::<*const u8>());
    assert!(size_of::<Image>() == size_of::<*const u8>() + 16);
    assert!(size_of::<Assets>() == 4 * size_of::<usize>());
};

#[cfg(test)]
#[test]
fn surface_images_are_unique_and_distinguish_shared_palettes() {
    let mut seen = [None; Body::ALL.len()];
    for image in IMAGES {
        let index = image.body as usize;
        let body = Body::ALL[index];
        assert!(body.is_solid());
        assert_eq!(crate::landscape::terrain_key(body) >> 7, index as i16);
        assert!(seen[index].replace(image.pixels).is_none());
    }
    for body in Body::ALL {
        assert_eq!(seen[body as usize].is_some(), body.is_solid(), "{body:?}");
    }
    for (a, b) in [
        (Body::Vesta, Body::Callisto),
        (Body::Iapetus, Body::Ganymede),
        (Body::Miranda, Body::Ceres),
        (Body::Titania, Body::Europa),
        (Body::Triton, Body::Pluto),
        (Body::Charon, Body::Ganymede),
    ] {
        assert_eq!(a.style(), b.style());
        assert_ne!(seen[a as usize].unwrap(), seen[b as usize].unwrap());
    }
}
