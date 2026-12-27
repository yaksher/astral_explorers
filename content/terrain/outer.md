# Terrain of the outer moons

[Rebuild script](../../tools/terrain/outer.py) · [Atlas layout](README.md) · [Offline checks](../../tools/terrain/test_outer.py)

The ten maps combine several kinds of evidence. Io, Enceladus and Titan
use broad elevation surveys. Europa, Ganymede and Callisto have regional
height models. Miranda, Titania and Triton include [digitized elevation
maps](uranian.md). Iapetus has [a partial Cassini reconstruction](iapetus.md).
Where surveys fall short, the game uses photographs and leaves
unmapped areas available for procedural terrain.

## Rebuild

From the project root, use Python 3.13, NumPy 2.4.2, Pillow 12.1 and curl.

```sh
python3.13 -B tools/terrain/outer.py --fetch
python3.13 -B tools/terrain/test_outer.py
python3.13 -B tools/terrain/test_schenk.py
python3.13 -B tools/terrain/outer.py --out target/outer-check
for file in target/outer-check/*.dem; do cmp "$file" "content/terrain/$(basename "$file")" || exit 1; done
```

The first command downloads missing inputs to `target/terrain-outer`. Omit
`--fetch` for an offline rebuild. The script verifies the SHA-256 of all 24
external inputs, including the requested range of the Io archive, before
decoding each file. It also reads the checked-in stereo grids for [Iapetus](iapetus-stereo.npz)
and [Ganymede](ganymede-stereo.npz).
Allow 1.35 GB for sources. The ten pyramids occupy about 16 MB.
The game needs only the pyramids. Retain the credits below with derivatives.
The ASU Io archive page does not specify a separate open license for the
numerical data. Cornell's Titan grids are CC0. This project includes
resampled elevations and excludes the source archives, figures and articles.

## Surveyed elevations

**Io.** [White, Schenk, Nimmo and Hoogenboom (2014)](https://doi.org/10.1002/2013JE004591)
combined 70 Galileo and Voyager stereo pairs with limb control. The input
is `DEM_White-Schenk/IoDEM.cub` from the [ASU Io Geodatabase 1.0v2a](https://rgcps.asu.edu/gis_data/)
by [Williams, Nelson and Milazzo (2021)](https://doi.org/10.3847/PSJ/ac097f).
Fetch bytes 159892540–272073816 inclusive, covering the compressed ZIP
member and its framing. This ISIS2 cube has 11,499 × 5,751 samples at about
1 km per pixel at the equator. Positive-west coordinates run from 360° W at
left to 0° W at right. Elevations are kilometres relative to the triaxial
figure. The paper estimates about 75% coverage. The cube's non-null posts
cover 53.8% by spherical area. After tapering the edges and holes over six
cells the stereo weight is 42.7%. The USGS mosaic supplies the remainder.

**Europa.** Use the five [USGS Galileo controlled stereo DTMs](https://stac.astrogeology.usgs.gov/docs/data/jupiter/europa/europa_controlled_usgs_dtms/)
from the [STAC collection](https://stac.astrogeology.usgs.gov/api/collections/galileo_usgs_photogrammetrically_controlled_dtms/items).
Credit M. T. Bland, R. L. Kirk, D. M. Galuszka, D. P. Mayer, R. A. Beyer
and R. L. Fergason, [Remote Sensing 13, 5097 (2021)](https://doi.org/10.3390/rs13245097).
The [CC0](https://creativecommons.org/publicdomain/zero/1.0/) GeoTIFFs
cover parts of Agenor Linea, Cilix crater, Pwyll crater, Rhadamanthys Linea
and the Yelland ridges, at post spacings of 62–815 m. Their elevations in
metres are local. The importer uses the mapped pixel edges on a 1,560,800 m
sphere centered at 180° E to integrate each footprint into the atlas.

**Europa and Ganymede.** Additional local stereo data by Paul Schenk from
Rutu Parekh, [Mass-Wasting Features on Galilean Icy Moons (2025)](https://doi.org/10.6084/m9.figshare.30434038.v1),
[CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) per the
[deposit metadata](https://api.datacite.org/dois/10.6084/m9.figshare.30434038.v1).
See also [Parekh et al.](https://doi.org/10.3847/PSJ/ae2f4a). We reprojected
and averaged the floating-point relief grids, interpreting the values as
relative kilometres. We excluded integer camera frames and overlapping
subsets of Conamara that cover only a few coarse cells.

| World | File ID and area | Post spacing | Atlas cells affected |
|---|---|---:|---:|
| Europa | [59001580](https://ndownloader.figshare.com/files/59001580) · Conamara | 34.5 m | 11 |
| Europa | [59001646](https://ndownloader.figshare.com/files/59001646) · Tyre | 28.1 m | 33 |
| Ganymede | [59001538](https://ndownloader.figshare.com/files/59001538) · Harpagia | 71.6 m | 11 |
| Ganymede | [59001565](https://ndownloader.figshare.com/files/59001565) · Arbela | 68.5 m | 26 |

The importer inverts each orthographic projection using its GeoTIFF radius
and origin. It bins valid post centers with a correction for foreshortening.
All nine local DTMs keep their internal height differences at atlas scale.
Each uses the estimated mean elevation within its footprint as a local
reference. Partial cells blend according to covered area. The five USGS
patches affect 445 cells in total. Individual scarps and other subcell
features disappear during averaging. The older global photomosaic can
also have registration offsets relative to the controlled DTMs.

**Ganymede and Callisto.** Oliver White and Paul Schenk (2024),
[Ganymede and Callisto impact feature ArcMap files](https://doi.org/10.6084/m9.figshare.25199435.v1),
[CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) per the
[deposit metadata](https://api.datacite.org/dois/10.6084/m9.figshare.25199435.v1).
We reprojected and averaged twelve DEMs in
[`GalileanArcMapFiles.zip`](https://ndownloader.figshare.com/files/44494754).
[White et al.](https://ntrs.nasa.gov/citations/20240015919) describe the
techniques. [Their tables 1 and 2](https://arxiv.org/pdf/2403.13912) give
the crater positions and dimensions. The cube labels omit vertical units.
We interpret values as relative kilometres, consistent with the reported
relief, and match each footprint's mean to the mosaic as above.

| World | DEMs and post spacings | Method |
|---|---|---|
| Callisto | Doh 85 m, Har 140 m | Photoclinometry |
| Ganymede | Eshmun 500 m | Stereo |
| Ganymede | Isis 1 km | Photoclinometry controlled by stereo |
| Ganymede | Neith 140 m, Lugalmeslam 150 m, Achelous 180 m, Melkart 185 m, Buto 190 m, Osiris 775 m, Anzu and Serapis 2 km | Photoclinometry |

Photoclinometry derives slopes from shading and can introduce broad
undulations. The importer reads the west-positive ISIS2 grids and the
tiled ISIS3 grids using each map's radius, projection and offsets.
Osiris uses east-positive longitude and a −25° map rotation. All maps
are orthographic except the sinusoidal Serapis strip. The latter extends
beyond the label's 68° W boundary at high latitudes and reaches about
±5 km at its southern end. We taper its contribution from full weight at
45° latitude to zero at 50° in both hemispheres. These twelve models
affect 19,656 atlas cells on Ganymede and 453 on Callisto before polar
filtering. Their area-weighted contributions are 4.43% and 0.09% of
each sphere, respectively.

On Ganymede the game also uses [JunoCam stereo](ganymede.md#in-the-game)
from the June 2021 flyby. The original regional terrain models retain
their weights where the surveys overlap. Direct JunoCam matches add
4.744% by area and interpolation adds another 2.155%.

Three grids are omitted. Tindr's instrument identifies Callisto while
its map label uses Ganymede and its radius. The Hathor–Teshub GeoTIFF
puts its footprint far from the published centers, and reversing its
longitude convention still misses Teshub's center. White et al. report
excessive regional fluctuations at Nidaba, possibly due to albedo variations.

**Enceladus.** [Schenk and McKinnon (2024)](https://doi.org/10.1016/j.icarus.2023.115827),
Lunar and Planetary Institute/USRA, [Cassini ISS global 200 m DEM](https://astrogeology.usgs.gov/search/map/enceladus-cassini-global-dem-200m-schenk).
This global stereo model incorporates nearly 100 local DEMs. The first row
and column are null padding, leaving 8,048 × 4,024 valid cells, centered at
180° E. Kilometres above the Thomas et al. triaxial reference ellipsoid
(axes 256.2, 251.4 and 248.6 km) become metres. The game keeps the relief
relative to that surface and uses spherical gravity.

**Titan.** [Corlies et al. (2017)](https://doi.org/10.1002/2017GL075518),
[Cornell Cassini RADAR products](https://data.astro.cornell.edu/titan_topo_corlies/)
distributed by the [Hayes group](https://hayesresearchgroup.com/data-products/).
Both 4 pixels/degree files in that ZIP match the
[Cornell eCommons CC0 release](https://ecommons.cornell.edu/entities/publication/88de3ac0-b77b-46fa-bb30-ba02f17cf12c)
byte for byte.
Use `topo_4PPD_interp.cub`, their global merger of altimetry, SARtopo and
stereophotogrammetry. The companion `topo_4PPD.cub` has measurements in
15.6% of grid cells, or 13.7% of surface area. Most of the result comes
from the authors' interpolation. The 1,440 × 720 ISIS3 grid uses metres
relative to a 2,575 km sphere. Its first post is 179.75° W, 89.75° N.
Roll the last column to 180° W and use the nearest row mean at the missing
north pole. The importer does not impose a gameplay sea level. A separate
[shoreline layer](titan.md) records the mapped lakes and seas.

**Miranda, Titania and Triton.** The [Voyager 2 importer](uranian.md)
reconstructs approximate heights from published stereo and shading maps.
After blending with the photos below, total support reaches 40.52%,
31.78% and 65.89% by area, respectively. The remaining coverage mask
calls for procedural relief.

**Iapetus.** The [Cassini reconstruction](iapetus.md) supplies 55,118
supported cells. The [PCK11 radii](https://naif.jpl.nasa.gov/pub/naif/generic_kernels/pck/pck00011.tpc)
provide the oblate figure. Beyond the [interpolated edges](iapetus.md#game-terrain)
the Cassini and Voyager mosaic constrains local contrast. An approximation represents
the most prominent part of the equatorial ridge, roughly [85–175° W](https://smd-cms.nasa.gov/wp-content/uploads/2023/09/CHARM_20071030_Iapetus.pdf#page=27).
We use a [13 km peak](https://science.nasa.gov/photojournal/iapetus-in-3-d/)
in a [70 km wide strip](https://www.sciencedirect.com/science/article/pii/S0019103514002176).
This profile applies only to the fallback and misses individual peaks and
breaks in the ridge.

## Photographic estimates

The following numbers describe the fraction of the sphere supported by the
**photo** after excluding zero-valued background and tapering boundaries.
They measure image coverage only. The last column is a chosen maximum
displacement for [the estimator](../../tools/terrain/relief.py). Albedo,
shadows and seams can all produce spurious relief. Brightness supplies
local contrast, never an absolute altitude.

| Mosaic and source | Published spacing | Center | Width | Support | Limit |
|---|---:|---:|---:|---:|---:|
| [Io](https://astrogeology.usgs.gov/search/map/io_voyager_galileo_ssi_global_mosaic_1km) | 1 km | 0° | 1,024 | ≈100% | 1,250 m |
| [Europa](https://astrogeology.usgs.gov/search/map/europa_voyager_galileo_ssi_global_mosaic_500m) | 500 m | 180° | 1,024 | 99.3% | 450 m |
| [Ganymede](https://astrogeology.usgs.gov/search/map/ganymede_voyager_galileo_ssi_global_mosaic_1km) | 1 km | 180° | 1,024 | 99.4% | 1,000 m |
| [Callisto](https://astrogeology.usgs.gov/search/map/callisto_galileo_voyager_global_mosaic_1km) | 1 km | 180° | 1,024 | 98.9% | 1,100 m |
| [Iapetus](https://astrogeology.usgs.gov/search/map/iapetus_cassini_voyager_global_mosaic_803m) | 803 m | 0° | 1,024 | ≈100% | 2,400 m |
| [Miranda](https://space.jpl.nasa.gov/tmaps/uranus.html) | 0.25° | 0° | 512 | 36.9% | 1,500 m |
| [Titania](https://space.jpl.nasa.gov/tmaps/uranus.html) | 0.25° | 0° | 512 | 29.2% | 1,300 m |
| [Triton](https://astrogeology.usgs.gov/search/map/triton_voyager_2_global_color_mosaic_600m) | 600 m | 0° | 1,024 | 65.6% | 850 m |

All maps are north up, with eastward columns. The 180° center products
receive a half-turn during area resampling. JPL's untagged Voyager TIFFs
are treated as simple cylindrical with 0° at the center. Northern gaps on
Miranda, Titania and Triton have no photo contribution. Input image
resolution varies across each mosaic and can be much coarser than the post
spacing. The two full elevation atlases also have width 1,024.

* Jovian mosaics courtesy of USGS Astrogeology Science Center, NASA/JPL,
  Voyager and Galileo SSI teams. Europa mosaic by Tammy Becker and the
  USGS control team. The [newer controlled Europa mosaics](https://astrogeology.usgs.gov/search/map/Europa/Mosaic/Equirectangular_Mosaics_of_Europa_v3)
  are another source for regional imagery.
* Iapetus courtesy of the Space Science Institute, Cassini team and Jet
  Propulsion Laboratory. Voyager images cover the polar gaps. The product
  filename says 783 m, while the geographic tags give 802.85 m per pixel.
* Miranda and Titania courtesy NASA/JPL-Caltech and USGS, Voyager 2
  mosaics, [JPL image policy](https://www.jpl.nasa.gov/jpl-image-use-policy/).
* Triton courtesy of Paul Schenk, Lunar and Planetary Institute, NASA/JPL,
  Voyager 2 and USGS. This RGB mosaic includes repaired grid lines.

## Coverage gaps and other products

* The [Uranian satellite mosaics and DEMs](https://repository.hou.usra.edu/handle/20.500.11753/1687)
  by Schenk (2020), his [Triton stereo and shading cube](https://repository.hou.usra.edu/items/17ae1e3f-d071-4b9c-b024-851e07b2d9b4)
  (`tndem-Thr-cyl-ZT151-101.cub`) and [Triton shading-only cube](https://repository.hou.usra.edu/items/10b4fdee-b852-45c4-95bc-c6e852e62e89)
  (`tndem-Thr-cyl_TA_Tds91.cub`)
  are known alternatives. The repository returned HTTP 403 on file access.
  These cubes are absent from this bake. The shading-only product suppresses
  long wavelengths.
* The [PDS Cassini shape archive](https://sbnarchive.psi.edu/pds4/cassini/)
  contains [Weirich et al. products](https://doi.org/10.5194/epsc-dps2025-115)
  for Dione, Mimas, Phoebe, Rhea and Tethys. None of those is in this game.
  No corresponding Iapetus model was in that archive at review.
* Other published work includes [Iapetus leading-side topography](https://doi.org/10.1016/j.icarus.2007.06.005)
  and [Juno/Galileo Ganymede DEMs](https://www.sciencedirect.com/science/article/pii/S0032063324001454).
  No registered grid from those studies was included. For a worked example
  of reconstructing Ganymede relief from JunoCam images, see the
  [Ames Stereo Pipeline guide](https://stereopipeline.readthedocs.io/en/stable/examples/junocam.html).
  Its camera refinement and residual distortions matter for registration.
  For Callisto,
  the cited Parekh study reports no stereo for its sites. See also the
  [USGS Jupiter inventory](https://fdp.astrogeology.usgs.gov/fdp/jupiter/).
* [Earlier Titan GTDR models](https://astrogeology.usgs.gov/search/map/titan_cassini_gtdr_data)
  and the [Enceladus photogrammetric point cloud](https://astrogeology.usgs.gov/search/map/enceladus_cassini_iss_global_point_cloud)
  are alternate estimates for the same surfaces. They are not added to the
  newer models.

## Checks

The five outer atlas tests check projection and relative-datum handling on
synthetic strips, sample registered locations in all ten atlases
and verify gap interpolation, coverage and relief bounds. The sample points include all
twelve White and Schenk crater centers. In this bake
the highest Io cell is 15,518.5 m at 10.02° S, 88.77° E near Boösaule
Montes. Titan at 79° N, 112° E measures −1,086.6 m in the source datum.
Enceladus spans −2,396 to +2,172 m after area filtering. These are checks
on the imported grids, before runtime terrain and water adjustments.
