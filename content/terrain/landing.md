# The guided Lune approach

Two 1,024 × 1,024 lunar terrain grids surround the approach near 0.003775° S, 98.214589° W. Coordinates refer to the game’s rotating lunar surface. Both grids store signed heights in metres above a 1,737,400 m sphere. Grid spacing describes the sampling interval, which can be finer than the landforms resolved by the sensors.

| Tile | Width | Spacing | Center longitude, latitude | Stored range | Quantization |
|---|---:|---:|---|---:|---:|
| [Region](lunar-region.tile) | 60.65 km | 59.2253 m | 98.25° W, 0° | −444.5 to 4,652.5 m | 0.25 m |
| [Descent](lunar-descent.tile) | 19.45 km | 18.9938 m | 98.208994° W, 0.003629° S | 298.0625 to 1,330 m | 0.0625 m |

## Sources and processing

- **Region** uses [NASA's SLDEM2015](https://pgda.gsfc.nasa.gov/products/54), the joint LOLA and SELENE Terrain Camera model of [Barker et al. (2016)](https://doi.org/10.1016/j.icarus.2015.07.039). The [northern](https://imbrium.mit.edu/DATA/SLDEM2015/TILES/FLOAT_IMG/SLDEM2015_512_00N_30N_225_270_FLOAT.LBL) and [southern](https://imbrium.mit.edu/DATA/SLDEM2015/TILES/FLOAT_IMG/SLDEM2015_512_30S_00S_225_270_FLOAT.LBL) labels specify 23,040 × 15,360 little-endian float32 heights in kilometres, 512 samples per degree in the mean Earth/polar axis frame. Fetch only the 512 rows nearest the equator in each file. Join columns 18,304 through 19,327 (zero-based), covering 260.75° to 262.75° east and ±1° latitude. Reject the three posts that differ from their 3 × 3 median by more than one horizontal grid step. The largest spike exceeds 300 m.
- **Descent** uses [Laura (2026), USGS data release](https://doi.org/10.5066/P16KFCUX), [Kaguya Terrain Camera stereo DTMs v2](https://stac.astrogeology.usgs.gov/docs/data/moon/kaguyatc_dtms/) (CC0 1.0). We acknowledge JAXA's Data ARchives and Transmission System (DARTS) for the SELENE imagery. Read the equidistant cylindrical georeference in [strip 05791](https://stac.astrogeology.usgs.gov/api/collections/kaguya_terrain_camera_usgs_dtms_v2_equi/items/TC1W2B0_01_05791S002E2617__TC2W2B0_01_05791N001E2617). Take rows 460 through 1,483 and columns 208 through 1,231. The offset east keeps a western coverage gap outside the window. Reject missing heights, invalid ray intersections and [stereo ray separations](https://stereopipeline.readthedocs.io/en/latest/tools/point2dem.html) above 5 m. The median accepted separation is 0.786 m. It measures agreement between rays and cannot determine absolute height accuracy.

Fill only the rejected posts (three in the region and 31 in descent) by iterating the four-neighbor average until the maximum change falls below 10⁻⁹ m. Abort if a gap touches an edge or extends more than three posts from valid samples. All other values remain fixed. Neither window wraps at its boundaries.

## Reproduce and compare

Use the [offline test dependencies](README.md#offline-verification) and curl. The first command below fetches about 123 MB, including two additional overlapping Kaguya strips for comparison. The [importer](../../tools/terrain/lunar.py) pins SHA-256 hashes for all six inputs, including the exact byte ranges from the two SLDEM files. Omit `--fetch` to use the cache. Omit `--compare` to skip the two check strips.

```sh
python3 -B tools/terrain/lunar.py --fetch --compare
cmp content/terrain/lunar-region.tile target/terrain-local/tiles/lunar-region.tile
cmp content/terrain/lunar-descent.tile target/terrain-local/tiles/lunar-descent.tile
```

Sample each comparison grid bilinearly at the centers of the 05791 posts. Omit footprints with unavailable neighbors. These differences include changes in resolution, shared inputs and common LOLA control. They test alignment and scale.

| Comparison | Valid overlaps | Median absolute difference | 95th percentile |
|---|---:|---:|---:|
| SLDEM2015 | 1,048,576 | 2.04 m | 6.43 m |
| TC 04947 (33.40 m) | 1,047,887 | 1.53 m | 4.75 m |
| TC 02781 (33.85 m) | 908,398 | 1.27 m | 3.59 m |

## Flight and rendering

The [lunar sampler](../../src/terrain/atlas/landing.rs) uses a centered 4 × 4 cubic at the same rotating coordinates as the [global Moon](inner.md). The central 60% of a tile's width and height has full weight. Each edge fades to the broader map over the next tenth of the grid. The remaining margin keeps the interpolation stencil inside the survey even at the 16 × 16 level. The two grids can therefore overlap without a hard step.

At coarser mesh spacings the sampler blends filtered levels, then fades the tile out between 16 and four cells across its extent. Within the surveys, synthetic craters and noise fade as measured detail takes their place. At full Kaguya resolution, only 12 m and 4 m noise remains, with combined amplitude below 0.19 m. This inferred roughness affects both ground contact and nearby triangles. Player excavations still modify the resulting surface. Flight guidance and contact use the finest available field independent of the camera. [Approach checks](../../tracker/51.md#guidance-and-contact-on-the-surveyed-moon) cover the shared grid edges, final surface and replay.

### Local slope lighting

The Moon uses one 2,048 × 1,024 RGBA8 slope texture. Red and green are
the [global slopes](reflectance.md#relief-between-mesh-vertices). The left
and right halves of blue and alpha hold the regional and descent slopes.
Each pair gives east and south rise over run. The renderer computes both
from the stored heights when the Moon enters the two-body cache. The
source tiles add 5.33 MiB to this cache and no extra texture binding.

The [shader](../../native/terrain.metal) projects the rotating direction
onto the survey's east and south axes. Subtracting the gradient at the
mesh scale from the finer gradient leaves the slopes between vertices.
The shader skips details narrower than a screen pixel, tapers the survey
edges and samples only the inner grid in its fully resolved core.
The outermost row and column on each side of each tile have zero slope
to prevent sampling across windows. No lighting term enters contact or
the autopilot. See the [registration and replay checks](../../tracker/51.md#lunar-survey-lighting).

## Local file format

The 40-byte little-endian header (`<4sHH4d`) contains magic `TIL\x01`, side length, last side length (16), metres per integer, east longitude and north latitude of the center in radians, and metres per post at the equator. Pixels run east and south from a half-cell inset. Signed int16 rows follow in order from finest to coarsest. Each level halves the side, preserving the extent. Average the original values with cosine latitude weights before quantizing each level. Each file occupies 2,796,072 bytes.
