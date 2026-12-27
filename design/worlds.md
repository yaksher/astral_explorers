# World scale

The [catalog](../src/system.rs) stores distances in kilometres or megametres at the data boundary and exposes SI units. The gravity solver uses each body's measured gravitational parameter directly. `Body::mass_kg` divides it by G = 6.67430 × 10⁻¹¹ m³ kg⁻¹ s⁻² for display. The uncertainty of G limits the significant digits of a mass in kilograms.

| Quantity | Reference |
|---|---|
| Planetary mean radii, rotation periods and masses | [JPL physical parameters](https://ssd.jpl.nasa.gov/planets/phys_par.html) |
| Individual gravitational parameters, including the Sun and asteroids | [JPL DE440 kernel](https://naif.jpl.nasa.gov/pub/naif/generic_kernels/pck/gm_de440.tpc) |
| Satellite dimensions, masses and distances | [JPL physical parameters](https://ssd.jpl.nasa.gov/sats/phys_par/) and [mean elements](https://ssd.jpl.nasa.gov/sats/elem/) |
| Orbital distances and approximate inclinations | [JPL approximate positions](https://ssd.jpl.nasa.gov/planets/approx_pos.html) |
| Solar and asteroid sizes | [NASA Sun fact sheet](https://nssdc.gsfc.nasa.gov/planetary/factsheet/sunfact.html) and [Dawn at Vesta](https://science.nasa.gov/mission/dawn/science/vesta/) |

## What is simulated

Earth has a mean radius of 6,371.0084 km. Its equator moves at about 465 m/s and the 180 km test orbit requires 7.80 km/s. The Moon has a mean radius of 1,737.4 km and travels 384,400 km from Earth's centre. Its sphere of influence extends about 66,183 km from its centre.

Orbits are circular, with authored starting phases. Earth, the launch site and the Moon share an orbital plane. The transfer window opens about twelve minutes after parking orbit insertion. The [lunar pilot](../src/guidance.rs) steers and stages the [Saturn stack](hardware.md) using the same controls available in manual flight. It aims for a 185 km parking orbit, makes a finite injection burn, releases the lander and corrects its approach inside the Moon's sphere. On descent it surveys a spiral of possible footprints and tracks the chosen site in rotating lunar coordinates.

The game uses patched conics and Laplace spheres of influence. Tiny moons Phobos and Deimos receive an 85 km local flight region so the orbit start, terrain and boundary checks have room. Primary switching, camera origins and terrain queries all use the same radius and orbital offsets. All worlds use spherical gravity. Shaded rings are visual.

## Physical terrain

The [terrain catalogue](../content/terrain/README.md) records products and processing for each solid world. The game assigns each map its own body-fixed axes. At time zero, +Y is longitude 0°, +X is 90° east and −Z is north. Spin carries this frame with the body. Starting orbital phases are authored, so the prime meridian of a tidally locked moon need not point at its parent.

Heights are radial metres relative to the game radius. Terrain referenced to a sea level or areoid retains that nominal zero. Shape meshes already encode departures from a sphere. For Io, Europa and Iapetus the game adds the [PCK11 reference figures](https://naif.jpl.nasa.gov/pub/naif/generic_kernels/pck/pck00011.tpc). For Enceladus it restores the [triaxial figure used by the survey](https://astrogeology.usgs.gov/search/map/enceladus-cassini-global-dem-200m-schenk). [Iapetus](../content/terrain/iapetus.md) uses Cassini stereo where available. The estimated ridge enters only the fallback surface. [Ganymede](../content/terrain/ganymede.md#in-the-game) adds stereo heights from JunoCam to the original regional surveys. The gas giants and the Sun have no solid terrain.

Earth retains the level apron, runway and local hills within 35 km of the launch site. They blend into GEBCO bathymetry over the next 45 km. Titan places the nominal waterline 900 m below the radar map's zero. [Cassini shorelines](../content/terrain/titan.md) determine which basins contain liquid, about 1% of the surface. Dry terrain rolls up to the local bank. Lake depths are procedural estimates. Both oceans have a smooth shore and a signed bed for contact.

The [sampler](../src/terrain/atlas.rs) uses periodic bicubic interpolation with constant polar rows. Where the source is incomplete it adds generated terrain in proportion to missing coverage. The same seeded three-dimensional noise adds local variation across cube faces. Physics uses the finest map and every local detail band, followed by the [excavation journal](simulation.md#local-terrain-history). A single radial height cannot represent caves or overhangs.

## Earth entry and orbital coasting

Earth's [atmosphere model](../src/earth_air.rs) uses the [U.S. Standard Atmosphere 1976](https://www.pdas.com/atmos.html). It integrates hydrostatic pressure within each temperature layer using geopotential height. Above 85 km it interpolates temperature linearly and density and pressure logarithmically between [5 km samples](https://www.pdas.com/bigtables.html). At 70 km that gives about 5.22 Pa and 0.0000828 kg/m³. At 120 km it gives 0.00254 Pa and 2.22 × 10⁻⁸ kg/m³. The same profile drives engines, the wind tunnel, flight dynamics, heating and forecasts.

The real atmosphere has no sharp edge. A smooth taper from 140 to 150 km finishes the handoff to vacuum coasting and high warp. The simulation omits secular orbital drag, solar-cycle density changes, winds and a distinct molecular flow model. The 180 km Earth test orbit and the lunar mission's 185 km parking orbit clear that boundary.

Other atmospheres use a reference pressure, temperature, scale height and top chosen for play. On the giant planets and the Sun a swept pressure limit ends a flight before it reaches a fictitious solid surface. There is no deep gas dynamics or weather forecast.
