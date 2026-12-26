# Planetary terrain data

The game uses compact elevation pyramids built offline. [Inner planets and the Moon](inner.md) gives the source products, alternate surveys, credits and rebake commands. [Asteroids, the Martian moons, Pluto and Charon](shapes.md) covers conversion of stereo grids and shape meshes. Keep the source credits with any distributed derivatives.

[Estimating height from images](photos.md) describes stereo reconstruction, calibrated photometric stereo and the single-mosaic approximation.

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
