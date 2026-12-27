# Work plan · From review to playable prototype

This plan defines scope and exit checks. Use [Conductor tickets](.conductor/tasks/) for outstanding work and the [task logs](tracker/README.md#tasks) for verification by ID.

[Project brief](README.md) · [Architecture](ARCHITECTURE.md) · [Positions](design/coordinates.md) · [Simulation rules](design/simulation.md) · [Test definitions and budgets](design/validation.md)

**Current priority.** Preserve [the single-craft mission](README.md) as an end-to-end regression. Keep physics independent of uncapped interactive rendering. Prioritize basic intercraft interaction, then full intracraft physics, then improved aerodynamics and heating. [Find ready tickets](tracker/README.md#find-work) in dependency order and [record verification](tracker/README.md#record-progress) as you work. Measure representative workloads throughout, keep hot data contiguous and leave room for SIMD.

Each [ticket](tracker/README.md#ticket-format) lives in `.conductor/tasks/<id>.json`. The tables below include completed prerequisites. Ticket dependencies name the work that still gates a slice. Search for a label such as `task-23` to include shared work and later follow-ups.

**Platform scope.** Use Rust and Cargo throughout. The original macOS renderer uses Metal; Linux and Windows use the SDL3 Vulkan adapter added in task 04. Keep the simulation headless and replayable frame descriptions independent of the graphics API. Qualify both backends independently.

**Expanded prototype backlog.** M0–M6 below retain the research-driven plan for later work. Some foundations overlap the first playable route. Their larger exit checks apply to the expanded prototype. Do not gate single-craft play on the encounter solver, structural graph or networking.

## Organizing implementation

Reuse six workstreams. Each owns its production code and public examples. A different owner builds the independent reference checks. On a small team these can run in batches. No task requires six machines or six simultaneous sessions.

| Owner | Responsibility | Independent check |
|---|---|---|
| W1 · Structures | Frame elements, free-body load recovery, plasticity, transient response and fragment state | Check W5's mass, topology and energy accounting |
| W2 · Contact | Continuous shape queries, contact solver, joints, mechanisms and tires | Check W1's physical reactions and residuals |
| W3 · Flight | Time, ephemerides, map, intercept index, chronological advance and warp | Check W2's event windows, misses and remaining time |
| W4 · Environment | Authoritative surface, air, water, heat and exposure | Check W3's primary changes, support and moving-frame conversions |
| W5 · Craft and controls | Content bake, editor, typed graphs, resource flows, controller programs, damage and gameplay UI | Check W6's snapshot, graphics and reload contracts |
| W6 · Host and integration | Workspace, replay, platform layer, native renderer, profiling, reload and multiplayer host | Check W4's boundary cases and warm-frame costs |

W6 owns integration and build wiring. W3 owns authoritative time and event sequencing. W5 owns graph edits. W1 and W2 propose physical results against the same pre-event revision. Only the host applies them. Shared schema changes require the producing and consuming owners to update fixtures together. Keep test references independent of the code being judged.

## M0 · Establish a reproducible headless build

**Start here.** Resolve identity, time and recoverability before adding a full vehicle. Run the first two tasks together, then open the remaining work in parallel.

| ID | Owner | Deliverable | Depends on | Exit check |
|---|---|---|---|---|
| 00 | W6 | Stable Rust toolchain pin, Cargo workspace, headless runner, unit test entry point, reproducible debug/release builds and run manifest | — | Fresh build can run one headless scene without window, GPU or network |
| 01 | W3 + W5 | SI and frame types, `f64` origins and bulk velocities, `f32` offsets and relative velocities, integer epoch, generation rules, event IDs, commands and fixtures | — | T01a separation, common velocity and drift. Round-trip a stale command, second rollover and 1 μs offset near 10¹² s |
| 02 | W5 + W6 | Immutable world revision, single-writer transaction, cycle and bridge edits, lossless save/restore of frame and integration state and effective input log | 00, 01 | T09 stale slot, injected capacity failure and replay subset. Old jobs cannot change restored state |
| 03 | W6 | Editor supervisor and checkpoint restart. Record the reference Mac configuration, first correct frame, builds, memory and failures | 02 | T09 rejects a same-size unit change. Restart restores the same instant and cursor |
| 04 | W6 + W5 | SDL3 window, native Metal device, portable frame data, one draw and compute pass in MSL | 00, 01 | T08 layout, readback, guard, resize, replay and presentation checks with no Vulkan dependencies |

Use the transaction and reload cases from [L6](research/reports/L6.md) for integration tests. Its two-device graphics criteria belong to the original language comparison. The current prototype has one graphics target.

## M1 · Prove the two physics foundations

Work on both columns concurrently. Do not require a full renderer for either.

| ID | Owner | Deliverable | Depends on | Exit check |
|---|---|---|---|---|
| 10 | W3 | Epoch-based `f64` conic evaluator, moving origin and primary transforms, cutoff and event brackets | 00, 01 | T01 with independent noncircular references and a manufactured powered segment. Check frame translations from T01a |
| 11 | W2 | Primitive linear, rotating and thin-target intersection cases, exact hits, conservative misses and explicit unresolved outcome | 00, 01 | T02 analytic cases with both movers, disjoint arrival times and tangent variants at large common offsets |
| 12 | W3 + W2 | Shared closest-approach and intercept queries, bounded track tree, cached clear intervals, earliest-event merge and warp | 02, 10, 11 | T02 curved case and WARP. No per-frame all-pairs narrow phase. An old clear result cannot survive a changed path |
| 13 | W5 | Parameterized cube and tank definitions, sockets, disjoint collision shapes, group weld preview, staged cuts and independent resource edges | 02 | T03–T04 topology, undo, exact mass and inertia, blocked guide and stage-plane checks |
| 14 | W1 | Unreduced frame reference and initial solver, localized loading, yield, permanent rest changes, jam and break | 01, 13 for assembly integration | T03 including order permutations and pulse-duration controls. Publish local reactions as well as bulk displacement |
| 15 | W4 | Synthetic rotating planet, exact ground and atmosphere boundaries, constant-gravity pad and moving support fixtures | 01 | T07 rotation and boundary controls. Cross-check W3 at raised equator and pole |

**Stop condition.** If a rejected encounter changes a coast, do not add high warp. If the model cannot distinguish free fall from a localized load, fix the load balance before optimizing welds. Publish a headless trace and one failing counterexample for every rejected shortcut.

## M2 · Integrate contact, strain and flight

| ID | Owner | Deliverable | Depends on | Exit check |
|---|---|---|---|---|
| 20 | W2 + W3 | Local `f32` contacts with CPU precision fallback, actual convex geometry, synchronized orientation queries, sustained manifolds, impulses and residual-time processing | 11, 12, 13 | T05 wall and cart cases. No repeated restitution, skipped second contact or solid hull across a hollow opening |
| 21 | W1 + W2 + W5 | Coupled group solve, finite pulse, same-time stage, loaded cut, fragment reconstruction and invalidation | 13, 14, 20 | T04 shared geometry and independent transient comparison. Repeat during spin and replay |
| 22 | W4 + W5 | Basic air loads, exposed strips, fuel flow, thrust limits, heat stores, stable ground and gravity through actual cutoff | 10, 13, 15 | T01 cutoff plus T06 heat and T07 shielding. Verify force locations before and after staging |
| 23 | W3 + W6 | Headless ascent, stage, coast, intercept, impact or miss, checkpoint restore and statistics | 12, 20–22 | Same accepted inputs replay at varied presentation schedules and worker counts. Log one event group per actual encounter. Repeat T01a across active flight, patched coasts and encounters |

The critical integration case is **21**. Keep a slower coupled path for unresolved deformations. If this misses the performance envelope, record the dominant cost and compare a reduced method against it. A faster path that changes whether a guide jams or which seam fails does not pass.

## M3 · Extend the playable mission to encounters

| ID | Owner | Deliverable | Depends on | Exit check |
|---|---|---|---|---|
| 30 | W6 | Camera-relative `f32` extraction, Metal instancing, local terrain patches, basic sky, map curves and on-screen timings | 04, 10, 15 | Flight and map show the same position at selected epoch. Camera changes do not affect simulation. T08 first full-panel capture |
| 31 | W5 + W1 | Original builder with placement, symmetry, batch welds, undo, staging and load overlay. Two configurable columns and one target craft | 13, 14, 30 | A player can see a missed weld, a blocked stage, impending loss of function and a redundant load path before launch |
| 32 | W5 + W3 | Pilot controls, default damping and attitude hold, translation, engine role masks, staging, trajectory planning and warp controls | 12, 22, 30 | T06 actuator cases. Show saturation and the reason warp stopped. A forecast cannot change a real orbit |
| 33 | W6 + W4 | Live texture and shader updates, coherent physical rebakes, terrain and flight save/restart, reference mission recording | 03, 23, 30–32 | Fly the first mission from a clean checkout, demonstrate miss and hit branches, restore before each event, and capture frame and simulation debt |

**Milestone artifact.** Supply one replay bundle, a short pilot walkthrough, the exact build recipe, a full-panel timing report and Metal test results. Include a recorded frame that can be decoded without linking Metal.

## M4 · Expand the playable physics

- **[Engine performance](tracker/22.md#liquid-engine-comparisons-22-p10).** Calculate atmospheric Isp curves dynamically from chamber pressure, propellant properties and nozzle geometry. Compare the resulting thrust and mass flow with the authored and imported curves.

- **40 · W2 + W1** after 21. Build hinges, motors, prismatic joints, suspensions, a wheeled carriage and independent units under shared controls. Pass T05 with 2 mm clearance across local origins, motor cutoff, support removal and closed loops. Try a compliant tire only against recorded rigid-wheel shortcomings.
- **41 · W4 + W2** after 20 and 22. Add volume clipping, righting moments, drag, splashdown, parking, support wake and mixed shoreline response. Pass T07 including simultaneous wet guide contact. No flooding or dynamic wave requirement.
- **42 · W4 + W1** after 22. Calibrate bounded air tables, stall, shielding, reentry, radiation, part conduction and deformation-induced exposure. Compare full rebuild versus dirty refresh at equal geometry and force distribution. Publish coverage gaps and unsupported regimes.
- **43 · W5 + W3** after 32. Add programmable control, deterministic budgets, query limits, multi-unit leases and fault feedback. Pass T06 under starvation, stale commands and changing center of mass.
- **44 · W5 + W1 + W2** after 21, 42 and 43. Add conditional tank and explosive events, atmospheric versus vacuum behavior, projectile and thermal interactions and bounded secondary work. Use the new T06 gameplay cases and independent play tests. This work extends beyond the review's passive event cases.

## M5 · Prove cooperative play and visual quality

These workstreams can start after M3 while M4 proceeds. Repeat their tests with the completed M4 feature set.

- **50 · W3 + W6** after 23 and 32. Start with two in-process clients and an impaired link. Implement leases, one warp clock, forecasts, consent, docking, undocking and join recovery. Pass T10 before adding an established network transport. Repeat with 2–4 real clients, record build compatibility and capture packet loss, replay cost and synchronization time.
- **51 · W6 + W4** after 30 and 33. Add planet patch streaming, atmosphere tables, orbital lighting, eclipse and exposure. Compare reference rays and near-ground seams on Metal. Validate MSL layouts and visual output with T08 before multiplying variants. CPU terrain remains authoritative. A synthetic edit in T07 tests invalidation without committing to crater gameplay.
- **52 · W6 + W5** after 33. Compare checkpoint restart against one coarse pure physics module in development. Apply T09 to reject wrong generations, live callbacks, layout drift and retained-image growth. Expand only where the iteration benefit survives recovery and release checks.

## M6 · Meet the full-prototype budget

Run T01–T10 including T01a on the MVP target and all four [scene workloads](design/validation.md) together. W6 publishes the frame breakdown. Each owner takes the highest measured cost in their subsystem. Compare in this order unless a trace identifies a more urgent bottleneck.

1. Reduce unnecessary work with intercept interval reuse, active lists, verified rest, immutable part bakes, bulk memory layout and bounded dirty updates. Compare a simple dense path and worst-case wake or rebake.
2. Add fixed work blocks, SIMD and parallel evaluation. Price scheduling and reductions on the same trace, including one highly connected craft. Keep an independent scalar oracle. Measure the cost of frame transforms, recentering and precision fallback. Compare local `f32` batches against the reference at equal accuracy.
3. Compare direct rendering with native indirect batches. Then consider conservative GPU physics filters under simultaneous full terrain load. Recover overflow from complete immutable input.
4. Consider local structural reduction, specialized fluid or thermal updates and third-party solver integration only where a measured bottleneck remains. Preserve consequential failure and collision outcomes.

**Definition of done.** A player can build, diagnose, launch, warp, encounter, land or splash down, use a mechanism and fly with a second pilot on the shared timeline. The test suite passes headless where applicable and on Metal, the M3 Max run meets the full-resolution 60 fps budget, and the largest stress scene has documented bounded behavior. Deliver reproducible build and replay instructions, measured performance distributions, dependency inventory and a list of remaining approximations. Report a missed target explicitly.

## After the MVP · Vulkan qualification

The [SDL3 Vulkan host](native/vulkan/README.md) consumes the shared frame descriptions. [Ticket 04](.conductor/tasks/04.json) covers the remaining native Windows and discrete GPU checks under T08. Keep simulation, saves and the frame producer independent of the renderer.

## Working conventions

- For each change, submit a focused patch, affected contracts, a reproducible command or trace, one regression case and the before/after result. Keep expected outputs outside the solver being checked. Version scene inputs and reference answers separately.
- For material comparisons use [L3](research/reports/L3.md) and the [L6 corrections](research/L-INDEX.md). If an agent comparison is needed, isolate hidden checks outside writable branches, equalize task and model budgets and count timeouts and review effort. No large agent trial is required to start.
- Record exceptions in the decision table with evidence, behavior at risk and the smallest reversal test. Keep slower correct paths until replacements pass. Compare practical experience as well as numerical quality.
- Defer independent multiplayer timelines, multi-body gravity, detailed buckling or fracture, fuel slosh, flooding, weather, waves, plasma, player-designed wing or nozzle profiles, editable craters and factories. Preserve extension points through trajectories, typed graphs, environment providers, content versions and terrain revisions.
