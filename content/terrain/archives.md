# Terrain archives beyond the playable worlds

Search [catalog.csv](catalog.csv) by body, product or file format. The December 2026 snapshot lists **783 distinct downloads** for additional bodies and some [playable worlds](README.md). It includes alternate resolutions, regional surveys, different spin solutions and duplicate coverage in different formats. No single index covers every release. The game never downloads these files.

| Product | Files | Interpretation |
|---|---:|---|
| `elevation` | 545 | DEM or DTM heights. Check the label for the vertical datum, units, missing pixels and any interpolation. |
| `radius` | 53 | Distance from the body's center. Subtract the local reference radius to obtain relief. |
| `shape` | 127 | Original model, including estimates from radar and imagery, laser data and SPICE digital shape kernels. Inspect coverage and uncertainty before treating a mesh as resolved terrain. |
| `derived shape` | 58 | Secondary representation from the PDS browser. Check the original dataset for resolution and provenance. |

The `source` column leads to the dataset, directory or product label. The `download` column identifies a file. For example, [Dione's equatorial product](https://sbnarchive.psi.edu/pds4/cassini/satellite-dione.cassini.shape-models-maps/data/global/dione_eqradius_g.xml) stores radius in metres while its [leading equator tile](https://sbnarchive.psi.edu/pds4/cassini/satellite-dione.cassini.shape-models-maps/data/regionalleadingequator/topographyplus/leqs00294_topo_g.xml) stores elevation relative to 561.4 km.

The catalog also includes the primary [Dawn Vesta and Ceres grids](shapes.md#dawn), [New Horizons Pluto and Charon grids](shapes.md#pluto-and-charon), and [Phobos and Deimos meshes](shapes.md#martian-moons) used by the game. The mesh downloads are ZIP archives containing OBJ files. The [Ceres SPC V2 global radius](https://sbnarchive.psi.edu/pds4/dawn/dwarf_planet-ceres.dawn.shape-models-maps_v2.0/data/global/ceres_radius_g.xml) is an alternate model with absolute radii. Display reflectance inputs are documented separately in [reflectance.md](reflectance.md).

The catalog covers all 24 numerical inputs used by the terrain importers. Six are Dawn and New Horizons grids or Mars moon meshes. Another five are [GMT NetCDF grids](inner.md). The remaining 13 [outer moon survey downloads](outer.md#surveyed-elevations) include six from the automatic USGS scans. The GMT files use the `.grd` extension. The Io ZIP contains `IoDEM.cub` and the Titan ZIP contains `topo_4PPD_interp.cub`. The shared `GalileanArcMapFiles.zip` entry covers Ganymede and Callisto. Four Parekh stereo downloads are GeoTIFFs with numeric Figshare URLs. The [Voyager figure plates](uranian.md) and [image-only estimates](photos.md) are described in the reconstruction notes and excluded from this numeric catalog.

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

## Asteroids, comets and Kuiper belt objects

- For **Bennu**, start with the [OSIRIS-REx laser and image models](https://naif.jpl.nasa.gov/pub/naif/pds/pds4/orex/orex_spice/spice_kernels/dsk/). For **Ryugu**, [JAXA](https://data.darts.isas.jaxa.jp/pub/hayabusa2/paper/Watanabe_2019/) provides shape models, derivatives and tools.
- [DART](https://naif.jpl.nasa.gov/pub/naif/pds/pds4/dart/dart_spice/spice_kernels/dsk/) has several resolutions for **Didymos and Dimorphos**. [Lucy](https://naif.jpl.nasa.gov/pub/naif/pds/pds4/lucy/lucy_spice/spice_kernels/dsk/) includes **Donaldjohanson** (`lcy_donj`). Pair each binary with its XML label. For new missions check [NAIF mission archives](https://naif.jpl.nasa.gov/pub/naif/pds/pds4/) under `spice_kernels/dsk/`.
- In the [PDS asteroid archive](https://sbn.psi.edu/pds/archive/asteroids.html) look under shape models for **Eros, Itokawa, Lutetia, Steins and Arrokoth**. [Thomas optical models](https://sbn.psi.edu/pds/resource/oshape.html) include **Ida, Gaspra and Mathilde**. Prefer spacecraft products where the same object appears in the [radar collection](https://sbn.psi.edu/pds/archive/radar.html). Radar also extends coverage to objects such as Apophis and Toutatis.
- The [Small Bodies Node model browser](https://sbn.psi.edu/pds/shape-models/) links original products and mesh downloads for **1P/Halley, 9P/Tempel 1, 67P/Churyumov–Gerasimenko, 81P/Wild 2 and 103P/Hartley 2**. Check viewing geometry on the unseen sides of flyby targets. For bilobed bodies such as 67P and Arrokoth, test for multiple radial intersections. A single height per direction loses recessed surfaces. Preserve the mesh where that happens.

## Search and refresh

From the repository root, search the checked-in file offline. The [builder](../../tools/terrain/catalog.py) uses Python 3 and curl for metadata only. It reads the [Small Bodies Node tables](https://sbn.psi.edu/pds/shape-models/) as text, joins dataset aliases, ignores previews and keeps the first entry per model URL. For example, the browser also lists Ceres' global ICQ under Occator. See the [Dawn regional releases](https://sbn.psi.edu/pds/resource/dawn/dwncfcshape.html) for the actual local DTMs.

```sh
grep -i 'dione.*elevation' content/terrain/catalog.csv
python3 -B tools/terrain/test_catalog.py
python3 -B tools/terrain/catalog.py --fetch
diff -u content/terrain/catalog.csv target/terrain-archives/catalog.csv
python3 -B tools/terrain/catalog.py --fetch --damit --out target/terrain-archives/expanded.csv
grep -i 'Pallas' target/terrain-archives/expanded.csv
```

`--fetch` fills missing metadata under `target/terrain-archives`. Omit it to rebuild offline. Use `--cache` with an empty directory to refresh and review differences before replacing the snapshot. The scan also covers selected NAIF mission directories, five Cassini satellite bundles, selected [USGS Astropedia folders](https://asc-astropedia.s3.us-west-2.amazonaws.com/?list-type=2&delimiter=/) and [Europa regional DTMs](https://stac.astrogeology.usgs.gov/api/collections/galileo_usgs_photogrammetrically_controlled_dtms/items). The builder lists 23 additional products explicitly. With the [offline test dependencies](README.md#offline-verification), run `python3 -B tools/terrain/test_sources.py` to check the importer URLs against the snapshot.

For the first 257 downloads, 252 returned HTTP 200 to HEAD requests, including retries after rate limiting. For the other five, Figshare redirected to the expected filenames but its storage host rejected HEAD with HTTP 403. The cached files matched the pinned SHA-256 hashes and formats. See the [survey checks](../../tracker/51.md#inner-system-archive-checks) for the additional 526 downloads. Reachability alone does not establish suitability. Check the files and their labels before importing.

`--damit` adds **23,795 candidate records** from the [asteroid table](https://damit.cuni.cz/projects/damit/exports) in the December check. Each points to the object's page by internal ID, with empty format and download fields. Some records lack a shape solution. Check [DAMIT's model fields](https://damit.cuni.cz/pages/documentation) before using a light-curve fit for a silhouette. A `calibrated_size` of 1 means kilometres and 0 means unit volume. Such fits alone cannot establish crater depths.

For other releases check [USGS GeoSTAC](https://stac.astrogeology.usgs.gov/geostac/) and the [USGS inventories](https://fdp.astrogeology.usgs.gov/fdp/saturn/) by system. Before baking, record the source version, credits and reuse terms, coordinate frame, longitude direction, reference radius, units, valid footprint and effective resolution. Where only images exist, follow the [image reconstruction guide](photos.md).
