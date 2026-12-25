# Retained construction gizmo UI geometry

**Done** · Profile ordinary editor translation/rotation gizmo redraw
on the exact eighth editor tip `c6aa52824765722a924bfe8a9730186d85f67523`.
No simulation, vehicle controls or physics changes.

Neutral `Handles::new` originally reconstructs and depth-sorts all
visible pieces on each redraw (288 bands plus four grips in rotate
mode). The candidate retains one exact neutral stock civilian member,
camera and tool key, and four possible rendered geometry spans (no
highlight or one of three axes). The member comparison uses the
existing exact `same_assembly_geometry` key, and camera projection,
canvas transform and scale use exact bits. Picking still calls the
original sorted-piece silhouette test every frame; it selects the
current highlight, and drag startup uses the original exact hit and
pointer. Held dragging and unsupported members use the prior fresh
path unmodified. Changed camera/member keys rebuild pieces and do not
copy a retained span on the first changed frame. No changed tessellation,
colors, order, draw packet, hit policy or drag math.

The actual callback diagnostic activates T/G through ordinary editor
input after selecting a stock member; uses projected live hover grips,
right-drag camera orbit, and stock/no-tool control. Each timing process
warms 24 callbacks then measures 360 on the ordinary release binary.
`ASTRAL_EDITOR_GIZMO_FRESH=1` forces the original fresh path in the same
release test executable; unset tests the candidate. Both exercise the
same user entry point and digest complete ordered UI vertices, scene,
text, thumbnail draws and revisions; craft/held state must not change.

```sh
cargo test --release --locked --no-run --bin astral-explorers
ASTRAL_EDITOR_GIZMO_FRESH=1 taskset -c 3 <test-binary> civilian_gizmo_frames --ignored --nocapture --test-threads=1
# Run candidate with ASTRAL_EDITOR_GIZMO_FRESH unset.
ASTRAL_EDITOR_GIZMO_FRESH=1 ASTRAL_EDITOR_GIZMO_CASE=vab-rotate-hover ASTRAL_EDITOR_GIZMO_PROFILE=1 taskset -c 3 gprofng collect app -p 1 -o fresh.er <test-binary> civilian_gizmo_frames --ignored --nocapture --test-threads=1
python3 benchmarks/editor-gizmo/compare.py base1.log opt1.log base2.log opt2.log base3.log opt3.log --raw samples.csv.gz --ends end-states.csv
```

## Profile and paired results

Baseline forced-fresh rotate-hover call tree on the candidate's exact
original-path switch, pinned CPU 3, 3,000 actual callback draws (24
warmup): 39/77 ms (50.65% of all sampled CPU) attributed to construction
gizmo, comprising 14 ms (18.18%) fresh generation/sort and 25 ms (32.47%)
shaded piece draw, including 20 ms in `Canvas::quad`. This confirms
that retaining both the sorted pieces and their exact rendered spans
targets the actual hotspot rather than merely avoiding allocations.
[Call tree](fresh-calltree.txt).

Five paired fresh process runs on Linux x86-64, Rust 1.95 ordinary
release test binary, 1340×850, 120% UI scale, CPU 3 pinned, alternating
pair execution order, no concurrent heavy timed work. Every frame
count, output digest, vertex count and pointer-work count agreed exactly
across all ten processes. Current-thread CPU median of run medians and
nearest-rank p95s, µs:

| Scenario | Forced fresh p50 / p95 | Retained p50 / p95 | Speedup |
|---|---:|---:|---:|
| Stock, no selected tool | 36.22 / 52.76 | 36.61 / 64.46 | 0.99× |
| VAB rotate, idle | 79.62 / 115.14 | 40.46 / 69.47 | 1.97× |
| VAB rotate, hover sweep | 81.57 / 112.78 | 41.07 / 69.82 | 1.99× |
| Hangar rotate, hover sweep | 71.72 / 102.57 | 31.81 / 50.33 | 2.26× |
| VAB translate, hover sweep | 47.79 / 78.20 | 39.51 / 67.06 | 1.21× |
| VAB rotate, moving camera | 91.70 / 144.93 | 91.71 / 124.06 | 1.00× |

Approximately 39–40 µs median saving in static rotate-tool work, 8 µs
in translate hover. Stock and moving camera controls remain neutral;
small stock tail variation is not a claimed improvement. These are
actual UI callback CPU timings, not native GPU/presentation or whole FPS.
The original held-drag path is retained, not offered as a speedup.
[Raw sample CSV](samples.csv.gz) · [exact end states](end-states.csv).

The new ordinary release exact oracle passed through fresh/neutral and
held draws in both construction tools, covering visible grip/center
hits, absent hover, camera and member rotation/zoom changes, exact
canvas transform/scale, warmed highlight spans, ordered vertex bits,
selected drag axis and sampled drag-unit bits. It requires exactly one
sorted rebuild per distinct geometry key and 2–4 rebuilt highlight spans.

Full ordinary release desktop suite: 346 passed, 28 ignored, one
baseline-reproduced `countdowns_use_reachable_events_and_recompute_during_ascent`
failure (`trajectory.rs:485`, missing `LUNE ENTRY`), identical to eighth.
No trajectory or simulation change.

Linux SDL offscreen/software Vulkan, 120% UI scale, native production
CLI stock VAB/hangar/struts/welds KFR and PNG captures matched the exact
eighth-tip outputs, with byte-identical replay PNGs. The new ignored
`civilian_gizmo_native_capture` fixture activates Rotate through real
input and warms the highlighted grip UI twice before capturing a third
callback; it asserts a live highlighted retained span when not forced
fresh. In both VAB and hangar, force-fresh versus warmed retained native
KFR/PNG output matched exactly, and fresh production CLI replay matched
both retained PNGs. Run with `ASTRAL_EDITOR_GIZMO_CAPTURE=path.png`,
`ASTRAL_EDITOR_GIZMO_FRESH=1` for fresh, unset for retained, and
`ASTRAL_EDITOR_GIZMO_HANGAR=1` for hangar. [Native hashes](native-sha256.txt).

No discrete GPU, physical display/input, macOS, Windows or frame-rate
qualification is claimed.
