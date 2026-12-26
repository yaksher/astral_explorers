# Titan’s lakes and seas

The [Corlies radar grid](outer.md) gives elevation, including large areas of interpolation. Low terrain alone is a poor predictor of standing liquid. The [signed shoreline tiles](titan.sea) use mapped boundaries. They leave [the elevation grid](titan.dem) and [ISS brightness](reflectance.md#titan) separate.

## Sources

Credit S. P. D. Birch and coauthors, [Geomorphologic mapping of Titan’s polar terrains](https://arxiv.org/abs/1608.01340), *Icarus* 282 (2017), 214–236, and the Cassini RADAR team. The [Cornell archive](https://data.astro.cornell.edu/titan_polar_mapping_birch/full_dataset/) includes an [explanation of the GIS layers](https://data.astro.cornell.edu/titan_polar_mapping_birch/full_dataset/Read%20Me.docx). It requests citation. No explicit redistribution license was found for the polygons. Confirm terms before distributing the derivative.

Only [filled seas](https://data.astro.cornell.edu/titan_polar_mapping_birch/full_dataset/Various%20Mapping%20Shapefiles/Birch%20Polar%20Geomorphic%20(2017)/north/Fm_NORTH.shp), [northern filled lakes](https://data.astro.cornell.edu/titan_polar_mapping_birch/full_dataset/Various%20Mapping%20Shapefiles/Birch%20Polar%20Geomorphic%20(2017)/north/Fl_NORTH.shp) and [southern filled lakes](https://data.astro.cornell.edu/titan_polar_mapping_birch/full_dataset/Various%20Mapping%20Shapefiles/Birch%20Polar%20Geomorphic%20(2017)/south/Fl_SOUTH.shp) count as liquid. Dry basins remain dry. The polygons reflect one interpretation of a radar survey with gaps and variable resolution. A missing polygon does not establish that the actual terrain is dry. Cassini did not sound every lake bottom.

## Projection and filtering

The [ArcGIS projects](https://data.astro.cornell.edu/titan_polar_mapping_birch/full_dataset/ArcGIS_Projects/) give spherical polar stereographic coordinates with a 2,575,000 m projection radius, a true-scale pole, a central meridian of 0° and zero false offsets. Use that radius even though the game uses a slightly smaller reference sphere. For a unit vector in the [game frame](../../design/worlds.md#physical-terrain), take `k = 5150000 / (1 + abs(z))`. Easting is `k x`. Northing is `−k y` at the north pole and `k y` at the south pole.

The [importer](../../tools/terrain/titan.py) fills the polygon rings by winding number, keeping islands dry. It estimates liquid fraction on a 15 × 15 subgrid and distances from the pixel centre to the nearest shoreline. Densifying each edge bounds the point sampling error by 1/64 of a pixel before quantization. Distances are in the projection plane. A smaller southern window preserves Ontario Lacus.

| Window | Centre in projected metres | Projected spacing |
|---|---:|---:|
| North | 256,000, −176,000 | 5,250 m |
| South | −456,000, −408,000 | 3,000 m |

The file begins with the 36-byte little-endian header `<4sHH7f`. Read magic `SEA\x01`, side 512, reserved zero, distance quantum 256 m, then the two rows of the table. Each level contains two adjacent squares, north on the left. Rows increase in projected northing. Per texel, decode the first byte as `(code − 127.5) × 256` metres, negative in liquid and saturated at ±32,640 m. The second byte holds liquid fraction scaled by 255. Average each field without wrapping, down to 4 × 4 per pole. Distance locates the bank and coverage retains narrow channels from farther away.

## Rendering and contact

The [surface sampler](../../src/terrain/atlas/titan.rs) uses a single liquid level, as on Earth. It starts from the interpolated radar elevation plus 900 m and procedural detail. A dry depression cannot flood solely because it is low. Below 140 m a smooth curve keeps the bed positive while preserving relative heights. Beside a mapped lake the ground rolls down to the shoreline. Away from the bank, values above 140 m remain unchanged.

Inside each outline the bed deepens with distance from shore, reaching a maximum at 24 projected kilometres. The two depth limits of 160 m in the north and 50 m in the south are gameplay approximations informed by [Ligeia Mare](https://www.jpl.nasa.gov/news/cassini-explores-a-methane-sea-on-titan/) and [Ontario Lacus](https://www.sciencedirect.com/science/article/pii/S0019103516301464). An individual lake can differ substantially. These are synthetic bottom profiles. They omit differences in lake levels, seasonal change and fluid flow. Contact uses the signed bed. Radar sees the higher of that bed and the liquid level. Excavation or impact modifies the sampled bed afterward.

The mesh selects a filtered distance using its projected spacing. When a pixel resolves more shoreline than the mesh, the [terrain shader](../../native/terrain.metal) reads the same tiles from blue and alpha in Titan's slope texture. It resolves the signed distance near shore, then blends to liquid coverage as the pixel grows. This keeps small islands and channels visible in orbit. The effect fades out where the geometry already resolves the shore, including nearby edits. No additional texture binding is needed. Unfocused distant bodies still use vertex colors alone.

## Reproduce

With Python 3.11+, NumPy, SciPy and curl, run the following from the repository root.

```sh
python3 -B tools/terrain/titan.py --fetch --check
cmp content/terrain/titan.sea target/terrain-local/titan.sea
python3 -B tools/terrain/test_titan.py
```

The check casts rays through the original polygons at all 524,288 DEM cell centres and weights each row by spherical area. Precision measures what fraction of the modeled liquid is inside mapped outlines. Recall measures what fraction of mapped liquid is recovered. Tiny lakes and channels may disappear at this spacing. See the [observed agreement](../../tracker/51.md#titan-shoreline-tiles).
