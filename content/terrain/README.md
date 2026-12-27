# Planetary terrain data

The game uses compact elevation pyramids built offline. These notes list products, credits, alternate surveys, gaps and rebuild commands. Keep the source credits with any distributed derivatives.

See [grid spacing and stored elevations](resolution.md) for all 21 worlds. Rebuild the table with `python3 -B tools/terrain/stats.py > content/terrain/resolution.md`.

The [source breakdown](provenance.md) separates published elevations, local stereo, interpolation, single-image estimates and procedural gap filling by surface area.

Run [the offline search](archives.md#search-the-collections-together) with Python 3. A bare query lists the playable worlds. Pass a name or number for data and source links, or coordinates for a lunar or Martian site.

```sh
python3 -B tools/terrain/find.py
python3 -B tools/terrain/find.py Ceres --limit 3
python3 -B tools/terrain/find.py Moon --at -84.225586 69.303844 --max-spacing 5
```

| Worlds | Elevation sources |
|---|---|
| [Mercury, Venus, Earth, Moon and Mars](inner.md) | Global grid products, including Earth bathymetry |
| [Guided Lune approach](landing.md) | Nested 59 m SLDEM2015 and 19 m Kaguya stereo surveys |
| [Ceres, Vesta, Phobos and Deimos](shapes.md) | Dawn terrain models and two triangulated shapes |
| [Pluto and Charon](shapes.md) | New Horizons stereo and limb maps, with photographic and procedural fill |
| [Io, Enceladus and Titan](outer.md) | Stereo, limb control and radar, with partial coverage or interpolation on Io and Titan. [Titan's shorelines](titan.md) use Cassini radar polygons. |
| [Europa, Ganymede and Callisto](outer.md) | Regional stereo and photoclinometry, including [JunoCam heights on Ganymede](ganymede.md), over image-derived relief |
| [Miranda, Titania and Triton](uranian.md) | Partial elevation maps digitized from scientific figures, supplemented with imaging |
| [Iapetus](iapetus.md) | Cassini stereo over 12.27% of the surface, local interpolation, photographic fill and an estimated western ridge |

[Estimating height from images](photos.md) describes stereo reconstruction, calibrated photometric stereo and the single-mosaic approximation.

[Terrain reflectance](reflectance.md) describes the separate surface color and brightness maps for orbital views.

[Converting spherical harmonics](archives.md#convert-a-model-to-terrain) covers 50 additional shape and elevation models, including the Eros and Psyche fits.

For more bodies and alternate models, search the [download list](catalog.csv) by name, format or product. The [archive guide](archives.md) explains coverage and vertical references. Use the [asteroid search](archives.md#asteroid-shape-solutions) to look up individual shape solutions by name, number or designation.

For a landing site on the Moon or Mars, [search the regional index](regional.md) by latitude and east longitude. It includes 7,586 LROC, HiRISE and Mars Express HRSC records and checks 86 [polar products](regional.md#lunar-polar-coverage) in the catalog. Add `--strips` to include 200,517 CTX and Kaguya stereo pairs offline.

## Inspect a globe

Use a desktop build for a north-up still of any solid world. The camera uses the same terrain meshes, materials, local relief and chart projection as the game. It isolates one body at time zero on a dark background, with no instruments, sky objects or atmospheric layer. A fixed directional light helps compare terrain across views. These are game renderings under test lighting.

```sh
cargo build --release --frozen --bin astral-explorers
target/release/astral-explorers --capture target/mars.png terrain Mars -5 -93 42
target/release/astral-explorers --capture target/stickney.png terrain Phobos -8 -58 68 2
target/release/astral-explorers --capture target/charon.png terrain Charon
```

The syntax is `terrain BODY [LAT EAST [LIGHT [ZOOM]]]`. Latitude and east longitude in degrees specify the disc center, with ranges ±90 and ±180. Both default to 0°. Longitude also sets the orientation at the poles. Light angle is measured from the camera direction, positive toward screen left, from −90° to +90° (default 38°). At zero, the light is directly behind the viewer. Zoom is optical, from 0.5 to 4. The default value of 1 fits the complete outer relief bound to 91% of the shorter dimension, leaving more space around irregular bodies.

The [reference views](../../benchmarks/frame/terrain_views.csv) cover all 21 worlds. Use `--globes` in the [image checks](reflectance.md#image-checks) to verify the entire frame on one or two graphics backends.

## Browse the terrain atlas

Generate the [offline atlas](../../tools/terrain/gallery.py) from a current desktop build with Python and Pillow.

```sh
python3 -B tools/terrain/gallery.py --binary target/release/astral-explorers --panel
```

Open `target/terrain-gallery/index.html` in a browser with JavaScript enabled. Keep the folder together. The full 3456 × 2234 build takes about 141 MiB. Omit `--panel` to capture at 1440 × 900. For a checked set of existing reference PNGs named `Mars.png`, `Earth.png` and so on, use `--frames DIRECTORY` in place of `--binary`. Verify the game build, camera table and panel setting before reusing older captures.

* **Globe** shows the selected native still. Choose a world by name or use the arrows. The latitude and east longitude identify its center.
* **Elevation** displays the packed signed contribution in metres. Choose a cell or move with the arrow keys. Longitude wraps. Move the level slider to inspect the stored area averages, down to 8 × 4. Each world keeps one color scale. Dark blanks have zero packed support.
* **Support** shows the weight before procedural fill. A cell can have full weight from interpolation or estimated photographic relief. The percentage does not measure scientific certainty. The two local lunar tiles are separate from the global levels.
* **Sources** colors each cell by its [source weights](provenance.md). The Surface column uses spherical area at the current level. Cell shows the selected sample. Choose a source name to jump to its strongest contribution, including small regional surveys. A direct link such as `index.html#Titan/sources` opens that view. The other views use `#Titan`, `#Titan/elevation` and `#Titan/support`.
* **Source archive** searches the checked-in download list. Type a body, designation, product or file format. Source links and file downloads require a connection. The notes, credits, grids and images are local. The [offline command](archives.md#search-the-collections-together) also searches DAMIT and regional footprints.

With a Chromium browser available, run `python3 -B tools/terrain/check_gallery.py target/terrain-gallery --browser chromium` to check the generated files, direct links, sample values, source jumps, keyboard navigation and archive searches. Pass the full browser executable path if needed. The check uses a disposable browser profile and one temporary HTML file in the atlas folder.

## Offline verification

From the checkout, run `python3 -B -m unittest discover -s tools/terrain -p 'test_*.py'`.
The tests require Python 3.11 or later, NumPy, Pillow and SciPy. They run without network access.
To bake the GMT grids described in [inner.md](inner.md), install h5py as well and
provide the cached source grids. Use `--out` with a temporary directory to compare
the output before replacing any packed files.

## Rendering levels of detail

The [CPU sampler](../../src/terrain/atlas.rs) wraps longitude, reflects the polar rows and interpolates 4 × 4 posts with a centered cubic on each axis. It selects a filtered level by angular grid spacing. At arbitrary spacings it blends adjacent levels smoothly. The regular power-of-two steps of the cube sphere each need one level. Subgrid noise fades out with increasing cell size. Contact queries always use the finest field.

The [renderer](../../src/landscape.rs) streams 8 × 8 cell patches and draws a complete parent level while the next one loads. Projected size controls subdivision all the way down to a six-patch disc. The first visibility check accounts for the body's radial limits and observed slopes. Each cached patch also records a bounding sphere and horizon distance for its posts and for each quadrant. The final check includes the fine grid and the parent positions it can morph toward. Hidden patches skip vertex projection and upload.

As the eye recedes, odd rows and columns collapse onto the next coarser grid. Once all four children would draw only their parent's positions, normals and materials, one parent patch can replace four child patches. Earth still visits its level 12 grids for tree placement.

Run `cargo run --release --frozen --example terrain_lod -- --fingerprint` for a repeatable camera sweep. Remove `--fingerprint` for timings. See [visibility measurements](../../tracker/51.md#terrain-visibility-from-the-ground-to-system-view) and [patch counts and image comparisons](../../tracker/51.md#fully-collapsed-terrain-grids).

## DEM file version 1

The [writer](../../tools/terrain/atlas.py) expects a north-up grid covering an entire sphere. Longitudes run east from −180° to +180°, latitudes from +90° to −90°. The bounds describe the **edges** of the raster. The first sample center is half a cell east and south of the upper left corner. Values are signed metres relative to the datum specified in each product's notes.

All multibyte fields are little-endian. The header occupies 12 bytes.

| Offset | Type | Meaning |
|---|---|---|
| 0 | 4 bytes | ASCII DEM and version byte 1 |
| 4 | u16 | Finest width, a power of two from 8 to 8192. Height is half the width |
| 6 | u16 | 0 for global coverage, 1 for a coverage pyramid |
| 8 | f32 | Metres per signed count, a positive power of two |

After the header come the elevation samples as signed 16-bit integers. Each level is row-major from north to south. Levels start with the finest, halve both dimensions and end at 8 × 4. Width `w` starts at sample `2 * (width² − w²) / 3`. A coverage pyramid, if present, follows all elevations in the same order with one byte per sample from 0 to 255.

Elevations already include their coverage factor. Add the uncovered fraction of the generated height once. This avoids mixing sentinel values into a crater or building a plateau around the edge of a survey. Each coarser level averages the covered heights and coverage by spherical area before quantization. A wrapped horizontal filter compensates for meridian convergence. The first and last rows use their respective longitude means, so a pole has one elevation.

Run `python3 -B tools/terrain/test_atlas.py` with NumPy to check level offsets, signed values, polar filtering, missing data and area preservation. Replacing heights can change flight outcomes. Update the simulation model and replay references along with changes to the active terrain.
