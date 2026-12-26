# Regional terrain on Mars and the Moon

[regional.csv.gz](regional.csv.gz) contains **7,586 terrain records** indexed in December 2026. The separate [stereo strip index](strips.csv.gz) adds 200,517 pairs. Together the two offline indexes contain 208,103 records. Counts include alternate formats, reference surfaces and overlapping coverage. The [game atlas](README.md) does not stream these data.

| Series | Records | Source and interpretation |
|---|---:|---|
| NAC_DTM | 1,332 | [LROC cumulative index layout](https://pds.mcp.nasa.gov/data/store/img/lunar_reconnaissance_orbiter/pds4/lroc/lro-l-lroc-5-rdr/LROLRC_2001/INDEX/CUMINDEX.LBL). The 666 sites each have an IMG and a GeoTIFF. |
| NAC_IFPASP | 2,102 | LROC automated stereo DEMs. Check the good-pixel mask before blending. |
| WAC_GLD100 | 35 | LROC global lunar stereo model in multiple projections and scales. |
| HiRISE | 1,377 | [Mars Orbital Data Explorer](https://ode.rsl.wustl.edu/mars/pagehelp/Content/Missions_Instruments/Mars%20Reconnaissance%20Orbiter%20%28MRO%29/HiRISE/HiRISE%20DTM.htm) and the [USGS DTM inventory](https://stac.astrogeology.usgs.gov/api/collections/mro_hirise_socet_dtms). Join by full ID including revision. |
| HRSC_areoid | 1,370 | [Mars Express HRSC level 4](https://ode.rsl.wustl.edu/mars/pagehelp/Content/Missions_Instruments/MEX/HRSC/DTMRDR.htm) heights above the areoid (`DA4`). |
| HRSC_spheroid | 1,370 | [The same strips](https://pds-geosciences.wustl.edu/mex/mex-m-hrsc-5-refdr-dtm-v1/mexhrs_2001/index/index.lbl) with heights above the reference spheroid (`DT4`). |
| CTX · strips | 44,628 | [USGS Mars Context Camera DTMs](https://stac.astrogeology.usgs.gov/docs/data/mars/ctxdtms/). Keep geoid-adjusted and unadjusted versions separate. |
| Kaguya · strips | 155,889 | [USGS lunar Terrain Camera DTMs](https://stac.astrogeology.usgs.gov/docs/data/moon/kaguyatc_dtms/), version 2 equatorial and both polar collections. |

The Moon search also checks [86 polar footprints](lunar_polar.csv) from the [direct download list](catalog.csv). These products already count toward the catalog total.

## Locate a site offline

Search offline for Apollo 12 or Jezero crater. Arguments are body, latitude and east longitude, in degrees. Use −180° to 180° for longitude. The output lists product ID, series, nominal metres per pixel when available and a link to the elevation data or its archive record. Add `--strips` to include the stereo strip index. Results start with the finest stated spacing. Unknown spacings come last. Use `--max-spacing` in metres to restrict results to known spacings at or under that value.

```sh
python3 -B tools/terrain/regional.py --at Moon -3.01 -23.42
python3 -B tools/terrain/regional.py --at Mars 18.44 77.45
python3 -B tools/terrain/regional.py --strips --at Moon -0.003775325 -98.21458938 --max-spacing 20
```

A west bound greater than the east bound crosses the antimeridian. Archive rectangles can include gaps or span nearly every longitude near a seam or pole. Check the actual footprint and pixel validity.

The last query finds the 18.99383 m Kaguya strip used for the [guided Lune approach](landing.md). Remove the spacing limit to include the two overlapping comparison strips and broader WAC surveys. The two other TC pairs near 180° east appear at longitude 180° instead.

- **record** points to a detached label, an IMG with embedded metadata, an ODE product page or a USGS STAC item. **m_per_pixel** is nominal sample spacing when supplied. Confirm the vertical reference, units and accuracy before merging.
- **primary** links to the mission file. For LROC GeoTIFFs the index lists the detached label. The builder uses its matching `.TIF` name. For HiRISE it keeps ODE's original IMG link. One tested Arizona IMG endpoint returned HTTP 500. Try **usgs_hirise** for a GeoTIFF when available.
- The builder matches 1,370 ODE products and 1,262 STAC records to the [USGS object listing](https://astrogeo-ard.s3-us-west-2.amazonaws.com/?list-type=2&prefix=mars/mro/hirise/controlled/dtm/). Some STAC links omit the stereo directory. The listing supplies 1,268 exact DTE file paths. Six revisions have only a file link, so their bounds remain blank. Hillshades, orthoimages and quality layers are excluded.

## Lunar polar coverage

Find the 5 m Amundsen Rim grids and the northern cap with

```sh
python3 -B tools/terrain/regional.py --at Moon -84.225586 69.303844 --max-spacing 5
python3 -B tools/terrain/regional.py --at Moon 88.2 -155 --max-spacing 5
```

The first search returns the DM1 LOLA surface and the 2022 Artemis candidate region A300. The second returns the 5 m northern GDR. Use the source labels and error maps to evaluate a site. The index tests for possible coverage, including interpolated or masked cells. Many Artemis sites share a footprint with their base laser survey.

| Series | Files | Footprint source |
|---|---:|---|
| LOLA_GDR | 38 | [Polar maps of both hemispheres](https://ode.rsl.wustl.edu/moon/pagehelp/Content/Missions_Instruments/Lunar%20Reconnaissance%20Orbiter%20%28LRO%29/LOLA/GDR/GDRDEM.htm) using the grid dimensions, offsets, latitude range and scale of each [PDS label](https://imbrium.mit.edu/DATA/LOLA_GDR/POLAR/IMG/LDEM_875N_5M.LBL). |
| LOLA_south | 8 | [Adjusted south polar grids](https://pgda.gsfc.nasa.gov/products/90) at 10 to 240 m. |
| LOLA_site | 27 | [Local laser surfaces](https://pgda.gsfc.nasa.gov/products/78) at 5 m. The index includes both Site20 versions. |
| NAC_SfS | 13 | [Camera shape from shading](https://pgda.gsfc.nasa.gov/products/104). Each [download](https://zenodo.org/records/17954508) includes a projected region boundary and a 5 m elevation file. Check the illumination and uncertainty layers. |

[lunar_polar.py](../../tools/terrain/lunar_polar.py) projects the target onto the hemisphere's polar stereographic plane with sphere radius 1,737,400 m and central meridian 0°. It checks the projected rectangle in metres. For caps, it also restricts the search to advertised latitudes, excluding the square image corners beyond that range. Spacing is in the projection, true at the pole. Local sites use the full rectangle. Check reference frames before aligning grids.

To reproduce the snapshot with Python 3 and curl, run

```sh
python3 -B tools/terrain/lunar_polar.py --fetch
cmp target/terrain-archives/pgda-check/lunar_polar.csv content/terrain/lunar_polar.csv
```

About 4.8 MB of metadata suffices. The builder reads 38 detached labels, the georeferencing fields of 35 classic TIFF or BigTIFF files, and the ZIP directory and CRC-checked README for each of 13 sites. Use a new `--cache` path for a fresh download. Omit `--fetch` to reuse cached data. Set `--out` to change the output path.

## CTX and Kaguya coverage

The reference footprints are search aids. The [USGS STAC](https://stac.astrogeology.usgs.gov/api/) ground sample distances are rounded to five decimal places in metres. On the 437 footprints whose reported bounding boxes span over 180°, the builder also reads the polygon rings. It wraps 266 rectangles across the dateline and keeps 171 broad or polar rectangles at full longitude. A ring enclosing a pole reaches ±90° even when its vertices stop short. Check the raster, error layer and mask at the intended coordinates.

CTX intervals range from 20 to 35.96 m. The Kaguya equatorial median is 31.59 m. The index preserves 388 unusually coarse Kaguya records above 1 km per pixel. For example [TC 01689 at 42° south](https://stac.astrogeology.usgs.gov/api/collections/kaguya_terrain_camera_usgs_dtms_v2_equi/items/TC1W2B0_01_01689S427E3594__TC2W2B0_01_01689S416E3594) reports 8,947.83 m and a 2 × 1,220 grid in its projection metadata. Screen for nominal resolution before importing.

## Mars Express reference surfaces

The [HRSC file index](https://pds-geosciences.wustl.edu/mex/mex-m-hrsc-5-refdr-dtm-v1/mexhrs_2001/index/index.tab) contains stereo terrain and orthoimages. Match the two terrain suffixes to the NASA Orbital Data Explorer by exact file path. Thirty-two records cross the prime meridian with a misleading longitude span over 180°. Unwrap the polygon vertices and reported extrema about the observation center. Search results use the enclosing rectangle. A strip can still cross the antimeridian or span a wide arc near a pole.

For example, [H0010_0009_DA4](https://pds-geosciences.wustl.edu/mex/mex-m-hrsc-5-refdr-dtm-v1/mexhrs_2001/data/0010/h0010_0009_da4.img) references the GMM3 equipotential surface. [H0010_0009_DT4](https://pds-geosciences.wustl.edu/mex/mex-m-hrsc-5-refdr-dtm-v1/mexhrs_2001/data/0010/h0010_0009_dt4.img) references a 3,396 km sphere. Both have 1,112 × 4,054 big-endian signed 16-bit heights in metres, missing value −32,768 and 50 m sample spacing in a sinusoidal projection. Read each embedded label before merging. Jezero crater has both versions of H0988_0000 at 75 m and H5270_0000 at 50 m.

Separate multi-orbit products include [DLR HMC30](https://hrscteam.dlr.de/public/data/regionaldtms.php), for example the [MC11E mosaics](https://hrscteam.dlr.de/public/data/HMC30/quads.php?quad=mc11e), and the [30 m Gale crater mosaic](https://zenodo.org/records/5808354). The single-orbit count excludes these products. The DLR file host was unavailable during the index build.

## Rebuild from metadata

Run [regional.py](../../tools/terrain/regional.py) with Python 3.9+ and curl. The default build reads about 190 MB of metadata, mostly the LROC table. The separate `--strips` build reads roughly 62 MB. `--fetch` fills missing cache entries. Omit it to rebuild offline. Use a new `--cache` directory for a clean refresh. Review changes before replacing the snapshot.

```sh
python3 -B tools/terrain/test_regional.py
python3 -B tools/terrain/regional.py --fetch
python3 -B tools/terrain/regional.py --fetch --strips
```

Outputs are `target/terrain-regional/regional.csv.gz` and `target/terrain-regional/strips.csv.gz` respectively. To search a newly built file by itself, pass its path with `--out` and the desired `--at` coordinates. The CTX and Kaguya entries store **record** links because file conventions vary. Pass one record to `--resolve` to print the current elevation asset URLs without downloading the raster.

```sh
python3 -B tools/terrain/regional.py --fetch --resolve \
  'https://stac.astrogeology.usgs.gov/api/collections/mro_ctx_controlled_usgs_dtms/items/B01_009842_1753_XN_04S063W__P21_009130_1753_XI_04S063W'
```

The December check reproduced the compressed snapshot byte-for-byte from cache. Representative LROC files and three corrected HiRISE GeoTIFF URLs responded to HEAD. Individual CTX and Kaguya records resolved to DEM URLs. These checks sample availability and leave raster validation to import time.
