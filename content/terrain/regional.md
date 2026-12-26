# Regional terrain on Mars and the Moon

[regional.csv.gz](regional.csv.gz) contains **7,586 terrain records** indexed in December 2026. The optional expanded index adds 200,517 stereo pairs. Counts include alternate formats, reference surfaces and overlapping coverage. The [game atlas](README.md) does not stream these data.

| Series | Records | Source and interpretation |
|---|---:|---|
| NAC_DTM | 1,332 | [LROC cumulative index layout](https://pds.mcp.nasa.gov/data/store/img/lunar_reconnaissance_orbiter/pds4/lroc/lro-l-lroc-5-rdr/LROLRC_2001/INDEX/CUMINDEX.LBL). The 666 sites each have an IMG and a GeoTIFF. |
| NAC_IFPASP | 2,102 | LROC automated stereo DEMs. Check the good-pixel mask before blending. |
| WAC_GLD100 | 35 | LROC global lunar stereo model in multiple projections and scales. |
| HiRISE | 1,377 | [Mars Orbital Data Explorer](https://ode.rsl.wustl.edu/mars/pagehelp/Content/Missions_Instruments/Mars%20Reconnaissance%20Orbiter%20%28MRO%29/HiRISE/HiRISE%20DTM.htm) and the [USGS DTM inventory](https://stac.astrogeology.usgs.gov/api/collections/mro_hirise_socet_dtms). Join by full ID including revision. |
| HRSC_areoid | 1,370 | [Mars Express HRSC level 4](https://ode.rsl.wustl.edu/mars/pagehelp/Content/Missions_Instruments/MEX/HRSC/DTMRDR.htm) heights above the areoid (`DA4`). |
| HRSC_spheroid | 1,370 | [The same strips](https://pds-geosciences.wustl.edu/mex/mex-m-hrsc-5-refdr-dtm-v1/mexhrs_2001/index/index.lbl) with heights above the reference spheroid (`DT4`). |
| CTX · optional | 44,628 | [USGS Mars Context Camera DTMs](https://stac.astrogeology.usgs.gov/docs/data/mars/ctxdtms/). Keep geoid-adjusted and unadjusted versions separate. |
| Kaguya · optional | 155,889 | [USGS lunar Terrain Camera DTMs](https://stac.astrogeology.usgs.gov/docs/data/moon/kaguyatc_dtms/), version 2 equatorial and both polar collections. |

## Locate a site offline

Search offline for Apollo 12 or Jezero crater. Arguments are body, latitude and east longitude, in degrees. Use −180° to 180° for longitude. The output lists product ID, series, nominal metres per pixel when available and a link to the elevation data or its archive record. Use `--strips` after building the expanded index below.

```sh
python3 -B tools/terrain/regional.py --at Moon -3.01 -23.42
python3 -B tools/terrain/regional.py --at Mars 18.44 77.45
```

A west bound greater than the east bound crosses the antimeridian. Archive rectangles can include gaps or span nearly every longitude near a seam or pole. Check the actual footprint and pixel validity.

For the [guided Lune approach](landing.md), run `python3 -B tools/terrain/regional.py --strips --at Moon -0.003775325 -98.21458938`. The three TC pairs near 261° east cover the site. The two matches near 180° east are spurious seam crossings.

- **record** points to a detached label, an IMG with embedded metadata, an ODE product page or a USGS STAC item. **m_per_pixel** is nominal sample spacing when supplied. Confirm the vertical reference, units and accuracy before merging.
- **primary** links to the mission file. For LROC GeoTIFFs the index lists the detached label. The builder uses its matching `.TIF` name. For HiRISE it keeps ODE's original IMG link. One tested Arizona IMG endpoint returned HTTP 500. Try **usgs_hirise** for a GeoTIFF when available.
- The builder matches 1,370 ODE products and 1,262 STAC records to the [USGS object listing](https://astrogeo-ard.s3-us-west-2.amazonaws.com/?list-type=2&prefix=mars/mro/hirise/controlled/dtm/). Some STAC links omit the stereo directory. The listing supplies 1,268 exact DTE file paths. Six revisions have only a file link, so their bounds remain blank. Hillshades, orthoimages and quality layers are excluded.

## Mars Express reference surfaces

The [HRSC file index](https://pds-geosciences.wustl.edu/mex/mex-m-hrsc-5-refdr-dtm-v1/mexhrs_2001/index/index.tab) contains stereo terrain and orthoimages. Match the two terrain suffixes to the NASA Orbital Data Explorer by exact file path. Thirty-two records cross the prime meridian with a misleading longitude span over 180°. Unwrap the polygon vertices and reported extrema about the observation center. Search results use the enclosing rectangle. A strip can still cross the antimeridian or span a wide arc near a pole.

For example, [H0010_0009_DA4](https://pds-geosciences.wustl.edu/mex/mex-m-hrsc-5-refdr-dtm-v1/mexhrs_2001/data/0010/h0010_0009_da4.img) references the GMM3 equipotential surface. [H0010_0009_DT4](https://pds-geosciences.wustl.edu/mex/mex-m-hrsc-5-refdr-dtm-v1/mexhrs_2001/data/0010/h0010_0009_dt4.img) references a 3,396 km sphere. Both have 1,112 × 4,054 big-endian signed 16-bit heights in metres, missing value −32,768 and 50 m sample spacing in a sinusoidal projection. Read each embedded label before merging. Jezero crater has both versions of H0988_0000 at 75 m and H5270_0000 at 50 m.

Separate multi-orbit products include [DLR HMC30](https://hrscteam.dlr.de/public/data/regionaldtms.php), for example the [MC11E mosaics](https://hrscteam.dlr.de/public/data/HMC30/quads.php?quad=mc11e), and the [30 m Gale crater mosaic](https://zenodo.org/records/5808354). The single-orbit count excludes these products. The DLR file host was unavailable during the index build.

## Rebuild from metadata

Run [regional.py](../../tools/terrain/regional.py) with Python 3.9+ and curl. The default build reads about 190 MB of metadata, mostly the LROC table. The optional `--strips` adds roughly 50 MB. `--fetch` fills missing cache entries. Omit it to rebuild offline. Use a new `--cache` directory for a clean refresh. Review changes before replacing the snapshot.

```sh
python3 -B tools/terrain/test_regional.py
python3 -B tools/terrain/regional.py --fetch
python3 -B tools/terrain/regional.py --fetch --strips
```

Outputs are `target/terrain-regional/regional.csv.gz` and `target/terrain-regional/all.csv.gz` respectively. Add `--strips` to either search example to include CTX and Kaguya. These series store **record** links because file conventions vary. Pass one record to `--resolve` to print the current elevation asset URLs without downloading the raster.

```sh
python3 -B tools/terrain/regional.py --fetch --resolve \
  'https://stac.astrogeology.usgs.gov/api/collections/mro_ctx_controlled_usgs_dtms/items/B01_009842_1753_XN_04S063W__P21_009130_1753_XI_04S063W'
```

The December check reproduced the compressed snapshot byte-for-byte from cache. Representative LROC files and three corrected HiRISE GeoTIFF URLs responded to HEAD. Individual CTX and Kaguya records resolved to DEM URLs. These checks sample availability and leave raster validation to import time.
