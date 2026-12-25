# Static map star background basis qualification

At exact `7fc60da58b79fd9738d5936f333e719ac1de7570`, inspected the current
production `chartSky` background ray expression `chartBasis(s)*normalize(...)`.
The HLSL translator explicitly rewrites some matrix/vector products; this one
was suspected of not preserving the Metal column convention. The actual Vulkan
computation disproves the suspected bug, so no production shader or translator
change is warranted. No other scenery, physical, flight or simulation path
was tested or modified.

The [test entry](chart_probe.metal), compiled by the actual production
converter via `compile_probe.py`, samples 256 camera rays in each of four
proper orthonormal chart bases (identity, axis permutation, planar rotation,
and a full non-axis-aligned rotation). It compares the original expression
against a literal independent column combination of the three basis vectors.
The alternate test entry replaces the matrix expression with local
`basis*ray`, which invokes the existing HLSL `mul` translation; no production
code is altered. Both shaders use the identical 256×8 RGBA32F output and
SDL Vulkan neutral compute readback driver in `benchmarks/sky/ring_probe.c`.

Run in a disposable directory containing the probe sources:

```sh
python3 -B compile_probe.py PATH_TO_REPO baseline
python3 -B compile_probe.py PATH_TO_REPO candidate
cc -O2 -Wall -Wextra -Werror -std=c11 -I "$ASTRAL_DEPS_ROOT/include" \
    PATH_TO_REPO/benchmarks/sky/ring_probe.c -L "$ASTRAL_DEPS_LIBDIR" \
    -Wl,-rpath,"$ASTRAL_DEPS_LIBDIR" -lSDL3 -o chart-probe
# Select the available Vulkan ICD/layer and SDL offscreen backend as in the
# preceding neutral shader qualification.
./chart-probe baseline.spv baseline.f32
./chart-probe candidate.spv candidate.f32
python3 verify_chart.py baseline.f32 candidate.f32
```

Linux SDL offscreen, software CPU llvmpipe (Mesa 25.0.7, LLVM19.1.7),
pinned ICD and validation enabled. Each shader gave 32 identical 32,768-byte
readbacks. Both agree with the literal reference in all 1,024 vectors: max
absolute per-channel error by basis 0, 0, 0, 5.96046448e-8 respectively;
no vector exceeds 1e-6. The entire baseline/alternate readback bytes are
identical, SHA-256 `e06906445c923f97cfd696c8e59e0ab1e0c30be25160db8a8cad254c84870580`.
[Raw hash/verification receipt](receipt.log). The alternate was not adopted;
no timing or hardware/GPU portability claim. Raw shader and readback files
retained separately.
