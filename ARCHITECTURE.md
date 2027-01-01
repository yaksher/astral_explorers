# Astral Explorers · Prototype architecture

**Decision record 3 · 21 December 2026**  
[Requirements](README.md) · [Positions](design/coordinates.md) · [Simulation rules](design/simulation.md) · [Acceptance tests](design/validation.md) · [Implementation plan](WORK_PLAN.md)

The **Rust** sandbox supports assembly, launch and free flight around eight planets and fourteen moons. The macOS client uses Metal, while Linux and Windows use SDL3 Vulkan; both share flight physics with the headless runtime. The original guided Earth-to-Moon flight remains a regression check. See [Explore the system](README.md#explore-the-system) for controls.

The remaining sections describe the expanded prototype design. The implementation includes an intercept index, coupled contact response, development-time Metal replacement and a [private LAN flight](README.md#fly-together-on-a-lan) in the desktop app. The full fleet workload, physical rebakes and production networking remain future work.

The first complete prototype targets **60 fps at the MacBook Pro panel's full 3456 × 2234 resolution** while a large craft is active. The reference Mac reports an M3 Max. The [frame benchmark](benchmarks/frame/README.md) measures a subset of the target workload.

## What was decided

| Decision | Why this starting point | Scope and checks |
|---|---|---|
| Stable Rust, Cargo workspace, one primary runtime language | Ownership checks help separate concurrent readers from writers. Contiguous storage, explicit allocations and native interfaces fit the work. Generated edits still need semantic tests for stale IDs, units and invalidation. | Keep Rust as the implementation language. Isolate platform-specific code and measure any proposed external library on a real workload. |
| Own the simulation and editor semantics. No general engine | Flight, intercept search, graph cuts and reload all need the same time, identity and event rules. | Adopt a library if it fills a specific gap, preserves those rules and meets the measured cost target. |
| [CPU `f64` origins and bulk velocities, local `f32`](design/coordinates.md) | Shared double-precision state fits orbital propagation and frame transforms. Local arrays stay compact and the GPU needs no doubles. | Subtract positions and velocities before narrowing. Check both error bounds. Refine sensitive contacts and structural results on the CPU. Measure full-frame costs. |
| Native Metal and MSL for the MVP | One target matches the full-panel performance requirement. Frame data and resource descriptions stay portable. | Add a native Vulkan consumer later if needed. No second backend or shared shader toolchain is required for the prototype. |
| One unforced coast evaluator and a shared path for active dynamics | Analytic translation is required on unchanged orbits. Air, water, contact, articulation and thrust can overlap. | Add sleep, reduced models or dedicated paths only after testing correctness at transitions and the cost of entering and leaving them. |
| One authoritative clock, local or hosted | Staging, waking, collision and docking each happen once. Private forecasts can run ahead. | Independent committed timelines are a later feature, subject to causal isolation and a clear multiplayer benefit. |
| [Private LAN experiment](design/multiplayer.md#private-lan-experiment) with immediate input relay and delayed authority | Each cockpit predicts the fleet and checks committed ticks. A separate TCP stream carries checkpoints during play. | TCP can stall behind loss. Direct UDP hints are optional. Measure replay cost and recovery under impaired links in T10. |
| Live assets and shaders, checkpoint restart for all physics, optional development-only library swaps | Most changes can be tested from the same saved instant. Physics reload can be restricted to replaceable batches with clear ownership. | Keep only restart for a batch that cannot be drained, validated or swapped profitably. Use direct calls in release. |

The [language synthesis](research/L-INDEX.md) and [independent audit](research/checks/L-INDEX-by-W1.md) establish a shortlist. They found no matched Astra/Sol success rate or native performance winner. Rust is the selected language. The [acceptance tests](design/validation.md) measure its implementation on the actual game workloads.

## Adding a planet or moon

Append a record to `system!` in the [world catalog](src/system.rs). Its identifier supplies the display name and its position supplies the serialized body ID. The parent tree generates satellite lists, encounter searches, map order and orbit destinations. Siblings sort by orbital radius independently of record order. The root is the Sun. Earth anchors published flight coordinates.

- `orbit` takes distance in megametres, sphere of influence in kilometres, and starting phase and inclination in radians. Measure inclination from the common XY plane of Earth’s equator, its orbit around the Sun and Moon’s orbit around Earth. Prograde motion is clockwise viewed from +Z. Give each satellite a disjoint sphere inside its parent’s sphere. Spin is in radians per second with zero selecting the orbital rate. Radius and warp thresholds are in kilometres. Gravity uses the SI gravitational parameter.
- Use `VACUUM` or `air(top_km, pressure_atm, scale_m, kelvin)`. The surface selects dry ground, ocean over a seabed, or gas without solid contact. The same model drives flight, predictions and terrain queries.
- Pick a matching [terrain preset](src/terrain/worlds.rs) and a fresh seed. For example, reuse Deimos for a rocky moon or Titan for an ocean world. Map tint is independent of the preset. Earth and Moon retain dedicated detail layers. Register a [baked elevation pyramid](content/terrain/README.md) and conservative signed height bounds in the [atlas](src/terrain/atlas.rs) for every solid body. Gas worlds have zero displacement. A new preset needs a generator and its corresponding [Metal material](native/terrain.metal). Keep the preset IDs in sync with [Metal](native/sky.metal).
- Run `cargo test --locked`. The catalog checks include the expected roster, sphere nesting, safe orbit starts, frame changes, relief and map selection. Version saved formats when changing their layout and bump the recording model when changing flight semantics.

## Runtime boundaries

```text
Part sources ──► offline baker ──► versioned content ─────────────────┐
Builder / pilot / VM / remote player ──► dated commands ──────────────┤
                                                                      ▼
                   ┌────────────── Simulation host ───────────────────────┐
                   │ accepted inputs + committed state at time T          │
                   │   ├─ flight + shared intercept index                │
                   │   ├─ environment + physical terrain                 │
                   │   └─ structures + mechanisms + contact              │
                   │       proposals and bounds → resolve → commit once  │
                   └────────────┬───────────────────────┬────────────────┘
                                ▼                       ▼
                    checkpoint + event log        immutable snapshots
                     replay / server join         ├─ map / forecasts
                                                  └─ frame builder
                                                      ├─ Metal (MVP)
                                                      └─ Vulkan (future option)
```

**The simulation host is the only writer of the shared world.** Offline play runs it in-process. A desktop LAN host runs the server on its flight worker. The optional [headless server](README.md#run-a-headless-server) runs the same authority in a separate process with no local pilot, prediction, window, audio or GPU. A worker may solve an isolated trial in scratch memory. It cannot publish an event, advance time, modify another worker's inputs or change a player-visible resource. A preview uses a private revision and may be discarded without undoing any physics.

### Proposed source boundaries

Use modules inside a small number of crates initially. The names below specify ownership. They need no corresponding shared libraries.

| Boundary | Owns and exports | Must remain independent of |
|---|---|---|
| `core_types` | SI quantities, frame IDs, `f64` origins and bulk velocities, `f32` offsets and relative velocities, epoch math, generational IDs, versioned data descriptions, commands, events and diagnostics | Device APIs, game globals |
| `content` and `bake` | Original part generators, materials, mesh detail levels, surface patches, validated physical definitions and dependency manifests | Live vehicle state |
| `sim/world` | Clock, entity storage, resource totals, checkpoint codecs, input order, commit and recovery | Renderer and transport |
| `sim/flight` | Body ephemerides, conic evaluation, patch search, common-time intercept windows and trajectory queries | Mutating the world or reading camera state |
| `sim/craft` | Typed topology, mass properties, actuators, bounded control programs, material and function states | Editor selection tree and network connections |
| `sim/mechanics` | Local rigid motion, signed loads, deformation, geometric contact, persistent constraints, joint and split proposals | Final authority over IDs, time or inventory |
| `sim/environment` | Planet-fixed terrain, air, water, shadowing, heat and surface motion at a given time and revision | Mesh streaming policy and visual waves |
| `session` | Local and server commands, control leases, snapshots, bounded prediction, warp requests and replay | Solver-private pointers and GPU resources |
| `client` and `render` | Original builder, flight and map UI, camera, immutable draw data, visibility, passes and native backends | Writing physics state |
| `tools` | Headless scenes, independent references, trace inspection, bake diagnostics and reload supervisor | Production simulation policy |

Dependencies point toward data and pure calculations. The host orchestrates calls between simulation modules. Keep the editor, transport and renderer outside the simulation dependency graph. The headless build must link and run without a graphics SDK.

### Runtime contracts

| Operation | Input → result | Rule |
|---|---|---|
| `evaluate` | Track, exact epoch, requested frame → center-of-mass position, velocity, error bounds and status | Read-only. An identical epoch and unchanged inputs use the same path in map and flight. |
| `intercepts` | Track revisions, radius envelopes, time interval → ordered possible windows, certified clear prefix, or unresolved range | Only the complete rejection of an interval permits a skip. A candidate never implies a hit. |
| `trial` | Immutable revision, input slice, proposed interval → endpoint, swept bounds, loads, crossing brackets, residuals | Disposable. Can be shortened and evaluated again. |
| `resolve` | Earliest validated group and left-limit state → state deltas and signed event accounting | Uses a common frame, contact set and generation. No external publication. |
| `commit` | Expected revision and prepared changes → next revision, event cursor and changed dependency keys | Reserve storage first. Publish all changes together or leave the old revision intact. |
| `extract` | Two committed snapshots and display epoch → draw records and diagnostics | Sample coast translation at display time and query attitude separately. No linear coast interpolation or blending across a patch, split, teleport or identity change. |

### Storage and parallel execution

Separate persistent identity from packed array index. An editor part has a stable logical ID. A live handle has a slot and generation. A job carries a world lineage and the specific topology, motion, geometry, mass, material, surface and control revisions it used. An unrelated camera or paint edit cannot invalidate the orbit index. An undo, redo or restore never makes a stale handle valid.

[Attachment graph storage](src/craft/graph.rs) supports isolated edits of variable-size assemblies. `Graph::from_craft` imports the pad’s physical instances, wet masses, fittings and welds. Workers read immutable snapshots. A batch reserves private buffers for the ordered changes and affected columns, then rebuilds component labels once if connectivity changed. The owner can commit only the next revision on the same timeline. Replacing a disconnected slot requires a fresh logical ID. Restoring a snapshot starts a fresh timeline even at the same revision number. These rules keep both overdue work and stale handles out of the restored graph.

The flight solver assigns dense slots to each physical layout. [Slot sets](src/slots.rs) keep the first 64 bits inline and grow by whole words. Staging and breakage remap these sets when a component gets its own layout. [Temporary solver storage](src/scratch.rs) uses the stack for small arrays and a heap allocation for larger ones.

Store each moving group's origin and bulk velocity as two `f64` vectors in its reference frame. Compute the transform into a nearby working frame once per group at a given epoch and revision. Reuse it across local `f32` part arrays. A sampled coast pose is disposable. The original epoch and state remain authoritative. See the [coordinate rules](design/coordinates.md) for frame changes, precision limits and recovery.

Store frequently scanned position, velocity, extent and activity columns contiguously. Keep cold authoring records and immutable assets by ID. Use local blocks of vectors or matrices for tightly coupled solves. Do not clone the world for each trial. Reuse bounded scratch, copy changed chunks and publish immutable snapshots through a small ring. A slow renderer may drop a presentation snapshot. Reliable events and committed time cannot be dropped.

The interactive client runs [flight physics](src/physics_worker.rs) on one persistent thread per mission. A bounded command queue carries input edges. The writer advances a private world and refreshes a spare snapshot with reusable allocations and shared immutable geometry. An atomic exchange rotates the spare, pending and visible buffers. The reader holds one buffer for the whole render callback, even if multiple newer states arrive. Tick timing is cumulative so a skipped frame cannot erase its physics samples. The renderer never waits for a new result. Offline missions and captures call the same [control and tick functions](src/pilot.rs) with explicit time. `astral_explorers::pilot::Run` is available with default features disabled. The writer consumes ordered commands and steps this state at 60 Hz while running. Program memory, warp and stop reasons belong to the run. Keyboard mapping, status text and file reads stay in the client.

The [live physics writer](src/pilot/warp_budget.rs) measures the last 12 ticks at the same manual physics rate. It caps the two longest times at the third longest before averaging. When the mean exceeds 1/60 second it estimates the sustainable rate from simulated time per second of work, rounds down to a supported level and starts a fresh window. An optional debug recording or LAN journal carries the decision at the completed tick. Playback never uses wall time to change warp.

The [test track](src/track_files.rs) queues a checkpoint after pause and neutral controls on that same FIFO. The physics writer serializes at the accepted boundary. A file thread validates and rotates the saved generations. On load it prepares a paused worker with fresh leases and a complete visible snapshot. The editor accepts both together at frame start. Resuming or leaving discards the pending load mailbox. A failed read or worker startup leaves the old run available.

With at least ten moving fragments at the start of an interval, the writer lends the world exclusively to a shared [Rayon Core pool](src/debris_parallel.rs) until the advance returns. Workers compute independent fragment trajectories within a private trial. Each worker owns one fragment and reads immutable terrain. A short lock distributes work in roster order or reverse roster order, depending on the trial. All workers finish before the solver uses their results. The first interruption in traversal order wins. Restore any work past it before refining the ground contact or advancing the remaining fragments to a shorter time. Pair selection, impulses, terrain changes and publication stay ordered. The pool holds no world state between advances. If workers are unavailable, use the [serial path](src/debris.rs).

Derive result slots and reduction leaves from canonical IDs independent of worker count. Merge in fixed order. A giant welded assembly still needs work partitioning inside its solve, with residual and failure-order checks. GPU work starts with presentation. Any physics offload must survive precision, overflow, readback and simultaneous terrain-load tests.

### Dependencies for the first build

| Use | Initial choice | Limit |
|---|---|---|
| Platform | AppKit on macOS, UIKit on iOS and iPadOS, SDL3 on Linux and Windows for input, window and native surface creation | No ownership of simulation time. Keep platform code behind a narrow adapter. |
| Graphics | Metal and MetalKit on Apple platforms, SDL3 GPU explicitly selecting Vulkan on Linux and Windows | Isolate unsafe code, native objects and queue completion. The Vulkan backend requires no Vulkan SDK at runtime. It loads precompiled SPIR-V through SDL3. |
| Shaders | Shared Metal Shading Language algorithms, translated to HLSL and SPIR-V for Vulkan | Specify buffer offsets, vertex formats, binding roles and conventions in testable data. No mandatory runtime compiler in release. |
| Runtime math, scheduling, content, controls | Rust standard facilities, analytic shapes and compact command programs. [Rayon Core](licenses/rayon-core.txt) with [Crossbeam](licenses/crossbeam.txt) for scoped debris work. | CSPICE and the independent 256-bit orbit solver are offline references. Eigen is an optional comparison for a suitable matrix class. Jolt is a scoped comparator for shape queries or local contact. |
| Tools and networking | Cargo tests, owned traces and timers, in-process simulated links. Private LAN tests use standard TCP and UDP. The first production candidate is GameNetworkingSockets behind a message interface. | Require full T10 before adopting a production transport. Consider cgltf for offline import, Tracy for diagnosis and a debug-only UI library only when a specific need appears. Defer Lua, a second scheduler and general engines. |

Before adoption, lock exact versions, native headers and build recipes. Check supported features, distribution terms, license notices, allocation behavior and replaceability. Compare against the simplest owned path at equal quality. See [L2](research/reports/L2.md), [L3](research/reports/L3.md), [L5 B1–B13](research/reports/L5.md) and [L6](research/reports/L6.md). No library was installed or benchmarked by this design.

### Client input

The [platform adapter](src/platform.rs) chooses a [control path](src/controls.rs)
on every frame, including frames with no new input. Desktop hosts supply
`Controls::KeyboardMouse` and the normal key, button, pointer and wheel fields.
UIKit supplies `Controls::Touch` on iPhone and iPad. A new touch host can feed
the same ordered down, move, up and cancel events in top-left safe-area points.
Keep contact IDs stable, retain the primary ID through its release frame, and
signal cancellation if contacts are lost. Leave secondary contacts secondary
until the sequence ends.

Rust derives the UI pointer from that stream. The [gesture router](src/touch_gesture.rs)
tracks which contacts belong to the scene, controls or joystick. The editor
and cameras share picking, previews, undo and zoom limits across input paths.
The host only adapts input and never needs to know which scene is active.

## Rendering at full panel resolution

Extract one immutable frame description with resource IDs, local transforms, instance ranges and pass inputs. Start with CPU frustum and horizon rejection, opaque instancing by mesh and material, separate transparent ordering, and explicit resource lifetimes. For each pass declare reads, writes, attachment formats and the next consumer. The Metal renderer owns encoders, pipelines, native handles and synchronization. Use two frames in flight initially. Never reuse a buffer slice before completion. An unavailable drawable, minimized window or surface change must leave simulation time alone.

**Vulkan extension point.** Record and replay the frame description without Apple types. Specify units, handedness, matrix order, clip depth, viewport orientation, color space and byte layout. A future native Vulkan backend can read it, bind its own shaders and choose its own synchronization and presentation strategy. Keep Metal-specific optimizations inside the renderer. Defer Vulkan bindings, shader translation decisions and driver qualification until that backend is scheduled.

1. Subtract the camera from each group origin in a common frame on the CPU in `f64`. Pack the relative translation and local geometry as `f32` for the GPU. Use local vertex coordinates and floating reversed depth. Render distant bodies with camera-relative transforms and consistent angular sizes. Keep camera cuts and origin changes out of the event log.
2. Stream cube-sphere terrain patches by projected geometric error with shared edge samples and stitched or morphed boundaries. Retain a coarser resident parent until children are complete. The CPU's planet-fixed height function, bounded hierarchy and sparse edit history own physical shape. A visual parent tile cannot stand in for missing contact data.
3. Establish an analytic horizon, original star field, sun and eclipse geometry, a single-scattering reference and controlled exposure. Add atmosphere-profile transmittance and multiple-scattering tables, then view-dependent sky and aerial perspective. Refine near the limb only if measured error warrants it. Stabilize exposure separately from sky radiance. Invalidate history on cuts, major profile edits and discontinuous viewpoint changes.
4. Compare direct instancing with Metal indirect command buffers only after measuring submission cost. A full command buffer must trigger complete fallback. Count stale commands, missing objects, update bytes and GPU waits. Preserve full-resolution scene and output for the acceptance run. Reduced-resolution scattering tables are allowed. Upscaling a smaller main scene is a separate quality setting.

In a [development build](README.md#edit-metal-shaders-during-play), a [replacement](native/reload.h) compiles on a separate queue with a fresh set of pipelines and procedural textures. The active shader binding layout and small draw probes define the acceptance checks. The main thread coalesces requests, rejects stale completions and installs the most recent successful request at frame start. Each submission retains the exact set it used through GPU completion. A release build omits the reload path.

The gameplay UI has three views. The builder previews welds, moving clearances, stage groups and load paths. Flight shows requested versus delivered control, attitude, thermal warnings, structural strain and the cause of any warp limit. The map marks current and predicted patches, burns and closest approaches. Selecting an intercept shows whether it is a forecast, a possible contact needing refinement or a committed event. Use original assets and layouts throughout.

## Saves, networking and warp

[Cooperative flight](design/multiplayer.md) uses one ordered session and one control station per pilot. A unanimous proposal replaces individual rate ceilings for the initial shared clock. Every pilot retains a unilateral brake. The fleet uses the ordinary flight solver and checks each vehicle’s warp limits.

The [desktop network worker](src/network_flight.rs) opens a [connection](src/lan/connection.rs), sends stamped orders and publishes a pilot view. Replace the LAN adapter behind that interface to change the transport, clock estimation, prediction or recovery. Only the adapter retains rollback images, hashes live worlds and maintains the delivery journal. Solo flight starts no network worker and keeps none of this history.

A checkpoint is a versioned, length-delimited, explicitly ordered data stream. Record schema and units, build and physics-content revisions, body model, exact time, frame identities and revisions, `f64` origins and bulk velocities, local state and any integration corrections needed for replay, next sequence numbers, original trajectory epochs and states, orientations, mass and inventory, active constraint state, weld rest changes, heat and status, programs, leases, due commands, terrain edits, deterministic random streams and event cursor. Persist any warm-start state that changes replay, or reset it at the same checkpoint boundary in live and restored runs. Rebuild disposable indexes and render caches. Never save pointers, native callbacks, GPU handles or running jobs.

Solo play starts with `Session::new` and keeps no command log. [World v29 and manual flight v44](benchmarks/mission/FLIGHT.md) share a [KSS v55 snapshot](src/recording/snapshot.rs) of the suspended simulation and vessel roster. It preserves the controller, individual part settings, solver state and coast clearance that determine the next step. The crew’s field survey travels with its ship. The optional mission log lives in the world envelope alone. Manual saves also retain the cockpit and map views and can resume an EVA with the pilot's surface grip intact. Loading validates the snapshot and restores the saved tick without executing physics.

For debugging and testing, `Session::recorded` captures [KMR v18 recordings](benchmarks/mission/FORMAT.md) of the launch designs, starting scenario and control edges. An orbit start records the selected body ID. A pad start records whether the pilot starts seated or walks to the hatch. The writer records the completed tick count at dispatch. The same controller interprets all edges in order, including those ignored while paused. Programs carry accepted source and expected topology revision. KMR playback reconstructs from launch, recomputes events and exposes every new impact pair on the writer. It can stop between batches of 64 ticks.

[Rover input replay](src/road_replay.rs) records the two effective control samples at each 60 Hz boundary after authority checks. A disconnected wheel drive has no steering demand. A linked rover can steer while coasting. RDL version 1 preserves that distinction, the lane, solo or paired mode, start tick and length. Supply the same run’s `Road` checkpoint to resume at its next boundary. The log checks the scene and tick range. The caller remains responsible for matching the physical history. The live worker keeps recording off by default.

[Track checkpoints](src/road_checkpoint.rs) store the lane, paired mode, next control tick, local time, wheel release order, mount history, topology counters, distance and motor work. KTR v1 rebuilds the original course and detached wheel contact pairs before it restores KMF v5. The low 32 bits of the scene revision encode the release order. The controller must establish new leases at the restored boundary. `cargo run --locked --release --example rover_stress -- 6 pair --restart` checks every simulated second, including damage. Checkpoint timings exclude disk access.

[Track sessions](src/track_save.rs) wrap one paused KTR record in KTS v1. The header records a pilot target, a link mask, camera yaw and elevation in radians, zoom and nested length. It rejects a link outside the selection, a nonexistent partner and invalid camera values. The lane and impact cursor come from the nested checkpoint. Drive inputs are neutral at the save boundary. A new worker starts at the next control tick, grants fresh leases only for the saved links and stays paused until resumed. KTS is limited to 64 KiB per slot.

Write a new checkpoint to temporary storage, validate its contents and atomically replace the active checkpoint while retaining the previous valid generation. Load into private state, run explicit migrations, then swap. Preserve logical identity and replay order while renewing process-local generations. Keep the accepted command log separate from the event log. Replay applies commands and compares regenerated outcomes. Snapshot catch-up consumes authoritative deltas after the cursor. Applying both paths to the same interval would double events.

[CheckpointStore](src/checkpoint.rs) keeps two generations of a bounded, versioned record per directory. One supervisor holds the advisory writer lock. KMS v1 wraps a payload with a generation number and CRC-32. Each caller supplies a size limit independent of the file and a decoder for the whole record. The rigid-scene adapter [MotionStore](design/coordinates.md#restart-a-rigid-body-frame) requires the exact KMF v5 length and frame key. Give each rigid scene revision its own directory. The writer validates a private copy, syncs and reads back the temporary file, then renames it over the older of two slots. Recovery chooses the highest intact generation even after a rewind. A truncated file or failed checksum allows fallback. An oversized file, an incompatible record with a valid checksum or an I/O error stops the operation. The [restart check](benchmarks/restart/README.md) covers process exits. [Flight checks](benchmarks/mission/FLIGHT.md) cover live saves and fresh-process restores. Power loss remains untested.

- **Two to four players.** The server owns one monotone clock. It validates each command's session, target generation, control lease, sequence and effective time. Deduplicate retries. Apply late commands only at a newly acknowledged valid future time or reject them. Record wall-triggered lease expiry, neutralization and warp changes at their accepted simulation epochs for replay. Use the same rules locally.
- **Warp.** A pilot proposes a rate ceiling or stop time. All active pilots must agree to the same proposal. Stop at the earliest relevant physical or scheduled boundary. Any pilot can reduce the rate. Display the limiting player or event. Permit high warp on clear tracks and verified stable support. Limit acceleration during burns and in air to work that fits the simulation budget. Private future views never commit.
- **Docking and loss of control.** Check consent, port alignment, relative motion and generations at the actual contact. Decide capture before rebound. Conserve combined linear and angular momentum and account for capture losses. Revalidate after simultaneous damage. Consume one pair of ports once. Create a fresh assembly revision and one delegated lease. Undock atomically and issue new leases. A disconnected pilot loses command authority at the server deadline. Neutralize pending actuation under that lease while preserving passive motion.
- **Production delivery target.** Commands, acknowledgements, topology events and joins use reliable ordered delivery. Identify the frame and epoch of every pose. Preserve full `f64` origin and velocity in authoritative state transfers. New pose snapshots can supersede old ones for the same generation. Start with 20 Hz pose delivery at 1× plus immediate material changes. During high warp send track revisions and clock anchors. Bound client prediction by 250 ms wall time, 30 active steps and a 2 ms replay budget per frame, whichever expires first. Resync from snapshot plus cursor on overflow, lineage mismatch or rejoin. Same-build replay uses identical accepted inputs. Cross-machine clients converge to authority within numerical tolerances.

See [P3d](research/reports/P3.md), [P5b](research/reports/P5.md) and [P6](research/reports/P6.md). Independent timelines remain deferred.

## Hot reload and recovery

The editor retains the current selection, camera and checkpoint location outside the simulation process. Every physics change starts from a recoverable committed instant. Keep the previous binary and corresponding content to reproduce a failed migration.

| Change | Publication boundary | Recovery |
|---|---|---|
| Texture, cosmetic mesh or sound | Validate new generation asynchronously, switch resident handles at a frame boundary | Keep old resources through their last submitted use. Discard or rerecord stale unsubmitted commands. |
| Shader or binding layout | Compile a replacement pipeline off the frame path. Validate reflection, offsets, stride, formats and diagnostic output. Replace all dependent bindings together. | Keep the whole old pipeline on failure. Wait for every referencing queue before retiring it. |
| Geometry, material, collider, port, atmosphere or physical terrain | Bake and validate a coherent replacement. At a simulation boundary recheck affected craft, support, mass, exposure, contacts and intercept envelopes. Publish visuals and physics against the same revision. | Keep old revision or reject incompatible live edits. Require an explicit migration for changed mass or inventory. Never silently add momentum or rebase a coast. |
| Physics implementation or schema | Default to a new process restoring a checkpoint and input prefix. Compare first correct frame with an optional compatible batch swap. | Failed migration leaves the old generation intact. A stale checkpoint must catch up or be retaken before switching. |

**Optional development code swap.** Start with isolated air-load or thermal batches, then qualify other pure batches independently. Keep the clock, commit path, job system, callbacks, memory ownership and GPU in resident code. Build a trusted, uniquely named `cdylib` with one versioned C entry point returning a function table. Validate calling convention, architecture, alignment, field types and meanings, units, state version and every required symbol. Pass host-owned spans and scratch per batch, explicit lengths and status codes. No Rust containers, unwinding, persistent pointers, module-owned destructors or saved thread-local state cross this boundary.

Probe the candidate in a disposable process. At a safe tick, stop admitting old jobs, drain or cancel and resubmit exactly once, validate shadow state, and publish data and dispatch together. An active callback or timeout aborts the swap. If safe reclamation cannot be proved, retain the image and restart after four retained generations or 256 MiB of retained images, whichever comes first. After a fault, restart and replay from the last valid checkpoint. No live physics replacement in a public multiplayer session. Release links ordinary crates directly and excludes the watcher, loader and development dispatch path. [L4 and its peer response](research/reports/L4.md) explain why a successful symbol lookup cannot guarantee safe replacement.

## Decision boundaries

The [physics synthesis](research/P-INDEX.md) and its [peer check](research/checks/P-INDEX-by-W1.md) support the fixture choices, not shipping readiness. The contact and deformation approximation, high-Mach aerodynamics, performance at full resolution, and library integration require measurement. Gameplay weapons and energetic effects are requested but outside the supplied survey's evaluated scope. Their proposed interfaces and acceptance tests are labeled separately. Future trials can revise these decisions without changing the confirmed gameplay requirements.
