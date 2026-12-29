# Axial material crossing trial

**23-metal-material** · One thread advances one relaxed pair in its local center-of-mass frame. This is a headless, untimed correctness experiment. The engine, fixtures, encounter scheduler and flight code are unchanged.

## Measured result

**At 64 subdivisions the split update gives 13.741344 mm of permanent shortening against 13.741348 mm analytically.** The same device's backward Euler control gives 9.674240 mm, 29.60% low. This isolates a discretization effect for the free axial pair.

[Metal capture](metal.csv) · Apple M3 Max, arm64, macOS 27.2.1 (26B131), Apple clang 21.0.0, Python 3.15.2. Two completed dispatches produced byte-identical CSVs. The 78 split and 78 backward Euler lanes passed their respective continuous and discrete oracles. All four expected rejects returned their assigned statuses. The [five tests](test_material.py) include damaged-record checks. The sandbox had no Metal device, so the capture used device access. No timings were taken.

| Subdivisions | BE set, mm | Split set, mm | BE plastic + projection, J | Split plastic, J | BE tensile break, ms | BE release, J | Split tensile break, ms | Split release, J |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 16 | 2.161238 | 13.741341 | 5.55545 | 34.35336 | 2.083333 | 1495.59 | 0.859551 | 625 |
| 32 | 6.586079 | 13.741342 | 17.51112 | 34.35336 | 1.041667 | 751.13 | 0.859551 | 625 |
| 64 | 9.674240 | 13.741344 | 25.21543 | 34.35336 | 1.041667 | 824.97 | 0.859551 | 625 |
| 128 | 11.588119 | 13.741362 | 29.68443 | 34.35341 | 0.911458 | 675.21 | 0.859551 | 625 |
| 256 | 12.631064 | 13.741285 | 31.98042 | 34.35321 | 0.911458 | 686.62 | 0.859550 | 625 |
| 1024 | 13.456473 | 13.741464 | 33.75329 | 34.35368 | 0.862630 | 626.97 | 0.859552 | 625 |
| Continuous | 13.741348 | 13.741348 | 34.35337 | 34.35337 | 0.859551 | 625 | 0.859551 | 625 |

At 64, the 81 J split trace reaches yield at 1.265698 ms, peaks at 33.741344 mm total shortening at 3.522028 ms and unloads to zero spring strain at 6.880792 ms. At 66.666667 ms, plastic work is 34.353363 J, damping 46.601337 J and kinetic plus elastic energy 0.045231 J. Unassigned residual is +0.000069 J. BE spends 24.18560 J on plateau work, 1.02983 J on projection, 33.55404 J on damping and 22.22972 J on numerical dissipation. The opening control retains 2,975.00036 J of kinetic energy after spending 625 J of 3,600 J once at the threshold.

- At 16, the 11.62 m/s case yields and reverses in one substep. The split response retains 46.883 µm of set. BE misses the excursion at every tested resolution. The 8 m/s case remains below yield throughout.
- At 64, the 64 m/s undamped case uses all 0.35 m of plastic travel at 8.502349 ms and rebounds after 398.8264 mm total compression. At 140 m/s and ζ = 0.1, the cap, fracture and subsequent contact occur at 3.299521, 4.348637 and 9.143707 ms. The 4,900 J initial budget pays 875 J plastic, 625 J fracture, 2,421.43 J damping and 978.57 J contact. BE misses the fracture at 16 and 32 and the subsequent hit through 64.
- At 16, `same-step` breaks at 0.505361 ms and collides once at 1.021758 ms before the 1.041667 ms boundary. The hit pays 9,374.999 J with 96.82458 N·s impulse after the separate 625 J release. Decreasing diameter back to 0.25 m puts the first hit at 3.861947 ms at 64.
- Over all split runs, maximum set error is 0.311 µm (1 kg / 3 kg), maximum yield time error 0.263 µs, maximum break time error 0.0073 µs and maximum contact time error 0.058 µs. More subdivisions can accumulate more rounding error. Reversing the 0.25 J oscillator after 0.1 s at 1,024 gives −1.000163 m/s versus −1 m/s at 0.2 s. Its 0.0000814 J gain is the largest absolute normalized ledger residual, 81.4 ppm on the 1 J scale floor or 0.0325% of its own energy. The split formula has no deliberate numerical damping.
- The first BE implementation divided the full incoming velocity expression by a factor close to one. The 128-subdivision cap-return set missed its discrete reference by 1.212 µm. Solving the same equation for the velocity increment passed the original 1 µm tolerance. The reference refinement check uses 65,536 subdivisions per tick because 16,384 still put cap-break 4.19 µs late against a 3 µs check. The 32-step audit check uses the archived v2 value of 17.51109 J.

## Question and fixed law

The Metal audit at `c52cbfc4` found 9.6743 mm of set at 64 subdivisions, 29.60% short of the continuous solution. Its backward Euler result agreed with a discrete scalar reference. The material review at `cdeb6a05` identified endpoint dissipation and the timing of threshold crossings as separate issues. Here both methods use the same masses, velocities, stiffness, damping, yield, travel and rupture limits on the GPU.

All distances are metres, all times seconds and all energies joules. With closing rate v positive, total shortening is q + p = 1 − L. The signed elastic compression q is measured from the shortened rest length 1 − p. Rest-length changes never renormalize the strain thresholds. Reduced mass μ = mₐmᵦ/(mₐ + mᵦ), ω² = k/μ, α = ζω and viscous coefficient c = 2μα.

- Before yield and during unloading, q′ = v and μv′ = −kq − cv. A free elastic control disables yield and break. Brittle mode retains the break in either direction. Crush mode flows at q = y only while loading with travel left.
- On the plateau, p′ = v and μv′ = −ky − cv. At zero rate stop flow and unload elastically. At the cap hold p fixed and resume elastic compression. Count ky Δp once. Every accepted plastic increment is nonnegative.
- At |q| = b dissipate the remaining spring energy kq²/2 once. Release without a second kick. In the broken state q only tracks position. A closing pair separated by gap 1 − p − q − d becomes eligible for contact immediately. At gap/v apply one inelastic impulse μv, book μv²/2 as contact loss and use the rest of the step with zero relative speed. An opening pair drifts freely.

The original 81 J case uses two 1 kg masses at ±9 m/s, one metre of rest length, k = 125,000 N/m, ζ = 0.1, y = 0.02, p limit 0.35, b = 0.1 and combined radii d = 0.25. The 625 J release controls use the same k and thresholds, zero damping and relative speeds of 120 m/s opening or 200 m/s closing. [All cases](reference.py) also include unequal masses, a near-peak yield, a sub-yield return, saturation followed by either rebound or fracture, and a conservative oscillator with an optional midpoint velocity reversal. The latter uses the audit's 5,000 N/m spring. No parameters vary by integration method or subdivision.

## What the kernel changes

The [Metal kernel](axial.metal) implements two scalar integrators. BE eliminates the velocity from the implicit endpoint and only then changes rest length and checks rupture. This reproduces the isolated axial v2 discretization with displacement stored directly. Its fixed-length plastic payment is reported in two columns. The sum of `plastic` and `projection` is the old payment. The former is ky Δp. The latter is k Δp (q_trial − y − Δp/2), which equals k Δp²/2 for an unsaturated return. `numerical` accumulates the backward Euler loss (μ Δv² + k Δq_trial²)/2. Endpoint fracture can overspend the intended release threshold.

The split method propagates a damped sine for the elastic branch and the exact exponential relaxation toward a negative terminal velocity on the plateau. A small-argument series avoids subtracting nearly equal floats in the plastic travel. It brackets reversal first, then searches the monotone prefix for a threshold with 24 bisections. This detects peaks hidden between samples. It consumes only the time up to the event, changes branch and continues. Exactness refers to the subflow equations. All device arithmetic is single precision, roots have finite accuracy and viscosity is independently integrated by five-point Gauss–Legendre quadrature of cv² on each piece. Energy residuals are left visible.

The [independent reference](reference.py) uses a double-precision phase and amplitude over entire elastic arcs, one analytic time to stop on the plateau and a whole-arc search for yield, exhaustion and rupture. Its damping work follows from the mechanical energy difference. The separate endpoint check uses actual length, rest length and endpoint rate. [Tests](test_material.py) also compare the analytic reference with 65,536 backward Euler steps per tick.

## Acceptance and rejection

At 60 Hz use 16, 32, 64, 128, 256 and 1,024 subdivisions. Compare each BE result to its discrete reference and each split result to the continuous reference. Require 1 µm for permanent set, 0.1 mm for final displacement and peak, 0.005 m/s for rate, 0.005 N·s for the contact impulse, 1 µs for event times and 0.1 µs for elapsed time. Energy columns each allow 0.1% of the reference magnitude with a 1 J scale floor. Independently check the total ledger within 0.1% of initial energy using the same floor. Check count, sign, ordering, unique matrix entries and device identity. The [audit](audit.py) prints maxima against the continuous reference for both methods.

The admissible domain is deliberately small. Limit ωh to 1 so an elastic segment spans at most one turning point. Require positive masses and stiffness, 0 ≤ ζ ≤ 0.5, ordered strain limits and a bounded work count. Status 1 rejects invalid parameters or oversized steps, 2 rejects exhausted segment budget, 3 rejects an already overlapping release and 4 rejects non-progress, non-finite state or invalid plastic travel. Discard any partial result with nonzero status. Four deliberate negative controls use zero mass, four subdivisions, one allowed segment, and a brittle release into an overlap.

## Reproduce

From this directory on a Metal-capable Mac with the macOS 15 SDK or newer, run the standalone host. The Objective-C++ host allocates shared buffers, requests safe math and waits for command completion. It has no CPU fallback. The Python reference uses only the standard library. Run the final command alone to check the archived capture on other systems.

```sh
sh build.sh
out=../../../../target/metal-material
"$out/axial" layout.h axial.metal < "$out/cases.txt" > "$out/replay.csv"
python3 -B audit.py "$out/replay.csv"
python3 -B test_material.py -v
```

## Coupling boundary

The first coupling test is a changing exclusion on two moving masses. The `same-step` variant increases the combined contact diameter from 0.25 m to 0.80 m so a just-released pair hits within the first 1/960 s. A queued collision at the next grid point would miss this deadline. Keep the pair's center-of-mass velocity fixed and apply equal and opposite impulses. No overlap projection, external force, friction or restitution is needed in these free pairs.

For an assembly, a pair trajectory would cease to be valid as soon as another force acts on either endpoint. Use an island-wide predictor with common event time. Bracket the earliest material event or moving-feature contact over the same prefix, re-solve that prefix including all shared-node forces and recheck the bracket before committing any work. At a cut, rebuild exclusions and sweep newly eligible pairs at the release state. Treat coincident constraints as a coupled block. On an invalid bracket, overlap without a defined correction, or segment-budget failure, roll back the whole island, subdivide or reject. Independent pair updates would spend shared kinetic energy more than once. This trial provides no accuracy or throughput claim for that larger algorithm.
