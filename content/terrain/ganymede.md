# Ganymede from JunoCam

We can recover relative heights from repeated views during the 7 June 2021 flyby. A surface feature projects to different places in the two cameras. We find the same feature in the original detector strips, then measure the radius at which those rays come closest. This is an independent reconstruction for the game. The published terrain models in [Ravine et al.](https://pmc.ncbi.nlm.nih.gov/articles/PMC10078141/) and the [updated 3D control network study](https://doi.org/10.1016/j.pss.2024.105981) are useful checks. Their rendered figures do not provide the underlying heights.

## Observations and geometry

Use the [PDS JunoCam archive](https://planetarydata.jpl.nasa.gov/img/data/juno/JNOJNC_0018/DATA/RDR/JUPITER/ORBIT_34/) for the following RDR pairs of `.IMG` and `.LBL` files. Credit NASA/JPL-Caltech/SwRI/MSSS. The [manifest](../../tools/terrain/juno_products.py) pins SHA-256 for all eight files and seven [NAIF Juno kernels](https://naif.jpl.nasa.gov/pub/naif/JUNO/kernels/). The reconstructed trajectory already includes Ganymede. The [Ames Stereo Pipeline example](https://stereopipeline.readthedocs.io/en/stable/examples/junocam.html) identifies the first pair and discusses registration, optical errors and the gaps between strips. Our importer uses NumPy, SciPy and SPICE for all four scans.

| Observation | Start UTC | Exposure (ms) |
|---|---|---:|
| JNCR_2021158_34C00001_V01 | 16:57:20.426 | 6.4 |
| JNCR_2021158_34C00002_V01 | 16:58:21.055 | 3.2 |
| JNCR_2021158_34C00003_V01 | 16:59:21.738 | 3.2 |
| JNCR_2021158_34C00004_V01 | 17:00:22.406 | 3.2 |

Each observation contains 28 frames. Each frame has three 1,648 × 128 strips in blue, green, red order. Read unsigned big-endian 16-bit samples. The camera rotates with Juno. A single perspective projection for a complete observation would displace features by hundreds of kilometres.

[Geometry](../../tools/terrain/junocam.py) follows the [instrument kernel](https://naif.jpl.nasa.gov/pub/naif/JUNO/kernels/ik/juno_junocam_v03.ti) and the [ISIS exposure timing](https://isis.astrogeology.usgs.gov/8.1.0/Object/Programmer/_juno_camera_8cpp_source.html). Each mid-exposure time uses the spacecraft clock, a 61.88 ms offset, a corrected 372 ms frame interval and half the labelled exposure. Use the reconstructed attitude at reception and the IAU_GANYMEDE orientation at light departure. Apply light time and stellar aberration to the apparent direction. All three bands use the same time within a frame and different optical offsets.

The initial sphere has a 2,631.2 km radius. Use the [GALA equilibrium figure](https://link.springer.com/article/10.1007/s11214-025-01149-7) for a smooth prior on local radius. Its semiaxes are 2,633.40, 2,632.04 and 2,631.59 km along the sub-Jupiter, transverse and polar axes. The reference figure helps constrain the cameras. The game uses only relative relief above that figure from this solution.

## Registration

1. [Match patches](../../tools/terrain/juno_match.py) on the tangent plane. Evaluate the detector mapping at the centre, four corners and four edge midpoints of each patch. Use a quadratic approximation between them. Reject blank, ambiguous or incomplete windows. Normalize local intensities so that changes of brightness and contrast have less influence on the peak.
2. [Fit](../../tools/terrain/register_juno.py) smooth corrections to projection and pointing. The objective uses distances between rays and a weaker reference-radius term. Also constrain sunlit edges against the figure. Match colours within each scan to constrain the optics, using the short time between bands only for camera registration. The `soft_l1` loss reduces the effect of mismatches.
3. Fit a second time with smaller patches and the improved camera. Reserve geographic blocks, every fourth limb sample, the area within 3° of [Tros](https://planetarynames.wr.usgs.gov/Feature/6091) and within 10° of the large dome near 0.5° N, 1.5° E. The last two exclusions apply to terrain ties and map registration. They leave both landmarks available for relief checks.
4. Match the green-band surface texture to the same 1 km [Voyager and Galileo mosaic](outer.md) used by the game. Fit a robust cubic surface to the horizontal offsets in local east and north. This final step moves the sites into the mosaic coordinates without modifying their heights.

The [fitted coefficients](../../tools/terrain/juno_calibration.json) describe these four observations only. The following ranges index `camera_px` from zero. Angular terms use equivalent pixels at the nominal focal length. Detector offsets are normalized by 800 pixels and the strip row by its half-height. Slow pointing changes use `(frame − 10) / 8` with frame numbering starting at zero.

| Entries | Correction |
|---|---|
| 0–6 | Common rotation vector, then four pitch offsets for the scan timing |
| 7–11 | Common magnification, two radial terms and relative blue and red magnification |
| 12–16 | Blue and red column and row shifts, common pitch drift per frame |
| 17–28 | Four yaw offsets, four roll offsets and four pitch drifts per frame |
| 29–34 | Lens decentring, shear, quadratic column and vertical scale corrections |
| 35–58 | Four scale offsets and five groups of four drift coefficients for quadratic pitch, linear and quadratic yaw, linear and quadratic roll |
| 59–60 | Changes in horizontal scale and vertical position with row inside a strip |

The final two terms address a pattern that repeats across the detector. This correction takes place before triangulation. `registration_km` contains paired east and north coefficients for powers through total degree three in `(latitude − 22) / 40` and `longitude / 44` in degrees.

## Reproduce the camera fit

Run from the repository root. The offline tests do not require SPICE, the PDS records or an internet connection. Only the source reconstruction loads SpiceyPy. The first command verifies the source products and downloads missing files if allowed. The fit uses the large USGS mosaic in the outer cache.

```sh
python3 -B tools/terrain/register_juno.py --fetch --out target/repeated-juno.json
python3 -B tools/terrain/test_junocam.py
```

The reference build uses Python 3.13, NumPy 2.4.2, SciPy 1.17.0, Pillow 12.1.0 and SpiceyPy 8.4.0 with CSPICE N0067. The solver may give small differences across math libraries. The supplied calibration keeps the normal reconstruction independent of re-fitting.

| Held-out check | Count | Initial median | Corrected median | Corrected 90th percentile |
|---|---:|---:|---:|---:|
| Stereo ray separation | 17,437 | 1,249 m | 167 m | 506 m |
| Illuminated limb, absolute residual | 431 | 13,990 m | 404 m | 1,328 m |
| Horizontal offset from the older mosaic | 2,110 | 23,116 m | 837 m | 2,036 m |

These residuals measure geometric consistency. They do not establish absolute vertical accuracy. The older mosaic itself has registration and lighting errors. Closely spaced patches, repeated views and colour bands can share systematics.

## Recover relative relief

Run the [stereo reconstruction](../../tools/terrain/ganymede.py) with the supplied calibration. It needs the four observations and SPICE kernels only. Omit `--fetch` if they are in `target/terrain-juno`.

```sh
python3 -B tools/terrain/ganymede.py --fetch --out target/ganymede-stereo.npz
cmp target/ganymede-stereo.npz content/terrain/ganymede-stereo.npz
python3 -B tools/terrain/test_ganymede.py
```

Start with a 3 × 3 lattice per candidate atlas cell. In each scan pair, match like colours and triangulate with the corrected optical model. Require a correlation above 0.795, a sine of the convergence angle above 0.22 and a ray separation below 0.18 times the root sum of squared range-to-focal-length ratios. Discard heights beyond ±4.5 km above the equilibrium figure. Remove a robust quadratic trend in detector column and scan position per pair and filter, omitting the reserved areas. This reduces long-wave calibration drift and can also attenuate broad real structures. Heights here are **local relative elevations**.

Accept a site in a pair only with two or three bands spanning at most 500 m. When several pairs cover a site, retain only estimates within 600 m of at least one other pair. Weight by inverse squared geometric sensitivity, computed as the above combined pixel scale divided by the sine of convergence. The last two scans have an especially weak baseline. Reserve their result for comparison. The table uses the original scan numbers and all shared sites before cross-pair rejection. A common scan or adjacent overlapping patches can share errors.

| Pairs | Common sites | Median absolute difference | 90th percentile |
|---|---:|---:|---:|
| 1+2 and 1+3 | 2,837 | 93 m | 263 m |
| 1+2 and 2+3 | 3,435 | 221 m | 580 m |
| 1+3 and 2+3 | 2,308 | 159 m | 417 m |
| 2+3 and 2+4 | 11,375 | 171 m | 466 m |
| 2+3 and 3+4 | 7,856 | 349 m | 863 m |
| 2+4 and 3+4 | 8,269 | 260 m | 621 m |

Bin the registered ray midpoints in the 1,024 × 512 grid. Each accepted cell needs four sites, median absolute deviation at most 350 m, four populated cells in a 3 × 3 window including itself and a deviation from the neighbourhood median under 950 m. [The result](ganymede-stereo.npz) stores signed metre medians in `heights_m` and the number of contributing sites in `support`. Support zero means missing. Of 154,720 combined sites, 144,133 contributed to **18,792 cells covering 4.786% of the surface** before overlap with older terrain maps.

### Checks on landforms

The [offline tests](../../tools/terrain/test_ganymede.py) evaluate two features withheld from registration and trend fitting. At Tros, median relative heights measured in annuli 40–55 km and 18–30 km from the centre are +480.5 and −484 m. The single cell within 12 km is −1,286 m. The resulting 965 m rim-to-floor depth and additional 802 m pit depth are close to the roughly 1 km and 750 m in [Ravine et al., section 4.2](https://pmc.ncbi.nlm.nih.gov/articles/PMC10078141/). At 16 km per equatorial cell, the pit profile is poorly resolved.

The dome has a median elevation of 2,544 m within 150 km of its centre, compared with 83.5 m at 350–500 km. Its inner 75 km reach 2,993 m at the 90th percentile. The same paper reports a roughly 3 km high dome. These checks establish plausibility at two locations with the same input imagery. In the 146 overlapping cells where [existing local models](outer.md) supply over 80% of the blend, the median absolute difference is 328 m. The median signed offset is +315 m and the correlation is only 0.30. Retain the published models wherever present.

## In the game

The [outer-moon importer](../../tools/terrain/outer.py) puts these relative heights in the same grid that flight, surface contact and the renderer use. We keep every older local terrain model at its original datum. If their combined weight is `w`, a JunoCam match replaces only the `1 − w` share. At 190 matched cells an existing model has some weight. The two sources contribute 4.431% and 4.744% of the globe respectively after blending and rounding. The [source weights](provenance.md) keep them separate.

In holes and along the edges, 60 Jacobi passes interpolate up to six grid steps from the nearest supported cell. The east-west term accounts for the shorter step at high latitudes. Farther away the photo estimate and any procedural fill still apply. Interpolation contributes 2.155% of the grid by area. The filter that maintains physical cell width toward the poles also blends adjoining columns at survey edges. The packed Tros rim, floor and pit are +479, −478 and −1,271 m using the same annuli as above. All heights are relative to the adopted surface. The reconstruction cannot determine the moon’s absolute figure.

### Checking the fill

With the [outer cache](outer.md#rebuild) available, withhold one block in seven outside the older surveys. Median absolute difference from 2,555 withheld cells in 5 × 5 blocks fell from 239 m with the image estimate to 87 m with interpolation. At the 90th percentile the difference fell from 595 m to 271 m. Using 9 × 9 blocks gave 232 m to 101 m at the median and 542 m to 307 m at the 90th percentile over 2,579 cells. These results test gaps inside the footprint. They do not measure errors beyond its perimeter.

```sh
PYTHONPATH=tools/terrain python3.13 -B - <<'PY'
import numpy as np
from outer import ROOT, PHOTOS, mosaic, regional_weights, source_path, stereo_fill
cache = ROOT / "target/terrain-outer"
spec = PHOTOS["ganymede"]
photo, _ = mosaic(source_path(cache, spec.url, spec.sha256, False), spec)
local = regional_weights("ganymede", cache, False)
with np.load(ROOT / "content/terrain/ganymede-stereo.npz") as data:
    z, known = data["heights_m"], data["support"] > 0
row, col = np.indices(z.shape)
for size in (5, 9):
    test = known & ((col//size + 3*(row//size)) % 7 == 0) & (local == 0)
    filled, _ = stereo_fill(z, known & ~test, photo, 6)
    for field in (photo, filled):
        print(size, test.sum(), np.percentile(abs(field[test] - z[test]), [50, 90, 99]).round(1))
PY
```
