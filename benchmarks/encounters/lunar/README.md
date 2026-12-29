# Moon impact practice and crater inspection

**Scenarios → Moon impact → 1 Vertical or 2 Angled.** Both start paused.
For a clear view, press **8 before 7**. This hides the flash and ejecta
before the first step. Press **7** three more times for the whole crater.
Press **8** again to restore the flash at that instant. **V** switches to
following the pilot, **C** resets to the site, and **P** resumes flight
and clears the filter.

| Vertical, first step at 4.532 ms | Angled, fourth step at 52.248 ms |
|---|---|
| [![Separated tank and pod over the new crater](combined/vertical-1-hidden.png)](combined/vertical-1-hidden.png) | [![Angled excavation at the original site](combined/angled-4-hidden.png)](combined/angled-4-hidden.png) |

The default flash can fill almost the entire first angled view. The first
close view with flashes hidden frames both pieces and crops part of the rim.
By step four the camera holds the rotating site while debris can leave the
frame. The inspection switch reveals the existing collision surface during
the usual 90 ms delay. The normal display keeps that delay. Sparks remain
visible. These are original 1440 × 900 Metal captures from the combined
release. The [practice-only images](practice/) predate [crater inspection](view/).

## What changed

[23-lunar-check](../../../tracker/23.md#combined-moon-practice-check)
combined only practice `f1c24818`, display `b2164ed2` and the independent
[support audit](support/) `70711cf5` on `04ffed92`. The tested merge is
`17ff8be56e94d7c483133fd766925d0a0fe18198`. All three histories and
tracker additions survived. In the only shared source file,
[mission.rs](../../../src/mission.rs), practice chooses the slot and
camera, and the paused pilot view selects the terrain to draw. No changes
to solver, orbital propagation, time steps, command encoding, network
protocol, content or reference tapes. No compiler trial or packaging here.

Models remain **453 stock / 454 imported**. KMR v18 uses two more values
of the existing origin byte, 15 vertical and 16 angled, each with the dry
stack and empty target. KSS v51 identifies practice via the existing
vessel roster. Camera framing derives from that identity. The same dry
stack in ordinary lunar orbit retained its own slot and regular camera.
KFS v44 and KMS v1 layouts are unchanged. Old apps do not recognize the
new KMR origins.

## Natural flight and saved state

[Per-case digests](parity.csv) cover 2,329 published steps at **each**
of 1, 2, 4 and 5 physics workers. All rows matched the retained Strike
histories. The same test settings reproduced both new four-step KMRs.

| Control | Steps per worker setting | Comparison |
|---|---:|---|
| Parked Saturn V pair, 500 m/s | 181 | Every state digest, reached epoch and work row, including rows 32/33 |
| Parked Saturn V pair, 250 m/s | 181 | Same, including rows 45/101/102 |
| Solo flight, pitch at 120 | 1,200 | Same, including row 760 |
| 14 craft and tank cases | 620 | All step logs including start, request, actual end, collision counts, work and state digest |
| 8 ground cases | 147 | Every serialized Flight byte and tick log, including 120 landing steps |

Saturn uses zero-based rows. Its driver hashes ships, debris, contact starts
and terrain. A separate copy with the stopwatch disabled reports the
work counters. Pair and ground cases include slow, clear, fast, glancing
and opposing passes where applicable. Ground digests concatenate serialized
states in tick order. These tests compare publication boundaries. They do
not bound penetration between steps or remeasure [Strike performance](../strike/).

The two new 1,050 kg approaches at 8 km/s reproduced the independently
built `04ffed92` [natural clock rows](practice/ticks.csv) and all eight
serialized states. The uninterrupted, deliberately stepped, live writer
and decoded replay paths agreed. Contact shortened the first request to
4.531606 ms vertical and 2.247596 ms angled. Each retained one debris
body. No work limit intervened. Steps 5–8 matched uninterrupted flight in
this build. After resume, the tests compared at the actual suspension point.

Both practice slots stored generations 1 and 2 at steps 1 and 4. Reload
reproduced each PNG and KFR. Truncating only a private copy of generation
2 recovered generation 1. Both approaches rejected checksummed model 451
saves and recordings, unknown origin 17, and hiding flashes without
`--paused`. The library also rejected wet stacks and nonempty targets.
Restart used the paused opening before load and the loaded point after
load. Another step from the loaded state matched direct commands.

Eight older recordings yielded identical KMS, PNG and KFR bytes to the
previous signed app's retained outputs. These covered both Saturn speeds
at 181, coasting and steered Rendezvous at 480, guarded 1M× and limited
50× warp, a one-part imported catalogue and guided touchdown at 123469.
The release `--mission` reached the Moon at T+468991.0 s at 0.35 m/s,
with 8.5% fuel and 633 m/s left.

## Display and limits

The [test-only observer](writer.rs) checked the actual terrain snapshot,
mesh vertices, draws, effects, poses, publication time, map round trip,
V/C and final checkpoint on each paused writer. All four meshes changed
even where their lengths matched. Showing flashes again restored the
original KFR. A second writer hid flashes before stepping, stayed hidden
through step 4 and resumed with P. It matched direct flight throughout.

| Approach and step | Visible terrain revision, ordinary → inspected | Mesh vertices | Effects |
|---|---:|---:|---:|
| Vertical 1 | 0 → 2 | 62,775 → 62,775 | 5 → 3 |
| Vertical 4 | 0 → 5 | 69,336 → 76,626 | 9 → 4 |
| Angled 1 | 0 → 3 | 63,828 → 63,828 | 6 → 3 |
| Angled 4 | 0 → 6 | 69,336 → 69,336 | 10 → 4 |

All 16 test packets replayed in release Metal and development Vulkan via
MoltenVK with 4× MSAA. On each backend, the restored PNG matched the shown
PNG byte for byte and the pre-hidden PNG matched the hidden PNG. No pixel
identity across different backends is assumed. The release also rendered
the list, picker, openings and both inspection steps, with additional
70% and 120% picker and inspection checks. Simulation tests exercised
keyboard, pointer and touch input. Physical devices, interactive performance,
other platforms and the cost of synchronous terrain refresh remain open.

The [slow support audit](support/) reproduced all five CSVs and four
unit checks. The slope can respond while still clear, and a parked rim
remains about 0.814 mm below the surface despite passing the 0.18 mm
patch check. This is an existing difference between radial and local patch
measurements. The change to display introduces no new physical clearance
guarantee.

## Reproduction

[Commands](reproduce.md) · [Binary SHA-256](builds.sha256) · [Frame and save SHA-256](frames.sha256)

On Apple silicon with Rust 1.101.0 the optimized serial suites passed
1,280 library and 845 desktop tests with 112 and 56 ignored by default.
Separate runs passed all 11 `million_` cases including precise node stop
and earlier contact, two catalogue checks, two desktop LAN tests, four
headless server loopback tests, six warp screenshots and two combined
writer tests. Counts overlap the default suites. No remote network tests.
