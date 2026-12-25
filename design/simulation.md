# Simulation rules

[Architecture](../ARCHITECTURE.md) · [Positions](coordinates.md) · [Acceptance tests](validation.md) · [Implementation plan](../WORK_PLAN.md)

The central rule is simple. A prediction can rule out work, ask for refinement or offer a possible event. Only the simulation host can change the world. A missed impact and a spurious orbit change caused by a rejected impact are both bugs.

## 1. Time and frames

Use SI metres, kilograms and seconds, radians, right-handed axes and explicit frame IDs. Label points, directions, angular rates, forces (N), couples (N·m), impulses (N·s), power (W) and energy (J). All contributions to one solve refer to the same instant and inertial origin. Preserve original body-relative state until a relative query can subtract nearby origins. Never subtract two distant single-precision world positions.

Follow the [position model](coordinates.md). Store a group’s origin and bulk velocity in `f64` in a named frame. Subtract common motion at the same epoch in `f64` before narrowing offsets and relative velocities to `f32`. Check both error budgets. Recenter working coordinates without changing the clock, trajectory, material state or constraints. Preserve any integration corrections that affect replay.

Use a signed 64-bit count of whole seconds and a normalized unsigned nanosecond remainder. Compute differences in integer time before converting a bounded local span to seconds at the precision the query needs. Derive control and step boundaries from integer ordinals and a rational rate, including the fractional remainder. Repeatedly adding rounded 1/120 s would drift. An event owns a time interval until resolved. Rounding an accepted instant to the simulation clock must fit both the temporal and spatial budget. If no representable instant qualifies, keep it unresolved. The wall clock controls how much work to request, never the physical answer.

A frame with origin O, orientation R and inertial angular velocity Ω transforms local x and relative velocity u as

```text
p = O + R x
v = velocity(O) + R u + Ω × (R x)
```

Apply both translations at the same epoch, including when primaries move. For coast evaluation choose nonrotating axes relative to the active primary. Evaluate terrain in the rotating body's frame. Recenter close contacts in a common local inertial frame. Use local floats for nearby geometry and camera-relative floats for presentation. Account for any remaining frame, rotation and rounding errors in the query.

## 2. Coast, thrust and the map

A coast record contains a trajectory generation, primary and ephemeris revision, gravitational parameter μ, immutable epoch t₀, Cartesian center-of-mass position r₀ and velocity v₀. Use CPU `f64` for these initial conditions, the orbit solve and the evaluated center-of-mass pose. Derive local `f32` views only after the frame transform. Use the full solver state for refinement, orbit transitions and cutoff. Keep attitude, local flex, inventory, heat and scheduled controller activity separate. Preserve an unchanged center-of-mass track even while the craft rotates. Motion of a part relative to the center still matters to collision detection.

- Use a safeguarded universal-variable Kepler solve from the original state at every requested epoch. Cache immutable invariants. Check degenerate input, conditioning, finite results and error bounds. Use bracketed refinement and higher precision for difficult phase reductions or return an explicit unresolved result. For an ellipse reduce whole revolutions only in state evaluation. A search across ten turns must cover all ten turns.
- The map, server, warp, flight display and intercept solver call this evaluator. The map may tessellate a path adaptively for display. No sampling point replaces the epoch and no display chord becomes authoritative motion.
- Enter active dynamics on a real trajectory-changing force, impulse or constraint. Integrate finite thrust, gravity, changing mass and environmental forces numerically. A maneuver plan gives a predicted cutoff. Actual fuel exhaustion, interruption or staging sets the real endpoint. Create a fresh coast from the solved center-of-mass state only when unforced again. Zero thrust, a rejected candidate, a controller query or a camera change alone cannot rebase a coast.
- Use authored nested spheres of influence with directional crossings. Inward entry selects the child and outward exit selects its parent. At exact tangency stay with the current primary. Resolve any eligible overlapping children by declared content priority and stable ID. Validate that content does not create instant switch cycles. Transform position and velocity continuously at the crossing. Acceleration may change. Recheck the new patch before continuing.
- At high warp, evaluate free spin analytically for the spherical or principal-axis case. For arbitrary torque-free bodies conserve inertial angular momentum and integrate orientation with bounded error. A conservative enclosing radius can screen spans without resolving attitude at every instant. Bring attitude up to the query epoch before a directional command, exposure or detailed contact. Schedule heat, control and resource deadlines even on coasts.

**Who owns a track?** A free assembly joined by welds and articulated physical constraints has a single center-of-mass coast in the point-gravity model. Solve relative motion about it, including internal actuator reactions and fuel transfer. Recenter local mass offsets consistently without jumping the geometry or feeding internal forces into the conic. An actual separation gives each free child its own state at the event. A detached carriage sharing controls is a separate mover, even while nearby. A trajectory-changing contact invalidates the affected motion predictions.

References and qualifications are in [P3a–b](../research/reports/P3.md), [P3's check](../research/checks/P3-by-W4.md) and [L3](../research/reports/L3.md).

## 3. One intercept solver for planning and warped collisions

**Known tracks give a scheduling advantage.** Index intervals where vehicles could approach closely. Do not run a local contact solver on the distant fleet each tick. The player's closest-approach view and the collision scheduler share the track representation and relative-distance calculations. A map query for the single nearest approach is insufficient for collision safety. The safety query must cover every possible overlap in the requested interval or identify what remains unknown.

1. **Bound the horizon.** For each track take the earliest of the requested horizon, next maneuver or control discontinuity, patch boundary, possible atmospheric or terrain entry, shape change and end of a certified prediction. Handle earlier possible encounters during that horizon too. A landed object follows its moving support. A forced craft provides a short bounded trial. Do not extrapolate an old conic through a burn.
2. **Index conservative envelopes.** Use time slabs with closed spatial bounds for each track segment. A same-primary radial range expanded by craft radius can reject disjoint shells early. Build a bounding volume hierarchy over overlapping time spans with whole-interval bounds in a common ancestor frame. Include translated primary motion, the full orientation and articulation envelope, possible deformation and numerical error. A change of primary or membership in a different partition never rules out a pair by itself. Include craft-to-ground and craft-to-supported-object queries. Terrain has its own bounded spatial tree.
3. **Search plausible pairs at common time.** For relative center displacement x(t), let ℓ be the line between its endpoints over duration h. With continuous velocity and a bound A on relative acceleration over the entire span, the maximum chord error is A h²/8. Reject only if the minimum norm of ℓ on that timed segment exceeds both enclosing radii added together, that error and outward rounding margins. Bound gravity using the minimum possible radius over the interval, including periapsis. Include moving origins and position and velocity rounding errors in the bounds. Use original data to refine uncertain local separation. Split at impulses. Without a valid bound, subdivide or declare uncertainty.
4. **Refine all relevant windows.** Use conservative subdivision and extrema of squared distance, including stationary points where relative position dotted with relative velocity is zero. A root finder on endpoint signs or one local minimum may miss a grazing or repeated pass. Process surviving intervals earliest first. Produce intervals of possible proximity, a certified clear prefix and the next search frontier. Exact linear sphere tests are a useful special case. Paths crossing at different times are insufficient for a hit.
5. **Schedule once and reuse.** Cache clear-through times and queued windows keyed by track, ephemeris, envelope and shape revisions plus interval and frame. Store empty-space certificates at hierarchy nodes where possible. Keep a time-ordered frontier rather than an all-pairs table per frame. Sliding the horizon searches uncovered intervals. A changed track invalidates affected pairs and ancestor bounds, including previously clear results. A new object must enter the index before any further skip. A spin or joint edit can preserve a conservative orientation-independent sphere rejection. Detailed misses also require matching attitude, articulation and deformation histories, together with terrain and support revisions. Never accept stale exclusions.
6. **Hand off to shape checks.** At the earliest window, evaluate both poses over that interval. Traverse per-craft convex hierarchies and check actual geometry at synchronized times. Maintain a lower distance bound and an upper closing-speed bound including both angular rates, lever arms and moving links. Refine uncertain features. A rotational sweep with stationary centers must work. A hollow rail uses multiple shapes that preserve its opening. Confirm contact, reject it without mutation or request more time resolution.

Restoring a flight during a certified clear interval must preserve its start, end, trajectory keys and any separating planes needed for revalidation. Its endpoint can select the first step of the local solver. Replacing that endpoint with a new one from a later epoch can shift contact time by a fraction of a nanosecond. Discard the sweep, search scratch and trial bodies. Recheck every retained key and plane before advancing.

Track interval count, hierarchy visits, candidate pairs, exact shape tests, cache hit rate, invalidations, unresolved spans and time advanced per real second. Dense overlapping fleets can still produce quadratic work. Split batches or reduce warp. Never silently truncate the candidates or depend on visibility. This implements the owner's intercept requirement using the conservative tests in [P2a](../research/reports/P2.md) and [P3b](../research/reports/P3.md).

## 4. Advance and commit

For active dynamics, begin at 120 nominal steps per simulated second with 60 Hz controls. At 1× wall time releases whole globally anchored intervals. A render request never truncates an active step. Split at authoritative events and retain the next original step boundary. The requested epoch below is a simulation deadline, independent of frame cadence. Extra contact iterations or local substeps do not advance the clock twice. A quiet coast can skip all nominal steps until the next relevant deadline. Use a semi-implicit velocity update with a time-centered force estimate and normalized attitude integration as the first active baseline. Integrate the group origin and bulk velocity in `f64`. Preserve small local increments through trial subdivision, active updates and restarts. Compare free burns against a separately refined integrator. For a candidate whose earlier occurrence changes the trial motion, reintegrate the shortened interval and revalidate it.

```text
advance(requested_epoch):
  while committed_epoch < requested_epoch:
    capture committed revision and outstanding work
    bound interval by request, exact commands and validity limits
    propose motion, force boundaries, intercepts, ground contacts and thresholds
    merge all bounds and candidate brackets in the same frame and time
    prove the earliest clear prefix, refine any overlapping candidates
    if an earlier possibility remains unresolved:
      shorten the trial or return the last safe time and a reason
    advance scratch state to the accepted boundary, integrating rates once
    resolve a genuine simultaneous group against its common left-limit state
    validate revisions, residuals, storage and accounting
    atomically publish new time, state, events and dirty keys
    re-query remaining time against the new state
```

**Tie policy.** A bracket overlap is uncertainty, not proof of simultaneity. Refine until separable or until the joint contact conditions are satisfied at a common representable instant. At such an instant close the previous half-open interval, credit its accumulated heat and loads, and latch first-reached thresholds. Resolve arriving contacts together on the pre-edit geometry. Apply resulting breakage and mass changes, then validate scheduled docking, staging and edits against the surviving graph. Recompute frame membership and environment. Apply still-valid command changes for the right-hand interval. Record deterministic priorities and IDs for discrete conflicts. Recheck zero-time consequences before advancing. A simultaneous arrival and stage command therefore cannot let the old craft evade the impact.

Already resting contacts use the sustained solve. Do not replay restitution. A zero-speed tangent is a touch with no impact kick. Initial overlap uses an explicit bounded separation correction and diagnostic, never an invented high-speed hit. Limit retries and zero-time iterations. On exhaustion slow warp and retry from the last valid state with smaller windows. If no progress is certified, pause that shared clock and identify the blocking pair and interval. Never spend time debt by skipping physics.

### Piloted formations

[Flight formations](../src/fleet.rs) place independently built vehicles on Earth’s level apron or in circular orbits. Each new ship enters at the current epoch. Solo pilots can select any supported orbit start. LAN pilots use Earth at 180 km. The four LAN stations can each launch multiple ships. Try the seven apron sites from the center outward in 80 m steps, reusing vacated sites. Check its enclosing radius against every existing hull before insertion. Launch clamps carry an unlit ship with Earth and exclude it from contacts until ignition. An orbit start uses the usual first stage, including any immediate cuts.

The first ship owns the shared encounter workspace. Each additional ship keeps its own attitude, guidance, feed and structural state. Advance each on a private trial, retry at the earliest interruption and append releases in ship order. A first pointing pulse or a guidance cut can stop a trial with no elapsed time. Keep that ship’s instantaneous change and restore every other body to the start. Recheck each ship’s rate limit before the next coast. All ships and fragments participate in the same swept contacts and tank effects. The two-body compression shortcut requires a single pilot and one passive body. Multiple pilots use the general contact solver. Ship slots survive a disconnect. Fragment indices follow all ships, so insertion shifts their support and impact references and invalidates cached pairs.

Shared impacts, sliding, released hardware and tank effects keep the same inertial source and epoch for each observer. Only a participant gets the cockpit sound path. Expire each pilot’s observations on the common clock.

## 5. Builder, mechanisms and structures

### From authored parts to a loaded vehicle

The placement tree serves selection, symmetry and undo. Maintain independent relations for material connections, movable joints and limits, resource flow, contact exclusions and control membership. A locked port contributes the explicitly chosen connection type. A weld cannot silently supply fuel, suppress all self-contact or give one pilot control of the other craft.

Build stock and customized parts with the same deterministic generator. Normalize parameter units. Validate dry mass, center, positive physical inertia, disjoint displacement volumes, section properties, sockets, collision pieces and visual meshes. Key immutable records by generator version, schema, geometry, inputs and material. Keep fuel fill, orientation, heat, plastic rest offsets, function and usage limits live. Rotate local inertia into one frame and apply the parallel-axis theorem. Recalculate mass moments on fuel transfer and stage separation. Account for mass leaving the craft and its momentum flux. A thrust model that already accounts for exhaust momentum must not add it again.

Offer a batch weld preview. Check compatible surfaces, gap, alignment, positive overlap, excluded stage planes, intended clearances and the swept travel of nearby mechanisms. Highlight unintended alternate load paths that would prevent staging. On acceptance, revalidate the preview generation, reserve resources and apply a single undoable graph edit. Keep intentional self-contact between moving units. Reject stale redo operations even if the old and new parts look identical.

### Solve and break

**Stiff baseline.** Begin with one compound rigid motion per welded component for bulk movement and an unreduced three-dimensional elastic frame for internal displacement and load. Give part sections and seams separate axial, shear, bending and torsional responses. A rigid part can contain several load sockets and deformable members. A transverse weld must transfer moments where specified. A purely axial horizontal pin does not reproduce that behavior. Compare a dense small reference with the runtime sparse solve before reduction.

- For slowly varying loads, assemble point forces, intrinsic couples, joint reactions, current masses and inertia. Remove the predicted rigid translation and rotation loads, including angular acceleration and centripetal terms. Project out the remaining free rigid modes with a mass-weighted constraint or null-space basis. Introduce physical supports only at real contacts. Uniform free fall must not look like a rocket fixed at one end.
- Solve the constrained elastic problem in transported component axes. Use a positive-definite solver only when those conditions hold after projection. Detect mechanisms, rank loss, negative stiffness and missing constraints. Retry with a rank-revealing reference or classify a free mechanism. Do not silently pin an unsupported node. Reuse symbolic work only while sparsity and ordering remain valid. Reuse numeric factors only while coefficients and constraints match.
- Carry elastic displacement, plastic rest change, damping, temperature, function and separation as distinct quantities. Start with piecewise elastic response and a plastic return to the authored yield surface, with persistent rest extension or curvature. Evaluate jam or lost function separately from breakage. A failed part can retain mass and contact. A cut is a graph operation. Rebuild sections after irreversible changes. Defer detailed buckling, fatigue and internal crack geometry.
- Apply consequential deformation to collision, attachment, exposure and control geometry. A rigid contact proxy is eligible only when estimated displacement plus uncertainty fits the clearance allowance. Start with a limit of 10% of remaining positive clearance and require refreshed geometry at active contacts. If contact identity, closure or failure can change during the pulse, solve the affected group together with its deformable members from the pre-event snapshot. Expand the group or use the full component if boundary reactions cannot be bounded.
- For short loads, resolve inertia and elasticity together over the pulse with progressively refined implicit substeps. Compare a coupled reference with any cheaper reconstructed load history. Track duration independently of nominal physics step. The same impulse applied over different durations need not cause the same damage. Never infer peak force from impulse divided by frame time.

During a pulse the implicit midpoint solve can use [block elimination](../src/stack_solve.rs) on an ordered chain with exactly axisymmetric masses and socket responses and no active wall tangent. Check the original mass-weighted residual for every result. If the geometry, a positive pivot or the residual fails, solve from the original loads with preconditioned conjugate gradients.

**Contact and robotics.** Use local `f32` for routine contacts. Where uncertainty can change contact order, impulse or structural failure, recompute from the original inputs on the CPU in `f64` or higher precision. Begin with clipped persistent manifolds, accumulated sequential impulses, friction bounds on the accumulated tangent impulse and a low-speed bounce cutoff. Refresh anchors on normal drift, feature changes, changed time step, geometry, mass, material, support or topology revisions. A warm start is a solver guess. Only the final momentum change enters the event record. Escalate poorly converged contacts to smaller steps and a local coupled block before considering a different solver. Version-specific linear cast and frozen target behavior in [P2's audit](../research/checks/P2-by-W3.md) rule out delegating the encounter guarantee to a generic cast.

Represent motorized revolute and prismatic joints, suspensions, limits and passive guides as constraints between distinct moving bodies. Do not impose a guide constraint and duplicate all of its constrained directions with hard contacts. Begin with rigid rounded tires under axle torque and suspension. Test a compliant ring only if matched traversal or traction tests justify it. In a free rolling carriage, control loss changes motor demand and leaves contact and momentum intact.

[Powered flight joints](../src/robotics.rs) identify the output branch by cutting the upper seam in the live connection graph. A bypass through a weld or strut locks that seam. [Rest transforms](../src/articulation.rs) carry the physical member IDs, inertia, wall panels, nozzle directions, sockets and stiffness bases through every unopened staging row. Compose the small elastic deflections on top of those transforms. Reuse the mounted shapes for swept self-clearance, encounter queries, surface support, selection and rendering. After separation, an unpiloted assembly retains its locked shape.

For each moving joint, split the airframe into the two connected rigid bodies with their current mass tensors. Solve the relative rate and reaction with the [mechanism solver](../src/mechanism.rs) at up to 1/240 s per substep. Subtract the common velocity and spin already integrated by flight. A parked base instead supports the load against local gravity. The provisional limits are 3,500 N m for the turntable, 6,000 N m for the hinge and 12,000 N for the ram. The shared bus pays a travel cost plus one charge unit per 15 kJ of positive motor work. There is no regenerative braking. Stops, blocked motion, loss of control and power failure latch the mechanism.

The solver processes simultaneous flight joints in installation order with other joints locked during each solve. It uses an end-of-step rigid pose for external impacts. This approximation excludes joint back-driving from contact impulses and simultaneous multi-axis dynamic coupling.

**One physical transaction.** Give the event group a unique ID, timestamp, common inertial origin, pre-state revisions and unique feature rows. For pair A, B use normal A→B and impulse J applied to B with −J applied to A at the same physical point. Use the final solver momenta or apply the recorded impulses once. The structural solver receives that load history without adding a second bulk kick. For deforming contact discard the old trial when resolving the coupled group. Never combine two trials' impulses.

A finite contact pulse consumes simulation time. Start a sustained coupled solve at first touch instead of committing a separate instantaneous impulse. End the trial at the earliest intervening break, command, new contact or separation. Advance only the accepted fraction and re-query. For docking, choose an eligible capture constraint instead of a rebound before the solve. Validate latch survival after damage, carry both momenta and account for energy lost on capture. If the latch cannot exist, discard the provisional capture and solve ordinary contact from the snapshot.

After a batch of failed or released edges, traverse the surviving graph in each affected former component. A redundant cut can leave one component. For each actual fragment sum member mass and momenta using its pre-separation velocity, including spin and resolved flex. Reconstruct center, inertia and angular momentum about a common reference. Preserve heat, plastic history, resources and surviving links. Account explicitly for released strain and work by separation devices. Renew contact, mass, trajectory, control and spatial revisions, then process the remaining time.

See [P1a–d](../research/reports/P1.md), [P1's check](../research/checks/P1-by-W2.md), [P2b–d](../research/reports/P2.md) and [P5a](../research/reports/P5.md).

## 6. Control and resources

The pilot, stability controller or bounded program emits a desired force and torque in an explicit frame. Provide direct throttle groups, rotation damping, attitude hold and translation by default. Assemble each physical actuator once with force f and moment (p − center) × f plus any intrinsic couple. Masks select main, reaction or shared roles. Recompute columns and bounds after mass, gimbal, pressure, damage or fuel changes. Constrain aggregate consumption at shared supply ports.

Use torque priority for hold and an exposed thrust priority for manual burns. Compare normalized bounded least squares with direct groups and incremental desaturation. Display the achieved-minus-requested residual and prevent controller windup. Direct groups remain a feasible fallback. Debit actual delivered impulse and separately declared idle costs. Advance fuel flow to depletion and schedule an exact cutoff. Shared controllers across vehicles send separate validated demands. No artificial reaction transfers across open space.

Compile player programs to bounded instructions over a read-only snapshot. Include expression work, queried objects, host calls, memory and queued commands in the budget. No ambient wall time or unlogged randomness. A complete output applies at the next valid control boundary. Discard partial outputs on exhaustion, neutralize that program's demand and surface the fault. A controller sleeping until a scheduled instant can permit warp. A program requiring continuous samples limits warp unless its output can be proved unchanged. See [P5b and its worked allocation case](../research/reports/P5.md).

## 7. Air, ground, water and heat

All providers share the trial interval and emit loads at their true points, intrinsic couples, heat rates, conservative boundary windows and revision dependencies. A shoreline crossing may invoke all providers. Specialization is optional and has to earn its maintenance and transition costs.

| Provider | First behavior | Recompute or wake when |
|---|---|---|
| Air | Co-rotating still atmosphere with smooth density falling to exact zero at an authored top. Use local relative velocity at each exposed part and wing strip, tabulated drag and lift by Mach and incidence, bounded transonic and stall curves, closed-bay tests and directional occlusion. Apply heating separately. | Staging, shielding, deployment, deformation or attitude changes can expose distant surfaces. Query directly or rebuild before using an invalid mask. A mass change moves lever arms even if geometry stays fixed. Compare FAR-like section or voxel bakes only if the baseline misses design effects. |
| Ground | Query authoritative planet-fixed height, normal, material, surface velocity and revision at time. Begin with active contact and verified rest. A parked pose is relative to a stable support and retains a swept envelope. | Approach, thrust, support edit, loss of friction, load shift, shoreline transition or scheduled mechanism motion. Revalidate support before deciding lift-off. Restore actual position-dependent ground velocity and spin on physical release. |
| Water | Clip disjoint sealed hull volumes against a calm local water plane. Apply ρgV at the displaced centroid. Compute drag at wet samples relative to water including body spin. Resolve entry time and seabed contacts without a second solid water surface. | Attitude, shape, immersion, primary or terrain revision changes. Prevent duplicate displacement from overlapping pieces and ensure still-water drag removes relative energy. No flooding, leak-driven water mass, wave dynamics or detailed flow in this scope. |
| Heat | One capacity per part, absorbed power from the environment and atmospheric entry, signed conduction per undirected edge and radiative loss. Integrate in joules. Use stable substeps or an implicit exchange when needed. | Visibility boundaries, contacts, geometry, thermal path cuts or the first reached status threshold. Old conductive paths operate only before the cut. Thermal updates do not re-fit coast translation. |

For heat thresholds, credit the preceding interval before the new shadow or load takes effect. Equality counts at the first instant reached, including the start of a plateau. Rearm only under an explicit recovery rule. Separate visual tint, temporary loss of availability, irreversible damage and physical separation.

These choices draw on [P4](../research/reports/P4.md), [P4's check](../research/checks/P4-by-W5.md) and [P5c–d](../research/reports/P5.md).

### Local terrain history

[Terrain](../src/terrain/edits.rs) indexes excavations in 64 m Cartesian cells in the rotating primary frame. Each cut lowers the existing rock surface by a smooth offset with a level inner half. Cuts below sea level expose water on Earth and Titan. Gas bodies reject cuts. A near physical query uses all frequency bands. Coarse views attenuate edits smaller than a grid interval. The current edit envelope is a radius of 2–64 m and depth up to a quarter of that radius.

The binary terrain log starts with `TER`, a single version byte (2) and a little-endian `u32` record count, limited to 16,384. Each record stores a [body ID](../src/system.rs) byte and five little-endian `f64` values in metres for the body-fixed center on the reference sphere, radius and depth. The generator and index are reconstructed. Invalidate both histories after their shared prefix, since reverting or branching can change support even at equal record counts.

## 8. Energy events and later gameplay extensions

For a closed contact group, record signed available dissipation as kinetic energy before plus external work minus kinetic energy after minus the change in stored mechanical energy. Include rotational motion and moving-support work. For open systems track exported mass and energy separately. Include retained fragments in final kinetic energy. Partition the remaining group amount once across heating, permanent change and explicit sinks. A negative unexplained remainder is a diagnostic. Do not clamp it away or let each feature spend the whole amount. P1's transient response and P5's heat history must close against the same group.

**Design proposal beyond the reviewed evidence.** The survey analyzed passive impact and heat. The following game behavior requires its own tuning and play tests.

- A moving projectile enters the same timed geometry query as another moving object. A thermal beam deposits absorbed energy only over visible intervals of the moving target. Both use ordinary part status, avoiding a second independent destruction system.
- A spent, intact or ineligible tank cannot release inventory. A triggered game explosive or eligible damaged tank consumes a finite authored resource once. Use separate, bounded effects for atmospheric pressure, expanding gas or ejecta and stress through connected solids. Ambient pressure vanishes in vacuum. Physical shielding and severed paths change the recipients. Visual effects have no authority.
- Queue secondary events with parent IDs, delivery time and remaining credit. Deduplicate recipients and stop cycles. Keep substantial fragments tracked. Aggregate or discard cosmetic particles first. If authoritative backlog reaches its budget, slow the simulation and resume in order. Defer plasma.

### Test cannons

[Jolt](../src/cannon.rs) is a fictional forward-firing test fixture. The magazine and cycling deadline belong to each physical mount. At an accepted firing command the simulation transfers the mass of one calibration puck to a separate free body, preserving the barycenter, angular momentum and linear momentum of the assembly. All ready mounts share the [ejection work solver](../src/ejection.rs) for that instant. The pucks then use ordinary continuous hull and terrain encounters. The mount orientation sets aim. Magazine depletion and damage follow the mounting part through separation. Docked vehicles and clamped vehicles inhibit the command.

### Staged burst charges

[Pyre](../src/combustion.rs) stores one release per physical mount in the [resource inventory](../src/craft/routing.rs). Staging assigns an absolute deadline to each selected copy before any cuts. A countdown limits the common advance to its deadline. Only a failed casing counts as a new open source, so a collision can still interrupt the advance early. Service simultaneous releases in body and member order after all bodies reach the accepted epoch. Close the source before distributing the pulse to prevent cycles.

Pyre and the larger Nova game charge use the same [heat, structure and impulse budgets](../src/blast.rs) as a sudden tank failure. Nova uses a wider reach for both ejecta and air pressure. These are fictional game ratings. The visual cue uses equivalent game fuel mass. The part keeps its dry mass and neither stores nor draws propellant.

### Shelter from tank failures and charges

Estimate exposure at the nearest face of each part. Other hulls, including vehicles waiting on clamps, use a single sample along the [release ray](../src/blast.rs). Clamped craft stay on the pad without absorbing the release. Test the finite segment against nearby facility solids at the release time. The solid floor also screens the receiver. Use the reference sphere on Earth’s flat launch plain, otherwise sample the edited terrain with 25 cm spacing and skip spans cleared by the local slope bound. Tangencies and details narrower than this spacing can be missed.

Cover stops the direct component. In air the receiver retains 8% of its pressure contribution before the small-dose cutoff and shared energy limit. This is a gameplay approximation. Water adds no shielding and there is no simulation of pressure reflecting from a wall. The connected structure still carries mechanical loads.

### Thermal pulse timing

[Lumen](../src/beam.rs) spends a precharged store over a second. During each control interval, extrapolate relative velocity and angular rate from the starting poses. Intersect the beam with deployed, deformed [piece geometry](../src/beam_ray.rs) out to 500 m. An outward offset bounds possible blockers and an inward offset bounds a guaranteed arrival. Subdivide ambiguous spans chronologically. Use the midpoint on intervals shorter than 0.5 µs or after 128 subdivision samples per emitter. An unresolved grazing interval can therefore be approximate.

The earliest change of receiving part or pulse cutoff bounds the shared step. Install power by physical member ID and let the existing thermal trial commit only accepted elapsed time. Clear the temporary sources after advancing. A broken or disconnected emitter loses its remaining charge. A lost receiver can stay opaque and continue to absorb energy. The same hull query includes the rotating [space center solids](../src/ground/buildings.rs). Structures and clamped vehicles block a pulse and remain undamaged. Clamps use the complete pre-ignition shape and center. A restrained burn after ignition advances heat, propellant and power up to the first failure. Clip the displayed line to the accepted poses after each step.

[Terrain shadows](../src/beam_ground.rs) use the rotating solid surface, including excavations. Water is transparent in this model. Reject distant arcs outside the highest shell. On the unedited Earth launch plain, use the near intersection with the reference sphere. Elsewhere sample the full physics height field every 4 m along the ray, refining to 1 m around indexed edits. A slope bound can skip longer clear spans. Refine the first bracket by bisection. Features narrower than the sampling interval can be missed, particularly at a tangent.

Only the transverse component of motion moves the height sample across the ground. Use it to bound possible changes of elevation. For motion shorter than one sample spacing, approximate uncertain clearances by two linear segments through the endpoints and midpoint in time. Otherwise split the exposure interval as for a moving vehicle. Always recompute the displayed endpoint against the accepted pose.

### Example end-to-end trace

A planned intercept window overlaps a staging time. Advance only to the earlier certified boundary. If staging happens first, retire the old envelope and search both child tracks, including a discarded booster. If an impact comes first, solve it once against the intact structure. A failed rung may change the load path without making two vehicles. Revalidate the pending stage command against the new topology. If no actual contact occurred, leave the original coast untouched. Each outcome can be replayed from the same preceding checkpoint and accepted input stream.
