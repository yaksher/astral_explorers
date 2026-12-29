# Should Astral Explorers switch languages?

**Keep Rust for the simulation and editor.** Profile snapshot copies and retries in a real crash before considering a port. In an isolated Rust experiment, reusing the buffers in `Stage` and `Bus` cut allocation calls from 144 to zero for 16 fixed-shape copies, but 176 calls remained across a stage change. No equivalent-work comparison shows that a rewrite would improve frame times.

This review covers `f3ccbff87c0fa99b9d977775b08d4b92d78c4a61`, [stock recording model 449](../src/recording.rs#L24-L29). The only new measurement counts allocation requests in a disposable export. All times below come from older builds. The signed builder source `a1d68505` differs from the merge in **205 files** under `src`, `native`, `Cargo.toml` and `build.rs`. Recheck performance and replay even when model IDs match.

## Where to spend effort

This is a suggested test order. A current frame profile could change it.

| Priority | Evidence | Next check |
|---|---|---|
| 1. Collision and break-up | [Trial copies](../src/intercraft.rs#L3633-L3661), [shortened advances](../src/intercraft.rs#L3780-L3837) and [retries](../src/intercraft.rs#L4249-L4298) can repeat work for many fragments. Reuse eliminated the measured allocation requests on one fixed vehicle, with substantial work left across a cut. | Separate accepted and discarded trials. Record bodies copied, shape changes, bytes, pairs, contacts, fragment advances and worker waits. Time uninstrumented builds separately. |
| 2. Edit and launch | Historically a thermal edit took 104.13 s in release and 13.05 s in play. A UI edit took 52.61 and 3.66 s. | Use play for iteration. Check native rebuilds and which executable launches before changing languages. |
| 3. Frame stalls | [Metal](../native/host.m#L949-L977) copies nonempty terrain, tree and sprite ranges into the frame buffer. [Vulkan](../native/vulkan/host.c#L858-L875) can skip unchanged revisions and counts. | Trace bytes copied, revision hits, cache misses, forecast join, GPU completion and presentation on the same frames. Test reuse with in-flight buffers and invalidation on edits or device loss. |
| 4. Saves and memory | A successful bounded snapshot walks the fleet twice. Cloned history, retained capacity and resident pages have different costs. | Compare a bounded single write, then a separate envelope-copy change. Record allocation, live capacity, page faults, footprint and disk publication separately. |

## What the allocation control found

[Flight](../src/flight.rs#L1151-L1169) forwards [`clone_from`](https://doc.rust-lang.org/std/clone/trait.Clone.html#method.clone_from) to its fields with [`reuse_clone!`](../src/lib.rs#L3-L17). Its stage vector can keep the outer allocation while derived [Stage](../src/flight.rs#L277-L305) replaces the per-stage loads and outputs. [Bus](../src/electric.rs#L27-L32) owns charge levels. [Slots](../src/slots.rs#L6-L11) can spill beyond one word and [Recovery](../src/recovery.rs#L14-L15) can hold parachutes. The experiment leaves the derived clones of Slots and Recovery unchanged.

The [runner](../benchmarks/rust-audit/run.sh) exports the pinned source, builds stock, applies the [Stage patch](../benchmarks/rust-audit/stage.patch), then adds the [Bus patch](../benchmarks/rust-audit/bus.patch). All changes stay in the export. The [probe](../benchmarks/rust-audit/clone_allocations.rs) alternates the lunar vehicle on the pad and after one guided 1/60 s launch step. The second pair alternates that launched state with a manual separation. It checks for fewer stages and more debris, exercising shrink and regrowth. Each row uses a separately warmed destination, one warm pair and eight counted pairs.

**Allocation calls / requested bytes per 16 assignments**, on macOS arm64, Rust 1.101.0 (`4fe83d837`), unoptimized, one physics thread. The [offline runner](../Makefile#L25-L32) pins 1.95.0 separately. Fresh replacement produced the same counts in all three builds. The other columns use `dst.clone_from(src)`. [Raw counts](../benchmarks/rust-audit/requests.csv) include the vector control.

| Input | Fresh clone | Stock reuse | Stage reuse | Stage + Bus reuse |
|---|---:|---:|---:|---:|
| Fixed stages | 144 / 26,368 | 128 / 12,544 | 0 / 0 | 0 / 0 |
| Fixed flight | 640 / 536,144 | 144 / 15,232 | 16 / 2,688 | 0 / 0 |
| Stages across cut | 128 / 21,952 | 112 / 9,856 | 16 / 2,688 | 16 / 2,688 |
| Flight across cut | 840 / 661,000 | 288 / 97,592 | 192 / 90,424 | 176 / 87,736 |

The 64-byte vector control gave 16 / 1,024 fresh and zero on reuse. All zeroed and reallocation counts were zero. Each destination matched its source byte for byte after every copy, including warmup. The single-ship check serializes `Flight` along with terrain and collision starts. All six length-prefixed streams matched (9,422,082 bytes each). The check excludes unencoded scratch and does not establish save, replay or multi-ship equivalence.

**No timing was taken.** [Allocator calls can depend on optimization](https://doc.rust-lang.org/std/alloc/trait.GlobalAlloc.html#safety). Counts omit deallocation, copying into retained buffers, other threads, peak memory and wall time. Across the cut, calls fell 39% but requested bytes fell only 10%. Attribute the remaining 87,736 bytes before expanding custom cloning. Verify retained memory after repeated growth and shrinkage.

Run with cached dependencies, the base commit and a fresh output directory. The [verification log](../tracker/00.md#rust-language-decision-and-copy-controls) includes results and limits.

```sh
mkdir -p target
sh benchmarks/rust-audit/run.sh target/rust-audit-repeat
```

## What earlier runs establish

**Build time.** The [M3 Max measurements](../tracker/00.md#desktop-compilation) used an export of `2e8491dc` with the profiles under test, Rust 1.95.0 and shared load. Elapsed edit times above do not predict a clean build here. Dev with line tables took 2.00 s for UI and 8.18 s for thermal. Splitting out elevation maps shrank metadata from 57 to 13 MiB, but thermal edit user CPU barely changed (11.31 → 11.11 s). [Play](../Cargo.toml#L54-L69) uses incremental compilation and 256 codegen units. [Cargo's `lto = false`](https://doc.rust-lang.org/cargo/reference/profiles.html#lto) retains local ThinLTO here. Explicit `off` cut edit times further but more than doubled guided mission CPU relative to release (10.76–11.27 versus 4.37–4.48 user seconds). Ordinary play took 4.60–4.67 in a separate pairing. Mission reports matched.

For routine testing use `cargo run --frozen --profile play`. Repeat the [two edit/revert probes](../tracker/00.md#desktop-compilation) with `--timings` and log time to the first correct frame. Check [Cargo invalidation](https://doc.rust-lang.org/cargo/reference/build-scripts.html#rerun-if-changed) with `-vv`. [build.rs](../build.rs#L3-L92) recompiles both Objective-C files when the Metal build script reruns. [Vulkan also watches shader inputs](../build.rs#L111-L142). [make app](../Makefile#L1-L18) installs from a literal `target/release`. With a [custom Cargo target directory](https://doc.rust-lang.org/cargo/reference/build-cache.html) this can fail or pick up an older executable. Verify artifact paths and hashes. The audit did not run packaging.

**Collisions.** [A folded endpoint](../src/intercraft.rs#L2892-L2914) can restore excluded ships for a fresh search. [One older lunar window](../tracker/23.md#lunar-coast-trials-after-rebasing-frame-loads) recorded 200,452 snapshots but only 939 pair searches. [Model 321 FLEET](../benchmarks/encounters/README.md#fleet-with-live-ships) had a 180.898 ms approach CPU p99 with 1,000 distant ships in one headless run, excluding publication and display. For a fragment scheduling test, include both sides of the [ten-active-piece pool threshold](../src/debris_parallel.rs#L6-L30).

Check the revision difference and inspect two local experiments outside this merge with Git.

```sh
git diff --shortstat a1d68505 f3ccbff8 -- src native Cargo.toml build.rs
git show 5340f235:benchmarks/encounters/crash-refresh/README.md
git show d8b52ee3:benchmarks/encounters/crash-sweep/breakable/comparison/README.md
```

- The scheduler check on `a1d68505` matched 1,562 steps across 1/2/4/5 workers on three model-449 crashes. It provided no timing verdict.
- The four-block destruction experiment on inputs from `4ba78336` recorded 500 m/s warm step p99 of 27.103 ms native and 27.205 ms for the selected `shell` arm, despite total wall time falling from 747.73 to 184.71 ms. Constant gravity, a plane, omitted atmosphere and no handoff back to the game preclude an equivalent-work or language comparison.

**Code generation and frame stalls.** [Explicit paired terrain expressions](../src/landscape.rs#L564-L581) produced packed square roots and divides on x86-64. In [three release pairs](../tracker/51.md#evaluate-mixed-leaf-morphs-in-two-independent-vertex-lanes) ascent packet CPU p50 fell 6.7%, while map p95 rose 1.2%. The first non-LTO variant regressed despite success in a ThinLTO example. The [slope row loop](../src/platform/terrain_maps/slopes.rs#L36-L77) reduced [median first lunar upload](../tracker/51.md#lighting-between-terrain-vertices) from 12.95 to 5.86 ms. [Inlining a matrix product](../tracker/23.md#transient-solver-throughput) saved 1.21–1.65% CPU for eight boosters, with peaks over 5 ms in 105 versus 104 of 240 runs overall. Inspect the shipping assembly and sample hot branches before attributing cost to bounds checks. None of these results warrants broad unchecked indexing.

[Model 343 impact frames](../tracker/23.md#the-impact-callback) spent 31.53 ms median CPU inside the render callback versus 0.61 ms outside that window. At the reviewed revision the [forecast worker](../src/forecast_worker.rs#L68-L101) overlaps work but waits for completion. Separate that wait, [tile turnover](../src/landscape.rs#L771-L782), native copies and shader execution. Moving work to Metal or Vulkan can add synchronization or move stalls to the GPU.

**Saves.** [Session snapshots](../src/recording/snapshot.rs#L25-L46) use a bincode size limit. In [locked bincode 1.3.3](../Cargo.lock#L22-L25), `src/internal.rs` lines 9–23 and 39–47 show a size traversal before writing. On each pass [Run](../src/pilot.rs#L212-L214) invokes the [fleet serializer](../src/fleet_snapshot.rs#L7-L23), which [allocates and encodes terrain](../src/terrain/edits.rs#L944-L956). [World](../src/world.rs#L38-L43) and [manual save](../src/flight_save.rs#L83-L94) each copy into their own envelope. Compare [LAN's bounded writer](../src/lan/checkpoint.rs#L33-L67), preserving exact bytes, size errors, atomic publication and restore. In the [model-389 loopback](../benchmarks/lan/README.md#writing-compressed-checkpoints-in-one-pass) experiment, host publication p95 fell 18.9% for one peer and 17.0% for three with compression enabled. Save latency remains unmeasured.

**Memory.** [Scratch](../src/scratch.rs#L5-L20) spills above 32 elements. [Prediction history](../src/lan/prediction.rs#L341-L354) sizes slots from checkpoint bytes, so its 32 MiB budget cannot bound all retained allocations. Measure 32- and 33-slot cases, peak fleet growth and post-eviction capacity. Separate heap from resident memory. In a [shader reload study](../benchmarks/frame/reload_memory.md), file-backed pages accounted for 50.531 MiB of a 53.812 MiB resident increase.

## When to reconsider

Rust already shares [simulation and replay across desktop and headless targets](../ARCHITECTURE.md#what-was-decided). C++ is the practical comparison for an existing native physics or rendering library. C provides a smaller control for one loop. Across either boundary, define who owns buffers, how long a callback can run and how failure crosses the interface. For Zig, Odin or Swift, first demonstrate equivalent builds and debugging on each required platform. The [original review](L-INDEX.md) found no matched project results ranking these choices.

1. **Find a repeatable bottleneck.** Start with the [crash workload](../examples/wreck_perf.rs#L1-L12), [fleet recovery](../benchmarks/encounters/README.md#fleet-recovery-after-contact), a quiet lunar coast and a rendered impact. Keep diagnostics separate from release timing. Reject changes that alter orbital physics, chronology, identity, contact order or the [guided flight and restore checks](../benchmarks/mission/README.md). Compare each target with its own reference.
2. **Try one boundary.** If a hot loop remains, compare optimized safe Rust with a C or C++ implementation of the same batch using the same buffers, CPU features, precision and fallback. Charge foreign calls, layout conversions, ownership checks, debugging and packaging on each target. For GPU offload compare scalar, current CPU, CPU on GPU layout and actual GPU through CPU consumption. Cover capacity exhaustion, fallback and stale handles. Keep the native implementation local if the gain is local.
3. **Apply the [performance gate](../design/validation.md#when-to-adopt-a-faster-path).** Target 30 independent randomized paired process blocks and at least 10,000 warm frames per core workload. Publish raw series and paired block-bootstrap intervals. Require correct output, at least 10% representative end-to-end p95 gain and at most 5% stress p99 regression with uncertainty bounds on every enabled target. Include rebuilds, misses and synchronization. Keep the simpler path when inconclusive.
4. **Reopen a whole-language decision only for a persistent, broad advantage.** The [language review](L-INDEX.md#what-the-evidence-supports) leaves comparative maintenance and iteration open. Repeat matched editor, solver and native integration changes with the same hidden tests. Record edit-to-first-correct-frame time, reviewer minutes and escaped defects, including stale IDs and failed rollback. A rewrite must also repay migration of the shared desktop and headless model, replay and save verification, native tooling and longer-term dual implementation costs. For an iteration-only proposal, compare against play plus [shader reload](../benchmarks/frame/README.md#live-shader-replacement) and snapshot restart.

**Numerical checks.** Preserve [binary64 operation order](../design/simulation.md) and keep fast math off. [The precision of functions such as `sin`](https://doc.rust-lang.org/std/primitive.f64.html#method.sin) can vary with platform and library. [Older Arm and x86-64 checkpoints](../tracker/50.md#trace-the-first-differing-checkpoint-across-cpu-architectures) first diverged by a bit, then matched 27,909 rows after fixes on one Mac. [A separate drop](../tracker/14.md#mount-folding-during-a-broadside-landing) crossed a 1 nm threshold at 0.93 versus 1.16 nm. Neither case proves a compiler defect or universal bitwise replay. Run [T01, T02, T05 and T09](../design/validation.md#reproducible-gates) plus T10 for networking.

For a future candidate, start with these focused checks in each clean source tree, using separate targets. Compare the ordered work output and the [five mission recordings and contacts](../benchmarks/mission/README.md) before collecting timings. These commands are proposed checks, outside this audit.

```sh
cargo test --frozen --no-default-features --lib t23_cloned_coast
cargo test --frozen --no-default-features --lib t10_checkpoint_output_limit
cargo run --frozen --release --no-default-features --example wreck_perf -- --work --case 103 8 powered turn
```
