# Voyager 2 elevation maps of Miranda, Titania and Triton

[Importer](../../tools/terrain/schenk.py) · [Checks](../../tools/terrain/test_schenk.py) · [Atlas layout](README.md)

These layers digitize published elevation maps. Heights are approximate
metres relative to each map's zero. The underlying floating-point grids
were unavailable. The published scales preserve relief but lose precision,
clip extreme elevations and carry the original measurement errors. Keep
these credits and the description of our changes with derivatives.

## Miranda and Titania

© Paul M. Schenk and Jeffrey M. Moore (2020), [Additional Maps and Stereo
Images for the Uranian Satellites](https://doi.org/10.6084/m9.figshare.12917592.v1),
supplement to [Topography and geology of Uranian mid-sized icy satellites in
comparison with Saturnian and Plutonian satellites](https://doi.org/10.1098/rsta.2020.0102).
The [PDF](https://ndownloader.figshare.com/files/24574557) credits the authors
under [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).
The [deposit](https://api.figshare.com/v2/articles/12917592) lists
[CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).

The importer extracts the lower JPEG panel of each figure directly from
the verified PDF. The upper optical mosaics play no part in digitization.
These north-up simple cylindrical maps span 180° W to 180° E and both
poles. Their first 300 rows contain labels and a scale bar in the unmapped
north. Those rows are discarded before sampling.

| Moon | Figure | Source pixels | Elevation legend | Metres per gray level |
| --- | --- | ---: | ---: | ---: |
| Miranda | 5a, page 11 | 1,523 × 762 | ±4 km | 31.4 |
| Titania | 2a, page 2 | 1,523 × 761 | ±7 km | 54.9 |

## Triton

© Paul M. Schenk et al. (2021), [Triton: Topography and Geology of a
Probable Ocean World with Comparison to Pluto and Charon](https://doi.org/10.3390/rs13173476),
*Remote Sensing* 13, 3476, [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).

* [Figure 3b](https://mdpi-res.com/remotesensing/remotesensing-13-03476/article_deploy/html/images/remotesensing-13-03476-g003a.png)
  is the lower panel of the 3,359 × 3,360 image. It shows the authors'
  stereo elevations with limb tracks and suspect geometry omitted.
* [Figure 6](https://mdpi-res.com/remotesensing/remotesensing-13-03476/article_deploy/html/images/remotesensing-13-03476-g006.png)
  (3,332 × 1,727) shows their photoclinometric elevations. This method
  reconstructs slopes from lighting. The authors' high-pass filter removes
  wavelengths of about 100 km and longer.
  The importer prefers stereo where the two maps overlap. It omits the
  southern stereo in Figure 3c because the authors question its reliability.

Both legends span ±500 m, about 3.92 m per gray level. Both plots use
north-up sinusoidal projection centered at 0° E. We fitted the map outlines
by measuring the left and right edges in each row. Width varies as the
cosine of latitude. The fitted equatorial widths are 3,259 and 3,265 pixels
respectively, with about one pixel of residual error along the outlines.
The importer masks the margins, companion panels and keys. It samples
the projections at 4 × 4 locations per output cell before area averaging.

## Reduction and checks

We approximate each legend with a linear black-to-white ramp. For gray
level `g`, we use `(g / 127.5 − 1) × positive legend limit` in metres.
To check that assumption, we fitted a line to the median of three adjacent
columns down each scale bar, skipping the five end pixels at each end.
Coordinates below are zero-based, measured from the top left of each JPEG
or full PNG. The residuals describe the scale bars alone.

| Plate | Center column | Bar rows inclusive | RMS residual in gray levels |
| --- | ---: | ---: | ---: |
| Miranda | 50 | 30–126 | 0.74 |
| Titania | 190 | 51–284 | 0.67 |
| Triton stereo | 1,739 | 2,890–3,070 | 2.57 |
| Triton photoclinometry | 1,760 | 1,285–1,465 | 3.25 |

We reject values through 20 and their immediate horizontal and vertical
neighbors to exclude black gaps, fiducial marks and compression artifacts.
This also loses some real deep terrain. JPEG loss, printing scales and
map registration limit accuracy beyond the gray level spacing.

All grids are reduced by spherical area, with a separate valid fraction.
The blend tapers over six cells at holes and survey edges, allowing
photographic relief to fill gaps where images exist. The percentages below
describe retained chart area and weight in the blend. They do not measure
the fraction of terrain independently verified to a given accuracy.

| Moon | Grid | Digitized area | Weight after taper | Before photo blending |
| --- | ---: | ---: | ---: | ---: |
| Miranda | 512 × 256 | 37.46% | 35.30% | −3,310 to +3,996 m |
| Titania | 512 × 256 | 26.87% | 25.08% | −5,847 to +6,991 m |
| Triton | 1,024 × 512 | 12.61% | 12.09% | −378 to +454 m |

From the project root, with Python 3.13, NumPy 2.4.2, Pillow 12.1 and curl,
run these checks independently of atlas generation.

```sh
python3.13 -B tools/terrain/schenk.py --fetch
python3.13 -B tools/terrain/test_schenk.py -v
```

The first command verifies SHA-256 digests and reports the values above.
It caches three files totaling about 6 MiB in `target/terrain-outer`.
Omit `--fetch` to read cached files offline. Four tests cover missing data,
map scales, sinusoidal registration, cropping and samples from each plate.
The real-data check skips any world whose inputs have not been fetched.
