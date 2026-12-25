# T01 coast references

Run from the project root. Cargo reads the frozen [Cartesian states](t01.csv). Rebuilding them only needs Python 3 and its standard library.

```sh
python3 benchmarks/orbit/reference.py | cmp - benchmarks/orbit/t01.csv
python3 -B benchmarks/orbit/epochs.py | cmp - benchmarks/orbit/epochs.csv
cargo test --locked --lib t01_ -- --nocapture
```

## Scene v2

[The generator](reference.py) starts each orbit at periapsis with position `(rp, 0, 0)` and velocity `(0, vp, 0)`. The CSV gives μ in m³/s², signed elapsed seconds and the in-plane position and velocity in m and m/s. The unit circle and Barker control both use μ = 1. Choosing `rp = 2` and `vp = 1` makes the parabola exact in binary64.

The five other cases start at 7,000,000 m with μ = 3.986004418 × 10¹⁴. Nominal eccentricities 0.4, 0.99, 1 ± 2⁻²⁰ and 1.5 set the launch speed. After rounding that speed to binary64, the generator derives the orbit and period from the actual bits. The same rule applies to elapsed time. A rounded query after 10,000 periods can differ from its intended phase by several microseconds.

The `_stress` rows sample both signs of 10,000 revolutions plus 0.375 s on the circle or 120 s on the two ordinary ellipses. For the near-parabolic pair they sample ±10⁹ s. The [T01 error limits](../../design/validation.md#t01--time-coasts-and-patch-transitions) apply throughout.

Version 2 adds ±191,800 s for the near-parabolic ellipse and ±207,800 s for the near-parabolic escape. These cases test subtraction error at small arguments of the Stumpff functions.

## Reference v2

The circle uses a direct angle. For all other nonzero times the generator brackets and bisects the elliptic or hyperbolic Kepler equation or Barker's equation. It differentiates the resulting coordinates analytically for velocity. Reversing time about periapsis negates `y` and `vx`.

Each solve runs at 96 and 128 decimal digits. Both brackets must straddle zero in the time residual, the finer one must lie inside the coarser one, and both Cartesian answers must round identically to binary64. The higher precision pass also checks specific energy and angular momentum before rounding.

## Split epochs v3

[The two queries](epochs.csv) are exactly 1 µs apart at 10¹² s. Combining seconds and nanoseconds in one binary64 value would collapse them to the same time. The [generator](epochs.py) keeps the time exact while evaluating both trajectories at 96 and 128 decimal digits.

The orbiter starts 6,551,008.4 m along +Y. Its +X speed uses binary64 division and square root with Earth's μ of 3.98600435507 × 10¹⁴ m³/s². The slight eccentricity from rounding matters over this many revolutions. The Moon follows a 384,400,000 m circle with starting phase 3.37 radians measured from +Y towards +X. Its angular speed comes from the high-precision circular orbit equation. The two samples show 7.80036 mm of spacecraft travel and 1.01830 mm of lunar travel.

## Powered flight and moving origin

`cargo test --locked --lib cutoff_fixture -- --nocapture` runs two [cutoff checks](../../src/cutoff_fixture.rs).

- The live T-22 and Pico test starts a burn in orbit and follows both mixture exhaustion and an early throttle cut into the next coast. The comparison uses a separate gravity integrator with rocket equation impulses and a moving mass center.
- The [P3b scene](../../research/reports/P3.md#p3b--find-and-commit-only-the-first-real-event) uses a unit circular path under prescribed thrust. It supplies the force law and a linearly moving second primary to the same integrator, coast sampler and radial event search used by flight and the map. Terrain and warp floors are absent. After cutoff at 1 s the first frame change is at 1.4 s and air entry at 1.428409615548 s. Each time must agree within 1 µs, and transforming back to inertial coordinates must preserve position and velocity. A cutoff at 0.731 s misses the second primary.

## Free precession

Run `cargo test --locked --lib t02_precessing_tank`. A T-22 coasts at 180 km with no thrust or stabilization. Its symmetry axis starts along (0.8, 0, 0.6) and its angular momentum *L* points along +Z. For transverse inertia *A* and axial inertia *C*, the nose circles Z at *|L| / A* = 6 rad/s. The independent comparison constructs the tangent to that circle and measures the additional roll about the nose at *0.6 |L| (1/C − 1/A)*. Each case checks the two basis vectors, kinetic energy, unchanged angular momentum and the retained epoch of the coast.

| Simulated interval | Warp calls | Previous maximum axis error | Analytic maximum axis error |
|---|---:|---:|---:|
| One 60 Hz tick | 1 | 8.15 × 10⁻⁶ | 1.22 × 10⁻¹⁶ |
| 2 s | 1 | 1.50 × 10⁻³ | 2.90 × 10⁻¹⁵ |
| 2 s | 120 | 9.41 × 10⁻⁴ | 2.24 × 10⁻¹⁵ |
| 1,024 s | 1 | 0.871 | 3.18 × 10⁻¹² |

Axis error is the Euclidean distance between unit vectors. After 1,024 s the previous midpoint update had 0.416% relative kinetic energy drift. [Analytic free rotation](../../src/rotation.rs) reduced this to 8.88 × 10⁻¹⁶ on the same M3 Max. Eligibility requires exactly equal transverse moments, zero cross moments and zero external torque. Only a single symmetric part can use the longer [quiet coast](../../src/ground.rs) while tumbling. Multi-part assemblies still sample internal loads. Forced and asymmetric rotations retain the midpoint integrator.

## Driven turns and free tumbling

Run `cargo test --locked --lib t02_driven_turn`. The [attitude update](../../src/rotation.rs) keeps the analytic coast of a symmetric body. For driven or asymmetric turns it projects the changing inertial angular momentum into the moving frame at the start of each substep. The old midpoint update reused one momentum across the whole trial. It also selected the step count from the midpoint rate, which can be small through a reversal.

For a step of duration *h*, differentiate the body equations *L′ = T − ω × L* and *T′ = T × ω* with *ω = I⁻¹L*. Here *T* is the body representation of the constant inertial torque. Expand the rotation vector through fifth order, including the cross products of successive derivatives. The resulting turn uses a single Rodrigues rotation with two small-angle polynomials. Each step starts with at most 0.08 radians of extrapolated spin and 0.0064 radians of angular acceleration times *h*². The inverse inertia norm bounds the contribution of torque as its axis turns. Shortening a contact trial only cuts the last substep it reaches.

The independent reference starts from the identity basis. At every stage of classical fourth-order Runge–Kutta, form *ω = Σᵢ eᵢ (eᵢ · (L₀ + T₀ t)) / Iᵢ* from the three world axes and advance each by *eᵢ′ = ω × eᵢ*. The test stores the resulting right and nose vectors. Error is the larger Euclidean distance between matching unit vectors. Halving the reference step changed any component by at most 2.4 × 10⁻¹¹. The first three cases cover 1/60 s.

| Motion | Reference steps | Error at `6a0f7a2` | Revised error |
|---|---:|---:|---:|
| Reversal on a spherical body | 512 | 5.56 × 10⁻⁴ | 6.9 × 10⁻¹² |
| Asymmetric driven turn | 512 | 5.82 × 10⁻³ | 4.2 × 10⁻⁹ |
| Torque turning into a slender body's roll axis | 4,096 | 1.97 | 7.3 × 10⁻¹¹ |
| Asymmetric coast for 2 s | 8,192 | 2.38 × 10⁻³ | 3.5 × 10⁻⁹ |

A free body with moments (80, 1, 80.5) and starting momentum (4, 4, 550) advanced through 512 two-second coasts. Absolute relative kinetic energy drift fell from 79.2 to 9.30 × 10⁻⁷. This checks energy separately from orientation and does not impose a phase bound after 1,024 s.

A diagnostic build counted 2,868,747 numerical pose queries over all 168 [crash cases](../encounters/README.md#measuring-crash-ticks). Of these 2,855,562 used one substep and the largest count was 15. A work limit of 2,048 steps per query bounds the cost of extreme spin. Above it the remaining phase is approximated around the midpoint momentum. Free tumbling beyond that limit still needs a long-duration treatment.
