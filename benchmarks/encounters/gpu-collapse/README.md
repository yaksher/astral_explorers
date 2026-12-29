# Metal collapse experiment

**Result.** The GPU executed the solver and all 66 small checks passed. Five of the six two-ship runs at 500 m/s stopped at the event limit with 32 substeps. Single-world Metal was slower than serial CPU. The elastic column completed with a large energy discrepancy. [Failures and convergence](#collapse-and-failures) · [CPU and Metal costs](#cpu-and-metal-cost-screen) · [Decision](#decision)

A local, headless test of a new particle and bond model on Apple silicon. No connection to the flight stepper, game saves, app, terrain renderer or orbital state. The two [built-in scenes](examples/) need no other branch or assets. Use a recent Xcode command-line toolchain and macOS 15 or later with access to the Metal device.

```sh
cd benchmarks/encounters/gpu-collapse
./build.sh
python3 -B run.py controls ../../../target/gpu-controls
../../../target/gpu-collapse/solver --scene examples/column.scene --mode crush \
    --ticks 4 --substeps 32 --trace --out ../../../target/gpu-column
```

Use a new output directory for each invocation. `build.sh` compiles the small Objective-C++ host and places `advance.h` beside it. The host compiles that file through Metal at runtime. A missing device, kernel error, invalid input, overflow or failed dispatch produces a nonzero exit. A stopped tick has **no published state**. Append `--cpu` for an explicit serial, one-lane control of the same algorithm. The device path never invokes it.

## Scene contract

ASCII, whitespace-separated, with optional `#` comments. All nodes precede all bonds. Both ID sequences start at zero with no holes. Each unordered bond appears once.

```text
scene 1 floor gravity
node id craft part x y z vx vy vz mass radius
bond id a b stiffness damping yield crush break
```

Use SI units in a right-handed local inertial frame with +Y up. `floor` selects an infinite fixed plane at Y=0 (0 off, 1 on). `gravity` is downward acceleration in m/s². Craft and part labels carry no collision exemptions. Each dynamic point mass has a spherical surface, with no independent spin. Initial center distance defines unloaded length L. Stiffness is N/m. Damping is the fraction of critical for an isolated pair. The last three fields are fractions of **initial** L. Use distinct, initially separated centers. The only excluded sphere pairs are directly connected, unbroken bonds. A failed edge immediately becomes eligible in the next sweep, including former neighbors on the same craft. A disconnected piece keeps all its nodes, positions and velocities.

`elastic` has finite compliance and never fails. `brittle` breaks if the absolute displacement relative to current unloaded length reaches `break × L`. `crush` first shortens the unloaded length permanently on compression above `yield × L`, up to `crush × L` total. The same failure test then applies to remaining elastic stretch or compression. The trigger is evaluated once at the actual substep endpoint. This is an approximate constitutive law, with no transient fracture interpolation. Plastic return removes elastic energy once. `plastic_j` includes both the plateau integral and finite-step return excess. `plateau_j` reports the former separately. `fracture_j` removes remaining stored energy, with the above-threshold portion in `overshoot_j`. No velocity kick, mass deletion, geometry swap, or wear from contact iteration.

## What runs where

The CPU reads the initial graph, constructs edge incidence in ID order, uploads shared Metal buffers and dispatches one group per independent scene per substep. There are 60 output ticks/s, 32 substeps/tick by default, and 24 sweeps per iterative solve. Change these through `--ticks`, `--substeps`, and `--iterations`. Each command buffer advances a full tick without per-substep CPU round trips. All the following phases execute on the device.

1. Uniform gravity kick. For each intact bond, linearize the current axial direction. With step h, stiffness k, dashpot c, extension d, relative normal speed u and signed impulse λ, solve `u + k d/(hk+c) + λ/[h(hk+c)] = 0`. Jacobi uses the sum of endpoint degrees divided by corresponding masses, plus compliance, as a diagonal upper bound. Each edge computes one increment. Both endpoints gather it with opposite signs. Braces transmit shear geometrically. These are axial members with no torque spring.
2. Expand center boxes for ballistic drift and check their endpoint bounds after each new velocity. If any trajectory would leave, rebuild the entire list before drifting. A second relative-motion box filter precedes the quadratic. Broad-phase padding never changes the contact distance. One owner per unordered pair computes the earlier entering root using the closest-line discriminant and the stable quotient. Tangency alone has no impulse. Reduce the earliest sphere or plane time, drift to it, rebuild simultaneous touching rows and solve even at the slice endpoint. Positive-gap points cannot enter on an arbitrary skin. Only a swept winner may have a positive gap from rounding, recorded and rejected above 1 mm.
3. Solve a frictionless, perfectly inelastic contact network. Each normal impulse is projected onto the nonnegative half-line. The diagonal majorizer sums the absolute normal Gram products per shared endpoint, weighted by inverse mass. Each endpoint gathers in neighbor order. No atomic accumulation of physical quantities. Atomic append indices are used only for optional diagnostic records, which are sorted by physical chronology and stable IDs after completion. Net work uses both incoming and outgoing speed for each accepted row. An individual row in a coupled contact can gain energy.
4. Requery arrivals over the remainder. An already solved touching pair has one affine separation vector until the next impulse, so it cannot open and then return on that segment. Residual closure is possible. Evaluate the closest approach of each admitted segment by clamping −x·v/(v·v) to its accepted duration, including the last. Stop if decreasing separation would go below half the sum of radii or a center reaches the ground plane. This guard does **not** guarantee small penetration. Report end depths independently after fracture. The material and contact phases are staggered, so a strike can transmit through bonds only on the next substep.
5. Commit irreversible material changes. Keep a compensated position remainder through drift and subtract centers before adding remainders for local queries. Carry sub-ulp time debits until representable. All physics arithmetic is binary32. This does not provide certified predicates or cross-device bitwise replay.

The architecture takes a fixed incidence order and symmetric edge gather from particle-network practice. Related approaches and their limits are discussed in the independent survey under `research/physics-gpu-collapse.md`. No third-party engine or production stepper executes here. The earlier `d8b52ee3` CPU study exposed shape replacement jumps, repeated narrow windows, implausible spread and pressure limits. This model moves the mass samples themselves, so their motion defines collision, permanent geometry and published positions together. Sparse samples leave real holes. The cost of one scene still includes global earliest-event synchronization.

## Inspecting the output

- `nodes.csv` and `bonds.csv` include initial tick 0 and all completed ticks. `rest` is the current unloaded length. The graph of unbroken edges defines surviving components.
- `stats.csv` records tick totals. `bounds` counts directed box tests. `checks` counts nonbonded upper-triangle candidate visits. `narrow` counts passes through the relative-motion filter. `epochs` counts accepted solve times, `contacts` and `floor` count nonzero net normal impulses. `max_depth` covers query and substep endpoint samples, `path_depth` covers ballistic segments, `end_depth` the final published endpoint after cuts. `max_closing` is residual post-solve speed in m/s. `external_y` and `angular_x,z` are per-tick gravity and support impulse and moment about the fixed local origin.
- Energy is cumulative in joules apart from instantaneous kinetic, potential and stored elastic energy. `kick_error_j` is discrete gravity work plus actual potential change. The balance `residual_j` is initial mechanical energy plus this quadrature correction minus current mechanical energy, contact work and both damage sinks. `dashpot_j` sums h c u² using the post-bond speed. `integration_j` is the remaining signed discrepancy, including numerical damping, finite iterations, contact splitting and roundoff. It can be negative. A resting point's support cancels its gravity kick. The work on that row is offset by kick quadrature, with no physical impact loss.
- `--trace` adds `events.csv` with within-tick step index, absolute time, endpoints, signed gap, incoming speed, net impulse along the normal **toward a**, and work. For a plane b is −1. For material changes the gap is elastic extension immediately before that update and impulse is zero. A repeat on the same ID need not be a new strike. `--capacity N` limits this journal per tick, default 65,536.
- Hard limits per world are 512 nodes, 4,096 links, 48 incident links, 96 nearby nonbonded neighbors excluding floor, 48 simultaneous rows per node, 128 epochs per substep and 512 MiB total solver buffers across the batch. Fault mask bits 1, 2, 4, 8, 16, 32, 64 and 128 indicate journal overflow, row capacity, coincident centers, invalid time, invalid result, epoch limit, neighbor capacity and unsafe drift. Rerun from immutable input on failure. No partially advanced tick is retried silently.

## Larger inputs and replay

The external cases come from the full-rank `23-metal-parts` set at `5f614cce`. If that sibling directory has not been merged, export just these benchmark inputs into a separate directory. Run from this benchmark folder. All destination directories must be new.

```sh
mkdir -p ../../../target/gpu-inputs
git -C ../../.. archive 5f614cce benchmarks/encounters/gpu-collapse/fixtures/generated \
    | tar -xf - -C ../../../target/gpu-inputs
f=../../../target/gpu-inputs/benchmarks/encounters/gpu-collapse/fixtures/generated
python3 -B run.py study ../../../target/gpu-study --fixtures "$f"
# Only in a coordinated slot
python3 -B run.py time ../../../target/gpu-clock --fixtures "$f"
```

The study records SHA-256 of the inputs, geometry, graph and ordered journal. It includes deliberate stress cases. A fault is recorded with its completed prefix and no fabricated endpoint. The two launch histories share the same undamaged sphere and graph inputs for all modes. Nominal mass for each Saturn is about 2,724,444 kg including fixed propellants. This is a truss fitting of the 21 physical slots on each ship. No fuel motion, venting, fluid, aerodynamics, local shell bending law, friction, hot exhaust, ground edits, map precision or fragment-to-orbit transition. Neither resolution is the native app or a validated model of a real accident.

`--batch N` advances N independent replicas of a scene in separate storage, on N threadgroups per dispatch or serially on one CPU lane. The host compares every replica's returned nodes and bonds byte for byte, and writes the first. This is a concurrency screen, not N interacting copies of a vehicle. `--timing` adds `wall.csv` and process diagnostics. Shared-buffer allocation, initial input copies, API and wait, GPU command execution, host readback, comparison, CSV and process startup are distinct costs. The number of solver bytes excludes host copies, command encoding, OS drivers and pipeline resources. GPU command time is nested in encode/submit/wait. Subtracting it gives elapsed host-side overhead, not CPU core time.

The timing script fixes a seed, randomizes workloads, and balances first backend within each of six paired process blocks. Each process is a new invocation, with OS and shader caches retained. Input, device creation, runtime compilation, allocation and upload happen once per process. Readback copies nodes and bonds for every scene at every tick. The end-to-end tick ends after the readback and replica check, before formatting diagnostics. External process duration includes CSV, OS launch and exit. Initial tick cost and subsequent tick costs are separate. These very short screens cannot qualify a faster path under [the adoption criteria](../../../design/validation.md#when-to-adopt-a-faster-path).

### Independent controls

From the same folder the `c52cbfc4` checker reconstructs the small cases without running the CPU comparator as its oracle.

```sh
mkdir -p ../../../target/check-inputs
git -C ../../.. archive c52cbfc4 benchmarks/encounters/gpu-collapse/checks \
    | tar -xf - -C ../../../target/check-inputs
c=../../../target/check-inputs/benchmarks/encounters/gpu-collapse/checks
python3 -B "$c/run.py" ../../../target/gpu-validation --solver ../../../target/gpu-collapse/solver
python3 -B "$c/compare.py" ../../../target/gpu-validation
```

```sh
for mesh in coarse fine; do
    python3 -B "$c/probes.py" "$f/saturn-$mesh-probe.scene" \
        "../../../target/gpu-study/saturn-$mesh-probe-crush-32"
done
python3 -B convergence.py ../../../target/gpu-convergence --scenes "$c/scenes"
python3 -B review.py ../../../target/gpu-clock ../../../target/repeat.csv
```

### Measured version and earlier controls

The [frozen hashes](evidence/measured.sha256) identify v3 used for all numbers below. Apple M3 Max, arm64 macOS 27.2.1, Apple clang 21.0.0, runtime Metal safe math and precise library functions. The sandbox returned no Metal device. With device access the kernel ran at 256 threads per group. The standalone offline Metal compiler was unavailable and unnecessary. No CPU result is labeled GPU.

The earlier independent records `ffc0ad58` (v1, 64/66) and `c52cbfc4` (v2, 66/66) concern different builds. V1 recomputed the whole broad phase on each sweep, used degree weights and omitted the gravity quadrature account. The latter omission failed both stationary checks. V2 included a bounded neighbor list, Gram weights, fuller depth sampling and the gravity account. V3 retains the low position remainder in relative queries, includes sub-ulp arrival time in the running debit and logs the stopping pair. A preliminary compensated query stopped on a 0.005648 ns approach to the floor that vanished in a single float subtraction. The final solver carries that debit instead. The same 128-event limit remains.

To reconstruct either earlier implementation, copy this directory to a disposable export in the same layout. Inside that copy run `gzip -dc evidence/v2.patch.gz | patch -p1` or use `v1.patch.gz`, then build there. Both patches were round-tripped against retained source files. The v1 first smoke used the legacy unbraced tank hubs. The v3 vehicle comparison uses full-rank fixtures throughout.

## What happened on the device

**Keep this an experiment.** All [66 independent checks](evidence/validation.csv) passed on v3. The [ID reversal and continuous comparisons](evidence/independent.txt) show the same motion in both supplied order reversals, but large timestep dependence. These checks include discrete reference agreement. They do not qualify the continuous model. The built-in 20 km/s approach gave a single 10,000 N·s normal impulse at 0.949999966 ms, with zero final speed and 100 MJ removed. Repeated column runs produced identical events, stats, nodes and bonds. [One event slot](evidence/overflow.txt) rejected tick 1, leaving only tick 0. On the release-return input the bond opened at 1.041667 ms, its lower endpoint reached the plane at 4.006229 ms, and the formerly connected spheres collided again at 7.914542 ms.

**The surface is porous.** For the same transverse 500 m/s shot the [independent geometry check](evidence/probes.txt) found 394.68 mm clearance on the coarse target. The fine shot hit node 168 at 12.290550 ms, against 12.290551 ms analytically. That interior hit is much later than the fitted outer cylinder. A sphere sweep solves the represented bead geometry only.

### Collapse and failures

[The study](evidence/study.csv) has **27 completed and six incomplete cases out of 33**. All six stops happened at 500 m/s in two-ship tests. Of 12 vehicle cases at 32 substeps, all six 250 cases and only the coarse elastic 500 case completed four ticks (66.67 ms). The five 500 stops in this subset plus the 64-substep coarse crush stop give six overall. The two 500 m/s single-projectile geometry controls completed. Every stop reached the epoch limit with a positive proposed interval. None was a consecutive repeat of the preceding winning pair. The last query records the frontier, not a unique attribution for 128 prior arrivals.

| Geometry and speed | Mode | Substeps | Last full tick | Failed tick / complete substeps | Next pair | Proposed µs |
|---|---|---:|---:|---|---|---:|
| Coarse head 500 | brittle | 32 | 2 | 3 / 28 | 120/136 | 1.043 |
| Coarse head 500 | crush | 32 | 3 | 4 / 13 | 0/127 | 6.461 |
| Fine offset 500 | elastic | 32 | 2 | 3 / 11 | 270/461 | 0.264 |
| Fine offset 500 | brittle | 32 | 2 | 3 / 15 | 18/244 | 17.238 |
| Fine offset 500 | crush | 32 | 2 | 3 / 30 | 250/483 | 0.122 |
| Coarse head 500 | crush | 64 | 3 | 4 / 35 | 113/121 | 0.040 |

At 250 m/s the coarse axial and fine offset first strikes occurred at 4.000 and 5.921 ms. At 500 m/s they occurred at 2.000 and 2.960 ms. The largest positive rounded sphere gap in a recorded impulse was 0.239 µm. The table compares only the two full 250 runs within each mode. Mesh and alignment vary together here. Each row retains all masses. A broken brace need not separate a component.

| 250 m/s, 32 substeps | Nodes / bonds | Mode | Shortened | Broken | Final groups | Peak path depth mm |
|---|---:|---|---:|---:|---:|---:|
| Head | 254 / 1,190 | elastic | 0 | 0 | 2 | <0.001 |
| Head | 254 / 1,190 | brittle | 0 | 72 | 6 | 0.011 |
| Head | 254 / 1,190 | crush | 252 | 24 | 2 | <0.001 |
| Offset | 488 / 2,472 | elastic | 0 | 0 | 2 | 0.496 |
| Offset | 488 / 2,472 | brittle | 0 | 112 | 4 | 0.060 |
| Offset | 488 / 2,472 | crush | 456 | 43 | 2 | 55.54 |

The worst accepted **path depth was 141.54 mm**, fine offset 500 crush. Depth was still 137.87 mm at its last published tick 2. Coarse 500 crush reached 58.93 mm and 50.84 m/s residual closing. At 64 substeps those became 30.59 mm and 50.46 m/s. Anti-tunnelling checks do not make these overlaps acceptable. The hard residual guard never fired in this series. Distinguish an already overlapped pair exposed by a new cut from penetration accumulated during active closure. These aggregate maxima cannot attribute all depth to one mechanism.

Peak errors across completed 32-substep vehicle endpoints were 2,750.88 kg·m/s linear and 2,188.24 kg·m²/s angular about the fixed origin, after subtracting gravity and plane reactions. At 64 the corresponding maxima were 6,402.78 and 4,021.08. Incoming axial momentum alone was about 681 million kg·m/s at 250. Absolute angular errors matter on nominally symmetric impacts. The [per-case records](evidence/study.csv) include both. The two-node free controls carry much smaller errors. Longer settling, thermal response and replay through the actual flight engine remain untested.

### Energy and material accuracy

**Completion is a weak test.** The elastic eight-node column completed four ticks while violating the energy balance. At 32 substeps the incident energy was 86.40 kJ. Tick 1 ended with 10.58 kJ kinetic and 43.54 kJ elastic, plus 68.38 kJ of reported contact loss. That is **36.10 kJ too much accounted energy** even before charging the dashpot. It does not mean final kinetic energy alone exceeded the input. The implicit bond predictor and actual constrained drift disagree about the displacement on which forces did work. This split can also suppress the motion being modeled.

[Refining steps](evidence/convergence.csv) at fixed 24 iterations per solve gives these separate diagnostics. Negative integration balance indicates unexplained excess after charging the post-bond dashpot estimate. The shortening and tension columns come from the independent two-node compression and extension inputs.

| Steps per tick | Elastic column tick 1 residual kJ | Elastic column tick 4 integration balance kJ | Crush column cuts | Compression set mm | Tension break ms |
|---:|---:|---:|---:|---:|---:|
| 16 | −79.11 | −135.67 | 4 | 2.16 | 2.083 |
| 32 | −36.10 | −61.89 | 4 | 6.59 | 1.042 |
| 64 | −9.31 | −28.23 | 2 | 9.67 | 1.042 |
| 128 | +6.21 | −12.90 | 2 | 11.59 | 0.911 |
| 256 | +14.19 | −6.12 | 2 | 12.63 | 0.911 |
| 512 | +18.13 | −2.99 | 2 | 13.18 | 0.879 |
| Continuous pair reference | | | | 13.74 | 0.860 |

The crush column at 32 substeps broke four links and permanently shortened members by 2.135 m summed over links. The brittle column broke eight links without shortening. At 512 the crush column broke two links, with 1.912 m summed shortening. Tensile rupture removed 751.13 J at 32, 824.97 J at 64 and 646.86 J at 512 for a 625 J threshold. Even the separate 16-step `bar-snap` input failed to break where finer steps did. Failure order, energy sinks and apparent stiffness are sensitive to step size. No measurement here calibrates strength, fracture heat or dissipation against hardware.

## CPU and Metal cost screen

[Host samples](evidence/host.txt), [all process invocations](evidence/process.csv), [all tick samples](evidence/samples.csv), [reduction](evidence/cost.csv) and [repeat hashes](evidence/repeat.csv). The coordinated shared-host slot on Dec 29 ran 02:31:10–02:31:21 UTC including preflight, the initial untimed batch checks and postflight. CPU idle samples were 86/85% before and 82% after. No other known concurrent timing. No device temperature, clocks, throttling or rendering-load controls. These are short headless observations. The results do not establish sustained thermals, interactive latency or flight frame rate.

**The single-scene Metal path was slower for every measured workload.** The larger batch used otherwise idle parallel hardware. One group per scene leaves much of the device unused for a single encounter. Only the host-side backend, not the numerical algorithm, differs deliberately. The finite-precision trajectories diverged. The measurements cannot isolate a like-for-like speed ratio for the same set of impacts.

All 72 process invocations and 336 requested ticks completed. No failed or excluded timings. The short vehicle timing prefixes are exactly two ticks each, before the stress stops above. These are separate untraced runs. Median elapsed milliseconds per tick, including API, wait and node/bond readback. Each vehicle entry has six first and six second observations. The 12-node ring has six first and 54 later observations. Eight-scene columns time the **whole batch**.

| Input | Copies | CPU first / later | Metal first / later | Device only later | Metal max | CPU / Metal >16.67 ms | CPU / Metal >33.33 ms |
|---|---:|---:|---:|---:|---:|---:|---:|
| Ring | 1 | 0.102 / 0.072 | 6.561 / 1.634 | 1.419 | 6.688 | 0 / 0 | 0 / 0 |
| Ring | 8 | 0.786 / 0.547 | 6.682 / 1.654 | 1.428 | 7.010 | 0 / 0 | 0 / 0 |
| Head 500 | 1 | 6.35 / 6.83 | 17.28 / 19.48 | 18.72 | 19.55 | 0 / 12 | 0 / 0 |
| Head 500 | 8 | 53.33 / 56.61 | 18.03 / 19.92 | 19.14 | 27.17 | 12 / 12 | 12 / 0 |
| Offset 250 | 1 | 18.08 / 21.60 | 46.95 / 74.36 | 73.67 | 75.02 | 12 / 12 | 0 / 12 |
| Offset 250 | 8 | 149.02 / 174.05 | 50.09 / 76.38 | 75.51 | 76.45 | 12 / 12 | 12 / 12 |

The [cost table](evidence/cost.csv) includes each process/setup breakdown. For one 488-node scene, median Metal parse took 3.89 ms and one-time setup took 17.84 ms, including 0.034 ms allocation and 0.740 ms upload. Tick 2 spent a median 0.700 ms outside the device, including 0.006 ms host readback. The independent eight-scene run allocated 97,535,392 solver bytes and spent 6.16 ms on initial input copies. One 254-node scene required 3,482,124 bytes, one 488-node scene 12,191,980. External process timing includes launch, CSV formatting, close and exit. Median whole-process single-scene costs were 24.09 / 67.37 ms (CPU / Metal) for head and 57.40 / 158.33 for offset. The separate eight-scene processes took 123.04 / 73.35 and 348.48 / 171.63 ms. Setup stays outside the individual tick samples.

### Why a speedup would be misleading

Within each backend, all 12 first-replica outputs per workload, combining single and batched runs across six processes, matched in all nodes, bonds and statistics. Every returned batch compared replica motions and bond states. Across backends **even tick 1 differs**. Head 500 had 51 CPU versus 48 Metal solve epochs and 88 versus 81 sphere impulses. Tick 2 had 80 versus 93 epochs and 243 versus 286 sphere impulses. Offset 250 had 80 versus 97 epochs in tick 1 and 236 versus 259 in tick 2. The ring's 180 floor impulses spread over 39 versus 61 first-tick epochs. The same set of geometry and material rules does not imply the same floating-point grouping of almost simultaneous roots. No result compares against an optimized parallel CPU implementation, apps running real terrain or the native full flight solver.

## Decision

Do not activate this path. The strongest next test is to resolve one coupled impact patch and its loaded bonds over the **same accepted displacement**, with an energy account and exact yield/break crossing on that patch. The two-node experiment in `31081758` is a useful threshold control, not a shared-node solver. The independent panel prototype at `f5b78fb1` addresses the surface gap separately. A local island should only run ahead when disjoint swept bounds protect against a new contact. A larger epoch cap or scaling independent replicas does not solve one crowded encounter. Retain the active-path depth, support, momentum, pressure and event-limit failures as regression cases. The companion survey `cdeb6a05` summarizes the literature and alternative solvers.
