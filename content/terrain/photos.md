# Estimating height from images

Choose a method according to the observations. A single picture with unknown lighting does not uniquely determine elevation, albedo or even which way a slope faces. The game labels such relief as synthetic. For the limitations of estimating shape from shading, see the [USGS comparison using lunar stereo controls](https://www.usgs.gov/publications/comparison-digital-terrain-models-two-photoclinometry-methods).

## Overlapping viewpoints

The [Iapetus reconstruction](iapetus.md) shows how this works on real
spacecraft images, from camera registration to a masked height field.
The [Ganymede example](ganymede.md) handles a rotating camera, colour
strips, optical errors and registration against an older mosaic.

Prefer published stereo terrain tied to a control network. To build a new one, start with the calibrated images, camera models and acquisition geometry. [USGS ISIS](https://isis.astrogeology.usgs.gov/) supports planetary image calibration. Register tie points and bundle-adjust cameras, choose pairs with adequate convergence, match pixels in stereo, triangulate and project onto the body's datum. The [Ames Stereo Pipeline lunar example](https://stereopipeline.readthedocs.io/en/stable/examples/kaguya.html) walks through these steps. Mask occlusions, high intersection error, moving shadows and areas with little parallax. Align with altimetry, limb or other control heights before merging tiles. [Shape from shading](https://stereopipeline.readthedocs.io/en/stable/sfs_usage.html) can refine the small scales of a controlled DEM.

For a small area with two known cameras, [stereo.py](../../tools/terrain/stereo.py) searches along the local vertical at each map grid point. It accepts a NumPy archive with these fields.

| Field | Meaning |
|---|---|
| `left`, `right` | Two 2D grayscale arrays with useful contrast in [0, 1]. Mask invalid pixels, cast shadows, saturation and unobserved areas with NaN |
| `cameras` | Two 3 × 4 projection matrices in the same Cartesian frame as the terrain, left first. Multiply by [x, y, z, 1] and divide the first two results by the third to get column and row. Depth must be positive. The center of the upper left pixel is (0, 0) |
| `xyz_m` | Rows × columns × 3 positions on a reference surface in metres. Use a tangent plane, a reference ellipsoid or a prior DEM. Choose ground spacing comparable to the camera resolution |
| `up` | A unit vector or one unit vector per cell. Positive height moves in this direction |
| `levels_m` | At least seven equally spaced trial offsets in metres, increasing and spanning the relief. Choose a step that shifts the two views relative to each other by roughly half a pixel |

```sh
python3 -B tools/terrain/stereo.py pair.npz stereo-patch.npz --window 7
python3 -B tools/terrain/test_stereo.py
```

The matcher projects the patch into both views at each offset. A local mean and contrast normalization allows different exposures. It requires at least 80% common support in a window, a correlation of 0.80 and a distinct peak away from the search boundaries. A quadratic fit refines the best offset. The output has `heights_m` relative to the supplied reference, boolean `coverage` and peak `correlation`. Excluded heights are NaN. Correlation alone is not a height uncertainty.

Use undistorted frame images or affine projections. A single projection matrix cannot describe a moving line scanner. Check visibility on curved surfaces and exclude the hidden side. The matching window smooths small features and will struggle across cliffs or occlusions. Apply the [pair selection guidance](https://stereopipeline.readthedocs.io/en/latest/examples/stereo_pairs.html) and compare independent measurements before accepting elevations. Neither a published anaglyph nor a pixel scale alone supplies a camera model.

## Same patch under several Sun directions

[photometry.py](../../tools/terrain/photometry.py) implements photometric stereo for a **small, map-projected patch** on a uniform square grid. Register the images to subpixel precision and correct for exposure. Use a NumPy archive with these arrays.

| Name | Input |
|---|---|
| `radiance` | K × rows × columns of linear intensity. Use NaN or zero for shadows, saturation, missing pixels and invalid observations |
| `lights` | K × 3 directions toward the Sun in local east, north, up coordinates. Need three linearly independent directions per usable pixel |
| `cell_m` | Scalar spacing in metres in both directions. Rows advance south |
| `reference_m` | Optional prior height grid. Sets the output mean and supplies slopes in unsupported areas. Without a reference, heights have mean zero |

```sh
python3 -B tools/terrain/photometry.py registered.npz patch.npz
```

With NumPy and SciPy this solves for surface normal times albedo, excludes ill-conditioned lighting and grazing slopes, and fits a height field to the edge gradients by least squares. The output contains `heights_m` and a boolean `coverage` array. This assumes diffuse Lambertian reflection, a common surface and effectively constant lighting direction over each view. Specular ice, misregistration and multiple scattering can all violate the model. Compare held-out controlled heights, correct any bias, then reproject the supported portion to the product grid and taper its margins before baking. The synthetic test covers a dome of known height, changing albedo, cast shadows and singular lighting. Spacecraft imagery still needs independent calibration and control.

## One mosaic or unknown lighting

[relief.py](../../tools/terrain/relief.py) creates a **game approximation** from a georeferenced 2:1 grayscale or color mosaic. Use north at the top, the western edge at 180°W, an east-positive power-of-two width and an explicit mask for blank or painted areas. The command uses NumPy and Pillow. For example, limit displacement to 600 m and write a separate preview file.

```sh
python3 -B tools/terrain/relief.py mosaic.png target/estimate.dem --mask surveyed.png --amplitude 600
```

Local contrast at four scales identifies textured rims and neighboring lows. Reversing the brightness leaves heights unchanged. Masked convolutions wrap longitude and continue over a pole on the far meridian. Alpha and the optional grayscale mask taper the transition to generated ground. Mapped color boundaries, photographic seams and cast shadows can still leave false ridges. The amplitude is an artistic choice. Do not infer a physical altitude, slope or landing hazard from the source image alone.

Run `python3 -B tools/terrain/test_relief.py` with NumPy and SciPy. The game needs none of the offline Python packages at runtime.
