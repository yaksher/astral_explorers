# Terrain on the inner planets and Moon

These five globes use signed elevations in metres. They include the seabed on Earth. Each source model has global grid coverage. Parts of each model come from interpolation or estimation between observations. A valid grid cell says nothing about how close the nearest instrument measurement was.

## Sources and credits

The Generic Mapping Tools (GMT) project distributes filtered versions of the following global models. The bake uses its 6 arcminute pixel grids. The first column links to the processing notes for each grid. The last column gives the width × height and approximate equatorial cell spacing of the finest level shipped with the game.

| GMT product | Source and vertical reference | Game grid |
|---|---|---|
| [Mercury](https://www.generic-mapping-tools.org/remote-datasets/mercury-relief.html) | USGS and the NASA MESSENGER team, [MDIS global DEM v2](https://astrogeology.usgs.gov/search/map/mercury_messenger_global_dem_665m), Becker et al. (2016). The team matched features in overlapping camera views to estimate relief at 665 m spacing. Heights use the [2,439.4 km reference sphere](https://planetarydata.jpl.nasa.gov/img/data/messenger/MDIS/MDIS/messdem_1001/DOCUMENT/MSGR_DEM_SIS.PDF#page=14). | 1024 × 512, 15.0 km |
| [Venus](https://www.generic-mapping-tools.org/remote-datasets/venus-relief.html) | D. Sandwell (2012), 1 arcminute global grid derived from [NASA Magellan radar altimetry](https://pds.nasa.gov/ds-view/pds/viewProfile.jsp?dsid=MGN-V-RDRS-5-GDR-TOPOGRAPHIC-V1.0). We keep the zero of `Sandwell_Final_Topo_Venus_2012_meter`. GMT gives elevations without specifying an absolute reference radius for this derivative. | 1024 × 512, 37.1 km |
| [Earth](https://www.generic-mapping-tools.org/remote-datasets/earth-gebco.html) | [GEBCO Compilation Group (2025) GEBCO 2025 Grid](https://doi.org/10.5285/37c52e96-24ea-67ce-e063-7086abc05f29), 15 arcseconds, land, ice surface and ocean floor. The [compilation](https://www.gebco.net/data-products-gridded-bathymetry-data/gebco2025-grid) combines [SRTM15+ v2.7](https://doi.org/10.1029/2019EA000658) with Seabed 2030 regional data. Mean sea level is the nominal zero, with local differences in some shallow waters. | 2048 × 1024, 19.5 km |
| [Moon](https://www.generic-mapping-tools.org/remote-datasets/moon-relief.html) | USGS and NASA, [LRO LOLA March 2014 DEM](https://astrogeology.usgs.gov/search/map/moon_lro_lola_dem_118m). Laser altimetry at 118 m grid spacing, relative to a 1,737.4 km sphere. | 2048 × 1024, 5.3 km |
| [Mars](https://www.generic-mapping-tools.org/remote-datasets/mars-relief.html) | USGS [blended DEM v2](https://astrogeology.usgs.gov/search/map/mars_mgs_mola_mex_hrsc_blended_dem_global_200m), 200 m grid, relative to the Martian equipotential surface (areoid). NASA Mars Global Surveyor MOLA laser altimetry with ESA Mars Express HRSC stereo terrain from DLR and the HRSC team. | 2048 × 1024, 10.4 km |

Retain these credits with distributions. [USGS credits and use guidance](https://www.usgs.gov/information-policies-and-instructions/copyrights-and-credits) distinguish USGS-produced data from third-party materials. The [GEBCO terms](https://www.gebco.net/data-products/gridded-bathymetry/terms-of-use) allow adaptation and distribution, including commercial use, with acknowledgement. These are game derivatives. GEBCO, IHO and IOC do not endorse the game. Never use these data for navigation or safety at sea.

## One-arcminute Earth relief

The [GMT GEBCO 2025](https://www.generic-mapping-tools.org/remote-datasets/earth-gebco.html) one-arcminute grid is a filtered version of the [15-arcsecond release](https://doi.org/10.5285/37c52e96-24ea-67ce-e063-7086abc05f29). It supplies additional relief for surface rendering. Flight contact still uses the six-arcminute source above. Each 30° tile is named for its southwest corner. The first pixel is in the northwest. The signed JPEG 2000 samples arrive in Pillow’s unsigned 16-bit mode with 32,768 added. The [reader](../../tools/terrain/gebco.py) checks the signed header and removes this bias before assembly. Height alone cannot identify water. Some exposed land lies below sea level.

Run `python3 -B tools/terrain/gebco.py --fetch` with NumPy and Pillow built with OpenJPEG. Omit `--fetch` to use the local cache. The [72 checksums](../../tools/terrain/gebco.sha256) pin the inputs. See the [reconstruction check](../../tracker/51.md#one-arcminute-earth-relief) for the output digest and example cells.

## Other global and regional maps

These sources offer independent checks or higher local detail. The game uses one continuous model per world to avoid steps from mismatched vertical references and boundaries between surveys.

- **Mercury.** [MESSENGER MLA](https://pds-geosciences.wustl.edu/missions/messenger/mla.htm) laser tracks and polar products complement MDIS imagery. The [USGS inventory](https://fdp.astrogeology.usgs.gov/fdp/mercury/) lists the 250 m north polar model, 220 m DLR quadrangles H03 and H05, and earlier Mariner 10 stereo.
- **Venus.** [Magellan global topography](https://astrogeology.usgs.gov/search/map/venus_magellan_global_topography_4641m) uses a 6,051 km offset for converting its stored elevations to radii. Apply that convention only to that product. The [PDS stereo terrain archive](https://pds-geosciences.wustl.edu/missions/magellan/stereo_topography.htm) covers parts of the radar swaths in greater detail. The [inventory](https://fdp.astrogeology.usgs.gov/fdp/venus/) describes coverage limits.
- **Earth.** [NOAA ETOPO](https://www.ncei.noaa.gov/products/etopo-global-relief-model) offers global ice and bedrock variants. [Scripps SRTM15+](https://topex.ucsd.edu/pub/srtm15_plus/) includes source IDs. The [GEBCO grid catalogue](https://www.gebco.net/data-products/gridded-bathymetry-data) includes updated bathymetry and type IDs, and [USGS 3DEP](https://www.usgs.gov/faqs/what-types-elevation-datasets-are-available-what-formats-do-they-come-and-where-can-i-download) has regional US elevation tiles.
- **Moon.** [LOLA polar products](https://pds-geosciences.wustl.edu/missions/lro/lola.htm) and the [LOLA–Kaguya SLDEM2015 merge](https://astrogeology.usgs.gov/search/map/moon_lro_lola_selene_kaguya_tc_dem_merge_60n60s_59m) resolve different regions. The latter covers 60°S to 60°N. The [USGS inventory](https://fdp.astrogeology.usgs.gov/fdp/moon/) also lists GLD100, Kaguya LALT and older control networks.
- **Mars.** [MOLA MEGDR](https://pds-geosciences.wustl.edu/missions/mgs/megdr.html) provides global and polar grids. [HiRISE stereo DTMs](https://hirise.lpl.arizona.edu/dtm/about.php) and the [Gale crater merged DEM](https://astrogeology.usgs.gov/search/map/mars_msl_gale_merged_dem_1m) give local detail for selected sites.

## Reproduce the bake

From the repository root, use Python 3.12 with NumPy and h5py. The recorded run used NumPy 1.26.4 and h5py 3.11.0. No GMT installation is needed.

```sh
python3 -B tools/terrain/inner.py --fetch
python3 -B tools/terrain/test_inner.py
python3 -B tools/terrain/inner.py --out target/terrain-inner/repeat
for file in target/terrain-inner/repeat/*.dem; do
    cmp "$file" "content/terrain/$(basename "$file")" || exit 1
done
```

Only `--fetch` enables downloads. [The importer](../../tools/terrain/inner.py) pins the five SHA-256 hashes and exact GMT server paths. The approximately 40 MB of original grids stay in `target/terrain-inner/` or the directory given by `--cache`. GMT occasionally replaces products in place. If a hash changes, use a cached copy or review the new product, its terms, registration and elevation range before updating the pin.

Each 3600 × 1800 grid labels its first sample 179.95°W, 89.95°S. The importer checks every coordinate and rejects fill values. It reverses the latitude rows and decodes the NetCDF scale and offset before checking the metre range. Earth uses 1 m per source count. The four other grids use 0.5 m per count with offsets of +4000 m on Venus, +6000 m on Mars and zero elsewhere. The output top edge is 90°N, the left edge is 180°W and longitude increases eastward.

**Mercury registration.** The pinned 6′ GMT file places the floor of [Rachmaninoff](https://planetarynames.wr.usgs.gov/Feature/14653) near 123°W. The [USGS map](https://pubs.usgs.gov/sim/3404/sim3404_sheet2.pdf) gives the crater center as 302.63°W, or 57.37°E. Both [MDIS and laser models](archives.md#spherical-harmonic-models) locate the basin there. Shift the GMT raster by 1,800 columns before filtering. The [MDIS material](reflectance.md#mercury) already spans 180°W to 180°E. Repeat the [registration checks](../../tracker/51.md#mercury-longitude-registration) if the pinned file changes.

Each output cell averages overlapping source cells by spherical area, including fractions at the edges. [The atlas writer](../../tools/terrain/atlas.py) filters near the poles, builds the lower resolutions and then quantizes heights. GMT's own Gaussian filter and this averaging soften narrow crests, trenches and small islands. Interpolation and procedural detail cannot restore measured detail at those scales.

## Validation

A fresh download and an offline rebake produced byte-identical files. The tests cover spherical area weights, registration, rejection of changed input and ten signed elevation samples in the shipped files. Compare the landscape and vertical scale at the cell-average resolution.

| World | Finest level min to max in m | Quantization in m | Example cell in m |
|---|---:|---:|---|
| Mercury | −5330.25 to 4079.25 | 0.25 | Rachmaninoff basin, 27.65°N, 57.05°E · −5330.25 |
| Venus | −2792.5 to 10039.5 | 0.5 | Maxwell Montes, 64.75°N, 3.25°E · 10014.5 |
| Earth | −9921 to 6112.5 | 0.5 | Mariana Trench, 11.35°N, 142.2°E · −9470 |
| Moon | −8508.5 to 10437.5 | 0.5 | Apollo 11 region, 0.67°N, 23.47°E · −1903.5 |
| Mars | −8130 to 21047 | 1 | Olympus Mons, 18.65°N, 133.8°W · 19816 |
