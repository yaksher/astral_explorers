# Saving concentrated terrain damage

The [opt-in benchmark](../../src/terrain/edit_benchmark.rs) measures the exact terrain journal against an estimate of uncompressed dirty tiles. Run it from the repository root.

```sh
RUSTC_WRAPPER= CARGO_INCREMENTAL=0 cargo test --release --frozen --no-default-features --lib terrain::edits::edit_benchmark -- --ignored --nocapture
```

Each crater has a 12 m rim radius and an 18 m footprint. The apron case keeps striking a 32 m square on a 2 m grid. The cluster and sparse cases expand at 8 m and 256 m spacing. Timings are a single local Apple Silicon release build, including reconstruction of the spatial index on decode. Each query is a full-resolution surface sample averaged over 4,096 visits to occupied sites and nearby ground.

| Layout | Impacts | TER bytes | Tiles | Tile MiB | Decode ms | Query µs |
|---|---:|---:|---:|---:|---:|---:|
| Apron | 128 | 5,384 | 24 | 0.19 | 0.017 | 0.76 |
| Apron | 1,024 | 43,016 | 30 | 0.23 | 0.070 | 3.98 |
| Apron | 8,192 | 344,072 | 30 | 0.23 | 0.569 | 28.75 |
| Cluster | 1,024 | 43,016 | 360 | 2.81 | 0.100 | 0.45 |
| Cluster | 8,192 | 344,072 | 2,353 | 18.38 | 0.705 | 0.50 |
| Sparse | 1,024 | 43,016 | 12,288 | 96.00 | 0.577 | 0.24 |
| Sparse | 8,192 | 344,072 | 98,304 | 768.00 | 2.670 | 0.25 |

Each modeled tile is a 16 m square with 32 × 32 samples of height change and scar intensity at 0.5 m pitch, two f32 channels. This estimate counts distinct touched tiles in a local tangent plane. It excludes tile keys, borders, compression, mip levels and any extra layers for overlapping troughs. Tile timings and fidelity are unmeasured. The TER measurements are actual serialized bytes, with no outer save container.

## Decision

Keep the exact journal and merge compatible slide segments. At this resolution the apron tile payload is 245,760 bytes. It wins at 5,852 crater records in the same footprint. Even the sparser cluster at 8,192 impacts still uses over 50 times as much tile space as TER. A universal switch would also change narrow grooves, small spike craters and their contact normals. Doubling tile resolution in both directions quadruples storage.

The first bottleneck in a repeatedly hit area is evaluating overlapping edits. Next prototype a derived tile cache per dense region, retaining small and recent features analytically. Count references per region, compare total tile bytes with the records that could actually retire, and avoid double-counting features crossing a boundary. Any persistent switch needs identical shared edge samples, deterministic reload and snapshot branching, unclamped accumulated depths, separate trough beds and banks, scar maxima, conservative slope bounds and tests of sub-metre contacts, coastlines and coarse meshes. A cache alone does not remove the 16,384-record limit.
