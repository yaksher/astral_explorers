# Combined editor performance verification

Exact production and test source tip
`87b1dcc16874183f1f6f7cc56cb9294cb26d8d44`, containing generic
catalogue chrome reuse, saved filename scan/fold and prefix lookup,
cold decorative preview split-page processing, and accepted-query
metadata indexing. No production source was edited during this run.

Linux desktop build, Rust 1.95, optimized release with thin LTO
disabled and 16 codegen units, shared dependency target. Build
completed in 49.41 s. The actual test executable was preserved
locally with SHA-256
`de8826dfb3c5a85c392688f3990c2bf3794f0c9de3aafd3903638977f0444a1d`.
The [build log](build.txt) and [test log](tests.txt) record the
observed results.

## Reproduce

```sh
export CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
cargo test --frozen --release --bin astral-explorers --no-run
python3 benchmarks/editor-filter/fixture.py /tmp/query-256 --parts 256
python3 benchmarks/editor-filter/fixture.py /tmp/query-2048 --parts 2048
# Set B to the desktop test executable printed by Cargo.
unset ASTRAL_KSP_PARTS
taskset -c 3 "$B" 'editor::catalogue::' --nocapture
for n in 256 2048; do
  ASTRAL_KSP_PARTS=/tmp/query-$n/parts.toml taskset -c 3 "$B" 'editor::catalogue::search_index_tests' --nocapture
done
for test in \
  split_visual_pages_preserve_channel_averaging_and_retention_budget \
  sidecar_preview_owns_distinct_geometry_and_missing_art_keeps_stock_pixels \
  sidecar_static_and_hover_use_the_independent_thumbnail_stream \
  unchanged_art_reuses_pages_even_when_moved_and_scrolling_replaces_them \
  preview_cache_retires_unseen_parts_and_reuses_default_pages \
  revisiting_a_visible_tile_reuses_pixels_and_retiring_it_discards_history \
  editor::designs::prefix_tests editor::designs::tests \
  cached_and_small_name_orders_match_exact_spelling_reference \
  owned_filename_scan_preserves_exact_large_directory_listing
do
  taskset -c 3 "$B" "$test" --nocapture
done
```

The sparse checkout included seven neutral cabin sidecar assets
and DockingRing's actual AEM and RGBA page; unrelated art was
not needed. The independent callback oracles ran against the
156-entry stock catalogue and synthetic 412/2,204-entry snapshots.

| Group | Passed | Ignored diagnostics |
|---|---:|---:|
| Catalogue (stock, including exact chrome/search callbacks) | 16 | 4 |
| Search index oracle, 412 entries | 2 | 1 |
| Search index oracle, 2,204 entries | 2 | 1 |
| Split-page / neutral sidecar / thumbnail exact controls | 6 | 0 |
| Saved prefix | 3 | 0 |
| Saved browser | 10 | 0 |
| Filename ordering / directory listing | 2 | 0 |
| Total invocations | 41 | 6 |

All passed, zero failures. 37 distinct tests, four repeated at
the two expanded catalogue sizes. Formatting and diff checks
passed. This is combined desktop CPU callback / filesystem
regression verification, not a new timing comparison, full
simulation run, native Vulkan screenshot/readback, physical GPU,
or macOS/Windows qualification.
