//! Development-only, panic=abort. The retained_image fault runs exclusively
//! in the disposable probe. No valid image has TLS or owned state.
mod abi;
mod model;
use abi::{CONTRACT, Table};
use model::Store;
include!(env!("ASTRAL_HEAT_EDIT"));

// SAFETY: the caller supplies disjoint aligned arrays of the given length
// with finite, physical inputs, valid for the duration of just this call.
unsafe extern "C" fn run(input: *const Store, output: *mut f64, n: usize) -> i32 {
    if n == 0
        || n > 65_536
        || input.is_null()
        || output.is_null()
        || !input.is_aligned()
        || !output.is_aligned()
    {
        return 1;
    }
    // SAFETY: the versioned entry contract above covers both spans.
    let (input, output) = unsafe {
        (
            std::slice::from_raw_parts(input, n),
            std::slice::from_raw_parts_mut(output, n),
        )
    };
    model::evaluate(input, output, ABSORPTION);
    if cfg!(wrong_result) {
        output[0] += 1.;
    }
    if cfg!(invalid_output) {
        output[0] = f64::NAN;
    }
    #[cfg(retained_image)]
    {
        // Negative control. A live per-thread destructor can prevent dyld
        // from retiring a library even when dlclose reports success.
        thread_local! {
            static HELD: std::cell::RefCell<Vec<u8>> = const { std::cell::RefCell::new(Vec::new()) };
        }
        HELD.with(|v| v.borrow_mut().push(1));
    }
    0
}

#[cfg_attr(missing_symbol, unsafe(export_name = "absent_v1"))]
#[cfg_attr(not(missing_symbol), unsafe(no_mangle))]
pub extern "C" fn astral_heat_v1() -> Table {
    let mut contract = CONTRACT;
    if cfg!(wrong_units) {
        contract.units[0] = *b"temp C  ";
    }
    if cfg!(wrong_schema) {
        contract.state_version += 1;
    }
    Table {
        contract,
        generation: if cfg!(stale_generation) {
            GENERATION.saturating_sub(1)
        } else {
            GENERATION
        },
        run: if cfg!(missing_function) {
            None
        } else {
            Some(run)
        },
    }
}
