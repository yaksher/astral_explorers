# Terrain archives beyond the playable worlds

Search [catalog.csv](catalog.csv) by body, product or file format. The December 2026 snapshot lists **257 distinct downloads** for additional bodies and some [playable worlds](README.md). It includes alternate resolutions, regional surveys, different spin solutions and duplicate coverage in different formats. No single index covers every release. The game never downloads these files.

| Product | Files | Interpretation |
|---|---:|---|
| `elevation` | 53 | DEM or DTM heights. Check the label for the vertical datum, units, missing pixels and any interpolation. |
| `radius` | 19 | Distance from the body's center. Subtract the local reference radius to obtain relief. |
| `shape` | 127 | Original model, including estimates from radar and imagery, laser data and SPICE digital shape kernels. Inspect coverage and uncertainty before treating a mesh as resolved terrain. |
| `derived shape` | 58 | Secondary representation from the PDS browser. Check the original dataset for resolution and provenance. |

The `source` column leads to the dataset, directory or product label. The `download` column identifies a file. For example, [Dione's equatorial product](https://sbnarchive.psi.edu/pds4/cassini/satellite-dione.cassini.shape-models-maps/data/global/dione_eqradius_g.xml) stores radius in metres while its [leading equator tile](https://sbnarchive.psi.edu/pds4/cassini/satellite-dione.cassini.shape-models-maps/data/regionalleadingequator/topographyplus/leqs00294_topo_g.xml) stores elevation relative to 561.4 km.

The catalog also includes the primary [Dawn Vesta and Ceres grids](shapes.md#dawn), [New Horizons Pluto and Charon grids](shapes.md#pluto-and-charon), and [Phobos and Deimos meshes](shapes.md#martian-moons) used by the game. The mesh downloads are ZIP archives containing OBJ files. The [Ceres SPC V2 global radius](https://sbnarchive.psi.edu/pds4/dawn/dwarf_planet-ceres.dawn.shape-models-maps_v2.0/data/global/ceres_radius_g.xml) is an alternate model with absolute radii. Display reflectance inputs are documented separately in [reflectance.md](reflectance.md).

The catalog covers all 24 numerical inputs used by the terrain importers. Six are Dawn and New Horizons grids or Mars moon meshes. Another five are [GMT NetCDF grids](inner.md). The remaining 13 [outer moon survey downloads](outer.md#surveyed-elevations) include six from the automatic USGS scans. The GMT files use the `.grd` extension. The Io ZIP contains `IoDEM.cub` and the Titan ZIP contains `topo_4PPD_interp.cub`. The shared `GalileanArcMapFiles.zip` entry covers Ganymede and Callisto. Four Parekh stereo downloads are GeoTIFFs with numeric Figshare URLs. The [Voyager figure plates](uranian.md) and [image-only estimates](photos.md) are described in the reconstruction notes and excluded from this numeric catalog.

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

`--fetch` fills missing metadata under `target/terrain-archives`. Omit it to rebuild offline. Use `--cache` with an empty directory to refresh and review differences before replacing the snapshot. The scan also covers selected NAIF mission directories, five Cassini satellite bundles, selected [USGS Astropedia folders](https://asc-astropedia.s3.us-west-2.amazonaws.com/?list-type=2&delimiter=/) and [Europa regional DTMs](https://stac.astrogeology.usgs.gov/api/collections/galileo_usgs_photogrammetrically_controlled_dtms/items). The builder lists 19 additional products explicitly. With the [offline test dependencies](README.md#offline-verification), run `python3 -B tools/terrain/test_sources.py` to check the importer URLs against the snapshot.

In December, 252 downloads returned HTTP 200 to HEAD requests, including retries after rate limiting. For the other five, Figshare redirected to the expected filenames but its storage host rejected HEAD with HTTP 403. The cached files matched the pinned SHA-256 hashes and formats. Reachability alone does not establish suitability. Check the files and their labels before importing.

`--damit` adds **23,795 candidate records** from the [asteroid table](https://damit.cuni.cz/projects/damit/exports) in the December check. Each points to the object's page by internal ID, with empty format and download fields. Some records lack a shape solution. Check [DAMIT's model fields](https://damit.cuni.cz/pages/documentation) before using a light-curve fit for a silhouette. A `calibrated_size` of 1 means kilometres and 0 means unit volume. Such fits alone cannot establish crater depths.

For other releases check [USGS GeoSTAC](https://stac.astrogeology.usgs.gov/geostac/) and the [USGS inventories](https://fdp.astrogeology.usgs.gov/fdp/saturn/) by system. Before baking, record the source version, credits and reuse terms, coordinate frame, longitude direction, reference radius, units, valid footprint and effective resolution. Where only images exist, follow the [image reconstruction guide](photos.md).
