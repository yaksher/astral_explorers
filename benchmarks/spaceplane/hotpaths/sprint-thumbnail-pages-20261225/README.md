# Sparse native thumbnail texture revisions

Exact incremental base `846ca463c8d9a267c5657685b16ec716400c2496`
(the prior native PNG capture optimization).
This is native Vulkan visual texture preparation only. No Rust
editor, thumbnail generator, packet ABI, KFR, shader, vehicle,
terrain or simulation changes.

## Actual changing-page workload

Using the exact release CLI and ordinary stock bay, captures
`--capture OUT.png bay --hover-preview 85 151 AGE` at ages
0, 0.15 and 0.35 seconds produced 26 visible 128² RGBA thumbnail
pages, **1,703,936 bytes** per completed frame.
All three [actual KFR/PNG and payload digests](fixture-digests.csv)
pairwise differ at exactly one image page, index 0. This is the
actual preview data from the normal producer, not fabricated
texture bytes or a change to preview content.
The old Vulkan backend recreates the whole 26-layer array,
uploads every base level and generates the complete mip chains
on each changed thumbnail revision.

## Exact sparse update and bounded lifetime

The original array remains an immutable anchor for sufficiently
small changing arrays. The first visible array or a changed page
count uses the original full upload without allocating/copying
an anchor. A second same-count revision arms an exact CPU snapshot
of the full array. On subsequent revisions, exact byte comparisons
against that anchor identify pages which differ. Keep at most
four one-layer **array** texture overrides. Each differing page
is uploaded to its own fresh texture and the *same* SDL mipmap
generation function runs. If an override's bytes have not changed,
retain that immutable texture; a page returning to anchor bytes
needs no override.

A thumbnail draw keeps the same pipeline, UV, sampler, location,
size and order. Only the local native texture binding and local
uniform page index change for an override (its sole layer is 0).
All other draws bind the original array with the original layer.
The producer's packet, frame record, texture format, color bytes,
shader and sampling operation are unchanged.

At most 32 anchor pages (2 MiB optional CPU pixel snapshot),
four override pixel copies (256 KiB), four one-layer textures
(349,520 raw texel bytes over all their mip levels, not a driver
allocation/RSS estimate). This is additional to the already
existing original texture array. No per-frame unbounded cache.
Changing page count, an anchor with more than four differing
pages, oversized array, allocation/texture preparation failure
or explicit force-full control returns to the ordinary full
upload; dense/failure fallback drops the anchor and a subsequent
same-count update can arm again. Hiding all thumbnails clears the
extra cache; an invalidated base revision is rebuilt when shown
again. Normal cleanup releases the cache. SDL retains released
textures for already queued users. No in-place write to a
potentially bound image, no assumed frame completion, and no
quality fallback.

`ASTRAL_EXPLORERS_FORCE_FULL_THUMBNAILS=1` is a native diagnostic
control retaining the original full-array visual path.
Albedo texture behavior is unchanged.

## Actual driver timing and uncertainty

The [native C driver](../thumbnail_pages_driver.c) includes the
real host update functions, uses two independent destination sets
on the same actual Vulkan device, and alternates the two actual
non-anchor preview phases in AB/BA order after establishing the
anchor with two genuine same-count revisions. It checks **every
actual GPU mip/layer byte** against the full-array control and
base-level bytes against the input stock page at every pair,
including warmups. No return-to-anchor or no-upload fast case is
counted as a moving-page timing win. GNU linker wrappers record
the actual SDL update calls without replacing them.

Every timed sparse sample uploads **26 regions / 1,703,936 bytes
→ one region / 65,536 bytes**, and creates 26 → one texture
array layers; both call SDL mipmap generation once on the
respective array. This is a 96.15% base-upload byte reduction.
All eight mip levels of every page are read back and compared.
No claim is made about physical GPU mip execution time.

Final lazy-armed candidate: three blocks, six warmup pairs and
24 retained pairs/block per depth (0 strict serial, 1 and 3 queued
pairs). 216 retained A/B sparse pairs and 54 cold pairs, all
complete mip bytes exact. Linux SDL Vulkan, Mesa 25.0.7 llvmpipe /
LLVM 19.1.7, one software worker, pinned logical CPU6.
Nearest-rank p50/p95 **thumbnail update call** CPU and wall µs
(excludes readback preparation/download, wait, actual rendering):

| Mode | A CPU | B CPU | A wall | B wall |
|---|---:|---:|---:|---:|
| Strict serial, retire each variant before next | 960.06/1412.07 | 279.55/622.05 | 974.00/1459.48 | 288.31/652.75 |
| One queued A/B pair | 1067.81/1848.67 | 294.01/536.96 | 1068.53/2279.60 | 417.69/5391.88 |
| Three queued pairs | 1069.46/1996.54 | 275.56/643.01 | 3139.74/8640.43 | 319.24/7025.74 |
| Cold full-array serial control | 801.05/973.85 | 806.37/1096.82 | 810.56/975.80 | 823.36/1117.67 |

[Serial](lazy-0.csv), [depth one](lazy-1.csv),
[depth three](lazy-3.csv), [cold](lazy-cold.csv) raw.
Sparse median CPU improves in every block (71–74% pooled);
strict serial wall and three-pair wall p50/p95 also improve.
Queued depth-one wall tail remains worse on this software-driver
A/B shared CPU/queue workload; wall latency is not claimed as a
universal gain. The serial control avoids cross-variant pending
GPU work and verifies the localized host cost. Cold median is
essentially unchanged (+5 µs, block medians mixed); tails vary.
No full interactive FPS or physical GPU timing claim.

An initial eager snapshot trial had strong sparse update results
([queued 1](eager-queued-1.csv), [queued 3](eager-queued-3.csv),
[confirmation](eager-confirm-3.csv), [serial](eager-serial.csv))
but its [cold control](eager-cold.csv) found consistent first-full
median overhead, 821.79 → 986.41 µs. That eager policy is
rejected: only a second same-count revision now pays the
one-time snapshot setup. Cold/static views and count changes
do not intentionally pay this additional copy. Initial eager
samples are not included in final statistics.

## Native correctness and reproduction

The final [Vulkan validation driver](validation-final.txt) verified
queued full mip readbacks plus 15 resource/fallback controls,
including 4/3/5 dirty pages (bounded overrides, retirement, full
fallback), same and returning page data, count/large-array changes,
and injected host/texture allocation failures. It compares actual
source bytes as well as all generated mip bytes. The synthetic
dirty/count/oversize controls alter only opaque texture data for
lifetime coverage, not a representative game workload.

The native driver's [full renderer 1× check](full-render-1x.txt)
uses the exact recorded packets from the actual stock CLI
captures and the production `render()` function, full-array and
sparse paths. Fourteen actual phase frame readbacks (including
cold, arm, sparse changes and returns) matched the original CLI
PNG-decoded BGRA pixels. A synthetic hidden-thumbnail frame and
the same-revision visible return match, with cache invalidation.
Validation was enabled and clean. The KFR record has no live
thumbnail revision; the test assigns successive revisions to
actual changed stock data, preserving all actual pixel/geometry
metadata.

Build the direct driver from the checkout with SDL3, libpng,
Vulkan, and the generated release shader header:

```sh
cc -std=gnu11 -O3 -ffunction-sections -fdata-sections \
  -Wl,--gc-sections -Wl,--wrap=malloc \
  -Wl,--wrap=SDL_CreateGPUTexture -Wl,--wrap=SDL_UploadToGPUTexture \
  -Wl,--wrap=SDL_GenerateMipmapsForGPUTexture \
  -I"$SHADER_DIR" -I"$DEPS/include" -I"$DEPS/include/freetype2" \
  -I"$DEPS/include/libpng16" \
  benchmarks/spaceplane/hotpaths/thumbnail_pages_driver.c \
  -L"$DEPS_LIB" -lSDL3 -lfreetype -lpng16 -lz -lm \
  -o target/thumbnail-pages-driver
```

Obtain the actual input KFR and PNG for each age from the release
CLI, with `ASTRAL_EXPLORERS_RECORD_FRAME` and 1× MSAA. Then run
the actual available Vulkan ICD, `SDL_VIDEODRIVER=offscreen`,
`LP_NUM_THREADS=1`, pinned CPU6:

```sh
ASTRAL_EXPLORERS_VULKAN_DEBUG=1 taskset -c 6 target/thumbnail-pages-driver \
  full age-0.kfr age-0.15.kfr age-0.35.kfr age-0.png age-0.15.png age-0.35.png
ASTRAL_EXPLORERS_VULKAN_DEBUG=1 taskset -c 6 target/thumbnail-pages-driver \
  1 3 age-0.kfr age-0.15.kfr age-0.35.kfr
for depth in 0 1 3; do
  taskset -c 6 target/thumbnail-pages-driver \
    24 "$depth" age-0.kfr age-0.15.kfr age-0.35.kfr > "lazy-$depth.csv"
done
taskset -c 6 target/thumbnail-pages-driver \
  18 cold age-0.kfr age-0.15.kfr age-0.35.kfr > lazy-cold.csv
```

Set `ASTRAL_EXPLORERS_VULKAN_MSAA` to the same requested sample
count as the input PNGs. Use only trusted verified stock KFRs
from the actual capture command; the direct test parser checks
KFR structure/CRC and relevant ranges, not a replacement for
the production Rust decoder.

## Actual release entry point

Both ordinary release binaries were built with
`cargo build --release --frozen --features civilian-profile --bin astral-explorers`.
Exact base binary SHA-256
`e53c628196e6f67af68c97c351d1c2668c24e34d58a2eee81d3eabc0872fbba4`;
final candidate
`9cff95876b78183a7899f81ad9b9f94abf10f60ec880e8f6da0e3669f4fa01d7`.
The candidate [release build](build.log) completed in 2m05s.

Actual candidate `--capture` at 1× all three stock phases and
4× age .15 matched the original [entire KFR and PNG bytes](actual-captures.csv).
The 4× original KFRs for all three phases also matched the
1× KFRs, as expected for identical packets.
The full changing renderer driver independently passed
[at 4×](full-render-4x.txt) all 14 stock phase readbacks and
the synthetic visibility gap, in addition to the same 1×
check. This explicitly exercises the actual changed native
texture bindings and local page index, not merely a first
fresh-process static capture.

Actual candidate `--replay-frame` at 1× verified
[three identical raw frames](replay.log) and an exact matching
PNG for age .15. The independent requested 1×/4×
[Vulkan depth/HUD/orientation fixture](fixture.log), three
[offscreen SDL window submissions](window.log), and
`cargo fmt --check` passed with no validation errors or
assertion failure in final runs. No monolithic Rust suite,
Windows/MSVC, Metal, physical GPU or display qualification
claimed. Interactive wall/FPS improvements remain unmeasured.
