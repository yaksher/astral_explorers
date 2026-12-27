# How much terrain comes from each source?

The game can draw a complete globe even where spacecraft never saw the surface. The table separates each **base grid** into contributions by surface area. Every row sums to 100% before rounding. These are weights in the terrain model. They do not measure confidence or vertical accuracy.

| World | Primary source | Primary (%) | Interpolation (%) | Image estimate (%) | Procedural gap (%) |
|---|---|---:|---:|---:|---:|
| Io | Stereo model | 42.662 | 0.000 | 57.338 | 0.000 |
| Europa | Local terrain models | 0.085 | 0.000 | 99.210 | 0.705 |
| Ganymede | Local models and JunoCam stereo | 9.175 | 2.155 | 88.064 | 0.606 |
| Callisto | Local terrain models | 0.090 | 0.000 | 98.778 | 1.132 |
| Titan | Radar footprint | 13.713 | 86.287 | 0.000 | 0.000 |
| Iapetus | Cassini stereo | 12.270 | 6.939 | 80.789 | 0.002 |
| Miranda | Digitized heights | 35.297 | 0.000 | 5.226 | 59.477 |
| Titania | Digitized heights | 25.078 | 0.000 | 6.700 | 68.221 |
| Triton | Digitized heights | 12.089 | 0.000 | 53.796 | 34.115 |
| Pluto | New Horizons model | 44.670 | 0.000 | 32.662 | 22.668 |
| Charon | New Horizons model | 43.770 | 0.000 | 29.608 | 26.622 |

**Ten more worlds use a published model across the globe.** This includes [Earth, Moon, Mercury, Venus and Mars](inner.md), [Ceres, Vesta, Phobos and Deimos](shapes.md), and [Enceladus](outer.md). The assembled models can already include gap filling, shape fitting and interpolation. The game imports no per-observation mask for these ten. In particular, a closed mesh can describe a hemisphere with little imaging.

## How to interpret a cell

* The [Galilean satellites](outer.md) use stereo, limb control and, in some local terrain models, shape from shading. Europa, Ganymede and Callisto preserve the local relief after tying their relative heights to a reference estimated from the mosaic. At survey edges each new footprint contributes a fraction `w` and scales earlier contributions by `1 − w`.
* [Ganymede](ganymede.md#in-the-game) retains the original 4.431% share from local terrain models. Stereo matches from JunoCam add 4.744%. Interpolation reaches up to six cells from a match. The atlas displays all three contributions separately.
* On [Titan](outer.md), the two Cornell grids let us distinguish measured locations from gaps. Of 161,469 original valid posts, 69,948 retain their value and 91,521 have a different value in the published interpolated grid. The median absolute difference across **all valid posts** is 2.39 m and the 90th percentile is 88.01 m. The atlas splits the radar footprint into 9.458% retained and 4.254% adjusted by surface area. Differences include very small adjustments. The missing north pole counts as interpolation. The game uses the authors’ complete grid for heights. These comparisons say nothing about [lake depth](titan.md).
* On [Iapetus](iapetus.md), the stereo layer counts accepted matches from calibrated Cassini images. Interpolation covers a band up to ten cells away, including holes between matches. The photo estimate also includes the approximated western equatorial ridge.
* On [Miranda, Titania and Triton](uranian.md) the primary contribution comes from digitized scientific figures, which include stereo and shading results. [Pluto and Charon](shapes.md) use the New Horizons numerical models, including limb control. Tapering a survey edge lowers its contribution.
* The [image estimate](photos.md) supplies plausible relief from texture at several scales. Albedo and shadows can create spurious highs and lows. The procedural gap is what remains after all mapped and estimated contributions. Smaller-scale procedural detail may still be added anywhere. The table excludes the separate [Lune survey tiles](landing.md), water, edits, the launch island and reference figures.

## Reproduce the weights

Read the archived table offline with the Python standard library. To rebuild it from original products, install NumPy and Pillow and use the [outer moon](outer.md) and [Pluto system](shapes.md) caches. Omit `--fetch` with a populated cache. The Cassini reconstruction is read from the checked-in stereo grid.

```sh
python3 -B tools/terrain/provenance.py --report
python3 -B tools/terrain/provenance.py --fetch
python3 -B -m unittest discover -s tools/terrain -p 'test_provenance.py'
```

[provenance.zip](provenance.zip) contains one `world.weights` member per mixed-source grid. Each member’s comment holds the matching `.dem` SHA-256 digest. These grids are for analysis and the offline atlas. The game never reads the archive.

The first unsigned byte plane holds the primary weight, except on Titan where it holds retained radar. A second plane holds adjusted radar on Titan, interpolation on Iapetus or JunoCam stereo on Ganymede. A third plane on Ganymede holds interpolation. Planes follow the game’s north-up, east-positive order, from the finest grid through 8 × 4. We apply the same [spherical filters](../../tools/terrain/atlas.py) independently at each level before rounding to 255ths. At a rounding boundary the final stored plane can lose one unit to stay within the total. Subtract the stored planes from packed support to get the photo estimate, or radar interpolation on Titan. Support defaults to 255 when absent. Subtract support from 255 to get the procedural gap.
