# Ordered terrain refill under camera motion

**Decision.** Keep this candidate on its experimental branch. Disjoint views refill substantially faster, at the cost of more processor time. The ordinary-flight control and limited panel data do not support enabling it by default.

See the [second trial](narrow/README.md) for a narrower trigger and exact job counts.

## Why batch the misses

* Losasso and Hoppe's geometry clipmaps retain nested grids and incrementally update the newly exposed terrain. The merged renderer already keeps a body-fixed cube-sphere patch cache. The part that still repeats on zoom, high-speed travel and disjoint views is filling missing 9 × 9 patches and their normal halos. [Geometry clipmaps, SIGGRAPH 2004](https://hhoppe.com/proj/geomclipmap/) · [GPU-based geometry clipmaps](https://hhoppe.com/gpugcm.pdf)
* Sucker Punch's grass system uses GPU procedural generation. Epic's landscape grass controls bound concurrent texture streaming and per-frame component creation, and support asynchronous readback work. Here terrain heights and edit journals already reside on the CPU. Small contiguous jobs can use those immutable fields directly. An existing complete-level barrier keeps the visual result deterministic even when adjacent jobs finish in different orders. [Procedural Grass in Ghost of Tsushima, GDC](https://gdcvault.com/play/1027033/) · [Unreal Engine landscape grass controls](https://dev.epicgames.com/documentation/unreal-engine/unreal-engine-console-variables-reference)
* Ubisoft and RedLynx describe GPU visibility, compacted submissions and indirect draws for many independent objects. This game already uses a single indexed terrain batch, per-child frustum and horizon rejection, post-level morph bounds, and cached static outputs. Trees share a stable level-12 scatter grid and separate model and sprite batches. A new indirect draw pipeline would still need the current CPU terrain samples. [GPU-driven rendering pipelines, SIGGRAPH 2015](https://advances.realtimerendering.com/s2015/index.html)

The earlier raymarch trial found orbital misses and expensive camera-relative chart construction. The direct sky-depth follow-up improved depth but added a draw and regressed most nearby controls. Both reports remain on their original branches. This change targets CPU streaming with the released mesh. [Prior mesh/cache measurements](../../../tracker/51.md#moving-terrain-draw-diagnostic)

## Contract

The flight and map budgets remain 160 and 112 new grids across all visible bodies. Six roots are always admissible. At the fourth actual miss in a breadth-first level with sufficient remaining budget and tiles, collect only the first remaining-budget misses, in traversal order. At least 24 misses are required. At most three helpers and the caller generate contiguous ranges, each with its own draw-local mesh sampler and ghost-cell scratch. A split can resample a few shared halo rows at a job boundary. The sampler uses the original coordinates, spacing, source snapshot and edit journal. The caller joins the jobs and inserts results in the same order. The original traversal then calculates each split and child visibility mask and exposes only complete levels. The first nonadmitted miss still interrupts the level. The caller alone updates patch ages, generates groves and emits the original ordered arrays.

No queue survives a draw. Only the threads live across frames. Small fills, low core counts, pool construction failure and unstreamed single captures use the serial generator. Fully reused output returns before this logic. Each job owns at most one level's share of the bounded admission batch. The large sample buffers are transient. Contact, collision and orbital calculations use their original paths.

One batch of 160 new tiles represents up to 1,084,160 bytes of logical halo sample data (11 × 11 × seven doubles × 160) across the jobs. It also produces up to 1,036,800 bytes of post payload (9 × 9 × ten doubles × 160) that would also be needed in the serial cache. Those counts exclude capacity rounding, hash tables, thread stacks and sampler state. Stream admission, the 4,096-grid flight history threshold and GPU buffer layouts stay unchanged.

## Reproduce

Use an arm64 Mac, Rust 1.101.0, Metal, ImageMagick for the contact sheet and a checkout at `f3ccbff8`. Apply only this study's benchmark files first. Build the clean renderer before applying the source diff. Use one private target and preserve the old executables across Cargo rebuilds. The camera driver copies private renderer source from the base revision and current checkout to separate directories, using the same dependency libraries and optimization settings. Invoke before building other feature sets into the same private target.

```sh
export CARGO_BUILD_JOBS=1 CARGO_INCREMENTAL=0 RUSTC_WRAPPER=
study=benchmarks/frame/terrain-throughput
mkdir -p target/study/base target/study/trial
cargo build --release --frozen --features civilian-profile --bin astral-explorers --example terrain_lod
cp target/release/astral-explorers target/release/examples/terrain_lod target/study/base/
gzip -dc "$study/refill.patch.gz" | git apply -
cargo build --release --frozen --features civilian-profile --bin astral-explorers --example terrain_lod
cp target/release/astral-explorers target/release/examples/terrain_lod target/study/trial/
python3 -B "$study/build.py"
python3 -B "$study/pilot.py" check
python3 -B "$study/pilot.py" time
python3 -B "$study/reduce.py"
```

To recreate the earlier gate in a disposable copy apply `initial/variant.patch` over the final source, rebuild the trial binaries and route driver, then use `pilot.py initial`. Restore the final trial binaries before running the final series. Use `python3 -B "$study/check_images.py"` after both series. Each arm's full-resolution images are compared byte for byte before assembling the smaller contact sheet. In the raw Metal data `callback_ms` includes worker wait, `callback_cpu_ms` is the calling thread alone and `end_to_end_ms` includes serial GPU completion. A GPU command is submitted each frame. The panel sweeps use 30 discarded warm-up callbacks and fixed 60 Hz virtual steps. Separate CPU rows in the camera driver use nanoseconds and exclude hashing and CSV output.

The CPU driver follows flight and stationary holds, Ultra cuts every ten callbacks, high-speed surface translation, abrupt near/orbit reversals, grove coverage, lunar orbit, a cube corner, map navigation and same-revision terrain edit replacement. It records the entire ordered vertex and tree stream via a digest for every frame including interrupted partial levels. The single-camera static flight is also a control for instantaneous reuse. This workload uses synthetic camera motion on real terrain. The separate full-panel profiles exercise the native app's flight and map inputs and actual GPU work.

## Fixed-camera comparison

Left is f3ccbff8 and right is the revised refill. From top to bottom, flight sweep, map sweep, fixed pad and steady flight. These are thumbnails. [Final PNG hashes](matched.csv) cover all 28 original full-panel renders across both pilots. All four captures per scene within a pilot matched byte for byte, including HUD and horizon. The ordered patch counts also agreed on every recorded frame.

![Paired native Metal captures](panel.jpg)

[Separate correctness run](fingerprint.csv) compares the count and ordered field digest of the terrain and both tree streams in each of 800 calls. All agreed, including the incomplete frames before convergence and through abrupt camera and edit changes. This checks for changed visibility, morphing and newly introduced popping in those samples. The grove case only reached 11 sprites. It cannot establish dense-forest performance. The digest uses the same Rust toolchain on both arms. Hash matching has a collision risk and does not measure defects already present on both arms.

## Native Metal pilot

Apple M3 Max, 36 GiB, macOS 27.2.1 (26B131), low power off. Shared desktop. At the three preflights on Dec 29 UTC, idle CPU and one-minute load were 74.67% and 7.00 (02:12 pilot), 58.20% and 10.72 (02:22 pilot with background indexing), 75.53% and 4.98 (02:26 CPU series). These were coordinated slots with ambient desktop activity. No isolation claim.

[First version](initial/summary.csv) scanned at the first miss and reserved less capacity for other work. Cuts improved from 2.060 to 0.921 ms p95 with about 20% extra total CPU. Slow translation regressed from 0.587 to 0.692 ms. Static pad GPU p95 rose from 9.31 to 20.70 ms with identical output. We retained this run and repeated with a longer static control and reversed scene order on the second pair.

[Revised version](summary.csv), 3456 × 2234, 4× MSAA, 0.35° terrain, Balanced clouds. AB then BA, two independent process pairs. Each cell is baseline → candidate in ms. Counts exclude warm-up and are per arm.

| Scene | Frames | Callback p95 | GPU p95 | GPU p99 | Serial frame p95 | Serial frame p99 |
|---|---:|---:|---:|---:|---:|---:|
| Flight sweep | 192 | 3.924 → 3.397 | 7.165 → 7.113 | 7.478 → 7.219 | 11.944 → 11.227 | 12.975 → 11.759 |
| Map sweep | 120 | 3.786 → 3.200 | 3.946 → 3.614 | 5.508 → 3.661 | 8.795 → 7.588 | 9.778 → 7.787 |
| Pad | 240 | 0.069 → 0.062 | 5.998 → 5.679 | 6.263 → 6.085 | 6.985 → 6.318 | 7.327 → 7.126 |
| Steady flight | 192 | 2.014 → 2.319 | 7.350 → 7.711 | 7.720 → 8.012 | 10.293 → 11.069 | 10.892 → 11.540 |

The initial static GPU spike did not recur. No revised serial frame exceeded 16.67 ms. Steady flight regressed by 7.5% at p95. Its submit p95 went from 0.166 to 0.163 ms and queue from 0.715 to 0.682 ms, but completion lag rose from 0.330 to 0.840 ms. Slot waits stayed below 0.001 ms. Uploads are included in submission and have no separate device clock here. Ordered geometry size stayed the same. See [all Metal clocks](metal.csv.gz) for the raw records. These serial captures cannot establish pipelined display cadence, sustained thermal behavior or a change in GPU cost.

## Paired CPU series

Run `python3 -B "$study/pilot.py" qualify` in a reserved slot and then `python3 -B "$study/qualify.py"`. Thirty fresh process pairs with fifteen AB and fifteen BA, shuffled with seed 5129. Each case starts with a new Landscape, 352 calls, first 16 discarded from warm statistics, 10,080 retained per case per arm. The pool persists across cases inside a process. [Raw rows](qualification.csv.gz) include startup. [Per-process quantiles](blocks.csv) use nearest rank. [Summary](qualification.csv) includes pooled percentiles, worst, over-budget counts, caller CPU and aggregate process CPU. Confidence bounds use 5,000 bootstrap resamples of whole process pairs, taking the lower median of paired quantile ratios. Frames within a process remain together. The timing route skips hashing. Its constant hash column has no correctness meaning.

| Case | Wall p95 ms | Wall p99 ms | Paired p95 change [95% interval] | Calling thread p95 ms | Process CPU total s |
|---|---:|---:|---:|---:|---:|
| Cut every 10 calls | 1.768 → 0.868 | 1.931 → 1.039 | −51.1% [−51.6, −50.2] | 1.768 → 0.850 | 14.73 → 17.93 |
| Near / orbit reversals | 2.397 → 1.615 | 2.597 → 1.898 | −33.6% [−35.4, −31.5] | 2.396 → 1.581 | 9.62 → 10.94 |
| Map changes | 1.804 → 1.381 | 2.044 → 1.624 | −24.8% [−25.5, −22.8] | 1.804 → 1.353 | 8.32 → 9.68 |
| Same-revision edits and zoom | 1.691 → 1.517 | 2.369 → 2.046 | −7.8% [−10.3, −7.4] | 1.690 → 1.510 | 2.76 → 3.09 |
| Low flight, 0.3 m per call | 0.516 → 0.532 | 0.556 → 0.604 | +1.5% [+1.1, +4.7] | 0.515 → 0.531 | 4.71 → 4.80 |
| Fast, 300 m per call | 1.088 → 1.100 | 1.207 → 1.234 | +0.4% [−1.4, +2.6] | 1.087 → 1.099 | 8.83 → 8.88 |
| Settled hold | 0.000209 → 0.000208 | 0.000209 → 0.000209 | clock floor | 0.000375 → 0.000375 | 0.006 → 0.006 |

All 147,840 timed calls including startup matched geometry counts across all runs. No warm draw exceeded 16.67 ms. Pooled quantiles can differ from the paired change because a slow process contributes many observations to the pooled tail. Low flight's paired p99 interval spans −0.34% to +5.30%. This fails to rule out a regression greater than 5%. Full frames have only two pairs and the flight sweep improved just 6% at p95. Neither the representative end-to-end gain nor all stress controls clear the [adoption criteria](../../../design/validation.md).

On machines with helpers, the cap leaves at least six logical CPUs outside the pool. This assumes the default four physics workers and does not enforce affinity or account for explicit physics thread overrides. Thread scheduling and competition for bandwidth remain uncontrolled. Cuts increased aggregate processor time by 21.8%, reversals by 13.8% and map changes by 16.4%. Each job rebuilds its own sampler and loses some halo reuse. The per-level slot vector, extra map lookups, joins and wake-ups all count toward these measurements. A six-core or smaller machine still incurs the qualifying suffix scan on eligible misses before falling back. No co-running crash workload, allocation profile, peak resident memory or sustained gameplay power measurement was made. A future trial should first eliminate the duplicated sampler work and distinguish burst admission from steady streaming without adding work to resident traversal.

### Measured revision

SHA-256 at capture, from the isolated branch based directly on f3ccbff87c0fa99b9d977775b08d4b92d78c4a61.

```text
1ca5e245b7435eec09b8c12ed2aa480c9c69aee17477d36d61b8447a63927e6d  src/landscape.rs
9df4a50aa2185887f4aaf9cbab5fcaa116952139aece4bbe9e865c882056a83f  src/landscape/refill.rs
17192274959f8a7fe578822ecbf8b5effd63e71930f4e909e27a015a8b8ee241  route.rs
5dd8a501ef8b07bf08c3be1549e6f3b975a6101c52e038e870a2f6a43b94af0f  base/route
9161c6d8ef834c25dbcaf4d8dab4a0ed3896ed2528069f6361bad77daffd2e74  trial/route
97e5560bb1ec8c7ba7b1e8f111804486297ab44464498bd2eaf138839768b11f  base/astral-explorers
6afd2f76eca814f8b60401d0a64ec97594689ae7cca8dd8895e54921b83ab98c  trial/astral-explorers
```
