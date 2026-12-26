//! Fixed bootstrap ABI. A different function table needs a new symbol.
//! All rows are host-owned. The module may not retain addresses or callbacks.
use crate::model::Store;
use std::mem::{align_of, offset_of, size_of};

pub type Run = unsafe extern "C" fn(*const Store, *mut f64, usize) -> i32;

#[repr(C)]
#[derive(PartialEq)]
pub struct Contract {
    pub version: u32,
    pub state_version: u32,
    pub arch: [u8; 8],
    pub convention: [u8; 8],
    pub sizes: [usize; 6],
    pub offsets: [usize; 6],
    pub units: [[u8; 8]; 7],
}

#[repr(C)]
pub struct Table {
    pub contract: Contract,
    pub generation: u64,
    pub run: Option<Run>,
}

pub const CONTRACT: Contract = Contract {
    version: 1,
    state_version: 1,
    arch: if cfg!(target_arch = "aarch64") {
        *b"arm64-le"
    } else {
        *b"amd64-le"
    },
    convention: *b"C f64 LE",
    sizes: [
        size_of::<Table>(),
        align_of::<Table>(),
        size_of::<Store>(),
        align_of::<Store>(),
        size_of::<f64>(),
        align_of::<f64>(),
    ],
    offsets: [
        offset_of!(Store, kelvin),
        offset_of!(Store, incident_w),
        offset_of!(Store, area_m2),
        offset_of!(Store, convection),
        offset_of!(Store, capacity),
        offset_of!(Store, seconds),
    ],
    units: [
        *b"temp K  ",
        *b"flux W  ",
        *b"area m2 ",
        *b"W/(m2 K)",
        *b"cap J/K ",
        *b"step s  ",
        *b"next K  ",
    ],
};
