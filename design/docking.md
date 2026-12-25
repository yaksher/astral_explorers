# Docking physics

The coupling tab offers three compatible ports. The 1.60 m NDS trainer, 1.75 m Dragon fitting and 2.3876 m IDA-2 adapter share a 1.42 m seal circle and the same contact surface. Their housings taper out to different stack diameters. The [hardware survey](../research/hardware/catalogue/fittings.toml) records which dimensions, masses and operating limits come from measured hardware. The segmented guide ring and the generous approach tolerances below are gameplay approximations. The exposed face sits on top of the stack. The craft check prevents hiding another stack part above it.

## Practice targets

**4 Dock** leaves the target as an unlit assembly. **5 Station** puts two fully simulated ships in a 180 km orbit, with their face centres 1.5 m apart and approaching at 0.075 m/s. Each first stage must stay intact and expose a usable port and an active command module or probe. The visitor and laboratory run separate electrical systems. Losing control on either side before capture prevents latching. In this solo exercise the laboratory answers a new arm request after separation if it still has control. In a shared flight each pilot decides independently.

The map and steering use the live state of the laboratory. A saved session preserves it as the second roster entry. Practice locks fleet changes and EVA, and a pad retry brings back the visitor alone.

## Contact

Arm both ends. Only the passive target grants standing consent. A pilot must be in control, flying and aboard. A clean first contact between the same two port instances can latch when the following conditions hold.

| Quantity at contact | Game envelope |
|---|---|
| Face centres | within 8 cm |
| Opposing axes | within about 3° |
| Normal approach | 0.001 to 0.5 m/s |
| Drift across the ring | at most 0.08 m/s |
| Relative rotation | at most 0.08 rad/s |

The solver measures speed at the moving faces, including rotation. Side scrapes, third-body impacts and failed approaches use ordinary collision response. The second ring swings into alignment, retaining its roll. The combined centre of mass and total linear and angular momentum determine the new motion. A capture that would add energy is rejected.

### Docking sight

Arm your port with **H**. With a working target port within 100 m, the sight appears
to the left of the port-gap strip. The violet dot marks the target face’s
current lateral position in the pilot’s port plane. The outlined diamond
projects that position to the pilot’s face plane using current relative
velocity. The estimate assumes no further thrust or rotation and is hidden
while opening, below 0.001 m/s closing, behind the plane or more than 60 seconds
from arrival.

The time above **MISS** estimates arrival at the face plane. **BEHIND** means
the other port is aft of that plane. **NO ETA** marks other cases without a
projection. The card also shows lateral **DRIFT**, face
**TILT** and relative **SPIN**. The green inner ring represents 8 cm of lateral
offset. The projected miss turns amber outside that ring. On a forward mount
with RCS, the sight labels **J/L** for left/right and **U/O** for up/down in
the pilot’s body axes. Arm RCS to use those controls. Follow the target,
cancel lateral drift and keep the faces opposing with little relative spin.
The ring alone cannot guarantee capture. The gap, facing, closing speed,
drift and spin must all meet the contact limits above. Once mated, use the
existing port-load card.

The sight also works for solo ships launched separately into the same world.
With no selected target, it looks for the nearest free, controllable ship
with a working port on the same body, within 100 m of face-to-face gap.
The other port may still be closed. The sight is advisory and does not select
a steering reference or arm either ship.

Use **Return to Space Center → Tracking Station** to pilot each ship in turn.
Arm each port with **H**, then switch back to the approaching ship. Separate
launches can have very different positions and velocities. Match the orbits
and align the faces manually before relying on the sight for the final approach.

### Reproduce the two-launch flight

The [recording example](../examples/orbital_docking.rs) puts the laboratory
and visitor in adjacent Earth orbit berths. Both start prograde. The
visitor points retrograde, holds that attitude and uses short translation
inputs to approach. It brakes to 15 cm/s for the last metre, remains docked
for five seconds and releases. The recorder checks the final state against
an independent replay. These inputs illustrate one approach to this pair.

```sh
cargo run --frozen --no-default-features --example orbital_docking
cargo run --frozen -- --capture target/approach.png recording target/orbital-docking.kmr --tick 4080 --camera free 1.6
cargo run --frozen -- --capture target/mated.png recording target/orbital-docking.kmr --tick 4520 --camera free 1.45
```

## Flight

A joint records both permanent member IDs and their current slots. At each common integration step, both craft contribute their current masses, inertia, forces and torques. The solver projects them back to the common motion about the barycentre using the parallel-axis theorem. Trial motion restores the joint with the rest of the world. Paired hulls stop colliding with each other while other contact pairs remain live.

One pilot controls the joined pair. In a two-pilot encounter the first ship in solver order takes the controls. The other retains ownership and can release. Staging is inhibited and propellant stays in the original vehicle. Capture and release invalidate old control leases. A saved session keeps both hulls and the joint. Removing a port, touchdown, a failed vessel or an overload breaks the constraint. A commanded release applies balanced impulses at the common face for 0.2 m/s separation.

### Port loads

After capture, the solver recovers the impulse and couple transmitted through the mating face. It removes the moment of the face force about the spacecraft centre of mass before evaluating the couple. The indicators on both ships use the same demand relative to four [IDSS reference loads](../research/hardware/catalogue/fittings.toml).

| Component | Reference |
|---|---|
| Axial force | 17.7 kN |
| Shear force | 16.7 kN |
| Bending moment | 68.7 kN m |
| Torsional moment | 15 kN m |

The root sum of squares of the four ratios is an estimated game rule. The card turns amber at 80% and the joint fails above 100%. A split step shorter than a microsecond can still cause a failure if it carries a large impulse. Otherwise it leaves the gauge at its last resolved reading. After a failure, arming the port clears the warning.

The initial implementation supports one occupied connection per craft. Multi-port station trees, crew transfer and cross-vessel fuel transfer are outside this model.
