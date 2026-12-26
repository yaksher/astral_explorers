# Regional terrain on Mars and the Moon

[regional.csv.gz](regional.csv.gz) contains **4,846 terrain records** indexed in December 2026. The optional expanded index adds 200,517 stereo pairs. Counts include alternate formats and overlapping coverage. The [game atlas](README.md) does not stream these data.

| Series | Records | Source and interpretation |
|---|---:|---|
| NAC_DTM | 1,332 | [LROC cumulative index layout](https://pds.mcp.nasa.gov/data/store/img/lunar_reconnaissance_orbiter/pds4/lroc/lro-l-lroc-5-rdr/LROLRC_2001/INDEX/CUMINDEX.LBL). The 666 sites each have an IMG and a GeoTIFF. |
| NAC_IFPASP | 2,102 | LROC automated stereo DEMs. Check the good-pixel mask before blending. |
| WAC_GLD100 | 35 | LROC global lunar stereo model in multiple projections and scales. |
| HiRISE | 1,377 | [Mars Orbital Data Explorer](https://ode.rsl.wustl.edu/mars/pagehelp/Content/Missions_Instruments/Mars%20Reconnaissance%20Orbiter%20%28MRO%29/HiRISE/HiRISE%20DTM.htm) and the [USGS DTM inventory](https://stac.astrogeology.usgs.gov/api/collections/mro_hirise_socet_dtms). Join by full ID including revision. |
| CTX · optional | 44,628 | [USGS Mars Context Camera DTMs](https://stac.astrogeology.usgs.gov/docs/data/mars/ctxdtms/). Keep geoid-adjusted and unadjusted versions separate. |
| Kaguya · optional | 155,889 | [USGS lunar Terrain Camera DTMs](https://stac.astrogeology.usgs.gov/docs/data/moon/kaguyatc_dtms/), version 2 equatorial and both polar collections. |

## Locate a site offline

Search offline for Apollo 12 or Jezero crater. Arguments are body, latitude and east longitude, in degrees. Use −180° to 180° for longitude. The output lists product ID, nominal metres per pixel when available and a link to the elevation data or its archive record. Use `--strips` after building the expanded index below.

```sh
python3 -B tools/terrain/regional.py --at Moon -3.01 -23.42
python3 -B tools/terrain/regional.py --at Mars 18.44 77.45
```

A west bound greater than the east bound crosses the antimeridian. Archive rectangles can include gaps or span nearly every longitude near a seam or pole. Check the actual footprint and pixel validity.

For the [guided Lune approach](landing.md), run `python3 -B tools/terrain/regional.py --strips --at Moon -0.003775325 -98.21458938`. The three TC pairs near 261° east cover the site. The two matches near 180° east are spurious seam crossings.

- **record** points to a detached label, an IMG with embedded metadata, an ODE product page or a USGS STAC item. **m_per_pixel** is nominal sample spacing when supplied. Confirm the vertical reference, units and accuracy before merging.
- **primary** links to the mission file. For LROC GeoTIFFs the index lists the detached label. The builder uses its matching `.TIF` name. For HiRISE it keeps ODE's original IMG link. One tested Arizona IMG endpoint returned HTTP 500. Try **usgs_hirise** for a GeoTIFF when available.
- The builder matches 1,370 ODE products and 1,262 STAC records to the [USGS object listing](https://astrogeo-ard.s3-us-west-2.amazonaws.com/?list-type=2&prefix=mars/mro/hirise/controlled/dtm/). Some STAC links omit the stereo directory. The listing supplies 1,268 exact DTE file paths. Six revisions have only a file link, so their bounds remain blank. Hillshades, orthoimages and quality layers are excluded.

## Rebuild from metadata

Run [regional.py](../../tools/terrain/regional.py) with Python 3.9+ and curl. The default build reads about 170 MB of metadata, mostly the LROC table. The optional `--strips` adds roughly 50 MB. `--fetch` fills missing cache entries. Omit it to rebuild offline. Use a new `--cache` directory for a clean refresh. Review changes before replacing the snapshot.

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
