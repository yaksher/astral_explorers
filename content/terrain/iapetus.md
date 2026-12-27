# Iapetus from Cassini stereo

[Height field and support mask](iapetus-stereo.npz) · [Camera table](../../tools/terrain/iapetus_cameras.json) · [Stereo matcher](../../tools/terrain/stereo.py) · [Checks](../../tools/terrain/test_iapetus.py)

We reconstructed part of the leading hemisphere from 13 pictures taken
by Cassini's narrow-angle camera on 31 December 2004. The result covers
**12.27% of the surface**, including much of Falsaron, part of Turgis
and a section of the equatorial ridge. It is a game estimate. The
[published study by Giese et al.](https://doi.org/10.1016/j.icarus.2007.06.005)
identified useful images in Table 1 and example pairs in Fig. 3. It used
a different control network and reference figure. Its accuracy estimates
do not apply to this reconstruction.

## Rebuild

Use Python 3.13, NumPy 2.4.2, SciPy 1.17.0 and curl from the repository root.

```sh
python3.13 -B tools/terrain/register_iapetus.py --fetch
python3.13 -B tools/terrain/iapetus.py --out target/terrain-stereo/rebuilt.npz
cmp target/terrain-stereo/rebuilt.npz content/terrain/iapetus-stereo.npz
python3.13 -B tools/terrain/test_iapetus.py
```

[Registration](../../tools/terrain/register_iapetus.py) checks the fitted
pixel shifts against the table. [Reconstruction](../../tools/terrain/iapetus.py)
uses the table directly, so it can also run on its own with `--fetch`.
Both scripts check SHA-256 on every input. Omit `--fetch` to work offline
with the 52 MiB cache in `target/terrain-stereo`. Use `--cache PATH` to
move it. Tiny differences in floating-point or compression libraries can
affect file comparisons across systems.

The NumPy archive contains two arrays of shape 512 × 1,024. Rows run
north to south and columns eastward from 180° W with a half-cell inset
at each edge. Coordinates are planetocentric. `heights_m` holds signed
16-bit radial offsets from the [PCK11](https://naif.jpl.nasa.gov/pub/naif/generic_kernels/pck/pck00011.tpc)
ellipsoid with semiaxes 745.7, 745.7 and 712.1 km. `support` holds the
number of agreeing viewing baselines, 2 or 3. **Zero support means no
estimate** even though the height slot contains zero. The file excludes
all photo fill, procedural detail and survey-edge interpolation. Grid
spacing at the equator is about 4.5 km. The matching window is wider.

## Inputs and camera convention

Credit the Cassini Imaging Team, NASA/JPL-Caltech and the Space Science
Institute. The [PDS Ring-Moon Systems Node](https://pds-rings.seti.org/)
distributes the calibrated
[first frame](https://pds-rings.seti.org/holdings/calibrated/COISS_2xxx/COISS_2008/data/1482676284_1483152379/N1483151512_1_CALIB.LBL)
and [remaining frames](https://pds-rings.seti.org/holdings/calibrated/COISS_2xxx/COISS_2008/data/1483152391_1483224331/)
in COISS_2008. Use files named `N<number>_1_CALIB.IMG` for the numbers in
the table, with adjacent `.LBL` files for metadata.

All 13 labels indicate full 1,024 × 1,024 ISSNA frames, filters CL1 and
CL2, CISSCAL 4.0beta stage 10, I/F, and no missing lines. The exposures
last 180–1,200 ms. Each VICAR file has a 4,096-byte label and one
4,096-byte binary header record before the little-endian float32 samples.
Use the embedded layout, including `NLB=1`, to avoid shifting the image
by one row.

The table freezes the acquisition geometry from
[JPL WebGeocalc](https://naif.jpl.nasa.gov/naif/webgeocalc.html).
To revisit it, select the Cassini Huygens kernel set (ID 5 at extraction).
Query each label's UTC `IMAGE_MID_TIME`, converted from day of year to
calendar date. Updating kernels can change the results.

- Request the rectangular state of IAPETUS relative to CASSINI in
  IAU_IAPETUS with LT+S. Negate X, Y, Z for the approximate camera
  center in kilometres.
- Request the frame transformation from CASSINI_ISS_NAC to IAU_IAPETUS
  with LT, time at FRAME1, matrix in one row and no angular velocity.
  Store the rows of the camera-to-body rotation in order.
- The [ISS instrument kernel](https://naif.jpl.nasa.gov/pub/naif/pds/data/co-s_j_e_v-spice-6-v1.0/cosp_1000/data/ik/cas_iss_v10.ti)
  gives a 2,003.44 mm focal length and 12 μm pixel pitch. For camera
  coordinates X, Y, Z, start at zero-based (511.5, 511.5), add the fitted
  shifts in pixels and subtract (X/Z, Y/Z) times the focal length in pixels.

## How heights were accepted

1. Reproject the three observation groups near 02, 08 and 14 UTC onto
   the reference ellipsoid. Fit per-frame pointing offsets on sparse
   19 × 19 patches at 0.145° and then 0.11° spacing. Require unambiguous
   correlation peaks. Minimize the distance between matched rays with
   soft constraints on heights and pointing. For three-view tracks, also
   check how far the point triangulated from the earliest and latest
   views misses the middle ray.
2. Reserve every fifth distinct source patch at each stage, grouping
   all matches to that patch together. The fine fit used 9,937 pairs
   and reserved 2,465. For 750 reserved third-view checks the median
   mismatch fell from 271 m to 103 m. These overlapping patches can
   share terrain and systematic errors. They test internal registration.
3. Search 37 overlapping pairs across the three observation groups.
   Compress brightness contrast and mask unusable pixels. At each of
   4 × 4 subcells per output post, [match local contrast](photos.md#overlapping-viewpoints)
   in 7 × 7 windows at trial radial offsets spanning −17 to +19 km.
   Scale the step by the convergence angle. Require at least eight
   accepted subcells, median correlation above 0.874 and median absolute
   deviation below 800 m.
4. Within each time combination take the best pair by correlation,
   coverage and scatter. Require at least two combinations to agree
   within 1.5 km. Take the median of participating heights. Drop cells
   with fewer than four supported posts in a 3 × 3 neighborhood and
   deviations of 2 km or more from the local median.

Of 55,118 accepted cells, 49,124 have three-way support. Before the
agreement cut, absolute differences between overlapping baselines had
medians of 148–303 m and 95th percentiles of 505–951 m. Shared exposures,
unknown camera distortion, imperfect light-time geometry, albedo
boundaries and shadows can bias all baselines together. Horizontal offsets
of roughly a degree are possible against the USGS image mosaic. There is
no independent absolute vertical control here.

As a geographical check, convert the USGS planetographic centers of
[Falsaron](https://planetarynames.wr.usgs.gov/Feature/14466) and
[Turgis](https://planetarynames.wr.usgs.gov/Feature/14488) to planetocentric
latitude. In supported sectors their median inner heights (0.22–0.70 crater
radii) are respectively 4.0 and 6.5 km below the median rim bands
(0.85–1.12 radii). Near 91–104° W, the 90th percentile of equatorial
heights within 1.75° of the ridge exceeds the median at 4–8° latitude by
5.9 km. These checks can catch reversed heights and longitude errors.

## Game terrain

The [outer-moon importer](../../tools/terrain/outer.py) keeps supported
cells fixed and interpolates holes and a ten-cell band along the edges.
It takes 60 passes of four-neighbor Jacobi relaxation with the east-west
weight adjusted for latitude. The outer boundary stays fixed at the
[photographic estimate and western ridge](outer.md#surveyed-elevations).
Larger unsurveyed regions retain that fallback. The game adds the reference
ellipsoid and small-scale weathering at runtime. The full pyramid uses
the same area and polar filters as the other worlds.

To check the interpolation, with the [outer cache](outer.md#rebuild)
available, hide repeating 5 × 5 blocks before filling. On 2,598 hidden
samples the median absolute difference from the withheld heights was
253 m, compared with 2,776 m for the fallback. At the 90th percentile
it was 761 m and 6,251 m respectively. This test describes small gaps
in the observed area. It cannot establish the depth of unseen basins.

```sh
PYTHONPATH=tools/terrain python3.13 -B - <<'PY'
import numpy as np
from outer import ROOT, PHOTOS, iapetus_background, stereo_fill, mosaic, source_path
spec = PHOTOS["iapetus"]
path = source_path(ROOT / "target/terrain-outer", spec.url, spec.sha256, False)
guess = iapetus_background(mosaic(path, spec)[0])
with np.load(ROOT / "content/terrain/iapetus-stereo.npz") as data:
    z, known = data["heights_m"], data["support"] > 0
row, col = np.indices(z.shape)
test = known & (row % 23 < 5) & (col % 23 < 5)
filled, _ = stereo_fill(z, known & ~test, guess, 10)
print(test.sum(), "hidden posts")
for field in (guess, filled):
    print(np.percentile(abs(field[test] - z[test]), [50, 90, 99]).round())
PY
```
