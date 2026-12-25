# Exact bounded stationary neutral UI native upload residency

Base `4e660edcfc1531e5226d099940eec57502ec855e`. This is a Vulkan-only visual
storage-transfer improvement, incremental to the already packed dynamic
upload path and existing Rust glyph/UI caches. There is no packet ABI,
KFR, Rust layout, geometry, shader, simulation, control or Metal change.

The native presenter previously uploaded the complete shape and glyph
ranges even after an exact stationary UI frame. The new policy compares the
complete bytes of each independently retained range, and only skips a write
when its exact length and every byte equal a previously encoded successful
upload. A pointer or hash is never an equality key. The CPU snapshot is
owned by the renderer, not the producer. A same-size second observation is
needed before remembering any bytes; a first cold observation does not buy
an allocation. After a mismatch (including a length change from a valid
snapshot), a 63-frame cooldown avoids repeatedly copying snapshots in a
changing view; countdown also progresses across length changes. Snapshot
recording happens only after the existing upload function successfully
encodes all selected ranges. A failed snapshot allocation disables reuse,
not rendering. The second stable observation can pay a one-time snapshot
allocation/copy, and a pause after a mismatch may take the cooldown before
reuse resumes.

Only indoor UI with no effect or flexible-pose ranges participates. All
outdoor/effect/pose views and forced replay retain the existing upload path.
Each range is capped at 256 KiB of application snapshot capacity (512 KiB
maximum total), with zero snapshots on a first cold observation. Empty or
oversize ranges, leaving the eligible view, forced upload, and teardown
release the owned snapshots. The original GPU destination capacities and
SDL cycle flags are not changed. An exact skip reads the already uploaded
buffer without writing it; every differing range still uses the original
complete copy and `cycle=true`, including when previous readers are active.
Set `ASTRAL_EXPLORERS_FORCE_FULL_UI_UPLOADS=1` for the existing full packed
upload behavior. Replay forces it automatically, as with scenery. The prior
packed-upload benchmark is explicitly pinned to full uploads, preserving
its original comparison.

## Actual neutral UI input

The four trusted KFR9s come from the previously verified neutral art-seam
CLI (`71151d2d4a00d85b25f01e26687ed56c89b3827f`, SHA-256
`9e9f87f6673e4d631a3178a00b68d4f7e77b3a5f005b34acd66198f5ae24249a`) and
ordinary `--capture ... bay --craft <neutral decorative design>` captures.
The driver validates KFR9 header/counts/CRC and passes through **only**
the actual shape/glyph byte arrays plus the indoor background uniforms.
All model, terrain, thumbnail and other records are ignored. The producer
CLI is fixture provenance, not an exact baseline/candidate executable.

| Actual neutral capture | UI shape bytes | UI glyph bytes |
|---|---:|---:|
| Single decorative column (`single-off`) | 123,012 | 66,000 |
| Separated decorative artwork (`gap-off`) | 123,300 | 66,120 |
| Aligned decorative artwork (`chain-off`) | 123,300 | 66,120 |
| Decorative different-size artwork (`mismatch-off`) | 123,444 | 66,240 |

[Source KFR and selected UI byte digests](fixture-digests.csv). The same-size
middle pair genuinely differs in both arrays. Only display bytes are tested;
no assembly geometry, dynamics or simulation is evaluated by the driver.

## Exact lifetime and native draw gate

The [direct SDL GPU driver](../ui_residency_driver.c) includes the production
Vulkan host. A/B differ only by `force_full_ui_uploads`. Every sample reads
back **all** active actual device shape/glyph buffer bytes and compares to
its input. Exact initial/repeated/changed/empty/forced/oversize/snapshot
allocation-failure controls, queue depth three and cleanup pass. The
[final validation run](validation-final.log) also encodes an exact-reuse
reader into an **active, unsubmitted** command buffer, then encodes a
same-sized changed upload before the first command is submitted. Both
application-visible destination handles remain unchanged. Submitting the
old reader followed by the new upload and comparing both full readbacks
produces exact bytes; this does not rely on any fence already being signaled.
The original SDL cycle behavior is thus exercised while an earlier reader
is known to be active. The focused [CPU policy test](../ui_residency_test.c)
checks pointer independence, a mutated same-address tail, length mismatch,
cooldown, bounds, hiding and retirement.

Full production `render()` without world/model geometry draws the actual
UI shapes/glyphs in 16 neutral indoor visual frames with fixed, changed,
resize and hide/show cases. All complete BGRA buffers match the force-full
path at requested [1×](ui-1x.log) and [4×](ui-4x.log) MSAA. The actual sample
counts are confirmed by the host logs. Validation is enabled and clean
on SDL 3.4.22 Vulkan llvmpipe. This is actual source-linked native rendering,
not a candidate standalone Cargo CLI, full game callback or physical GPU
qualification. A matching candidate Cargo build/replay remains pending.

## Matched performance

Linux x86-64 cloud VM, SDL 3.4.22, Mesa 25.0.7 llvmpipe/LLVM 19.1.7,
`LP_NUM_THREADS=1`, pinned CPU 6, optimized C `-O3`. Four independent
runs (depth 1 and depth 3, each repeated), three alternating A/B blocks
inside each, 8 warmups plus 192 retained samples per workload/arm/block.
Arms run separately and retire all GPU work before switching, rather than
competing in the same pending queue. Depth 1 retires each previous sample;
depth 3 retains up to three independent queued readers. 27,648 retained
individual samples (13,824 matched observations per arm) plus 1,152 warmup
samples, all exact buffer readbacks. Non-validation timing interval is
`upload_dynamic` only, excluding command acquisition, readback preparation,
queue submission/wait, actual UI draws and game callback. Current-thread CPU
and monotonic wall times. The linker wraps actual SDL upload/transfer calls
and host snapshot reallocations to count real application-visible calls;
this is not a GPU allocator or RSS measurement.

Workloads: fixed actual single neutral UI, same-size alternating actual
`gap/chain` UI, different-sized alternating actual `single/mismatch` UI,
independent fixed shape/alternating real glyph ranges (composite control),
96-frame same-sized dwell, and two-frame different-sized dwell.
[All raw samples](pairs.csv.gz) and [full p50/p95/call-count summary](summary.csv).
The following CPU and wall p50/p95 ranges are extrema of the four separate
three-block summaries (not pooled or cherry-picked pairs), µs:

| Workload | A CPU p50 / p95 | B CPU p50 / p95 | A wall p50 / p95 | B wall p50 / p95 |
|---|---:|---:|---:|---:|
| Fixed | 26.30–28.06 / 30.36–46.32 | 4.24–4.40 / 4.57–4.84 | 26.28–28.07 / 30.94–47.42 | 4.20–4.37 / 4.52–4.79 |
| Same-size churn | 27.37–29.06 / 31.58–45.93 | 27.34–29.09 / 34.14–46.68 | 27.35–29.03 / 31.57–45.91 | 27.33–29.08 / 34.13–46.63 |
| Size churn | 27.23–29.04 / 34.94–58.65 | 27.26–29.06 / 35.78–58.50 | 27.21–29.03 / 34.92–62.91 | 27.25–29.06 / 35.87–58.45 |
| One range stable | 26.77–28.49 / 37.35–56.28 | 14.06–14.46 / 15.67–21.35 | 26.75–28.47 / 36.88–56.16 | 14.03–14.44 / 15.63–21.56 |
| 96-frame dwell | 26.44–28.19 / 31.27–52.85 | 4.46–4.55 / 27.68–34.40 | 26.42–28.18 / 31.24–52.84 | 4.42–4.53 / 27.64–34.74 |
| Two-frame size dwell | 26.77–28.63 / 29.38–58.85 | 26.96–28.54 / 34.13–53.24 | 26.76–28.63 / 29.20–66.29 | 26.94–28.53 / 34.30–53.31 |

Fixed median CPU improves 83–84%, and one-range-stable median 47–49%, with
both p95 measures improving in all four runs. Per 576 retained fixed
samples/arm/run, 1,152 actual upload regions, 576 transfer allocations and
108,870,912 upload bytes become zero. With one range stable, regions
1,152→576, transfer allocations unchanged at 576, bytes 109,105,920→38,085,120.
The 96-frame dwell reduces transfer allocations 576→219 and bytes
109,105,920→41,482,980; p50 and p95 CPU/wall improve in all runs. No retained
snapshot reallocations in these warmed workloads. In the short size-dwell
control there are six snapshot realloc requests totaling 569,052 requested
bytes per run (not live allocation or RSS); no transfers or bytes avoided.

Changing size and same-size churn preserve all previous uploads. Median CPU
and wall differences are under 0.8 µs in every changing control. Their p95s
are mixed; no persistent meaningful wall-tail or CPU regression established.
For example, the two-frame size-dwell wall p95 changes 29.20→34.30,
60.06→53.31, 66.29→39.88, and 39.44→38.22 µs in the four matched runs. The
prior rejected thumbnail-cycle experiment showed persistent isolated wall
tails; these controls do not show that behavior. This is a localized host
upload CPU, allocation-call and byte-transfer gain, not FPS, callback or
physical GPU/presentation latency.

## Reproduce

Generate the actual neutral inputs from the prior seam-capture diagnostic or
use another trusted matching four-record neutral UI set with same-size/different
bytes in the middle. Build current Vulkan shaders (or use the exact unchanged
shader header from the matching build), SDL3/FreeType/libpng/zlib dependencies:

```sh
cc -std=gnu11 -O3 benchmarks/spaceplane/hotpaths/ui_residency_test.c \
  -o target/ui-residency-test
./target/ui-residency-test
cc -std=gnu11 -O3 -ffunction-sections -fdata-sections \
  -Wl,--gc-sections -Wl,--wrap=realloc \
  -Wl,--wrap=SDL_CreateGPUTransferBuffer -Wl,--wrap=SDL_UploadToGPUBuffer \
  -I"$SHADER_DIR" -I"$DEPS/include" -I"$DEPS/include/freetype2" \
  -I"$DEPS/include/libpng16" \
  benchmarks/spaceplane/hotpaths/ui_residency_driver.c \
  -L"$DEPS_LIB" -lSDL3 -lfreetype -lpng16 -lz -lm \
  -o target/ui-residency-driver
export SDL_VIDEODRIVER=offscreen SDL_AUDIODRIVER=dummy LP_NUM_THREADS=1
F=(target/art-seam/native/{single-off,gap-off,chain-off,mismatch-off}.kfr)
ASTRAL_EXPLORERS_VULKAN_DEBUG=1 taskset -c 6 target/ui-residency-driver 4 3 "${F[@]}"
for msaa in 1 4; do
  ASTRAL_EXPLORERS_VULKAN_DEBUG=1 ASTRAL_EXPLORERS_VULKAN_MSAA=$msaa \
    taskset -c 6 target/ui-residency-driver ui - "${F[@]}"
done
for run in 1-1 3-1 3-2 1-2; do
  taskset -c 6 target/ui-residency-driver 192 "${run%-*}" "${F[@]}" > "pairs-$run.csv"
done
```
