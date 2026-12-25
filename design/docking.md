# Docking physics

The coupling tab offers a symmetric end ring. The [R5 station adapter references](../research/hardware/R5/report.md) inform its exterior. The 1.25 m envelope, 210 kg mass and all operating limits here are provisional game values. The exposed face sits on top of the stack. The craft check prevents hiding another stack part above it.

## Contact

Arm both ends. Only the inert target in the practice scene grants standing consent. A pilot must be in control, flying and aboard. A clean first contact between the same two port instances can latch when the following conditions hold.

| Quantity at contact | Game envelope |
|---|---|
| Face centres | within 8 cm |
| Opposing axes | within about 3° |
| Normal approach | 0.001 to 0.5 m/s |
| Drift across the ring | at most 0.08 m/s |
| Relative rotation | at most 0.08 rad/s |

The solver measures speed at the moving faces, including rotation. Side scrapes, third-body impacts and failed approaches use ordinary collision response. The second ring swings into alignment, retaining its roll. The combined centre of mass and total linear and angular momentum determine the new motion. A capture that would add energy is rejected.

## Flight

A joint records both permanent member IDs and their current slots. At each common integration step, both craft contribute their current masses, inertia, forces and torques. The solver projects them back to the common motion about the barycentre using the parallel-axis theorem. Trial motion restores the joint with the rest of the world. Paired hulls stop colliding with each other while other contact pairs remain live.

One pilot controls the joined pair. In a two-pilot encounter the first ship in solver order takes the controls. The other retains ownership and can release. Staging is inhibited and propellant stays in the original vehicle. Capture and release invalidate old control leases. A saved session keeps both hulls and the joint. Removing a port, touchdown, a failed vessel or a load above the 450 kN game limit breaks the constraint. A commanded release applies balanced impulses at the common face for 0.2 m/s separation.

The initial implementation supports one occupied connection per craft. Multi-port station trees, crew transfer and cross-vessel fuel transfer are outside this model.
