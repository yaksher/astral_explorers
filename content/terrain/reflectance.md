# Surface reflectance sources

These data supply terrain color or relative albedo. Elevation comes from the [height maps](README.md). All output grids run north to south and −180° to 180° east. Each uses the elevation grid's pixel registration and body-fixed axes.

## Rendering and replay

The [native hosts](../../native/terrain_maps.h) validate the embedded images at startup. They upload surface color and slope maps together on the first terrain draw for a body. The two most recently drawn bodies stay resident. The largest pair of color pyramids occupies 32 MiB. A third body replaces the older pair of textures after both uploads succeed. See [residency and readback checks](../../tracker/51.md#terrain-texture-residency). The terrain draw binds one surface image for the primary flight body or the [selected chart surface](../../tracker/51.md#terrain-detail-on-focused-moons). A resolved body in Focus View takes priority at the chart pivot. Otherwise the largest visible globe gets the slot. Other bodies retain their vertex palettes. The body identifier selects the texture independently of the palette, so Vesta and Callisto can share colors without sharing features. The image bytes stay out of frame recordings. Replay with the same set of embedded maps.

Both hosts read the first vertex of each 9 × 9 patch to choose a fragment shader. Earth and the Moon each have a dedicated version. Draws containing only the other worlds share a third. Mixed charts that include Earth or the Moon use the combined shader. The four versions share vertex data, bindings and a single draw per scene. Metal sets a function constant and Vulkan builds four modules from the same source. See [lunar timing and image checks](../../tracker/51.md#terrain-shader-specialization).

The [terrain shader](../../native/terrain.metal) computes the angular width of a pixel before the longitude wrap and blends adjacent levels. Longitude repeats and latitude clamps. The observed field replaces orbital grain where coverage is complete and a pixel spans a texel. The local rock, edit and launch-site treatments remain. On Earth the mosaic fades in from 28 to 790 metres per pixel, outside the launch island. Where it agrees with the local shoreline, most of the transition takes place by 165 metres per pixel. On Mars the bright part of the polar belts supplies an estimated ice mask. These display choices have no effect on contact.

All 21 solid worlds have a separate surface material. The shader uses warm rock tints for the Mars moons, a weak radar contrast on Venus and near-infrared brightness on dry Titan terrain. For Deimos, Miranda, Titania, Triton, Pluto and Charon, the camera coverage ends partway across the globe. In gaps the renderer samples the 32 × 16 level, or a coarser one if needed. Dividing this low-frequency color by its valid fraction lets nearby hues fade across the boundary. With little nearby coverage the local procedural palette takes over. The orbital grain fades from 46% strength in large gaps to 23% where that coarse level has substantial coverage. This estimate is for display only. It leaves the mask, terrain heights and original color values intact. See the [paired renderer checks](../../tracker/51.md#surface-materials-on-all-solid-worlds).

### Relief between mesh vertices

On a cache miss, the [slope generator](../../src/platform/terrain_maps/slopes.rs) takes centered east and south differences at each resolution of the global DEM. It uses physical distances, wraps longitude, flattens the two polar rows and attenuates unsupported stencils with the coverage mask. The two components use the red and green channels, with 128 representing zero. A nonlinear scale reserves precision for gentle slopes. Metal and Vulkan retain two worlds for switching between flight and a chart target. Two 2,048-wide RG8 pyramids occupy 10.67 MiB. In blue and alpha the Moon carries [two local grids](landing.md#local-slope-lighting), Earth carries [color differences](#earth), and Titan carries [polar shorelines](titan.md#rendering-and-contact) at 1,024 wide. The largest pair of slope textures uses 21.33 MiB, excluding staging, alignment and resources still in flight. The slope data is generated at runtime.

Where the mesh spacing exceeds the pixel footprint, the shader subtracts the slope at the estimated mesh scale from the slope at pixel scale. It transforms the difference back to the scene's axes before lighting. The mesh supplies the longer wavelengths and local edits. Filtering uses the chart's lens-adjusted terrain angle and a half-degree estimate in flight. The effect fades out at fresh cuts and the launch site, and skips open water and undersampled detail. It affects neither physics nor silhouettes. [Measurements and checks](../../tracker/51.md#lighting-between-terrain-vertices) include the additional GPU cost.

### Local texture

The [ground shader](../../native/terrain.metal) bakes two repeatable noise channels on a 96³ grid. Both renderers clamp and round them to 8-bit levels before filtering. The first three layers establish large-scale variation. The four finer layers follow two independent paths so each sample depends on at most four previous ones. Folding the position into a 32 m interval before the fine rotations retains precision. The integer rotations move by whole texture periods at that boundary. The fine displacements are bounded to limit amplification of small interpolation errors. All seven layers still fade out as the pixel footprint grows. These are color variations only. See the [close-up checks](../../tracker/51.md#close-up-ground-grain).

### Image checks

Run the [image check](../../benchmarks/frame/terrain_images.py) with Python, NumPy and Pillow. With one executable the check compares 46 fresh captures with three replays each. It also replays two lunar frames with a test Sun 23° above the horizon. Pass a second executable from the same revision to compare a 140-pixel-radius sample on each globe and a 430 × 230 terrain sample in flight. The cross-backend threshold is two RGB counts per channel on every world. The test uses the 1440 × 900 layout. Use `--case mercury-lit` for Caloris, `--case mars-seam` for the longitude wrap or `--case mars-pole` for the pole. Use `--case rim --case regional --case landed` to check the [lunar approach](landing.md).

```sh
python3 -B benchmarks/frame/terrain_images.py target/metal/release/astral-explorers --compare target/vulkan/release/astral-explorers
python3 -B benchmarks/frame/terrain_images.py target/metal/release/astral-explorers --compare target/vulkan/release/astral-explorers --panel --case ascent --case regional --case landed
```

`--panel` switches to 3456 × 2234. It checks a 340-pixel-radius sample on a globe and a 904 × 590 area starting at (2176, 1060) to the right of the cabin in flight. This catches differences in fine grain that can disappear at lower resolution.

The closer views with a `-lit` suffix use radii of 245 and 600 pixels respectively at the two resolutions. Io, Europa, Miranda, Titania, Triton, Pluto and Charon also require at most 0.5% of sampled pixels to clip at 255 in any channel. The Titania check samples the unseen north separately to catch a return of Europa's strong blue fissures.

Use `--globes` to run the 21 [isolated terrain views](README.md#inspect-a-globe) at Ultra quality, or `--case titania-globe` to select one. This mode checks the entire frame, including the limb. It also requires a lit center and a two-pixel border of uniform background. The capture reserves a negative chart atmosphere key for this view. Both hosts compute the terrain lens once per draw in `terrain_vertex_scene`. The final four floats of its vertex-only copy carry the projected center and scales. The original frame, fragment and tree inputs stay intact. This keeps reciprocal rounding from shifting samples along ridges or the limb.

The [survey boundary check](../../tracker/51.md#grain-across-partial-camera-coverage) compares two patches in each Deimos, Pluto and Charon close-up. It measures the standard deviation of the difference between pixel brightness and the four-neighbor mean, at a separation of three pixels on a 900-pixel-high frame. The fill must retain 45% to 180% of the fine contrast in the adjacent measured patch.

## Rebuild

Use Python 3.11+ with NumPy and Pillow, SciPy for Earth and the Mars moons, OpenJPEG support in Pillow for Earth, and curl for the first download. The [source decoders](../../tools/terrain/reflectance.py) and [material writer](../../tools/terrain/materials.py) pin the SHA-256 of each input. `--fetch` retrieves missing sources. Omit it to use the local cache. The writer stages outputs under `target/terrain-materials` by default. Review them before replacing the checked-in versions.

```sh
python3 -B tools/terrain/materials.py --fetch
python3 -B tools/terrain/test_reflectance.py
python3 -B tools/terrain/test_materials.py
python3 -B tools/terrain/test_earth.py
for f in content/terrain/*.alb content/terrain/earth.chroma; do cmp "$f" "target/terrain-materials/${f##*/}" || exit 1; done
```

An ALB file starts with the three ASCII letters, version byte 1, then little-endian unsigned 16-bit width and channel count. Levels use the [same spherical filtering and offsets as DEM](README.md#dem-file-version-1), from full resolution to 8 × 4, with one unsigned byte per channel. Earth uses two images described below. Io, Ganymede, Pluto, Charon and Triton store RGB multiplied by photographic support, followed by that support. Venus, Deimos, Miranda and Titania store two channels. The first is brightness multiplied by coverage and the second is coverage. The other files have one channel. Where a single-channel mosaic has gaps, the filter fades to the nearest available latitude mean. No fill is a new observation.

## Earth

NASA Earth Observatory’s [Blue Marble Next Generation](https://science.nasa.gov/earth/earth-observatory/blue-marble-next-generation/), by Reto Stöckli, supplies the [July 2004 unshaded GeoTIFF](https://assets.science.nasa.gov/content/dam/science/esd/eo/images/bmng/bmng-base/july/world.200407.3x21600x10800_geo.tif). The 21,600 × 10,800 EPSG:4326 RGB image is contrast enhanced. Residual clouds and snow can be ambiguous. See the [technical description](https://earthobservatory.nasa.gov/ContentFeature/BlueMarble/bmng.pdf) and [NASA imagery reuse guidance](https://science.nasa.gov/earth/faq/).

The [material builder](../../tools/terrain/earth.py) integrates the mosaic and the [one-arcminute GEBCO bed](inner.md#one-arcminute-earth-relief) by spherical area. The [NASA SVS land mask](https://science.nasa.gov/svs/draining-the-oceans/) ([4096 × 2048 PNG](https://assets.science.nasa.gov/content/dam/science/cds/svs/a000000/a003400/a003487/landmask4K.png)) distinguishes inland lakes from land below sea level. Narrow waterways, coastlines and ice margins can differ between sources. The renderer keeps the July colors at large scales. Ground cover, slope and a latitude-dependent snow line take over at close range. Contact uses the [flight grid](inner.md) and the game’s launch island.

Two local height averages add gentle ridge and valley contrast without a fixed light direction. Depth controls the broad transition from shoals to deep water. The source color adds reef detail. Sun glint varies with viewing angle and a filtered three-dimensional roughness field anchored to Earth. Water colors and roughness are illustrative.

- `earth.alb` holds luminance `Y = (R + 2G + B) / 4` and land fraction `A` at 4096 × 2048. The shader uses [the same interpolation as the Moon](#moon), easing the contrast boost at shorelines.
- `earth.chroma` holds the residuals of `Co = (R − B) / 2` and `Cg = G − Y` at 2048 × 1024. Subtract the prediction `(0.18 A − 0.125, 0.04 A − 0.014)` before reducing the grid. Encode each residual as `128/255 + 1.5 × residual`. Restoring the prediction at full resolution limits color bleed across coasts. The shader reconstructs RGB as `(Y + Co − Cg, Y + Cg, Y − Co − Cg)`.
- Both use ALB version 1. The two pyramids together use 26.67 MiB. Rebuild them together with `python3 -B tools/terrain/materials.py --world earth --fetch`. The default input cache is `target/terrain-earth` and can be set with `--earth-cache`.

## Moon

The [NASA SVS CGI Moon Kit](https://science.nasa.gov/svs/cgi-moon-kit/) credits Ernie Wright/USRA, Noah Petro/NASA GSFC, LROC/ASU and LOLA. The [2025 color map](https://assets.science.nasa.gov/content/dam/science/cds/svs/a000000/a004700/a004720/lroc_color_16bit_srgb_4k.tif) is 4096 × 2048. It uses Hapke-normalized WAC imagery in sRGB with exposure and white balance adjustments and monochrome LOLA fill poleward of 70°. Linearize sRGB before computing relative luminance. See the [SVS reuse FAQ](https://science.nasa.gov/svs/svs-faq/).

The Moon keeps all 4096 × 2048 luminance samples, about 2.66 km apart at the equator. The shader samples slightly finer than the pixel footprint and adds a bounded fraction of the difference from a broader level. Under magnification it blends toward a five-sample approximation to Catmull–Rom interpolation. The highlight rolloff keeps bright ejecta visible.

Filtered noise bridges the remaining scale gap down to the [local material](#local-texture). Sparse synthetic bowls and rims follow the Sun. Their positions stay fixed in the Moon’s frame. Contributions fade by projected size, around fresh cuts, and as the near ground takes over. These small features have no survey support or collision shape. The [approach check](../../tracker/51.md#lunar-approach-detail) compares the same ground at two output sizes.

## Mars

The [ASU TES products](https://tes.mars.asu.edu/products/) provide Philip Christensen’s 2002 MGS/TES global albedo map as an [image](https://tes.mars.asu.edu/mineral_map/global_albedo_8ppd.img) and [label](https://tes.mars.asu.edu/mineral_map/global_albedo_8ppd.lbl). The 2880 × 1440 grid gives planetocentric bolometric Lambert albedo. Subtract 0.06 and divide by 0.26 to map the display range to [0, 1]. Mask values ≤ 0.060001 to remove the inferred artificial polar floor. The label does not identify these cells as missing.

## Mercury

The [USGS global MDIS mosaic](https://astrogeology.usgs.gov/search/map/mercury_messenger_mdis_basemap_md3_color_global_mosaic_665m) and [MESSENGER MDIS archive](https://pds.nasa.gov/ds-view/pds/viewProfile.jsp?dsid=MESS-H-MDIS-5-RDR-MD3-V1.0) credit NASA/MESSENGER, Applied Coherent Technology and USGS. See [USGS credit guidance](https://www.usgs.gov/information-policies-and-instructions/copyrights-and-credits). The 23040 × 11520 mosaic’s 750 nm green plane is normalized to 30° incidence, 0° emission and 30° phase. DN zero marks missing data in 3.15% of cells. Use relative values only and expect residual polar shadows.

## Venus

The [Magellan GREDR product](https://astrogeology.usgs.gov/search/map/venus_magellan_global_fresnel_reflectivity_4641m) records radar power reflectivity. Credit Peter Ford, Gordon Pettengill, Fang Liu, Joan Quigley, Magellan and USGS. The 4,641 m GeoTIFF has a null row above and a null column west of the 8,192 × 4,096 grid centred on 0°. Discard the margins and ignore zeros. Average the power coefficient `(DN − 1) / 200` by area before stretching the range 0.055 to 0.29 logarithmically. This provides contrast for the rock palette. Radar reflectivity does not determine its visible color or elevation. The high radar return of [Maxwell Montes](https://planetarynames.wr.usgs.gov/Feature/3766) checks the registration.

## Titan

[Weller et al., USGS](https://doi.org/10.5066/P14FAEKS) registered Cassini ISS imagery to radar control points. Credit NASA/JPL-Caltech/SSI and USGS. Their [CC0 release](https://www.sciencebase.gov/catalog/item/68a5107ad4be02198e361c35) includes a full-size, grayscale PNG preview of the 938 nm surface mosaic. It has the same 23,048 × 11,524 cells as the [equirectangular product label](https://www.sciencebase.gov/catalog/file/get/68a5107ad4be02198e361c35?name=Titan_Controlled_GlobalEqui_V6NoArcEdgesClouds_702M_WeightedAverage_ComboIncV2Ema60_Sharpen31x31.lbl). Use the published 64.020268146515647 pixels per degree, clip the fractional margins, rotate 180° and divide valid codes by 255. The 702 m sampling and 31 × 31 sharpening do not establish the effective resolution or absolute reflectance.

Dark code 1 is valid. Reject only zero, verified against the floating-point south-polar mosaic. A small gap near 68° S, 96° E fades into the latitude mean. [Xanadu](https://planetarynames.wr.usgs.gov/Feature/6958) and [Shangri-La](https://planetarynames.wr.usgs.gov/Feature/6990) check orientation. The [previous composite](https://astrogeology.usgs.gov/search/map/titan_cassini_iss_global_mosaic_4005m) through flyby T100 showed a conspicuous arc at northern mid-latitudes. The shader now preserves the contrast of the controlled mosaic on polar terrain. Liquid color comes from the signed bed, separately from the ISS brightness. [Cassini radar](outer.md) supplies the elevations.

## Enceladus

[Ntinos and Rodriguez (2026)](https://doi.org/10.5281/zenodo.23669861) describe the [processing method](https://planetary-research.org/article/view/349) and release the dataset under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Credit NASA/Caltech-JPL/University of Arizona/Osuna-CNRS-Nantes Université, [Brown et al.](https://doi.org/10.1007/s11214-004-1453-x) and [Le Mouélic et al.](https://doi.org/10.1016/j.icarus.2018.09.017). The VIMS file `vims_sr_mosaics/data_enceladus/enc_vims_sr_1_80401.img` contains 1440 × 720 near-infrared I/F at 1.80401 μm, normalized to 0° incidence, emission and phase. NaN denotes missing data. Adaptations under CC BY include resampling, filtering, contrast adjustments and colorization.

## Phobos and Deimos

[Ernst et al. (2023)](https://doi.org/10.1186/s40623-023-01814-7), Johns Hopkins APL, [Small Body Mapping Tool](https://sbmt.jhuapl.edu/shared-files/). The [Phobos v004 73 m](https://sbmt.jhuapl.edu/shared-files/files/phobos_g_073m_spc_obj_0000n00000_v004.csv.zip) and [Deimos v002 41 m](https://sbmt.jhuapl.edu/shared-files/files/deimos_g_041m_spc_obj_0000n00000_v002.csv.zip) files give position, slope, albedo and other values at 786,432 plate centres each. These are coarser solutions of the [same shapes](shapes.md#martian-moons) near the stored equatorial sample spacing. Confirm SBMT redistribution rights before shipping.

The [facet sampler](../../tools/terrain/facets.py) normalizes each centre to a direction, then searches for the eight closest directions within two equatorial texels. Gaussian weights have a half-texel standard deviation. The signal runs from 0.055 to 0.081 for display. This stretch preserves local markings and has no physical units in the game. Phobos has complete coverage. Deimos has 490,010 finite albedos. Missing plates contribute to the coverage denominator. Brightness fades to the procedural material near the edge. See the [registration and area checks](../../tracker/51.md#martian-moon-albedo).

## Ceres and Vesta

Weirich, Gaskell, Schorghofer and Mazarico, [Ceres SPC V2.0](https://doi.org/10.26033/pg55-5p20), NASA PDS, 2026. The [DataCite record](https://api.datacite.org/dois/10.26033/pg55-5p20) lists CC0. The [2222 × 1111 GeoTIFF](https://sbnarchive.psi.edu/pds4/dawn/dwarf_planet-ceres.dawn.shape-models-maps_v2.0/data/global/ceres_albedo_g.tif) is centered on 180° E. Use the [product description](https://sbnarchive.psi.edu/pds4/dawn/dwarf_planet-ceres.dawn.shape-models-maps_v2.0/document/productdescription.pdf) for dimensionless relative albedo despite the [label's](https://sbnarchive.psi.edu/pds4/dawn/dwarf_planet-ceres.dawn.shape-models-maps_v2.0/data/global/ceres_albedo_g.xml) metre unit. Using the full 360° extent aligns [Cerealia Facula](https://planetarynames.wr.usgs.gov/Feature/15530) with the DTM. Divide by 1.5 before quantization to retain the bright spots.

Roatsch et al., [Dawn FC2 Vesta mosaics](https://sbn.psi.edu/pds/resource/dawn/dwnvfcmosaics.html), NASA/JPL-Caltech/UCLA/MPS/DLR/IDA, 2015. The [555 nm browse JPEG](https://sbnarchive.psi.edu/pds3/dawn/fc/DWNVFC2_2/BROWSE/HAMO_COLOR/VE_HAMO_00N_330E_CYL_FILT2.JPG) is a display stretch of [photometrically corrected imagery](https://pds.nasa.gov/ds-view/pds/viewProfile.jsp?dsid=DAWN-A-FC2-5-MOSAIC-V1.0). See [NASA Open Data](https://data.nasa.gov/dataset/dawn-fc2-derived-vesta-global-mosaics-v1-0-53c09) and the [errata](https://sbnarchive.psi.edu/pds3/dawn/fc/DWNVFC2_2/ERRATA.TXT). Use 330° E as the central meridian and treat the 1024 × 512 samples as nodes, matching the explicit −210° to 150° bounds and [Vesta terrain](shapes.md). The mask discards the black border, values ≤8 or ≥250, and pixels outside 80° S to 60° N. These cutoffs are estimates. Aricia Tholus and Canuleia ejecta check the alignment.

## Galilean satellites

These north-up planetocentric mosaics come from the [USGS Astrogeology Science Center](https://astrogeology.usgs.gov/search/map/jupiter-voyager-and-galileo-global-mosaics), NASA/JPL, the Galileo SSI and Voyager imaging teams and PDS. The products use west-positive labels. Columns run east. The GeoTIFFs place 0° at the center on Io and 180° on the other three moons. File spacing can be finer than the available images. Contrast matching, residual shadows and color processing limit the use of brightness as physical albedo.

| Product | Source samples | Spacing | Area with valid input | Registration check |
|---|---:|---:|---:|---|
| [Io merged color](https://astrogeology.usgs.gov/search/map/io_galileo_ssi_voyager_color_merged_global_mosaic_1km) | 11,445 × 5,723 | 1 km | >99.99% | [Pele](https://planetarynames.wr.usgs.gov/Feature/4638) |
| [Europa](https://astrogeology.usgs.gov/search/map/europa_voyager_galileo_ssi_global_mosaic_500m) | 19,631 × 9,816 | 500 m | 99.51% | [Pwyll](https://planetarynames.wr.usgs.gov/Feature/4878) |
| [Ganymede merged color](https://astrogeology.usgs.gov/search/map/ganymede_voyager_galileo_ssi_color_global_mosaic_1_4km) | 11,520 × 5,760 | 1.436 km | 99.59% | [Tros](https://planetarynames.wr.usgs.gov/Feature/6091) |
| [Callisto](https://astrogeology.usgs.gov/search/map/callisto_galileo_voyager_global_mosaic_1km) | 15,138 × 7,569 | 1 km | 99.14% | [Lofn](https://planetarynames.wr.usgs.gov/Feature/3451) |

Io combines the ratios of a [false-color Galileo mosaic](https://astrogeology.usgs.gov/search/map/io_galileo_ssi_global_color_merge_mosaic_1km) with higher-resolution monochrome detail. Both merged products retain the three display bands. Only all-zero RGB triples denote missing pixels. Filter valid samples by spherical area, taper the mask toward gaps and premultiply before building coarser levels. This avoids dark stripes in filtered areas that straddle the cut through the source image. The grey Europa and Callisto mosaics were normalized with a lunar-Lambert model. The filter drops zeroes and uses the same longitude registration as the [image estimates](outer.md#photographic-estimates).

The renderer stretches the merged color and blends toward the procedural palette where support falls. Europa uses an estimated blue-white ice and brown lineament palette. Callisto uses a warm grey scale with bright ejecta. For Io and Europa, when the brightest lit channel exceeds 0.8, the shader gradually compresses highlights toward 1 while keeping the channel ratios. These are display choices. See the [render checks](../../tracker/51.md#galilean-materials-in-orbit).

## Iapetus

The [Cassini and Voyager mosaic](outer.md#photographic-estimates) supplies relative variation. Credit the Space Science Institute, Cassini team and Jet Propulsion Laboratory. Illumination changes and contrast matching across frames limit its use for albedo. The game treats this as an approximation.

## Miranda, Titania and Triton

The [Voyager 2 mosaics](outer.md#photographic-estimates) supply both surface markings and, in some places, a [weak estimate of relief](photos.md). Credits for [Miranda and Titania](https://space.jpl.nasa.gov/tmaps/uranus.html) go to NASA/JPL-Caltech and USGS, and for [Triton](https://astrogeology.usgs.gov/search/map/triton_voyager_2_global_color_mosaic_600m) to Paul Schenk, Lunar and Planetary Institute, NASA/JPL and USGS. Use the 1,440 × 720 monochrome mosaics for Miranda and Titania and all three display bands of the 14,138 × 7,069 Triton mosaic. Each is centred on 0°. Retain a separate coverage mask to avoid painting the unseen north with the dark frame border. Residual shading, contrast adjustments and repaired grid lines limit photometric accuracy. See [surface registration checks](../../tracker/51.md#radar-infrared-and-voyager-surface-maps).

## Pluto and Charon

Credit NASA, Johns Hopkins APL, Southwest Research Institute and the New Horizons teams. The [PDS composition archive](https://pds.nasa.gov/ds-view/pds/viewProfile.jsp?dsid=NH-P%2FPSA-LEISA%2FMVIC-5-COMP-V1.0) describes photometric correction and registration to the [panchromatic base maps](shapes.md#pluto-and-charon). The [Pluto](https://pds-smallbodies.astro.umd.edu/holdings/nh-p_psa-leisa_mvic-5-comp-v1.0/data/mosaic/nh_pluto_color_mosaic.lbl) and [Charon](https://pds-smallbodies.astro.umd.edu/holdings/nh-p_psa-leisa_mvic-5-comp-v1.0/data/mosaic/nh_charon_color_mosaic.lbl) labels describe processed values that approximate radiance factors. Their effective resolution varies strongly around the globe.

The [color importer](../../tools/terrain/new_horizons.py) reads the near-infrared, red and blue planes. It skips the methane band. Pluto has 11,487 × 5,744 samples centred on 180°E. Charon has 3,808 × 1,904 centred on 0°. These are little-endian float32, north up, with eastward columns. Reject a sample from all three bands if any value falls outside [0, 1.25]. This removes ISIS nulls and rare hot pixels in Charon's blue band.

The colors are illustrative. Display red combines 30% near-infrared and 70% red. Green averages red and blue. A common power curve stretches all channels. See the [registration check](../../tracker/51.md#new-horizons-surface-colors).

The broader [LORRI/MVIC mosaic](https://science.nasa.gov/photojournal/global-mosaics-of-pluto-and-charon/) has a different brightness response. The importer fits its grayscale to mean RGB on the overlap. Within the grayscale-only footprint, it borrows nearby low-frequency color and adds 60% of the local grayscale detail. It widens the filter in steps where less than one sixth of its weight falls on common samples. At 1,024 columns the largest kernel reaches 63 texels in each direction. The estimate fades to the neutral fit beyond that range. Only the union of the two camera footprints contributes to photographic support. The [withheld-strip checks](../../tracker/51.md#color-at-the-new-horizons-coverage-boundary) measure the limits of this approximation. Both the unmapped surface and its lighting retain procedural detail.
