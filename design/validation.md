# Acceptance tests and performance budgets

[Architecture](../ARCHITECTURE.md) · [Positions](coordinates.md) · [Simulation rules](simulation.md) · [Implementation plan](../WORK_PLAN.md)

**These are test specifications.** See the [task logs](../tracker/README.md#tasks) for measured results and [Conductor tickets](../tracker/README.md#find-work) for remaining checks. The confirmed scale, full-panel frame rate, collision eligibility and scope are in the [brief](../README.md). Percentiles, stress cases, safety margins and implementation cutoffs below are starting engineering decisions. Freeze a version of the scene and the tolerances before comparing implementations.

## Frame budget

| Item | First acceptance target | How to count it |
|---|---|---|
| Primary machine | M3 Max MacBook Pro, internal 3456 × 2234 panel, Metal, 60 fps | Verify the actual drawable and main scene render dimensions. Full-resolution color and depth, no dynamic resolution, generated frames or main-scene upscaling. Log power mode, refresh, driver, OS, memory and thermal state. |
| MVP renderer scope | Metal only | Build and qualify without Vulkan tools, headers, libraries or a second device. Keep frame replay data free of native handles. |
| Physics at 1× | p95 ≤5 ms per displayed frame, p99 ≤7 ms | Include both nominal 120 Hz steps, event search, material changes, dirty work, job waits and publication. Include simulation debt and all retries. Separately record cumulative CPU worker time. |
| Other CPU work | p95 ≤4 ms per frame | Input, script dispatch outside the solver, snapshot extraction, UI, visibility, submission and streaming waits. Charge simulation-side script work to physics only. |
| GPU | p95 ≤14 ms, p99 ≤16 ms | Include terrain, sky, opaque and transparent passes, effects, UI, uploads, compute and dependencies. |
| Complete warm run | Sustain 60 fps with p99 critical work ≤16.67 ms, no unbounded debt, ≤1% missed 60 Hz deadlines and no unreported hitches | Measure end-to-end work, actual presentation cadence and queue depth separately. CPU and GPU overlap. Stage percentiles cannot be summed to establish frame time. Flag every interval over 33.33 ms, including fallback and rebuild. |
| Memory | Stable warm high-water mark, no monotonically retained generations | Record peak bytes per cache, host scratch, GPU resources, pending edits and transient peaks. Report unified allocations once. Bound all queues and compare repeated reload cycles with a clean run. |

Use one deterministic flight recording for each scene. Archive the content and build revisions, seed, compiler options, platform, concurrency, workload counts, camera path, effective inputs, exact clock trace, event list, checkpoint and raw timings. Test both with and without presentation. Pin scene composition so skipping expensive gameplay cannot produce a passing frame. During timing, validate consumed outputs and disable capture tools. Report cold startup, first-use compilation, warm operation and edit bursts separately.

- **FLEET** has one 500-part player vehicle, ten nearby 50-part vehicles and 1,000 distant coasting craft. Run quiet transfer, atmospheric launch with staging, near-surface flight and rendezvous. Include moving offscreen targets. Record active parts and detected contacts per frame. The 1× budget applies to this workload.
- **BURST** has 2,000 active parts, dense overlaps, a loaded separation, debris, support changes and simultaneous controller work. Report worst frame and recovery time. It may slow down honestly. It must preserve correctness.
- **WARP** uses the same distant population with both disjoint and intersecting shells. Compare 1×, 20× and a long direct seek against a dense independently verified event trace on small cases. Record simulated seconds per real second, invalidations and the number of exact tests avoided. A clean skip must not run all nominal ticks or inspect every pair every frame.
- **VIEW** repeats the full-panel launch and orbital camera with 2,048 and 65,536 instances at 1%, 50% and 95% visibility. Add a terrain streaming burst, rapid camera cut and competing compute. Repeat with the primary FLEET simulation active.

## Reproducible gates

The IDs below are shared by the work plan and eventual tests. For a failure, save the smallest replay plus the first divergent time, revision, group ID, input, expected and actual output and residual. Half-step convergence is a diagnostic alongside an independent oracle. Never bless output solely because two implementations agree.

### T01 · Time, coasts and patch transitions

Compare Cartesian position and velocity against independent anomaly equations with at least 256-bit working precision and checked bracketing. Include a unit circle, a parabolic control using Barker's equation and SI cases with μ = 3.986004418 × 10¹⁴ m³/s² and periapsis 7,000,000 m. Use eccentricities 0.4, 0.99, 1 ± 2⁻²⁰ and 1.5, classified from actual input bits. Compare forward and backward times, periapsis, near-parabolic encounters and 10,000-revolution stress. Use CSPICE only as an extra check within its domain.

For ordinary cases require Euclidean position error ≤1 mm + 10⁻¹² times reference distance and velocity error ≤1 μm/s + 10⁻¹² times reference speed. For long-period and near-parabolic stress, report separate phase and vector errors and flag any case exceeding those limits as unsupported until refined. Uncertainty must prevent unsafe clearance. No silent relaxation. Check a 1 μs separation near 10¹² s. Seek directly and via 30/60/120/144 Hz frames with shuffled map calls. Identical accepted inputs on the same build must give identical results at the same epoch.

Use the [P3b manufactured trajectory](../research/reports/P3.md) to test powered cutoff at 1 s, a moving-primary patch at 1.4 s and atmospheric entry at 1.428409615548 s. Require ≤1 μs event error, continuous inertial state through the patch and one transition each. Interrupt the burn and require the actual cutoff state. An active step partitioned by display requests fails even if its final error is small.

#### T01a · Position, velocity and frame invariance

- Place two points at 0 and 0.002 m on a single axis of a shared frame. Translate their parent by 0, ±600,000, ±7,000,000 and ±150,000,000,000 m along each axis. Use an independent high-precision reference. Remove the shared translation before narrowing. Require the measured gap to be within one `f32` spacing of 2 mm in this isolated conversion. As a negative control, flatten the last positive case to absolute `f64` coordinates before subtraction and verify that the resulting 2.01416015625 mm fails this check. Reject nonfinite inputs before publication.
- Use parallel velocities of 7,500 and 7,500.01 m/s. Require a relative speed of 0.01 m/s within 1 μm/s. Narrowing both first produces 0.009765625 m/s and must fail. Check orbital velocity error in T01 on the authoritative `f64` solution. Repeat T02 at 20 km/s with a common velocity added to both objects. Verify contact time and momentum after transforming back.
- At a 100 m offset and 120 Hz integrate 0.1 mm/s for 5 s. Require 0.5 mm displacement within 1 μm in the accumulated state. Check the derived `f32` view against its own rounding bound. Repeat with opposing drift, local recentering, a checkpoint midway and common bulk motion of 7.5 km/s. Require identical continuation after restore on the same build.
- Repeat T02's grazing and thin-target fixtures, T05's 2 mm guide and T07's rotating support under the same parent-frame translations. Move the parent frame and all physical sources together. Compare contact classification, event order, separation, relative velocity and momentum in one common basis under the original tolerances. Include a guide across two working origins. A camera change alone must leave the committed state identical. Recentering working coordinates cannot change the coast epoch or trigger an event.
- Include cases whose uncertainty spans a hit and a miss. Check that the filter retains the pair and the refined result uses original source data. Compare local and wider paths for residuals, refinement counts, byte stride, working set and end-to-end timing on FLEET and BURST. Charge frame conversions, recentering and fallback to the frame that triggers them.

### T02 · Intercept and fast motion

| Fixture | Independent expected result |
|---|---|
| Circular point orbit with the SI μ and 7,000,000 m radius, stationary 500 m target at the midpoint of a 60 s arc | Unperturbed entry 29.933740197573 s, exit 30.066259802427 s. Chord error 3,660.297263 m. A bare chord misses. These are detection times before any response. |
| Shift that target radially inward by 501 m, 500 m and 499.999 m | Respectively a 1 m miss that survives the coarse filter, a tangent and a shallow crossing. Also test 500.001 m and an outward 501 m miss. A tangent alone must not switch primary. A rejected probe leaves the original epoch and state untouched. |
| Spheres of radius 0.5 m at x = ±10 m, moving toward one another at 10,000 m/s each | First contact at 0.95 ms. A 0.01 m radius sphere moving from −10 m at 20,000 m/s toward a centered 2 mm thick slab touches at 0.49945 ms. |
| Two 0.05 m spheres at (10(t−0.25),0) and (0,10(t−0.75)) over one second | Crossing paths, minimum simultaneous distance √12.5 m, no contact. |
| A 0.05 m tip at radius 2 m turning 180° in 20 ms, stationary 0.05 m sphere at (0,2,0) | First contact about 9.681657 ms. Repeat a whole revolution with equal endpoint poses. Change angular rate without changing the center track and invalidate detailed misses. |

Require no omitted hit and no spurious committed impact. Resolve both the ≤1 μs time bracket and ≤1 mm local separation gate. For the 20 km/s transverse case 1 mm allows at most 50 ns of timing error before other errors. Tangency requires a separate closest-distance bound. Report unresolved cases as failures of coverage, never count them as correct misses. Repeat with scheduled staging, a new offscreen object, a changed track, a moving primary and a deliberately exhausted search budget. Verify the clock stops at the certified frontier.

### T03 · Builder, stiffness and failure

Use [P1](../research/reports/P1.md) and [P5](../research/reports/P5.md) as separate controls.

- A 2 m cantilever with EI = 2,000 N·m² and tip force 15 N gives 20 mm deflection, 0.015 rad slope and 30 N·m support moment. Require ≤1% relative error and less than 0.2 mm unloaded drift over 5 s.
- For 1 kg and 3 kg masses a uniform 4 m/s² field must give less than 0.12 N spurious internal force. Equilibrated 16 N localized on the first mass gives 12 N internal force within 1%. Repeat with spin and changing fill. Check independent section loads, including the two-series-spring interior load with fixed endpoints.
- A 1,000 N/m member yielding at 10 N goes to 16 mm extension and unloads to 6 mm permanent set. Latch a jam at 4 mm plastic set. Break a separate seam on reloading to 20 mm total extension. Peak input work is 0.11 J. Require within 0.1 mm and 1% energy. Check equal impulse, unequal duration against the [P1c oscillator](../research/reports/P1.md).
- Compare customized and stock definitions through load, edit and replay. No per-step generator work. Reject stale previews, invalid shapes and accidental cross-stage or guide welds. Compare direct recomputation after stage, undo, fuel update and slot reuse.

### T04 · Shared loaded-cut fixture

The survey's P1 beam columns and P5 cubes have different dimensions. Use the following **single integration fixture** for builder, contact and structural workers. This extends the P5 topology with new synthetic spring parameters. Do not transfer P1's beam answers to it.

1. Place twenty 1 m cubes of 2 kg at (0, ±0.5, i + 0.02·[i ≥ 5]) m for i = 0…9. No rotations, gravity or link mass. Connect 18 axial seams including two stage couplers across rows 4–5. Preview and accept ten transverse seams. Expect 28 edges, one component, cycle rank 9 and mass 40 kg. Center is (0,0,4.51) m. Principal inertias before loading are (348.6706666667, 338.6706666667, 16.6666666667) kg·m². Use absolute errors 10⁻⁹ kg, 10⁻⁹ m and 10⁻⁸ kg·m² respectively.
2. Cut a redundant rung, verify connectivity, restore it with a fresh generation and reject a delayed job from before the edit. A simultaneous release of both couplers now creates two ten-part components of 13 edges each. Independently test splitting under spin. Do not reuse the preloading inertia oracle after deformation.
3. For the loaded variant, reset the welded graph. Each seam uses coincident rest anchors at the midpoint between adjacent centers, three linear springs of 200,000 N/m and three small-angle torsional springs of 2,000 N·m/rad. Use no damping, no yielding and no internal collision between the bonded cubes for this isolated fixture. Translate rows 5–9 together by +0.5 mm along x without changing rest data. Start from rest. Only the two stage links store strain, 0.025 J each.
4. At t = 0 a 1 kg sphere of radius 0.05 m just touches the −x face of the shifted y = −0.5 m cube in row 5 at face center. Initial velocity is +2 m/s along x. Give this contact a frictionless linear compressive law of 200,000 N/m with zero force on separation. At 0.25 ms cut both stage links. Route their **current** stored energy to an explicit dissipation sink without a separation impulse. Continue to 10 ms. Require positive contact load at the cut. Disable unmodeled interfaces in this synthetic reference.
5. Compare with a separately assembled full transient solve starting at 10 μs steps and halving until the next refinement changes peak force and total impulse by <0.1%. Split exactly at the cut. Require ≤2% error in peak load and integrated impulse, correct cut order and component IDs, and no duplicate kick. Check initial system momentum (2,0,0) kg·m/s and energy 2.05 J against total final member, sphere, strain, contact and sink accounts. Proposed residual limits are 10⁻⁶ kg·m/s and 0.1% of initial energy. Compare angular momentum about the same fixed origin. If a frozen-contact approximation fails, require coupled response.

### T05 · Contact and mechanism stability

Use [P2b–d](../research/reports/P2.md). A unit mass sphere with radius 0.05 m at x = 0.26 m, speed +10 m/s and elastic walls at 0 and 1 m hits at 69 and 159 ms, ending at 0.46 m and +10 m/s after 200 ms. Recover both opposite 20 N·s impulses exactly once. Allow 1 μs and 0.1 mm. In the two-cart inelastic case from P5c, conserve 2 kg·m/s and assign the 0.5 J loss only once.

Run a centered 0.100 m slider with 2/5/10/20 mm clearance on each side. No false jam or impulse. Test yaw, seams, opposing masses up to 10,000:1, four-bar closure, released support and motor cutoff. Require penetration <10% of clearance, static and linkage drift <0.2 mm over 5 s, resting RMS speed <1 mm/s and unexplained energy gain <0.1% of nonzero input energy. Check a 0.25 m radius wheel at 1 m/s over seams and 1 cm and 5 cm steps. Compare material grip, motor work and contact-point slip under matched load before adding deformable tires.

### T06 · Controls, heat and energy events

- Use the [P5b](../research/reports/P5.md) two-jet fixture with 10 N per +x actuator at y = ±1 m. Move the center of mass to y = +0.25 m. A 12 N torque-free request needs 7.5 and 4.5 N. For 20 N, torque priority achieves 16 N with zero torque. Force priority achieves 20 N and +5 N·m. Check disabled jets, shared supply and main/RCS role changes. A program with expensive nested queries must exhaust its budget without publishing partial commands.
- Apply 20 W to a 2 J/K part initially at 300 K for 1 s with complete shade from 0.4 to 0.6 s. Expect 16 J, final 308 K and first reaches of 302/304/306 K at 0.2/0.4/0.8 s. Split at exact boundaries. Test equal-capacity conduction against exponential temperature-difference decay and cut the link during exchange. No later transfer across that link.
- **New gameplay tests beyond the survey.** Use a timed projectile passing between ticks, a thermal source crossing shade, a previously spent tank and 100 simultaneous events. Compare attached, isolated, shielded and severed targets in air and vacuum. No ambient pressure in vacuum, no duplicated release and no change in authority when particles are disabled. Reconcile mechanical, stored, heat and sink totals.

### T07 · Air, land, water and terrain

Start aerodynamic comparison with a symmetric rocket, swept incidence on a wing, exposure after staging and a deployed control surface. Freeze the input geometry and record Mach, Reynolds number and angle of attack for each reference curve. Start with Mach 0.3, 0.8, 1.0, 1.2, 2 and 5, incidence −20° through +20° in 2° steps and explicitly matched Reynolds-number data where available. Flag extrapolations. Require symmetry, correct moment sign and a convergent heating history. Outside supported data do not claim validated stall or heating accuracy.

At Ω = 10⁻⁴ rad/s, a 1,000,000 m body contributes 100 m/s at its equator, 100.01 m/s at 100 m height and zero linear spin speed at the pole. Preserve angular velocity at every site. Test real lift-off independently from a wake. Cross the [P6 index ridge](../research/P-INDEX.md) at 2 km/s. Require first and last crossings at 15.5 and 16.5 ms and a tangent at 16 ms in the higher pass. Change a support tile under a resting craft, reload and require consistent heights within 1 cm, correct normals and no stale support.

Use [P4d](../research/reports/P4.md) for a 1,000 kg, 2 × 1 × 1 m box in 1,000 kg/m³ calm water. Require 0.5 m draft within 1 cm and correct roll sign for centers 0.50 and 0.30 m above keel. Twin hulls should restore at −8,992.5 N·m per radian within 10%. Test the prescribed shoreline path at 0.125 s water entry and 1.75/11 s ramp contact before enabling feedback. Then compare converged drag and contact under step refinement. Flooding is excluded.

### T08 · Native graphics

On the reference Mac with native Metal, render an asymmetric 64² RGBA8 triangle with blending, sRGB and MSAA off. Independently check orientation, depth and interior channels within 1/255. Dispatch 65,537 distinguishable integer records including offsets, matrix and stride sentinels and a partial final group. Demand exact readback and intact guard bytes. Deliberately swap same-size fields and verify the test catches it. Include real presentation, resize, minimize, failed reload and missing optional features. Replay a captured frame from backend-independent data. Check that no GPU doubles or Apple handles are required in the frame description.

At full panel resolution test ascent, horizon, sunset, eclipse, a 1 cm local movement with the camera and subject together at planetary distance, a patch boundary and a camera cut. Compare fixed-exposure reference rays before temporal processing. Target ≤1 pixel geometric jump and p95 absolute sky luminance error ≤0.25 stops on a declared mask with a fixed dark floor. Check color and exposure separately. Force capacity four with five visible instances, then one in the next frame. No omissions, stale draws or partial stale buffer updates across two in-flight frames.

**[Vulkan qualification](../.conductor/tasks/04.json).** Replay these inputs through native Vulkan on a discrete x86-64 PC. Record the GPU, feature set, driver, display and OS. Repeat the layout, pixel, synchronization and presentation checks, including a 3456 × 2234 offscreen render and a supported native display resolution. This is outside the MVP exit criteria.

### T09 · Replay, transactions and live changes

Exercise graph edits at 256 and 65,536 parts as isolated storage tests. Reuse a slot, deliver an old job and inject a failed reservation. Require the entire old revision or the entire new one. Separately recover process exhaustion from a checkpoint. Vary 1/2/4/8 workers, include empty chunks and a giant island, and compare ordered event payloads and state at common epochs. A visible result hash alone is insufficient. Round-trip frame identity, epoch, `f64` origin and bulk velocity, local motion and any saved integration corrections. Verify the restored pose and subsequent event sequence.

For every supported replacement compare a clean checkpoint restart with the same edit applied live. Inject a missing symbol, a same-size unit mismatch, a late callback, an active worker, a shader compile error and three outstanding submissions. Verify generation retirement, error reporting and resident memory after 100 changes. A failed edit preserves the last good scene. Keep optional physics swaps only if compatible edits improve p95 edit-to-correct-frame by ≥20%, p99 publication pause ≤16.67 ms and optimized release has no reload dispatch. Include build, signing, restart and warmup in the comparison.

### T10 · Cooperative play

Use the [P3d](../research/reports/P3.md) 1000/1010/1080 s forecast, unexpected burn and rendezvous sequence with 2–4 clients. Replay with 20/80/180/500 ms one-way delay, jitter, loss, duplication, reordering, disconnect and rejoin. Require one dock, one split, no stale lease mutation and convergence at the same event cursor for the same server-effective command trace. At 20× a quarter second of real time could imply 600 active 120 Hz steps. Require bounded prediction or snapshot recovery. Report correction error, time waiting for warp, bytes per peer and replay cost.

## When to adopt a faster path

Use [L3's protocol](../research/reports/L3.md) and [the P6 reconciliation](../research/P-INDEX.md). Compare identical inputs, quality, precision, target, clock policy and usable output. Include sparse, half-full and dense cases, worker tails, intentionally tiny output capacity and recovery from immutable inputs. For the linear filter compare exact ordered pair IDs against integer interval hulls. For offload compare a wider scalar reference, the production CPU path, the CPU using the GPU representation and the GPU through CPU consumption. Include one 4,096-edge cycle versus 128 cycles of 32 edges and report convergence as well as equal edge counts.

For a performance decision target 30 independent paired process blocks and at least 10,000 warm frames per core workload. Randomize order, publish raw series and paired block-bootstrap intervals. A smaller pilot can reveal a bug but cannot settle a tail comparison. Require correct results, ≥10% p95 end-to-end gain on the affected representative trace and ≤5% p99 regression under stress, supported by uncertainty bounds on each enabled target. Count synchronization, rebuild, missed-cache and fallback work. With inconclusive evidence retain the simpler implementation.
