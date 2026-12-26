# Terrain archives beyond the playable worlds

Search [catalog.csv](catalog.csv) by body, product or file format. The December 2026 snapshot lists **1,161 distinct downloads** for additional bodies and some [playable worlds](README.md). It includes alternate resolutions, regional surveys, different spin solutions and duplicate coverage in different formats. No single index covers every release. The game never downloads these files.

| Product | Files | Interpretation |
|---|---:|---|
| `elevation` | 772 | DEM or DTM heights. Check the label for the vertical datum, units, missing pixels and any interpolation. |
| `radius` | 67 | Distance from the body's center at grid, control or mesh points. Subtract the local reference radius to obtain relief. |
| `elevation coefficients` | 9 | Spherical harmonic models of Earth topography relative to sea level. |
| `radius coefficients` | 41 | [Spherical harmonic shape models](#spherical-harmonic-models). Evaluate the radius field before subtracting a reference surface. |
| `shape` | 208 | Original model, including estimates from radar and imagery, laser data and SPICE digital shape kernels. Inspect coverage and uncertainty before treating a mesh as resolved terrain. |
| `derived shape` | 63 | Alternate mesh format or reduced model from PDS or JAXA. Check the original dataset for resolution and provenance. |
| `synthetic relief` | 1 | A radar simulation input with an ambiguous vertical scale. Exclude it from metric height queries. |

The `source` column leads to the dataset, directory or product label. The `download` column identifies a file. For example, [Dione's equatorial product](https://sbnarchive.psi.edu/pds4/cassini/satellite-dione.cassini.shape-models-maps/data/global/dione_eqradius_g.xml) stores radius in metres while its [leading equator tile](https://sbnarchive.psi.edu/pds4/cassini/satellite-dione.cassini.shape-models-maps/data/regionalleadingequator/topographyplus/leqs00294_topo_g.xml) stores elevation relative to 561.4 km.

The catalog also includes the primary [Dawn Vesta and Ceres grids](shapes.md#dawn), [New Horizons Pluto and Charon grids](shapes.md#pluto-and-charon), and [Phobos and Deimos meshes](shapes.md#martian-moons) used by the game. The mesh downloads are ZIP archives containing OBJ files. The [Ceres SPC V2 global radius](https://sbnarchive.psi.edu/pds4/dawn/dwarf_planet-ceres.dawn.shape-models-maps_v2.0/data/global/ceres_radius_g.xml) is an alternate model with absolute radii. Display reflectance inputs are documented separately in [reflectance.md](reflectance.md).

The catalog includes 27 inputs for heights and shapes plus 72 [one-arcminute GEBCO tiles](inner.md#one-arcminute-earth-relief) for Earth surface detail. The [guided lunar approach](landing.md) uses two SLDEM2015 files and one Kaguya stereo DTM. Two other Kaguya DTMs provide registration checks. Six are Dawn and New Horizons grids or Mars moon meshes. Another five are [GMT NetCDF grids](inner.md). The 13 [outer moon survey downloads](outer.md#surveyed-elevations) include six from the automatic USGS scans. The GMT files use the `.grd` extension. The Io ZIP contains `IoDEM.cub` and the Titan ZIP contains `topo_4PPD_interp.cub`. The shared `GalileanArcMapFiles.zip` entry covers Ganymede and Callisto. Four Parekh stereo downloads are GeoTIFFs with numeric Figshare URLs. The [Voyager figure plates](uranian.md) and [image-only estimates](photos.md) are described in the reconstruction notes and excluded from this numeric catalog.

## Search the collections together

Run [find.py](../../tools/terrain/find.py) from the repository root. The tool reads checked-in files with the Python standard library. It never fetches an image or a model.

```sh
python3 -B tools/terrain/find.py
python3 -B tools/terrain/find.py "1 Ceres" --limit 3
python3 -B tools/terrain/find.py "1999 RQ36" --only catalog
python3 -B tools/terrain/find.py --text "radius coefficients" --limit 5
python3 -B tools/terrain/find.py Io --only asteroids
python3 -B tools/terrain/find.py Moon --at -0.003775325 -98.21458938 --max-spacing 20
python3 -B tools/terrain/find.py Mars --at 18.44 77.45 --json
```

With no arguments, see the **21 playable grids**. A body query searches all four collections. `--only` selects one. Each section gives the number of matches before applying `--limit` (default 25 per section). Use `--text` for case-insensitive substring matching in a name, product type, dataset, format or download. Use `--json` for full fields, including alternate HiRISE links, grid dimensions, spacing and packed support. An empty section is omitted.

| Collection | What the results mean |
|---|---|
| `game` | Local files, equatorial grid spacing and the [methods used to fill each world](README.md). Packed support includes estimated relief. See [landing.md](landing.md) for finer Moon tiles. |
| `catalog` | 1,161 downloads, with links to data and documentation. Some archives contain several models. A joint survey can appear under either moon. |
| `asteroids` | 37,800 [DAMIT solutions](#asteroid-shape-solutions) for 23,794 bodies. The links point to individual model pages. Check the scale flag. |
| `sites` | [Regional survey records](regional.md) for the Moon and Mars. The 208,189 searchable rows include 86 polar downloads already in the catalog. Some rows have no usable footprint or valid pixels at the requested point. |

An exact name, number or designation ignores case, spaces, accents and punctuation. Examples include `Lune`, `Mars I`, `67P`, `1998 KY26` and `4 Vesta`. Alternate identifiers come from the records, [JPL mission targets](https://ssd.jpl.nasa.gov/sb/targets.html) and the [PDS Pluto identifier](https://pds.nasa.gov/ds-view/pds/viewContext.jsp?identifier=urn%3Anasa%3Apds%3Acontext%3Atarget%3Adwarf_planet.134340_pluto&version=1.1). For namesakes like Io, Europa, Dione and Titania, the default query finds the moon. Request the asteroid by number or use `--only asteroids`.

Use `--at LAT EAST` for Moon or Mars in degrees, east longitude −180 to 180. This searches the site records only, ordered by increasing nominal spacing. `--max-spacing` keeps known spacings up to the limit in metres. Inspect pixel masks and vertical references before combining surveys. For CTX and Kaguya, follow the [STAC record](regional.md#rebuild-from-metadata) to its current elevation assets.

## Spherical harmonic models

These files encode a whole surface as weighted spherical harmonics. Degree limits the spatial frequencies that can be represented. Multiple truncations of the same fit share observations. A low-degree solution can constrain global shape without resolving individual craters. The [indexer](../../tools/terrain/harmonics.py) keeps frame and format distinctions, and excludes gravity coefficients. Check the [SHTOOLS dataset guide](https://shtools.github.io/SHTOOLS/python-datasets.html) and each record before synthesis.

| Body | Data and maximum degree | Registration and limits |
|---|---|---|
| Mercury | [USGS stereo 5759](https://zenodo.org/records/10809345) and [GTMES150](https://pds-geosciences.wustl.edu/messenger/mess-h-rss_mla-5-sdp-v1/messrs_1001/data/shadr/gtmes_150v05_sha.lbl) | The MESSENGER laser and occultation fit is a separate SHADR table. Coefficients are in kilometres. The label recommends stopping at 148 to reduce aliasing. |
| Venus | [VenusTopo719](https://zenodo.org/records/3870926) | Text with four columns. The degree-zero term is 6,051,877.36 m. Avoid applying a Magellan raster offset. |
| Moon | [LOLA 5759](https://zenodo.org/records/10820774), [LDEM128 11519](https://zenodo.org/records/11533784), [superseded MoonTopo2600p](https://zenodo.org/records/3870924) | LOLA uses DE421 mean Earth/polar axis coordinates. The other two use principal axes. Transform the coordinates before comparing heights. |
| Mars | [MOLA 5759](https://zenodo.org/records/10794059) | The degree-zero term is 3,389,500.12 m. Obtain areoid heights by subtracting the radius of the areoid at each point. |
| Ceres and Vesta | [Ceres DLR SPG 5399](https://zenodo.org/records/10820608), [Ceres JPL SPC 1023](https://zenodo.org/records/10812848), [Vesta DLR SPG 5759](https://zenodo.org/records/10820681) | Ceres has two distinct Dawn solutions. Their mean radii differ by 9.30 m. |
| Eros and Psyche | [Eros laser 719 and SPC 511](https://zenodo.org/records/10820812), [Psyche 2017 and 2021](https://zenodo.org/records/12522382) | Psyche's two fits reach degrees 29 and 10. Use the corrected 2021 designation. A single radius per direction cannot describe overhangs. |
| Enceladus and Titan | [JPL SPC 1023](https://zenodo.org/records/10813481), [Titan Mitri 6 and Corlies 8](https://zenodo.org/records/10806604) | Titan uses signed orders for cosine and sine, with uncertainty in column four. The functions are **unnormalized** and include the Condon–Shortley phase. |

The Zenodo models credit Julia Maia (Mercury) and Mark Wieczorek (other bodies), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Except for Titan, these radius models use 4π normalization without the Condon–Shortley phase. Coefficients are in metres. Use the dataset description to identify each format. In particular, all 13 `.sh.gz` files contain compressed [BSHC](https://shtools.github.io/SHTOOLS/file-formats.html#bshc) binary data. Read little-endian float64 minimum and maximum degree, the triangle of cosine coefficients and then the sine triangle, each in ascending degree and order. The `.shape.gz` files contain compressed text.

### Convert a model to terrain

Use a local file with its original name from [catalog.csv](catalog.csv). The [converter](../../tools/terrain/synthesize.py) supports all 50 listed coefficient products. It writes the full [terrain pyramid](README.md#dem-file-version-1) without changing the selection of maps compiled into the game.

```sh
python3 -B tools/terrain/synthesize.py target/terrain-archives/gtmes_150v05_sha.tab --radius-m 2439400 --out target/mercury-laser.dem
python3 -B tools/terrain/synthesize.py target/terrain-archives/Moon_LOLA_shape_719.bshc.gz --width 2048 --radius-m 1737400 --out target/moon-mean-earth.dem
python3 -B tools/terrain/synthesize.py target/terrain-archives/Earth2014.TBI2014.degree2160.bshc --degree 511 --out target/earth-bathymetry.dem
```

* For radii, set `--radius-m` to the reference sphere in metres. Otherwise the converter subtracts the constant coefficient, giving relief around the mean radius of the fit. It converts GTMES kilometres to metres first. Elevation models retain their own datum. Use a sphere only when appropriate. For example, comparing an Enceladus radius to its Cassini stereo relief requires subtracting the [triaxial ellipsoid](outer.md#surveyed-elevations) along each ray. The Mars flight map uses the areoid.
* The output width defaults to 1,024. Choose powers of two from 8 through 8,192. The default maximum degree is the smaller of the model limit and half the width minus one. Use `--degree` to lower it. A degree-8 fit on a large grid still describes broad shape. Very sharp boundaries can ring. The converter preserves each product's source frame and never fills a mask from brightness.
* NumPy handles degrees through 1,023 using [normalized Legendre functions](https://mitgcm.org/~mlosch/geoidcookbook/node11.html), equatorial symmetry and one real inverse FFT per row. For higher degrees install [ducc0](https://pypi.org/project/ducc0/) in the offline environment. Its scaled transform avoids underflow near the poles. Both evaluate the same pixel centers, starting half a cell east of 180°W. The [tests](../../tools/terrain/test_synthesis.py) compare analytic shapes and an independent SciPy expansion.
* The Titan files use the [published phase](https://zenodo.org/records/10806604) and [signed orders](https://shtools.github.io/SHTOOLS/file-formats.html#dov). Positive orders encode cosine and negative orders sine. The older Mitri model has a substantial unresolved orientation discrepancy against the Corlies radar grid. Keep these two models separate. See [comparisons with the game grids](../../tracker/51.md#spherical-harmonic-terrain-checks).

### Earth grids and spectra

Hirt and Rexer's [Earth2014 notes](https://ddfe.curtin.edu.au/models/Earth2014/readme_earth2014.dat) distinguish the physical surface with water (`SUR`), the bed without water or ice (`BED`) and the bed with ice retained (`TBI`). The [1′](https://ddfe.curtin.edu.au/models/Earth2014/data_1min/) and [5′](https://ddfe.curtin.edu.au/models/Earth2014/data_5min/) directories supply elevations and geocentric radii, each in BIN and GMT formats. Both grids use geodetic latitudes. BIN is big-endian signed 16-bit metres with cell centres from west to east and rows from south to north. Add 6,371,000 m to `Earth2014Shape_minus_6371000m` to recover the radius. The 5′ grids average 5 × 5 finer cells.

The corresponding BSHC files model elevations. The 2160-degree models truncate the 10800-degree fits. The earlier [Earth2012 archive](https://ddfe.curtin.edu.au/models/Earth2012/readme_earth2012.dat) supplies ZIP files containing degree-2160 text coefficients for both elevations and radii, in three water/ice variants. The index excludes rock-equivalent mass surfaces, ice thickness, masks and potentials. See the [file checks](../../tracker/51.md#shape-coefficients-and-earth-grids).

## Inner system surveys

The [survey indexer](../../tools/terrain/surveys.py) pairs gridded data with labels and omits counts, quality layers, slope derivatives and shaded renders. Read the label before converting a pixel to a height. The map projection radius, stored value offset and desired elevation datum can all differ. Four USGS links lead to large GeoTIFFs, up to 22.7 GB, of the [inner system models](inner.md) and the LOLA–Kaguya merge.

| Body | How to use these downloads |
|---|---|
| Mercury | The [MLA 250 m polar label](https://pds-geosciences.wustl.edu/messenger/mess-e_v_h-mla-3_4-cdr_rdr-data-v2/messmla_2101/gdr/img/hdem_75n_250m.lbl) specifies 75–90°N. Multiply by 0.5 for metres above 2,440 km. The projection uses 2,439.4 km, also the reference of the global MDIS model. Align the two surfaces before blending. |
| Venus | Four [GTDR projections](https://pds-geosciences.wustl.edu/mgn/urn-nasa-pds-magellan_gxdr/data/) encode radius with a 6,039,999 m offset. The [stereo grid label](https://pds-geosciences.wustl.edu/mgn/urn-nasa-pds-magellan_stereo_topography/data/mosaic_allstereo.xml) specifies 6,040,000 and [the overlap](https://pds-geosciences.wustl.edu/missions/magellan/stereo_topography.htm) covers about 20% of Venus. The earlier [1° gravity team map](https://pds-geosciences.wustl.edu/mgn/mgn-v-rss-5-gravity-l2-v1/mg_5201/topo/topogrd.lbl) stores kilometres above 6,051.848 km. `topo.dat` and `topogrd.dat` use binary and ASCII, respectively. |
| Earth | [NOAA ETOPO 2022](https://www.ncei.noaa.gov/products/etopo-global-relief-model) includes the seafloor. At 15 arcseconds start with 288 surface tiles. Replace the matching 62 tiles to expose the bed beneath the Greenland and Antarctic ice sheets. Each 30 and 60 arcsecond variant is a single global file. Heights use the [EGM2008 geoid](https://www.ngdc.noaa.gov/mgg/global/relief/ETOPO2022/docs/1.2%20ETOPO%202022%20User%20Guide.pdf). For land detail [NASADEM](https://doi.org/10.5067/MEaSUREs/NASADEM/NASADEM_HGT.001) covers 56°S to 60°N. [Copernicus DEM](https://dataspace.copernicus.eu/explore-data/data-collections/copernicus-contributing-missions/collections-description/COP-DEM) includes vegetation and structures. |
| Moon | [24 cylindrical](https://imbrium.mit.edu/DATA/LOLA_GDR/CYLINDRICAL/IMG/) and [38 polar](https://imbrium.mit.edu/DATA/LOLA_GDR/POLAR/IMG/) LOLA `LDEM` integer grids use 0.5 m steps. `LDEC` gives shot counts. The 40 [SLDEM2015](https://imbrium.mit.edu/DATA/SLDEM2015/) floating grids give heights in kilometres and extend only to ±60°. Both reference 1,737.4 km. The 512-pixel-per-degree floating grids come in tiles. The 41 JPEG 2000 elevation files are alternate encodings from [global](https://imbrium.mit.edu/DATA/SLDEM2015/GLOBAL/JP2/) and [tile](https://imbrium.mit.edu/DATA/SLDEM2015/TILES/JP2/) directories, with separate labels. Quality grids are excluded. | Check the labels even when the filenames give the same bounds. For the global 128-pixel-per-degree map, the [floating-point version](https://imbrium.mit.edu/DATA/SLDEM2015/GLOBAL/FLOAT_IMG/SLDEM2015_128_60S_60N_000_360_FLOAT.LBL) starts at 0° E. The [signed half-metre version](https://imbrium.mit.edu/DATA/SLDEM2015/GLOBAL/JP2/SLDEM2015_128_60S_60N_000_360_JP2.LBL) starts at 180° W.
| Mars | [MOLA MEGDR](https://pds-geosciences.wustl.edu/missions/mgs/megdr.html) has 29 topography (`megt`) and 29 radius (`megr`) downloads. Each set has three globals, four 64 pixel/degree tiles, sixteen 128 pixel/degree tiles and six polar grids. Topography uses the areoid. Read offsets independently for the cylindrical and polar products. |

For example, search the file for `LDEM_875S` to find polar coverage from 87.5°S at 5, 10 and 20 m per pixel. The [regional index](regional.md#lunar-polar-coverage) searches 86 of these lunar products by coordinates alongside the camera stereo terrain.

### Mercury's polar terrain

* The [adjusted MLA grids](https://pgda.gsfc.nasa.gov/products/87) cover 65–90°N at 250 m and 55–90°N at 500 m. Both heights and projections reference 2,439.4 km. The companion `HDEC` files give observation counts.
* For [Prokofiev crater](https://pgda.gsfc.nasa.gov/products/85), [Barker et al.](https://doi.org/10.3847/PSJ/ac7d5a) combined laser data with shape from shading. Read elevation in kilometres from band 1 of the [125 m stack](https://pgda.gsfc.nasa.gov/data/Barker_Prokofiev/Barker_Prokofiev_stack_125mpp_readme.pdf). The raw ZIP contains a separate 1,080 × 1,080 `run-DEM-final-Prokofiev.tif` with a 2,440 km projection sphere and −32,768 nulls. Check its transform before aligning with the trimmed 1,074 × 1,108 stack.
* South of 75°S, [Bertone et al.](https://doi.org/10.3847/PSJ/acaddb) used MESSENGER camera images. Use the [revised 250 m grids](https://doi.org/10.5281/zenodo.19740142) under CC BY 4.0. In permanent shadow, [one model interpolates from neighbours and the other assumes crater profiles](https://pgda.gsfc.nasa.gov/products/88). Neither gives measured crater floors there. Both grids use a 2,439.4 km sphere. The [shadow mask](https://zenodo.org/records/19740142/files/HDEM_75S250M_mask.tif) covers a smaller area and has a 2,440 km projection sphere. Use nearest-neighbour reprojection at cell centres, preserving unknowns outside its bounds. See the [registration check](../../tracker/51.md#polar-surveys-and-cassini-heights).

### Lunar laser and image products

The [PGDA indexer](../../tools/terrain/pgda.py) adds 55 files. Some cover the same region at different scales or use a different reference frame. See the [file checks](../../tracker/51.md#lunar-laser-and-image-products).

| Coverage | Which data to read |
|---|---|
| [27 south-polar site grids](https://pgda.gsfc.nasa.gov/products/78) | Use the 5 m `*_surf.tif` surfaces, including both Site20 versions. Pixel values are in metres. Consult shot counts and the total height error map. Interpolation between tracks limits the effective resolution. |
| [Adjusted LOLA south pole](https://pgda.gsfc.nasa.gov/products/90) | Use `LDEM_*_ADJ.TIF` for heights in metres. Grids start at 60°S (240, 120, 60 m), 75°S (30 m), 80°S (80, 40, 20 m) and 83°S (10 m). The `EFFRES` layer estimates effective resolution. |
| [Global principal axes](https://pgda.gsfc.nasa.gov/products/95) | The 64 and 128 pixels/degree grids store elevations relative to 1,737.4 km. Transform MOON_PA DE421 coordinates before combining with mean Earth/polar axis grids. Pixel-centred samples come in GeoTIFF and GMT. GMT also provides gridline registration. Check units in each container. [Harmonic expansions](https://doi.org/10.5281/zenodo.11533784) use the 128 pixels/degree gridline version. |
| [LuNaMaps optical navigation](https://pgda.gsfc.nasa.gov/products/92) | The NASA TAR has 30 m polar stereographic GeoTIFFs for a lunar approach corridor. Select the shape-from-shading DEM, keeping its reference LOLA, disparity and overlap checks separate. The [Zenodo ZIP](https://doi.org/10.5281/zenodo.10258683) contains the associated software. |
| [13 Artemis III candidate regions from 2022](https://pgda.gsfc.nasa.gov/products/104) | [Bertone et al.](https://doi.org/10.3847/PSJ/ae5b70) refine the laser terrain with differently lit NAC views. The [CC BY 4.0 ZIPs](https://doi.org/10.5281/zenodo.17954508) use site IDs 00–12. Select `A3nn_GLDELEV_005.tif` for 5 m elevations in metres relative to 1,737,400 m. Read `GLDMASK` for illuminated image counts and `GLDSIGM` for uncertainty. Use the [site bounds](https://zenodo.org/records/17954508/files/README.md) to shortlist downloads. |

## Additional moons

| Targets | Product and coverage |
|---|---|
| Saturn · [Dione](https://sbn.psi.edu/pds/resource/weirichdioneshape.html), [Tethys](https://sbn.psi.edu/pds/resource/weirichtethysshape.html) | Cassini stereophotoclinometry. Use the global product for the base and regional models for detail. The bundles include assessment data and regional photometry. |
| Saturn · [Mimas](https://sbn.psi.edu/pds/resource/weirichmimasshape.html), [Rhea](https://sbn.psi.edu/pds/resource/weirichrheashape.html), [Phoebe](https://sbn.psi.edu/pds/resource/weirichphoebeshape.html) | Global shape models with quality assessments. Use the assessment layers to judge where fine relief is supported. |
| Saturn · Pan, Daphnis, Atlas, Prometheus, Pandora, Epimetheus, Janus, Telesto, Calypso, Helene, Hyperion | [Cassini small moon models](https://sbn.psi.edu/pds/resource/saturnsatshapes.html) constrain regional slopes and the largest craters. Reported uncertainties are typically under 500 m. |
| Jupiter · Amalthea, Thebe. Neptune · Larissa, Proteus | [Stooke optical models](https://sbn.psi.edu/pds/resource/stkshape.html) provide bulk geometry. Check which faces the spacecraft observed before using local relief. |
| Uranus · Ariel, Umbriel, Oberon | [Schenk's Voyager archive](https://repository.hou.usra.edu/handle/20.500.11753/1687) groups mosaics and DEMs together. Check the ISIS cube labels and valid pixels for each moon. The [USGS inventory](https://fdp.astrogeology.usgs.gov/fdp/uranus/) lists partial stereo coverage for Ariel. A global projection can include extensive gaps. |

### Alternate satellite releases

* **Phobos.** [Mars Express HRSC](https://pds-geosciences.wustl.edu/mex/mex-msa-hrsc-5-refdr-phobos-maps-v1/mexhrs_5001/data/dtm/) provides a 100 m cylindrical grid and four 150 m Mercator and polar views. The attached IMG labels specify west longitude and signed big-endian metres above an 11.1 km sphere. Mask −32,768. Prefer IMG for heights. The north polar JPEG 2000 differs from its IMG by one count in 16 cells, including one mask change. Some decoders bias signed JPEG 2000 by 32,768.
* **Nix and Hydra.** Simon Porter fit [Nix](https://doi.org/10.6084/m9.figshare.12779948.v1) and [Hydra](https://doi.org/10.6084/m9.figshare.12779975.v1) to New Horizons imagery. The gzip files contain ASCII STL. Check scale before using these unitless vertices. Nix spans 96.83 × 67.66 × 62.99 in file coordinates, about twice the published 48.4 × 33.8 × 31.4 km. Hydra spans 51.99 × 36.50 × 29.28, consistent with the quoted dimensions in km. The data chiefly constrain its northern hemisphere. The Figshare pages show CC BY 4.0. The API omitted the license in this snapshot. Credit Porter and confirm terms before shipping meshes.
* **Titan.** [Corlies et al. at Cornell](https://ecommons.cornell.edu/entities/publication/88de3ac0-b77b-46fa-bb30-ba02f17cf12c) supply five CC0 ISIS cubes. The two 4 pixels/degree products separate supported samples from the interpolated global grid. At 32 pixels/degree, `alt`, `sar` and `dtm` separate altimetry, SARtopo and stereo. The older [GTDR archive](https://astrogeology.usgs.gov/search/map/titan_cassini_gtdr_data) has 76 labelled images of alternative shape fits through flyby T77. They store metres above a 2,575 km sphere. These fits overlap.
* **Titan’s poles.** [Birch et al. (2017)](https://arxiv.org/abs/1608.01340) used overlapping radar products distributed by [Cornell](https://hayesresearchgroup.com/data-products/). The [topography directory](https://data.astro.cornell.edu/titan_polar_mapping_birch/full_dataset/Topography%20Data/) contains three 64 pixel/degree DTM mosaics, a 32 pixel/degree SARtopo mosaic, two northern DEMs and a southern DEM. All seven use little-endian, tiled, single-band float ISIS cubes with positive east longitude and a 2,575 km projection sphere. Sample spacing may be much finer than the input survey. The [readme](https://data.astro.cornell.edu/titan_polar_mapping_birch/full_dataset/Read%20Me.docx) warns of vertical offsets between SARtopo swaths. Confirm the vertical reference and ties before blending them with Corlies. The Ontario 8-bit mosaic has no recoverable elevation scale in its label. `ontario_bathymetry.map` contains projection parameters. Both are omitted from the [terrain count](../../tracker/51.md#titan-polar-topography).
* **Enceladus.** The [Bland et al. control network](https://doi.org/10.5194/isprs-annals-V-3-2020-579-2020) has 892,457 points. Read the [USGS CSV](https://planetarymaps.usgs.gov/mosaic/Enceladus/enceladus_cassini_iss_shapemodel_bland_2019/enceladus_2019pm_point_cloud.csv) header. The first four columns give ID, planetocentric latitude, east longitude and radius in metres. WKT reverses the two angles. The [coverage estimate](https://astrogeology.usgs.gov/search/map/enceladus_cassini_iss_global_point_cloud) varies from 96.3% at 1 pixel/degree to 92.5% at 2. Use the uncertainty and parallax columns when gridding. The [global and polar 2.2 km rasters](https://astrogeology.usgs.gov/search/map/enceladus_cassini_iss_gridded_radius_2_2km) already subtract 251,500 m despite `radius.tif` in the filenames. Mask the float32 null near −3.403 × 10³⁸ before interpolating. Add 251,500 m to recover radii before changing to the game's triaxial figure.
* **Europa.** [Matteoni's Ménec Fossae release](https://doi.org/10.35003/8CU23S) contains a CC0 [shape-from-shading estimate](https://doi.org/10.1029/2022JE007623) made with Galileo images. The delivered GeoTIFF has 2,144 × 1,759 samples in geographic degrees on a 1,560.8 km sphere. Honor its geotags and mask the float32 null sentinel. The local height zero and extreme values need review before blending.
* **Ganymede.** The [Nippur Sulcus simulation](https://zenodo.org/records/7341462) uses one Galileo image. Its [ENVI label](https://zenodo.org/api/records/7341462/files/2400i_DEM_radius_equi_prep_sh_rad_coord.hdr/content) specifies 835 × 1,057 little-endian float32 samples at 187.93 m in separate DEM, latitude and longitude bands. After rejecting the nulls, the first band ranges from −1,858 to 2,631. Although the [method](https://doi.org/10.1029/2023JE007836) describes a radius transformation, those stored samples cannot directly represent radii. This file is excluded from the game.

#### Leads without verified downloads

The [Giese et al. Europa stereo archive](https://data.mendeley.com/datasets/fdzhc3wywr/1) lists nine CC BY 4.0 GeoTIFFs. Its [public file metadata](https://data.mendeley.com/public-api/datasets/fdzhc3wywr/files?folder_id=root&version=1) includes checksums and links for Cilix, Conamara, Darkspot, Mannannan, Powys, Pwyll and Yelland. Conamara and Yelland each have two resolutions. All nine file requests returned HTTP 403 here. Other deposits include [Thrace Macula](https://doi.org/10.17169/refubium-38694) and [Libya Linea](https://doi.org/10.17169/refubium-42039). These leads are outside the download count.

## Asteroids, comets and Kuiper belt objects

- **Ceres and Vesta.** [Ceres LAMO](https://sbnarchive.psi.edu/pds3/dawn/fc/DWNCLSPG_2/DATA/DTM/) covers Ahuna Mons, Ernutet, Haulani, Ikapati, Kupalo, Occator and Yalode at 32.04 m per pixel. In addition to their cylindrical grids, [Ceres HAMO](https://sbnarchive.psi.edu/pds3/dawn/fc/DWNCHSPG_2/DATA/) and [Vesta HAMO](https://sbnarchive.psi.edu/pds3/dawn/fc/DWNVSPG_2/DATA/) supply polar stereographic projections at 136.72 m and 69.54 m. Mask −32,768 first. For radius in metres add 470,000 to the Ceres sample or 255,000 to twice the Vesta sample. Use the SPG frame kernels named in the catalogs (`dawn_ceres_SPG20160107.tpc` and `dawn_vesta_SPG20160901.tpc`) for registration.
- For **Bennu**, start with the [OSIRIS-REx laser and image models](https://naif.jpl.nasa.gov/pub/naif/pds/pds4/orex/orex_spice/spice_kernels/dsk/). For **Ryugu**, [JAXA](https://data.darts.isas.jaxa.jp/pub/hayabusa2/paper/Watanabe_2019/) provides the original 3M polygon model, a CSV of its face centers and radii in km, and 800k, 200k and 49k polygon OBJs. The 49k DAT contains the same shape as the smallest OBJ in the gravity tool's format.
- [DART](https://naif.jpl.nasa.gov/pub/naif/pds/pds4/dart/dart_spice/spice_kernels/dsk/) has several resolutions for **Didymos and Dimorphos**. [Lucy](https://naif.jpl.nasa.gov/pub/naif/pds/pds4/lucy/lucy_spice/spice_kernels/dsk/) includes **Donaldjohanson** (`lcy_donj`). Pair each binary with its XML label. For new missions check [NAIF mission archives](https://naif.jpl.nasa.gov/pub/naif/pds/pds4/) under `spice_kernels/dsk/`.
- In the [PDS asteroid archive](https://sbn.psi.edu/pds/archive/asteroids.html) look under shape models for **Eros, Itokawa, Lutetia, Steins and Arrokoth**. [Thomas optical models](https://sbn.psi.edu/pds/resource/oshape.html) include **Ida, Gaspra and Mathilde**. Prefer spacecraft products where the same object appears in the [radar collection](https://sbn.psi.edu/pds/archive/radar.html). Radar also extends coverage to objects such as Apophis and Toutatis.
- The [Small Bodies Node model browser](https://sbn.psi.edu/pds/shape-models/) links original products and mesh downloads for **1P/Halley, 9P/Tempel 1, 67P/Churyumov–Gerasimenko, 81P/Wild 2 and 103P/Hartley 2**. Check viewing geometry on the unseen sides of flyby targets. For bilobed bodies such as 67P and Arrokoth, test for multiple radial intersections. A single height per direction loses recessed surfaces. Preserve the mesh where that happens.

### Comet 67P

The [Rosetta V2 release](https://pds.nasa.gov/ds-view/pds/viewDataset.jsp?dsid=RO-C-MULTI-5-67P-SHAPE-V2.0) contains 36 SPICE DSKs, 36 VRML files, four OBJ files and four Rosetta plate files. The extras directory adds a printable STL. Match the method, version and resolution before comparing surfaces. The [user guide](https://pds-smallbodies.astro.umd.edu/holdings/ro-c-multi-5-67p-shape-v2.0/document/user_guide.asc) identifies SHAP2, SHAP4S, MTP009 and MTP019 as Cheops frame models. SHAP5 has a relative rotation of 0.28° and a translation of (2.8, 1.3, 17.0) m.

Later work includes [SHAP7](https://doi.org/10.1051/0004-6361/201731798) with 44 million facets, a [125,000-facet VTK with region labels](https://doi.org/10.17632/2845znt54k.1) and the [MiARD SHAP8 models](https://www.miard.eu/homepage/publications/) in `global_combined.zip`. See also [CNES](https://rosetta-3dcomet.cnes.fr/?q=en) for the 132 million facet reconstruction. These leads sit outside the direct download count. Access to some full-resolution products requires contacting the authors.

## Asteroid shape solutions

Search [asteroids.csv.gz](asteroids.csv.gz) offline. A number matches the asteroid number exactly. Names and provisional designations support partial matches and ignore spacing, punctuation and letter case.

```sh
python3 -B tools/terrain/damit.py --find Pallas --km
python3 -B tools/terrain/damit.py --find 469219
python3 -B tools/terrain/damit.py --find '2008 TC3'
```

The December 26, 2026 snapshot lists **37,800 solutions for 23,794 objects**. The [main index](https://damit.cuni.cz/projects/damit/asteroid_models) contributes 37,792 and [the tumbler table](https://damit.cuni.cz/projects/damit/tumblers) contributes eight fits for bodies in excited rotation. The query preserves alternatives such as the [convex](https://damit.cuni.cz/projects/damit/asteroid_models/view/101) and [nonconvex](https://damit.cuni.cz/projects/damit/asteroid_models/view/102) models of Pallas. Check the authors' uncertainties, orientation and scale. A light-curve fit can constrain a silhouette without resolving small craters.

The [field definitions](https://damit.cuni.cz/projects/damit/pages/documentation) distinguish 306 kilometre-scale fits (`calibrated_size=1`), 3,992 unit-volume fits (`0`) and 33,502 unspecified scales. Use `--km` to select only explicit calibrations. Blank convexity flags are also unknown. The solution page links to references and available files. The index does not imply a mesh was downloaded or checked.

Metadata adapted from **DAMIT**, Astronomical Institute of Charles University, Josef Ďurech and Vojtěch Sidorin. See [Ďurech, Sidorin & Kaasalainen (2010), A&A 513, A46](https://ui.adsabs.harvard.edu/abs/2010A%26A...513A..46D/abstract) and [licensing and citations](https://damit.cuni.cz/projects/damit/pages/about_damit). The site uses [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) except where stated otherwise. The [builder](../../tools/terrain/damit.py) joins object and solution IDs, expands flags and adds links. Cite the original paper for each model you use as well as the database.

## Search and refresh

From the repository root, search the checked-in file offline. The [builder](../../tools/terrain/catalog.py) uses Python 3 and curl for metadata only. It reads the [Small Bodies Node tables](https://sbn.psi.edu/pds/shape-models/) as text, joins dataset aliases, ignores previews and keeps the first entry per model URL. For example, the browser also lists Ceres' global ICQ under Occator. See the [Dawn regional releases](https://sbn.psi.edu/pds/resource/dawn/dwncfcshape.html) for the actual local DTMs.

```sh
grep -i 'dione.*elevation' content/terrain/catalog.csv
python3 -B tools/terrain/test_catalog.py
python3 -B tools/terrain/catalog.py --fetch
diff -u content/terrain/catalog.csv target/terrain-archives/catalog.csv
python3 -B tools/terrain/catalog.py --damit --out target/terrain-archives/expanded.csv
grep -i 'Pallas' target/terrain-archives/expanded.csv
```

`--fetch` fills missing metadata under `target/terrain-archives`. Omit it to rebuild offline. Use `--cache` with an empty directory to refresh and review differences before replacing the snapshot. The scan also covers selected NAIF mission directories, five Cassini satellite bundles, selected [USGS Astropedia folders](https://asc-astropedia.s3.us-west-2.amazonaws.com/?list-type=2&delimiter=/) and [Europa regional DTMs](https://stac.astrogeology.usgs.gov/api/collections/galileo_usgs_photogrammetrically_controlled_dtms/items). The builder lists 51 additional products explicitly and uses the [tile manifest](../../tools/terrain/gebco.sha256) for the finer Earth grid. With the [offline test dependencies](README.md#offline-verification), run `python3 -B tools/terrain/test_sources.py` to check the importer URLs against the snapshot.

For the first 257 downloads, 252 returned HTTP 200 to HEAD requests, including retries after rate limiting. For the other five, Figshare redirected to the expected filenames but its storage host rejected HEAD with HTTP 403. The cached files matched the pinned SHA-256 hashes and formats. See the [survey checks](../../tracker/51.md#inner-system-archive-checks) for the additional 526 downloads. Reachability alone does not establish suitability. Check the files and their labels before importing.

The [additional satellite and Ryugu checks](../../tracker/51.md#alternate-satellite-and-ryugu-checks) cover 14 entries in `alternate_rows()`. The [additional spacecraft checks](../../tracker/51.md#additional-spacecraft-archives) include both Pluto moons and the [spacecraft indexer](../../tools/terrain/spacecraft.py). `--damit` appends the local solution index to the catalog, giving 38,961 rows. A solution has a source page and empty format and download fields. It is counted separately from the 1,161 direct downloads.

To refresh the asteroid snapshot, try `python3 -B tools/terrain/damit.py --tables --fetch` for the three [CSV exports](https://damit.cuni.cz/projects/damit/exports). If the bulk model table is unavailable, as it was in December, use `python3 -B tools/terrain/damit.py --pages --fetch`. This fallback reads the same asteroid and tumbler tables, then caches the model listing in ID order with a two-second delay between requests. The December run used 378 pages. It checks the total count on every page, ordering, foreign keys and uniqueness. Use an empty `--cache` for a new date. Omit `--fetch` to repeat from an intact cache. Both methods write `target/terrain-archives/damit/asteroids.csv.gz` by default. Review changes before replacing the tracked snapshot.

For other releases check [USGS GeoSTAC](https://stac.astrogeology.usgs.gov/geostac/) and the [USGS inventories](https://fdp.astrogeology.usgs.gov/fdp/saturn/) by system. Before baking, record the source version, credits and reuse terms, coordinate frame, longitude direction, reference radius, units, valid footprint and effective resolution. Where only images exist, follow the [image reconstruction guide](photos.md).
