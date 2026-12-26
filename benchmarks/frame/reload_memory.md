# Memory during development shader edits

The [shader replacement test](README.md#live-shader-replacement)
checks pixels and texture values after each edit. The optional
[memory log](reload_memory.h) samples the same process after the old
shader set retires. It also follows the renderer through destruction
and reconstruction. All of this runs in the test helper. It adds no
tracking code to the game.

## Reproduce

On a Mac with Metal, run from the project root. Use a fresh output path
for each run. The first two runs use the ordinary T09 comparison
against 100 independently launched processes. The third compiles the
same sources in isolation. The metric files contain byte counts.

```sh
set -eu
export RUSTC_WRAPPER=
work="$(mktemp -d)"
unset ASTRAL_EXPLORERS_REUSE_SHADERS
ASTRAL_EXPLORERS_RELOAD_MEMORY="$work/unique.csv" \
    cargo test --release --frozen --bin astral-explorers t09_shader_replacement_stress \
    -- --ignored --nocapture --test-threads=1
ASTRAL_EXPLORERS_RELOAD_MEMORY="$work/two.csv" ASTRAL_EXPLORERS_REUSE_SHADERS=1 \
    cargo test --release --frozen --bin astral-explorers t09_shader_replacement_stress \
    -- --ignored --nocapture --test-threads=1
ASTRAL_EXPLORERS_RELOAD_MEMORY="$work/libraries.csv" \
    cargo test --release --frozen --bin astral-explorers t09_shader_library_residency \
    -- --ignored --nocapture --test-threads=1
python3 -B benchmarks/frame/reload_memory.py "$work"/*.csv
```

Use `python3 -B benchmarks/frame/test_reload_memory.py` and
`python3 -B benchmarks/frame/reload_memory.py benchmarks/frame/reload-memory-*.csv`
to validate and summarize the checked-in series without a GPU.

## How to read the counters

The renderer trials require all 100 BGRA readbacks and optical tables to
match the corresponding fresh process. A weak reference verifies release
of each old shader set after its autorelease pool drains. The last set
and renderer must also disappear. Keeping the same Metal device, the
test creates a renderer from the restored original source, checks its
output against a fresh process, releases it and runs the main loop for
five seconds. It samples memory after each of those steps.

The library control calls `newLibraryWithSource` with the same 100
optical edits, then repeats them in order. Each library must disappear
through a weak reference before the next sample. This process creates
no renderer, textures, command queues or pipeline states.

The helper samples only itself. It reads resident bytes, physical
footprint, internal, external, reusable and compressed pages, and the
graphics ledger from `TASK_VM_INFO`. External pages are file-backed.
The heap columns sum active and allocated bytes over all malloc zones.
The Metal column comes from `MTLDevice.currentAllocatedSize`. These
counters overlap and should never be added. In particular, graphics
charges and address-space residency can vary independently. The sample
order alternates between drawing last and waiting for a fresh process
last, which can give background work different amounts of time to finish.


## M3 Max results

One run per condition on macOS 27.2.1 (26B131), 36 GiB. Both renderers
used 4× MSAA with API validation off. The Metal host and shaders matched
`0b3e3340`. These are **memory** trials. Compiled sources may be warm.
Every replacement, rebuilt renderer and retirement check passed.

| Trial, first → hundredth sample | Resident MiB | File-backed MiB | Live malloc MiB | Metal MiB |
|---|---:|---:|---:|---:|
| [Distinct edits](reload-memory-unique.csv) | 30.547 → 84.359 | 15.250 → 65.781 | 4.291 → 4.297 | 30.344 → 34.594 |
| [Two alternating edits](reload-memory-two.csv) | 31.656 → 39.219 | 15.250 → 15.750 | 4.411 → 4.420 | 30.344 → 34.594 |
| [Libraries alone](reload-memory-libraries.csv) | 15.969 → 69.750 | 9.031 → 58.547 | 1.619 → 1.663 | 0.078 → 0.078 |
| Same libraries again | 69.750 → 69.750 | 58.547 → 58.547 | 1.662 → 1.662 | 0.078 → 0.078 |

The file-backed counter grew by 50.531 MiB, about 94% of the 53.812 MiB
resident increase with unique edits. Library compilation alone reproduced
49.516 MiB of file-backed growth. That counter was flat throughout the
second pass. Rebuilding the renderer in the original process did not
reclaim these pages.

The graphics ledger moved between tens and hundreds of MiB during editing.
Compare the samples taken after releasing the second renderer and idling
for five seconds.

| Trial | Resident MiB | File-backed MiB | Physical footprint MiB | Metal MiB |
|---|---:|---:|---:|---:|
| Distinct edits | 80.891 | 65.797 | 18.204 | 0.703 |
| Two alternating edits | 33.594 | 15.766 | 18.579 | 1.703 |
| Libraries alone, after both passes | 69.781 | 58.578 | 6.798 | 0.078 |

The two renderer runs ended within 0.4 MiB of each other in physical
footprint despite a 47.3 MiB resident difference. These measurements
narrow the investigation to source compilation. They cannot identify
individual mappings, predict reclamation under pressure or bound memory
over a longer session. Keep checkpoint restart available for long edits.
