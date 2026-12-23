# Positions and precision

[Architecture](../ARCHITECTURE.md) · [Simulation rules](simulation.md) · [Acceptance tests](validation.md)

**Keep each craft’s origin and bulk velocity in CPU `f64`. Use `f32` for positions and velocities relative to a nearby moving frame.** Two pilots on different planets can each have precise local physics. Moving a camera never changes where the simulation runs.

## What gets stored

| Scope | Representation | Lifetime |
|---|---|---|
| Active craft or group | Frame ID, epoch, axes and revision, with three `f64` components each for origin in metres and bulk velocity in m/s | Advance the group state in double precision. Preserve the state and any integration corrections needed for replay. |
| Unforced coast | Primary-relative `f64` center-of-mass position and velocity at an immutable epoch, plus primary and ephemeris revision | Evaluate the patched conic on the CPU in `f64` with refinement when needed. A sampled pose never replaces the orbit. |
| Parts and contacts | Local `f32` offsets and relative velocities, with original shape and material parameters available for refinement | Share the frame transform across a batch. Use `f32` for routine contact and structural work. |
| Terrain | Body-fixed patch origin in `f64`, local basis, nearby heights and vertices in `f32` | Use the rotating support’s velocity. Avoid adding small heights to a planet-sized radius in single precision. |
| Screen and map | Camera-relative `f32` instance transforms and local vertices | Rebuild per view. Scale distant map geometry on the CPU before narrowing. No GPU doubles. |

Time keeps its separate integer seconds and nanoseconds. Each origin or bulk velocity takes 24 bytes of coordinate data per group. A packed local vector takes 12 bytes before any alignment padding.

## Form a local position and velocity

1. Evaluate both poses at the same epoch. If two craft orbit the same planet, omit the planet’s common motion around its star. For distinct frames, transform only the differing branches into a common basis. Include origin velocity and spin as in [simulation §1](simulation.md).
2. Subtract the working origin and its velocity in `f64`. Check position and velocity errors separately before narrowing the differences to `f32`. Reuse the result for all parts in that group at the same epoch and revision. Parts already sharing a basis can stay in local coordinates.
3. Start with components below 128 m for clearance-sensitive work. Recenter around a contact pair or use several local origins within one coupled solve when necessary. Choose origins deterministically from simulation state. Transform both position and velocity together. Preserve constraints, momentum, physical identity and coast generation.
4. Use a local inertial frame for each short solve. If the working origin accelerates, subtract that acceleration from local dynamics so the bulk and local updates account for it exactly once. Keep the physical terrain query in its rotating frame.

[OrbitalState::relative_site](../src/orbital_state.rs) converts a site into a nearby working frame at the same epoch. Supply the displacement and velocity in nonrotating axes, including spin at the site. Keep the returned local state for refinement. Its `packed` method checks the position and velocity rounding errors separately against the caller’s limits in metres and m/s. Those limits cover conversion only. Account for uncertainty in the source or trajectory separately.

For example, two craft moving along the same axis at 7,500 and 7,500.01 m/s close at 1 cm/s. Converting both speeds to `f32` first gives 0.9765625 cm/s. Subtracting in `f64` first preserves the closing speed to the precision of a small local float.

## Restart a rigid-body frame

Use [`Mechanism::save_motion` and `restore_motion`](../src/motion_checkpoint.rs) between completed steps of a rigid-body scene. Supply a stable frame ID and the scene revision. Rebuild the same members, inertias, shapes, materials and contact pairs in the same order before restoring. Change the revision whenever those definitions change. The record checks the ID, revision and counts. The caller owns the immutable definitions.

KMF version 5 stores a one-byte [primary ID](../src/system.rs), integer epoch, origin, bulk velocity, impact cursor and base units. The loader requires metres, kilograms, seconds and radians. A producer declaring centimetres fails the compatibility check even if all field sizes still match. Each member keeps its working origin, local position and velocity, orientation and spin in binary64. Contacts retain their history and latest readings. The [replay test](../src/motion_replay.rs) compares the complete byte stream after each step. An impact ordinal belongs to one mechanism timeline. Simultaneous contacts share it, and steady support consumes no ordinal.

[Joint state](../src/joint_checkpoint.rs) includes released connections, motor and steering demands, unwrapped shaft position, suspension and stop settings, the moving mount socket, work, losses and both sets of reactions. Recreate the original ratings, steering hardware and second sockets. Floating bodies need the same cells and water definition. Their last impulses and work survive reload. Each solve rebuilds its temporary constraint rows and samples. Flight trajectories, mount damage, input logs and other world state require separate records.

## Where rounding matters

| Component magnitude | Spacing to the next larger `f32` | Spacing to the next larger `f64` |
|---|---:|---:|
| 100 m | 7.63 μm | 1.42 × 10⁻¹⁴ m |
| 600,000 m | 62.5 mm | 0.116 nm |
| 7,000,000 m | 500 mm | 0.931 nm |
| 150,000,000,000 m | 16,384 m | 30.5 μm |

Even double precision has limits. Adding 2 mm to 150 billion metres in `f64` and subtracting that origin again gives about 2.01416 mm. A guide’s 2 mm clearance belongs in vehicle coordinates. Keep both sides of a nearby interaction relative to their closest shared frame for as long as possible.

- **Slow motion.** At 120 Hz, 0.1 mm/s advances only 0.833 μm per step. Repeatedly adding this to a 100 m `f32` offset can erase the motion. Use a closer origin, compensated accumulation or a wider accumulator where needed. Persist any corrections that affect replay.
- **Thrust and cutoff.** Integrate the group state numerically during a burn. Retain full CPU precision through cutoff, separation and primary changes. Derive the new coast from the solved state once unforced. Map, warp, flight and intercepts share that evaluator.
- **Fast or ambiguous contact.** Include source, transform, timing and rounding uncertainty in swept bounds. If a velocity, clearance, impulse or structural decision is too sensitive for `f32`, recompute from the original trajectories and geometry in `f64` or higher precision. Widening rounded local data cannot recover lost detail. Hold warp at the last certified time if classification remains uncertain.

## Decision and evidence

The [M3 Max benchmark](../benchmarks/origins/README.md) compared integer and double origins with identical local inputs. The [results](../benchmarks/origins/summary.txt) varied with group size and how the compiler combined the loops. Double origins simplify orbit and integration work, with no extra coordinate storage over 64-bit integers. The benchmark does not establish full-game performance.

Use [T01a and the fleet workloads](validation.md) to test origin changes, relative velocity, drift, precision fallback and frame cost. The 128 m working range is an initial test value. See also the supplied [flight analysis](../research/reports/P3.md), [rendering precision example](../research/reports/P6.md) and [measurement protocol](../research/reports/L3.md).
