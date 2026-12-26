# Vesta, Ceres, Mars’s moons, Pluto and Charon

Each globe has 1024 × 512 samples at the finest [atlas level](README.md). Heights are signed metres above the [game’s reference sphere](../../src/system.rs). This includes the flattening of Vesta and Ceres and the irregular shapes of the Martian moons. The table gives equatorial cell spacing on that sphere and the range of the finest stored grid before the game adds local terrain.

| Body | Reference radius | Equatorial spacing | Stored metres | Primary source |
|---|---:|---:|---:|---|
| Vesta | 262.7 km | 1.61 km | −50,678 to +30,128 | [Dawn FC2 stereo terrain](https://sbn.psi.edu/pds/resource/dawn/dwnvfcshape.html) |
| Ceres | 469.7 km | 2.88 km | −27,456 to +17,267 | [Dawn FC2 stereo terrain](https://sbn.psi.edu/pds/resource/dawn/dwncfcshape.html) |
| Phobos | 11.08 km | 68 m | −3,025 to +2,766 | [Ernst et al. global mesh v004](https://sbmt.jhuapl.edu/shared-files/files/phobos_g_018m_spc_obj_0000n00000_v004.lbl) |
| Deimos | 6.2 km | 38 m | −2,084 to +2,426 | [Ernst et al. global mesh v002](https://sbmt.jhuapl.edu/shared-files/files/deimos_g_020m_spc_obj_0000n00000_v002.lbl) |
| Pluto | 1,188.3 km | 7.29 km | −3,777 to +5,591 | [New Horizons terrain](https://pds-smallbodies.astro.umd.edu/holdings/nh-p_psa-lorri_mvic-5-geophys-v1.0/data/dtm/nh_pluto_dtm.lbl) and [mosaic](https://pds-smallbodies.astro.umd.edu/holdings/nh-p_psa-lorri_mvic-5-geophys-v1.0/data/mosaic/nh_pluto_mosaic.lbl) |
| Charon | 606 km | 3.72 km | −13,917 to +6,676 | [New Horizons terrain](https://pds-smallbodies.astro.umd.edu/holdings/nh-p_psa-lorri_mvic-5-geophys-v1.0/data/dtm/nh_charon_dtm.lbl) and [mosaic](https://pds-smallbodies.astro.umd.edu/holdings/nh-p_psa-lorri_mvic-5-geophys-v1.0/data/mosaic/nh_charon_mosaic.lbl) |

## Dawn

Credit NASA, the Dawn team and the German Aerospace Center (DLR). The high-altitude mapping orbit (HAMO) models use stereophotogrammetry. Their global projections include interpolated areas near the poles. The [importer](../../tools/terrain/shapes.py) reads the PDS3 cylindrical products after three header records, excludes signed big-endian 16-bit value −32768 and computes spherical area averages over the valid data.

- **Vesta** uses Preusker et al. (2016), [DAWN-A-FC2-5-VESTADTMSPG-V1.0](https://sbnarchive.psi.edu/pds3/dawn/fc/DWNVSPG_2/CATALOG/FC2_VESTA_HAMO_DTM_SPG_DS.CAT). About 95% direct coverage, 23,040 × 11,521 nodes at 64 per degree, approximately 70 m spacing. Each count adds 2 m to 255,000 m. Both polar rows contain constant radii. The attached label on `VE_HAMO_G_00N_330E_EQU_DTM.IMG` gives a 330°E center in the Claudia double-prime system. The catalog narrative says 30°E. The label puts [Marcia crater](https://planetarynames.wr.usgs.gov/Feature/14882) at 8.98°N, 339.55°E. The resulting floor lies about 8 km below the nearby rim.
- **Ceres** uses Roatsch et al. (2016), [DAWN-A-FC2-5-CERESHAMODTMSPG-V1.0](https://sbnarchive.psi.edu/pds3/dawn/fc/DWNCHSPG_2/CATALOG/FC2_CERES_HAMO_DTM_SPG_DS.CAT). About 98% direct coverage, 21,600 × 10,800 cells over 0° to 360°E, approximately 137 m spacing. Each count adds 1 m to 470,000 m. One missing south polar scanline in `CE_HAMO_G_00N_180E_EQU_DTM.IMG` leaves over 99.77% of each affected atlas cell’s area available. The valid portion supplies the average. [Ahuna Mons](https://planetarynames.wr.usgs.gov/Feature/15409) rises about 4 km above nearby terrain.

A steep line around 36° S, 247° E coincides with [Urvara's northern scarp](https://www.nature.com/articles/s41467-022-28570-8). The signed height falls 3.75 km toward the basin between 35.5° and 36.5° S. The [separate SPC radius grid](https://sbnarchive.psi.edu/pds4/dawn/dwarf_planet-ceres.dawn.shape-models-maps_v2.0/data/global/ceres_radius_g.xml) gives a 3.33 km drop on the same cells. Both grids also show a drop of over 4 km eastward at 4° N from 344° to 346° E, on the western side of [Rongo](https://planetarynames.wr.usgs.gov/Feature/15343). The model retains both scarps. The two reconstructions share Dawn imagery.

The polar projections repackage the global models. Other products include [pre-Dawn Vesta meshes](https://naif.jpl.nasa.gov/pub/naif/generic_kernels/dsk/asteroids/vesta/), the [Ceres SPC shape model](https://pds.nasa.gov/ds-view/pds/viewProfile.jsp?dsid=DAWN-A-FC2-5-CERESSHAPESPC-V1.0), [seven low-altitude Ceres regions](https://dawngis.dlr.de/data/Ceres/dtm_ceres.php) and [polar crater models](https://doi.org/10.26033/pg55-5p20). The global stereo products give a consistent height reference across landing sites. DLR also credits Jaumann, Preusker et al. (2017), *Topography and Geomorphology of the Interior of Occator Crater on Ceres*, LPSC 48, abstract 1440.

## Martian moons

Credit C. M. Ernst et al. (2023), [High-resolution shape models of Phobos and Deimos from stereophotoclinometry](https://doi.org/10.1186/s40623-023-01814-7), and the Johns Hopkins University Applied Physics Laboratory [Small Body Mapping Tool](https://sbmt.jhuapl.edu/shared-files/). The updated global meshes have 12,582,912 triangles at about 18 m spacing on Phobos and 3,145,728 at about 20 m on Deimos. Imaging quality varies across each surface. In particular, Deimos’s side facing away from Mars has limited image coverage.

The mesh coordinates are kilometres in a right-handed body frame. +X points toward Mars, +Y is 90°E and +Z is north. The importer casts four rays per output cell and retains the outermost intersection on each ray. This loses any recessed surfaces hidden along the same radial direction. It checks complete coverage and compares the reconstructed volume with the mesh header. The final grids give 5,693.285 km³ and 1,033.259 km³, respectively, both within two parts per million of the source volumes. [Stickney](https://planetarynames.wr.usgs.gov/Feature/5707) lies around 49°W on Phobos.

The SBMT archive also has coarser meshes and 10 m regional Phobos maps. Earlier solutions include [Thomas optical models](https://sbn.psi.edu/pds/resource/oshape.html), the [Gaskell Phobos model](https://sbn.psi.edu/pds/resource/phobosshape.html) and [Willner et al. Phobos topography](https://naif.jpl.nasa.gov/pub/naif/generic_kernels/dsk/satellites/phobos_2014_09_22.cmt). We use one global solution per moon to keep the origin and prime meridian consistent.

## Pluto and Charon

Credit NASA, Johns Hopkins University Applied Physics Laboratory, Southwest Research Institute and the New Horizons geology and geophysics team. A. Stern (2018), [NH-P/PSA-LORRI/MVIC-5-GEOPHYS-V1.0](https://pds-smallbodies.astro.umd.edu/holdings/nh-p_psa-lorri_mvic-5-geophys-v1.0/catalog/dataset.cat), PDS Small Bodies Node. The LORRI and MVIC products have 300 m equatorial pixels. Pluto’s 24,888 × 12,444 samples start at 0°E. Charon’s 12,693 × 6,347 samples start at 180°W. The grids run north to south with longitude increasing eastward.

Use the binary32 little-endian terrain values directly in metres, masking bit pattern `FF7FFFFB`. The catalog prose says kilometres, but both image labels specify `UNIT = "m"`. The raw extrema agree with their labelled metre ranges, including Charon’s roughly 14 km deep [Caleuche Chasma](https://planetarynames.wr.usgs.gov/Feature/15732). Pluto’s [Sputnik Planitia](https://planetarynames.wr.usgs.gov/SearchResults?Feature+Type=31_Planitia%2C+planitiae&Target=149_Pluto) is about 1.1 km below the reference sphere at its center.

The catalog describes direct stereo products over about 30% of each world. The combined grids also draw on limb profiles and other constraints. Their valid areas below include all non-null samples. The [area resampler](../../tools/terrain/grid.py) respects partial cells and fades the terrain over six cells at survey edges. The [mosaic estimate](photos.md) fills the remaining weight wherever relative brightness is available. Brightness zero marks missing imagery. The 450 m Pluto and 650 m Charon displacement limits are game choices. Albedo, shadows and image joins can produce false relief.

| World | Valid terrain area | Valid mosaic area | Terrain weight | Estimated weight | Procedural remainder |
|---|---:|---:|---:|---:|---:|
| Pluto | 45.24% | 76.86% | 44.67% | 32.66% | 22.67% |
| Charon | 44.31% | 73.99% | 43.77% | 29.61% | 26.62% |

The first two columns overlap. The last three integrate the blend weights over the sphere. Both south polar regions remain unobserved in these products. The same PDS release includes Bond albedo maps. Those describe reflectance. [GMT’s Pluto relief grids](https://www.generic-mapping-tools.org/remote-datasets/pluto-relief.html) offer lower-resolution alternatives.

## Reproduce and verify

Use Python 3.11 or newer with NumPy and curl on PATH. The recorded run used Python 3.13 and NumPy 2.4.2. Only `--fetch` enables downloads. The eight SHA-256 pins in [shapes.py](../../tools/terrain/shapes.py) cover the full PDS files and original SBMT ZIPs. The complete cache takes about 3.0 GiB under `target/terrain-shapes/`. Select `--cache` to put it elsewhere, or use repeated `--world` arguments to rebuild selected bodies.

```sh
python3 -B tools/terrain/shapes.py --fetch --out target/terrain-shapes/repeat
for file in target/terrain-shapes/repeat/*.dem; do
    cmp "$file" "content/terrain/$(basename "$file")" || exit 1
done
python3 -B tools/terrain/test_grid.py
python3 -B tools/terrain/test_shapes.py
```

Keep these credits and the processing notes with derivatives. See [PDS citation guidance](https://pds.nasa.gov/datastandards/citing/) and [NASA media guidance](https://www.nasa.gov/nasa-brand-center/images-and-media/). The SBMT download page and product labels give provenance without an explicit standalone license for these revised meshes. Check provider terms before wider distribution. The game ships derived radial samples only.
