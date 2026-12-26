# VIEW with launch and orbit cameras

The [fixture](../../examples/view_workload.rs) starts with an ordinary
full-panel KFR. It measures the [flight frustum](../../src/visibility.rs)
on a fixed population, then writes the retained draws to a replayable
frame. Culling and rendering have separate clocks.

## Reproduce the matrix

Run on macOS with Metal. Use a fresh output directory. The fixture
creates new files and refuses to replace existing cases.

```sh
export RUSTC_WRAPPER=
cargo test --frozen --example view_workload
cargo build --frozen --release --bin astral-explorers --example view_workload
bin=target/release/astral-explorers
d=target/view
mkdir -p "$d/base"
ASTRAL_EXPLORERS_PANEL=1 ASTRAL_EXPLORERS_RECORD_FRAME="$d/launch.kfr" \
  "$bin" --capture "$d/launch.png" flight 45
ASTRAL_EXPLORERS_PANEL=1 ASTRAL_EXPLORERS_RECORD_FRAME="$d/orbit.kfr" \
  "$bin" --capture "$d/orbit.png" orbit Earth 0 --camera free 1.48
for name in launch orbit; do
  target/release/examples/view_workload "$d/$name.kfr" "$d/matrix" >"$d/$name.csv" || exit 1
done
for f in "$d"/matrix/*.kfr "$d"/launch.kfr "$d"/orbit.kfr; do
  name=$(basename "$f" .kfr)
  MTL_DEBUG_LAYER=1 ASTRAL_EXPLORERS_VERIFY_REPLAY=2 \
    "$bin" --replay-frame "$f" "$d/base/$name.png" || exit 1
done
cmp "$d/launch.png" "$d/base/launch.png"
cmp "$d/orbit.png" "$d/base/orbit.png"
clang -fobjc-arc -O2 -framework Foundation -framework CoreGraphics -framework ImageIO \
  benchmarks/frame/view_pixels.m -o "$d/view-pixels"
"$d/view-pixels" "$d/base"
```

Use the [paired driver](README.md#paired-frame-replays) with
`--replay target/view/matrix/launch-65536-95.kfr`, for example,
to measure rendering of a retained list. Both builds must accept
the same KFR version. Regenerate frames after a format change.

## Population and timing

Each candidate has one position and bounding radius in camera-relative
metres. Use the captured axes, principal point and focal length. The
camera uses the UI-scaled canvas from scene slots 0 and 1. In these
captures it was about 1608 × 1039 units inside a 1728 × 1117 point
window. Generating the grid in window points would put the right and
bottom cells beyond the projected edges.
The population is a grid in projection, at depths from 2 to 4.5 m.
One flat-shaded octahedron supplies all 24-index draws. A permutation
with multiplier `0x9e3779b1` and offset 23 interleaves the requested
number of visible objects with misses on all four edges, behind the
camera and below the size threshold. Round the target to the nearest
whole instance. Check the exact retained IDs in original order. The
visibility fraction counts frustum survivors before depth or UI occlusion.

The timed section selects IDs into a reused vector. Discard 30 passes,
then report nearest-rank percentiles for 120 more passes in microseconds,
using both thread CPU and elapsed time. The CPU clock includes reading
the wall clock. Generation, pose assembly, scene extraction, file I/O
and rendering are outside this interval. After selection, append the
draw records, validate the encoded frame and check all fields after
decoding it. The CSV checksum is the KFR trailer.

## Full-panel run

The [launch](view-launch.csv) and [orbit](view-orbit.csv) results use
KFR v25 from `7fad51c1` with the fixture and the canvas correction,
Rust 1.95.0 release, Apple
M3 Max and macOS 27.2.1. The original captures had no secondary draws.
All twelve frames retained the prescribed IDs. At 95% in the larger
population, median CPU time was 168 µs for both views.
Launch CPU p95 was 218 µs. Other jobs shared the machine. These short
runs check the workload.

Metal API validation reported two identical 3456 × 2234 readbacks at
4× MSAA for each populated and original frame. The originals also
matched their captures byte for byte. The [pixel check](view_pixels.m)
compares decoded RGBA values against each unpopulated view.

| Candidates | Visibility | Retained | Changed pixels, launch | Changed pixels, orbit |
|---:|---:|---:|---:|---:|
| 2,048 | 1% | 20 | 388 | 364 |
| 2,048 | 50% | 1,024 | 17,808 | 17,629 |
| 2,048 | 95% | 1,946 | 33,744 | 33,173 |
| 65,536 | 1% | 655 | 11,317 | 11,093 |
| 65,536 | 50% | 32,768 | 572,203 | 559,422 |
| 65,536 | 95% | 62,259 | 1,087,192 | 1,062,192 |

The camera test reverses the view and restores it without replacing the
population or output buffer. The full [VIEW gate](../../design/validation.md#frame-budget)
still needs live camera cuts with terrain streaming, competing compute
and an active FLEET simulation. A frozen replay cannot measure those costs.
