//! The clean restart links the edited batch directly. Output one frame
//! immediately, then the continuation used to check event ordering.
mod frame;
mod model;
use frame::{FOLLOW, Frame};
use std::io::{self, Write};
include!(env!("ASTRAL_HEAT_EDIT"));

fn main() -> io::Result<()> {
    let mut f = Frame::read(io::stdin().lock())?;
    if f.generation.checked_add(1) != Some(GENERATION) {
        return Err(io::Error::other("wrong checkpoint generation"));
    }
    let mut out = io::stdout().lock();
    for _ in 0..=FOLLOW {
        f = f.direct(GENERATION, ABSORPTION);
        out.write_all(&f.bytes())?;
        out.flush()?;
    }
    Ok(())
}
