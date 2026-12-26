# Terrain archives beyond the playable worlds

Search [catalog.csv](catalog.csv) by body, product or file format. The December 2026 snapshot lists **800 distinct downloads** for additional bodies and some [playable worlds](README.md). It includes alternate resolutions, regional surveys, different spin solutions and duplicate coverage in different formats. No single index covers every release. The game never downloads these files.

| Product | Files | Interpretation |
|---|---:|---|
| `elevation` | 555 | DEM or DTM heights. Check the label for the vertical datum, units, missing pixels and any interpolation. |
| `radius` | 55 | Distance from the body's center at grid, control or mesh points. Subtract the local reference radius to obtain relief. |
| `shape` | 127 | Original model, including estimates from radar and imagery, laser data and SPICE digital shape kernels. Inspect coverage and uncertainty before treating a mesh as resolved terrain. |
| `derived shape` | 62 | Alternate mesh format or reduced model from PDS or JAXA. Check the original dataset for resolution and provenance. |
| `synthetic relief` | 1 | A radar simulation input with an ambiguous vertical scale. Exclude it from metric height queries. |

The `source` column leads to the dataset, directory or product label. The `download` column identifies a file. For example, [Dione's equatorial product](https://sbnarchive.psi.edu/pds4/cassini/satellite-dione.cassini.shape-models-maps/data/global/dione_eqradius_g.xml) stores radius in metres while its [leading equator tile](https://sbnarchive.psi.edu/pds4/cassini/satellite-dione.cassini.shape-models-maps/data/regionalleadingequator/topographyplus/leqs00294_topo_g.xml) stores elevation relative to 561.4 km.

The catalog also includes the primary [Dawn Vesta and Ceres grids](shapes.md#dawn), [New Horizons Pluto and Charon grids](shapes.md#pluto-and-charon), and [Phobos and Deimos meshes](shapes.md#martian-moons) used by the game. The mesh downloads are ZIP archives containing OBJ files. The [Ceres SPC V2 global radius](https://sbnarchive.psi.edu/pds4/dawn/dwarf_planet-ceres.dawn.shape-models-maps_v2.0/data/global/ceres_radius_g.xml) is an alternate model with absolute radii. Display reflectance inputs are documented separately in [reflectance.md](reflectance.md).

The catalog covers all 27 numerical terrain inputs. The [guided lunar approach](landing.md) uses two SLDEM2015 files and one Kaguya stereo DTM. Two other Kaguya DTMs provide registration checks. Six are Dawn and New Horizons grids or Mars moon meshes. Another five are [GMT NetCDF grids](inner.md). The 13 [outer moon survey downloads](outer.md#surveyed-elevations) include six from the automatic USGS scans. The GMT files use the `.grd` extension. The Io ZIP contains `IoDEM.cub` and the Titan ZIP contains `topo_4PPD_interp.cub`. The shared `GalileanArcMapFiles.zip` entry covers Ganymede and Callisto. Four Parekh stereo downloads are GeoTIFFs with numeric Figshare URLs. The [Voyager figure plates](uranian.md) and [image-only estimates](photos.md) are described in the reconstruction notes and excluded from this numeric catalog.

## Inner system surveys

The [survey indexer](../../tools/terrain/surveys.py) pairs gridded data with labels and omits counts, quality layers, slope derivatives and shaded renders. Read the label before converting a pixel to a height. The map projection radius, stored value offset and desired elevation datum can all differ. Four USGS links lead to large GeoTIFFs, up to 22.7 GB, of the [inner system models](inner.md) and the LOLA–Kaguya merge.

| Body | How to use these downloads |
|---|---|
| Mercury | The [MLA 250 m polar label](https://pds-geosciences.wustl.edu/messenger/mess-e_v_h-mla-3_4-cdr_rdr-data-v2/messmla_2101/gdr/img/hdem_75n_250m.lbl) specifies 75–90°N. Multiply by 0.5 for metres above 2,440 km. The projection uses 2,439.4 km, also the reference of the global MDIS model. Align the two surfaces before blending. |
| Venus | Four [GTDR projections](https://pds-geosciences.wustl.edu/mgn/urn-nasa-pds-magellan_gxdr/data/) encode radius with a 6,039,999 m offset. The [stereo grid label](https://pds-geosciences.wustl.edu/mgn/urn-nasa-pds-magellan_stereo_topography/data/mosaic_allstereo.xml) specifies 6,040,000 and [the overlap](https://pds-geosciences.wustl.edu/missions/magellan/stereo_topography.htm) covers about 20% of Venus. The earlier [1° gravity team map](https://pds-geosciences.wustl.edu/mgn/mgn-v-rss-5-gravity-l2-v1/mg_5201/topo/topogrd.lbl) stores kilometres above 6,051.848 km. `topo.dat` and `topogrd.dat` use binary and ASCII, respectively. |
| Earth | [NOAA ETOPO 2022](https://www.ncei.noaa.gov/products/etopo-global-relief-model) includes the seafloor. At 15 arcseconds start with 288 surface tiles. Replace the matching 62 tiles to expose the bed beneath the Greenland and Antarctic ice sheets. Each 30 and 60 arcsecond variant is a single global file. Heights use the [EGM2008 geoid](https://www.ngdc.noaa.gov/mgg/global/relief/ETOPO2022/docs/1.2%20ETOPO%202022%20User%20Guide.pdf). For land detail [NASADEM](https://doi.org/10.5067/MEaSUREs/NASADEM/NASADEM_HGT.001) covers 56°S to 60°N. [Copernicus DEM](https://dataspace.copernicus.eu/explore-data/data-collections/copernicus-contributing-missions/collections-description/COP-DEM) includes vegetation and structures. |
| Moon | [24 cylindrical](https://imbrium.mit.edu/DATA/LOLA_GDR/CYLINDRICAL/IMG/) and [38 polar](https://imbrium.mit.edu/DATA/LOLA_GDR/POLAR/IMG/) LOLA `LDEM` integer grids use 0.5 m steps. `LDEC` gives shot counts. The 40 [SLDEM2015](https://imbrium.mit.edu/DATA/SLDEM2015/) floating grids give heights in kilometres and extend only to ±60°. Both reference 1,737.4 km. The 512 pixel/degree products come in tiles. |
| Mars | [MOLA MEGDR](https://pds-geosciences.wustl.edu/missions/mgs/megdr.html) has 29 topography (`megt`) and 29 radius (`megr`) downloads. Each set has three globals, four 64 pixel/degree tiles, sixteen 128 pixel/degree tiles and six polar grids. Topography uses the areoid. Read offsets independently for the cylindrical and polar products. |

For example, search the file for `LDEM_875S` to find polar coverage from 87.5°S at 5, 10 and 20 m per pixel. To find local camera stereo terrain by coordinates, use the [regional index](regional.md).

## Additional moons

| Targets | Product and coverage |
|---|---|
| Saturn · [Dione](https://sbn.psi.edu/pds/resource/weirichdioneshape.html), [Tethys](https://sbn.psi.edu/pds/resource/weirichtethysshape.html) | Cassini stereophotoclinometry. Use the global product for the base and regional models for detail. The bundles include assessment data and regional photometry. |
| Saturn · [Mimas](https://sbn.psi.edu/pds/resource/weirichmimasshape.html), [Rhea](https://sbn.psi.edu/pds/resource/weirichrheashape.html), [Phoebe](https://sbn.psi.edu/pds/resource/weirichphoebeshape.html) | Global shape models with quality assessments. Use the assessment layers to judge where fine relief is supported. |
| Saturn · Pan, Daphnis, Atlas, Prometheus, Pandora, Epimetheus, Janus, Telesto, Calypso, Helene, Hyperion | [Cassini small moon models](https://sbn.psi.edu/pds/resource/saturnsatshapes.html) constrain regional slopes and the largest craters. Reported uncertainties are typically under 500 m. |
| Jupiter · Amalthea, Thebe. Neptune · Larissa, Proteus | [Stooke optical models](https://sbn.psi.edu/pds/resource/stkshape.html) provide bulk geometry. Check which faces the spacecraft observed before using local relief. |
| Uranus · Ariel, Umbriel, Oberon | [Schenk's Voyager archive](https://repository.hou.usra.edu/handle/20.500.11753/1687) groups mosaics and DEMs together. Check the ISIS cube labels and valid pixels for each moon. The [USGS inventory](https://fdp.astrogeology.usgs.gov/fdp/uranus/) lists partial stereo coverage for Ariel. A global projection can include extensive gaps. |

### Alternate satellite releases

* **Titan.** [Corlies et al. at Cornell](https://ecommons.cornell.edu/entities/publication/88de3ac0-b77b-46fa-bb30-ba02f17cf12c) supply five CC0 ISIS cubes. The two 4 pixels/degree products separate supported samples from the interpolated global grid. At 32 pixels/degree, `alt`, `sar` and `dtm` separate altimetry, SARtopo and stereo. The older [GTDR archive](https://astrogeology.usgs.gov/search/map/titan_cassini_gtdr_data) has 76 labelled images of alternative shape fits through flyby T77. They store metres above a 2,575 km sphere. These fits overlap.
* **Enceladus.** The [Bland et al. control network](https://doi.org/10.5194/isprs-annals-V-3-2020-579-2020) has 892,457 points. Read the [USGS CSV](https://planetarymaps.usgs.gov/mosaic/Enceladus/enceladus_cassini_iss_shapemodel_bland_2019/enceladus_2019pm_point_cloud.csv) header. The first four columns give ID, planetocentric latitude, east longitude and radius in metres. WKT reverses the two angles. The [coverage estimate](https://astrogeology.usgs.gov/search/map/enceladus_cassini_iss_global_point_cloud) varies from 96.3% at 1 pixel/degree to 92.5% at 2. Use the uncertainty and parallax columns when gridding.
* **Europa.** [Matteoni's Ménec Fossae release](https://doi.org/10.35003/8CU23S) contains a CC0 [shape-from-shading estimate](https://doi.org/10.1029/2022JE007623) made with Galileo images. The delivered GeoTIFF has 2,144 × 1,759 samples in geographic degrees on a 1,560.8 km sphere. Honor its geotags and mask the float32 null sentinel. The local height zero and extreme values need review before blending.
* **Ganymede.** The [Nippur Sulcus simulation](https://zenodo.org/records/7341462) uses one Galileo image. Its [ENVI label](https://zenodo.org/api/records/7341462/files/2400i_DEM_radius_equi_prep_sh_rad_coord.hdr/content) specifies 835 × 1,057 little-endian float32 samples at 187.93 m in separate DEM, latitude and longitude bands. After rejecting the nulls, the first band ranges from −1,858 to 2,631. Although the [method](https://doi.org/10.1029/2023JE007836) describes a radius transformation, those stored samples cannot directly represent radii. This file is excluded from the game.

#### Leads without verified downloads

The [Giese et al. Europa stereo archive](https://data.mendeley.com/datasets/fdzhc3wywr/1) lists nine CC BY 4.0 GeoTIFFs. Its [public file metadata](https://data.mendeley.com/public-api/datasets/fdzhc3wywr/files?folder_id=root&version=1) includes checksums and links for Cilix, Conamara, Darkspot, Mannannan, Powys, Pwyll and Yelland. Conamara and Yelland each have two resolutions. All nine file requests returned HTTP 403 here. Other deposits include [Thrace Macula](https://doi.org/10.17169/refubium-38694) and [Libya Linea](https://doi.org/10.17169/refubium-42039). These leads are outside the download count.

## Asteroids, comets and Kuiper belt objects

- For **Bennu**, start with the [OSIRIS-REx laser and image models](https://naif.jpl.nasa.gov/pub/naif/pds/pds4/orex/orex_spice/spice_kernels/dsk/). For **Ryugu**, [JAXA](https://data.darts.isas.jaxa.jp/pub/hayabusa2/paper/Watanabe_2019/) provides the original 3M polygon model, a CSV of its face centers and radii in km, and 800k, 200k and 49k polygon OBJs. The 49k DAT contains the same shape as the smallest OBJ in the gravity tool's format.
- [DART](https://naif.jpl.nasa.gov/pub/naif/pds/pds4/dart/dart_spice/spice_kernels/dsk/) has several resolutions for **Didymos and Dimorphos**. [Lucy](https://naif.jpl.nasa.gov/pub/naif/pds/pds4/lucy/lucy_spice/spice_kernels/dsk/) includes **Donaldjohanson** (`lcy_donj`). Pair each binary with its XML label. For new missions check [NAIF mission archives](https://naif.jpl.nasa.gov/pub/naif/pds/pds4/) under `spice_kernels/dsk/`.
- In the [PDS asteroid archive](https://sbn.psi.edu/pds/archive/asteroids.html) look under shape models for **Eros, Itokawa, Lutetia, Steins and Arrokoth**. [Thomas optical models](https://sbn.psi.edu/pds/resource/oshape.html) include **Ida, Gaspra and Mathilde**. Prefer spacecraft products where the same object appears in the [radar collection](https://sbn.psi.edu/pds/archive/radar.html). Radar also extends coverage to objects such as Apophis and Toutatis.
- The [Small Bodies Node model browser](https://sbn.psi.edu/pds/shape-models/) links original products and mesh downloads for **1P/Halley, 9P/Tempel 1, 67P/Churyumov–Gerasimenko, 81P/Wild 2 and 103P/Hartley 2**. Check viewing geometry on the unseen sides of flyby targets. For bilobed bodies such as 67P and Arrokoth, test for multiple radial intersections. A single height per direction loses recessed surfaces. Preserve the mesh where that happens.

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

`--fetch` fills missing metadata under `target/terrain-archives`. Omit it to rebuild offline. Use `--cache` with an empty directory to refresh and review differences before replacing the snapshot. The scan also covers selected NAIF mission directories, five Cassini satellite bundles, selected [USGS Astropedia folders](https://asc-astropedia.s3.us-west-2.amazonaws.com/?list-type=2&delimiter=/) and [Europa regional DTMs](https://stac.astrogeology.usgs.gov/api/collections/galileo_usgs_photogrammetrically_controlled_dtms/items). The builder lists 40 additional products explicitly. With the [offline test dependencies](README.md#offline-verification), run `python3 -B tools/terrain/test_sources.py` to check the importer URLs against the snapshot.

For the first 257 downloads, 252 returned HTTP 200 to HEAD requests, including retries after rate limiting. For the other five, Figshare redirected to the expected filenames but its storage host rejected HEAD with HTTP 403. The cached files matched the pinned SHA-256 hashes and formats. See the [survey checks](../../tracker/51.md#inner-system-archive-checks) for the additional 526 downloads. Reachability alone does not establish suitability. Check the files and their labels before importing.

The [additional satellite and Ryugu checks](../../tracker/51.md#alternate-satellite-and-ryugu-checks) cover the 14 entries in `alternate_rows()`. `--damit` appends the local solution index to the catalog, giving 38,600 rows. A solution has a source page and empty format and download fields. It is counted separately from the 800 direct downloads.

To refresh the asteroid snapshot, try `python3 -B tools/terrain/damit.py --tables --fetch` for the three [CSV exports](https://damit.cuni.cz/projects/damit/exports). If the bulk model table is unavailable, as it was in December, use `python3 -B tools/terrain/damit.py --pages --fetch`. This fallback reads the same asteroid and tumbler tables, then caches the model listing in ID order with a two-second delay between requests. The December run used 378 pages. It checks the total count on every page, ordering, foreign keys and uniqueness. Use an empty `--cache` for a new date. Omit `--fetch` to repeat from an intact cache. Both methods write `target/terrain-archives/damit/asteroids.csv.gz` by default. Review changes before replacing the tracked snapshot.

For other releases check [USGS GeoSTAC](https://stac.astrogeology.usgs.gov/geostac/) and the [USGS inventories](https://fdp.astrogeology.usgs.gov/fdp/saturn/) by system. Before baking, record the source version, credits and reuse terms, coordinate frame, longitude direction, reference radius, units, valid footprint and effective resolution. Where only images exist, follow the [image reconstruction guide](photos.md).
