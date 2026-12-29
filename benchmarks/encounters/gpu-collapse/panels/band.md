# Thin S-IC wall at the nominal radius

**23-metal-panel, query-only follow-up.** Compare the [node-centre and isotropic controls](README.md#saturn-v-wall) with a thin polygonal band located at the nominal tank radius. This uses the same 5 kg, 0.25 m radius probe, 500 m/s speed, 32 ms horizon and eight original [bonded parents](sic.panel). The mesh is static. No velocity, effective mass or torque transfer to the network is assumed.

**Outcome.** Sixteen strips per quadrant resolved all 64 crossings and 32 misses after one bounded retry. A cylinder crossing still arrived up to 120.931 µs late. Eight strips had three unresolved grazing shots. Even the finest mesh exceeds the [1 µs and 1 mm fast-motion check](../../../../design/validation.md#t02--intercept-and-fast-motion) against the physical cylinder. Keep this offline.

## Geometry

[The generator](band.rs) unwraps the staggered pair of hoops into azimuth and height. Each parent has a 90° base and an apex halfway across at the opposite height. Cut the base into an even number n of equal azimuth intervals. An end interval gives one triangle. Each interior interval gives a quad split into two coplanar triangles. This needs 2n − 2 children per parent. The vertices use integer keys for azimuth column modulo 4n and height row, shared across parent edges and the seam. The test checks outward normals, opposite incidence at every interior edge, the two open rims and the minimum edge midpoint radius.

The cylindrical radius is R = 5.0292 m. Each strip spans π/(2n) radians. Its two vertical sides lie in one chord plane at radius R cos(π/(4n)) from the axis. All its triangles lie on that plane, so the maximum radial deficit of the intact polygon is R (1 − cos(π/(4n))). This is a static geometry bound. It gives no uniform bound on time of impact for grazing trajectories. A line may even miss the polygon while crossing the cylinder. There is no artificial thickness on the thin meshes.

Each child inherits all three cut epochs of its parent, including children that touch none of its edges. Bond 371 clips the descendants of parent 0 (87, 85, 82) and 376 clips those of parent 1 (89, 83, 84). Both cuts occur at 4 ms, before any impact. These are material removals specified by the test, with no new inference of fracture from stress. All sweeps use the [Metal kernel](panel.metal) in query-only mode. The virtual corners have zero mass. Every readback must preserve all velocities and return zero impulse and zero inverse effective mass, even at a hit.

## Checking first contact

The same [angular grid](cases.rs) gives 16 rotations (i + ½)π/32 for i from 0 to 15, each with transverse offsets 0, 2.5, 4.75, 5.25, 5.2793 and 5.5 m. Before rotation the path starts at (8, −85.61264, offset) and moves along −X. With sphere radius r = 0.25 m and transverse offset b, the analytic exterior arrival is (8 − √((R + r)² − b²))/500 seconds when b ≤ R + r. This gives 64 crossings and 32 misses, including sixteen gaps of just 0.1 mm. Five further controls check unrotated centre and oblique impacts, the two cut patterns and a 1 mm initial overlap at the entry surface of each representation.

The first upper bound is the earliest interior witness among all children. Every hit whose lower bound precedes or equals that witness is a contender. The report records a bit per parent and the number of child contenders. A retained frontier that could precede that witness blocks the shot, including an unresolved start even if the far side produces a hit. No first event is accepted when blocked. Each batch runs in both lane orders and compares all fields after undoing the permutation. Each order repeats three times with different output poison and checks every byte and guard.

Long sweeps set a 32 µm distance guard from 16 m of travel. On shallow approaches this can leave the first event uncertain within the kernel's 0.9 µs bracket. Retry each nonzero unresolved frontier once, starting 100 µs before it (clamped at zero) and covering up to 250 µs, clipped at the original horizon or cut. Rebase from binary64 inputs before packing floats. Retain the original uncertainty unless the new sweep returns a hit. Round the translated bracket outwards and check it against the original [independent polynomial oracle](oracle.rs). The oracle also checks every full and shortened lane, including all clears. It never chooses retries. A zero-time overlap stays blocked.

## Reproduction

Use the same Apple Silicon toolchain as the [first run](README.md#m3-max-observations). From this directory with the fixture commit available locally, run

```sh
set -eu
dir=../../../../target/metal-panel-band
mkdir -p "$dir/fixtures"
for grid in coarse fine; do
    name=saturn-$grid-probe.scene
    git show "5f614cce:benchmarks/encounters/gpu-collapse/fixtures/generated/$name" > "$dir/fixtures/$name"
done
./run.sh --band "$dir/fixtures" > "$dir/recheck.txt"
cmp band-m3-max.txt "$dir/recheck.txt"
"$dir/check" "$dir/fixtures" > "$dir/original.txt"
cmp m3-max.txt "$dir/original.txt"
```

## Apple M3 Max results

The [readback](band-m3-max.txt) matched a second process. The original [5,718-query report](m3-max.txt) from `f5b78fb1` also reproduced byte for byte. The coarse scene SHA-256 starts with `d1ef5b16c40240d4`. Its ordinary spheres alone leave a 394.679 mm gap.

The grid results below separate a **miss** of the physical cylinder by the tested geometry from an **unresolved** GPU first event. The binary64 reference counts crossings of that same geometry, including known hits the GPU could not resolve. All six profiles cleared every one of the 32 true misses. None reported a first arrival more than 1 µs early. Delay and radial deficit are measured on accepted exterior hits relative to the cylinder. Averages therefore cover different subsets.

| Surface | Reference hits / 64 | GPU hits | Misses | Unresolved before → after retry | Mean / peak delay (µs) | Peak radial deficit (mm) |
|---|---:|---:|---:|---:|---:|---:|
| Node centres | 32 | 32 | 32 | 0 → 0 | 3,835.012 / 5,006.333 | 1,984.095 |
| 1.207008 m isotropic reach | 44 | 44 | 20 | 0 → 0 | 1,391.371 / 5,374.270 | 759.872 |
| R2 | 52 | 52 | 12 | 2 → 0 | 825.083 / 2,231.039 | 382.825 |
| R4 | 56 | 55 | 8 | 4 → 1 | 260.248 / 1,253.605 | 94.404 |
| R8 | 64 | 61 | 0 | 14 → 3 | 124.644 / 648.099 | 24.217 |
| R16 | 64 | 64 | 0 | 16 → 0 | 38.791 / 120.931 | 6.058 |

R8 retained the 5.25 m shots at 8.4375°, 42.1875° and 87.1875°. Their reference first contact is at 15.539131 ms. R4 also retained the last angle at 5.25 m. Across all levels the peak accepted lane error against its own triangle was 9.363 ns or less. The larger cylinder errors come from geometry. The rotations are commensurate with the facets, particularly at R16 where each rotation advances by one facet. These results are specific to this grid and height.

| Surface | Centre (ms) | Oblique b = 2.5 m (ms) | Only 371 cut (ms) | Both 371 and 376 cut |
|---|---:|---:|---:|---|
| Nominal cylinder with corresponding openings | 5.441600 | 6.700548 | 25.558400 | Clear |
| Node centres | 8.526812 | 11.683390 | 22.461942 | Clear |
| Isotropic reach | 6.085644 | 8.231057 | 6.452561, neighbours | 6.452561 ms, neighbours |
| R2 | 5.441600 | 7.471472 | 25.517205 | Clear |
| R4 | 5.441600 | 6.874857 | 25.548605 | Clear |
| R8 | 5.441600 | 6.755431 | 25.555981 | Clear |
| R16 | 5.441600 | 6.701289 | 25.557797 | Clear |

The centre shot reaches a shared vertical edge. Both child contenders belong to parent 0. After cut 371 the first thin-wall hit comes from parent 1, with two contenders. Its inside arrival is (8 + R − r/cos(π/(4n)))/500 seconds, slightly earlier than for the round wall. All children of either removed parent cleared exactly to 4 ms. The isotropic control instead struck neighbouring parents 4 and 7, closing the intended passage. In every loaded control, the initial overlap blocked a later candidate regardless of input order.

### Work per 101 shots

The indexed mesh is built once per level. This host still expands one 160-byte input and reads one 128-byte result per projectile and triangle, plus each retry. All facets are tested, including the back wall, with no broad phase. Counts below describe one forward pass with its retries. Reversals, repetition, CPU reference work and setup are separate checks. Nothing was timed.

| Surface | Vertices / triangles | Sag bound (mm) | Initial lanes + retries | Visited intervals + retry visits | Clipped lanes | Input + output bytes |
|---|---:|---:|---:|---:|---:|---:|
| Node centres | 8 / 8 | — | 808 + 1 | 5,473 + 46 | 3 | 232,992 |
| Isotropic reach | 8 / 8 | — | 808 + 0 | 10,655 + 0 | 3 | 232,704 |
| R2 | 16 / 16 | 382.825 | 1,616 + 2 | 11,647 + 90 | 6 | 465,984 |
| R4 | 40 / 48 | 96.635 | 4,848 + 8 | 24,577 + 315 | 18 | 1,398,528 |
| R8 | 88 / 112 | 24.217 | 11,312 + 30 | 49,976 + 1,617 | 42 | 3,266,496 |
| R16 | 184 / 240 | 6.058 | 24,240 + 42 | 93,108 + 1,870 | 90 | 6,993,216 |

The original and retry columns count every child, including later candidates. For example, R8 retained 32 lanes in the first pass, retried 30 and kept seven unresolved. Two were at initial load. The remaining five left three grid first events unresolved. R16 retained only the two initial-load lanes after retry. The largest single query visited 104 of its 256 allowed intervals.

## Limits

The generator maps rest positions onto one static strip. Moving the original nodes would require a justified interpolation of the offset surface, its velocity and the transpose of that velocity map for the nodal reaction, including the moment from the offset. Ordinary barycentric forces on the inset parents would act at a different point. No virtual impulse is applied. The trial covers no evolving geometry, stress-driven cuts, shell caps, simultaneous solve or flight integration.
