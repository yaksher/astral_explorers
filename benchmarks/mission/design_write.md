# Linear saved-design text traversal

Exact baseline: `72e4b44d62ab64f36109bf1fc3eb435982c9b7b3` (the shared
validation base including the previously delivered performance passes).
This change is independent of previous checkpoint, static texture and
KFR optimizations; no physics or renderer path is touched.

The KSP7–11 encoder used to emit the per-piece settings by iterating
logical indices and locating every index again for its stage, pose,
configuration and part. In radial-rich designs, both the indexed
lookup and the floating-index check repeatedly traverse the ring
table. That made emitting settings (including default values that
are ultimately omitted) quadratic in the number of rings. The new
pass visits the existing logical storage order exactly once: central
stack, then each ring's optional rail followed by its side stack.
No new persistent index or allocation is required. The version
selection, skip-default predicate, formatting, wing settings,
welds, struts, and separately encoded detached groups are unchanged.
The parser and all validation/error paths are untouched.

## Workload and procedure

The ignored desktop test `editor::files::tests::profile_saved_design_write`
uses the real `Craft::encode` and `Library::save` (the same code path
as Save As and overwrite). Cases are the stock Kestrel, a 514-part
center-only stress craft, and valid synthetic civilian multi-tank
assemblies with 128, 512 and 2,048 radial attachments, one side tank
on every second central tank. Every design is decoded/validated once
before timing, and every final file is loaded and checked against the
original design. The constructed radial text is independently required
to round-trip byte-for-byte. The cases exercise save text, not flight,
layout performance or rendering.

The save benchmark uses actual temporary file creation, write, sync,
and rename on overwrite, not an in-memory stand-in. The warm temporary
filesystem does not represent a slow durable disk.
The test measures 31 batches, reporting per-call CPU and wall p50/p95
(64 calls per stock encode batch, 8 for medium designs, 1 for the
largest; one actual save per batch). Setup, validation/loading,
output file checks and cleanup are excluded from the timings.

Apply only the ignored benchmark test addition to the exact baseline
checkout, leaving its encoder unchanged. Build both release desktop
tests with the same settings and preserve the two executables printed
by Cargo:

```sh
CARGO_PROFILE_RELEASE_DEBUG=1 cargo test --frozen --release \
    --bin astral-explorers profile_saved_design_write --no-run
python3 benchmarks/mission/compare_design_write.py BEFORE AFTER \
    --pairs 5 --cpu 5 --csv /tmp/design-write.csv
```

The runner interleaves before/after order and compares all five complete
saved .craft files byte-for-byte on every paired block. It reports the
median of block quantiles. No loading-speed, display FPS, or cold-disk
claim is implied.

## Results

Linux AMD EPYC 9V74 shared cloud, Rust 1.95 thin-LTO release with debug=1,
pinned CPU 5. Three alternating [same-binary controls](design_write_control.csv)
and five [candidate pairs](design_write_pairs.csv) ran after the heavy
builds, with approximately 4 GiB available RAM. Controls exhibited
substantial small-operation jitter in individual blocks; the largest
design encode control differed by less than 9% per block. All 25 final
before/after craft files were byte-identical and all actual loads
reconstructed the original design.

| Case | Logical pieces | Saved bytes |
| --- | ---: | ---: |
| Stock | 12 | 161 |
| Center514 | 514 | 1,035 |
| Radial128 | 385 | 2,770 |
| Radial512 | 1,537 | 11,230 |
| Radial2048 | 6,145 | 46,558 |

CPU medians of block p50/p95, in microseconds:

| Operation | Baseline p50 | Candidate p50 | Baseline p95 | Candidate p95 |
| --- | ---: | ---: | ---: | ---: |
| center514 encode | 18.428 | 10.913 | 27.167 | 17.817 |
| center514 save | 24.827 | 18.387 | 51.045 | 20.781 |
| radial128 encode | 48.563 | 21.993 | 72.986 | 31.014 |
| radial128 save | 58.226 | 30.195 | 97.074 | 51.406 |
| radial2048 encode | 7230.574 | 340.544 | 10580.003 | 421.384 |
| radial2048 save | 8017.259 | 373.533 | 10767.280 | 579.338 |
| radial512 encode | 505.580 | 91.367 | 623.792 | 122.400 |
| radial512 save | 492.739 | 96.133 | 606.307 | 169.060 |
| stock encode | 1.362 | 1.097 | 1.849 | 1.677 |
| stock save | 9.284 | 8.363 | 18.147 | 14.191 |

For the actual library save path, center514 median CPU falls 25.9%,
radial128 48.1%, radial512 80.5%, and radial2048 95.3% (8.02 to 0.374
ms, about 21.5×). Each of the five blocks improves for each of these
four workloads. The largest raw encode similarly improves 95.3%
(7.23 to 0.341 ms). Wall time closely follows CPU on this temporary
filesystem. The stock design is a small absolute difference, within
control variability; no robust stock save claim is made. The radial
stress cases demonstrate the removal of repeated index traversal,
not ordinary gameplay or slow durable-disk behavior.

## Format and actual user path checks

The optimized headless dev/test build (O1, no LTO) passed all nine craft
save-format tests, including a new independent canonical fixture from
the old encoder with central pose, staged rail, side tank custom
configuration, empty rail and detached group settings. It also passed
all 13 parked/detached design tests, the snapshot model/schema guard
and recording corruption/size/order guards (24 total). Existing
canonical version, wing, strut and malformed format checks remain
unchanged and passed.

The optimized release desktop executable passed both ordinary library
file tests (one opt-in timing test ignored) and all ten actual saved
design dialog/input tests. Those tests exercise Save As, overwrite
confirmation, loading a saved design, history, browser navigation and
renaming/cancellation, using the real storage path. The timed benchmark
above exercises actual publication and reloading on that same path
with much larger designs. No new save format, decoder behavior,
permissions, error message or atomic replacement policy was
introduced. Native macOS/Windows and cold-disk performance remain
unmeasured.
