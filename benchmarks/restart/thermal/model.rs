//! The only change between edits is the fraction of incident heat absorbed.
#[path = "../../../src/thermal/exchange.rs"]
mod exchange;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Store {
    pub kelvin: f64,
    #[cfg(wrong_layout)]
    pub area_m2: f64,
    pub incident_w: f64,
    #[cfg(not(wrong_layout))]
    pub area_m2: f64,
    pub convection: f64,
    pub capacity: f64,
    pub seconds: f64,
}

pub fn evaluate(stores: &[Store], next: &mut [f64], absorption: f64) {
    for (s, t) in stores.iter().zip(next) {
        *t = exchange::exchange(
            if cfg!(wrong_units) {
                s.kelvin + 273.15
            } else {
                s.kelvin
            },
            absorption * s.incident_w,
            s.area_m2,
            s.convection,
            s.capacity.recip() * s.seconds,
        );
    }
}
