# Saturn V point networks for the Metal collapse trial

**23-metal-parts · Inputs only.** These are headless local SI fixtures for the v1 solver. They carry no orbital state. Use the same scene for each of the engine's `elastic`, `brittle` and `crush` modes. The elastic control retains finite compliance. It cannot certify true rigid motion.

## Run and regenerate

From the checkout root with Python 3 and the standard library, validate the checked-in scenes. Regeneration is deterministic.

```sh
d=benchmarks/encounters/gpu-collapse/fixtures
python3 -B "$d/generate.py"
python3 -B "$d/measure.py"
python3 -B "$d/test_fixtures.py" -v
```

To verify the installed inventory against Astral at `f3ccbff87c0fa99b9d977775b08d4b92d78c4a61`, run the optional Rust extractor. Use the source revision above and a populated Cargo cache.

```sh
sh "$d/export.sh" | cmp - "$d/saturn.csv"
```

[The extractor](export.rs) uses `Craft::lunar().check()`, installed hardware and `Flight::propellants` at the pad. It checks both independent total mass accessors. [The 21-slot manifest](saturn.csv) includes adjusted tank geometry, the sleeved engine width, permanent fairing ring and distributed shell mass, stage membership and the four individual fin positions. Slot is the instance index. Repeated part names do not identify unique placements. All masses are in kilograms, lengths in metres, impact budgets in joules and moments in kg·m².

## Scene conventions

Each ASCII file starts with `scene 1 floor gravity`, where floor is 0 or 1, its height is zero and gravity is positive downward. Local +Y points up. A `node` row gives dense ID, craft, slot, position xyz, velocity xyz, total mass and contact radius. A `bond` row gives dense ID, endpoint IDs, stiffness in N/m, damping ratio, compressive yield strain, maximum plastic shortening strain and break strain. Rest length is the initial Euclidean distance. All three strains are fractions of the initial length.

The `saturn-{coarse,fine}-{head,offset}-{250,500}.scene` files contain two complete vehicles. Craft 0 stands on the floor and craft 1 is inverted a metre above its nose. Offset shifts craft 1 by +1.1 m in X and turns it by half a sector around Y. The incoming transform is a proper rotation. Both ships have identical point masses and topology. The only velocity change is the incoming craft's downward translation. Floor response, gravity, bond failure and self-contact belong to the engine.

Under constant velocities the pole pair (radii 0.75 m) first touches at 4.000 / 2.000 ms head-on or 5.921 / 2.960 ms offset, for 250 / 500 m/s. These are geometric checks before response. The floor can affect the actual times. The paired scenes use 9.81 m/s² downward gravity. All controls, including the unsupported side shots, use zero gravity.

## Installed mass and spatial model

[Allocation](allocation.csv) stores dry, fuel, oxidizer and local inventory by node for one ship of each resolution. Copy it to the inverted ship with the node ID offset by the number of nodes per ship. Each ship has 186,936.909 kg dry, 692,396.768 kg fuel, 1,845,110.082 kg oxidizer and zero local propellant, totalling **2,724,443.759 kg wet**. The stage increments in pad report order are 12,028.630 kg (slots 0–3), 124,082.269 kg (4–9), 485,431.900 kg (10–13) and 2,102,900.960 kg (14–20).

| Per ship | Coarse | Fine |
|---|---:|---:|
| Sectors per hoop | 4 | 6 |
| Axial stations on S-IVB / S-II / S-IC | 2 / 3 / 5 | 4 / 5 / 8 |
| Nodes / bonds | 127 / 595 | 244 / 1,236 |
| Maximum degree | 14 | 20 |
| Least initial sphere clearance, m | 0.0960 | 0.0760 |
| Linearized bond rank | 375 | 726 |
| Center Y, m | −78.429156 | −78.429135 |
| Ixx = Izz, kg·m² | 1,307,572,942 | 1,307,581,954 |
| Iyy, kg·m² | 34,629,918 | 34,630,029 |

[Full tensors](geometry.csv) use point masses about the center of mass in the original craft frame, with Y zero at the cabin top. Sphere radii serve contact only. There is no separate spin inertia on a node.

- The three main tanks use a thin cylindrical dry wall plus uniform solid-cylinder liquid for inertia. For radius R, height H, dry mass D, liquid L and n layers, the hoop radius is 0.76R. Distribute (D + L/2)/0.76² kg between the hoops, including all D. Put the remaining liquid on axial hubs. Pitch H/√(n²−1) gives axial variance H²/12. Both levels reproduce Iyy = (D + L/2)R² and Ixx = Izz = Iyy/2 + (D + L)H²/12 for each tank. Liquid is locked to the nodes, with no flow or slosh.
- Smaller axial parts each use one hoop at the mean of their face radii divided by √2, so their axial thickness is lost in the mass model. The fairing retains the stock 90 kg base at slot 6. Its separate 1,533.468 kg shell follows the fitted shoulder, 9.75 m barrel and 4.25 m taper. Conical strip areas weight the rings at 85% of the local radius and the last polar node. Inertia outside the main tanks is approximate.
- Hoops alternate half-sector phases on each tank. Spokes, axial links, diagonal braces and links to neighboring hubs resist distortion. Each pair of adjacent slots 0–16 has a seam with three links per sector. Fins 17–20 are individual 231 kg points at installed centers, each attached to four nodes on two successive S-IC rings. These links encode the stack and branch load paths. A contact sphere radius is capped at 42% of its nearest neighbor distance. No two spheres start overlapped, even across a live bond.
- The separated control removes all slot 13–14 links. It raises the upper group by 1 m and gives it +2 m/s along Y. The lower group starts stationary. This prescribes a free two-component initial state without modeling separation work.

### Strength assumptions

For every part, divide the installed impact rating by its number of incident bond ends. Add the two end shares to obtain a provisional work W for each link. For reduced mass μ, initial length l and break strain e, choose ω = √(2W/μ)/(el), limited to 500–950 s⁻¹, then K = μω². Damping ratio is 0.25. Yield begins at 2% compression. Within a slot e = 16% and allowable shortening is installed crush depth / height clamped to 10–45%, with 30% for unspecified depth. Between slots e is 7% times the larger mount multiplier (up to 9.45%) and available shortening is 10%.

These are trial constitutive choices. In particular the frequency minimum affects **587 of 595** coarse links and **1,224 of 1,236** fine links per ship. Actual fracture work can differ substantially from the installed rating. Crushing, brittle release and intact elastic response share the same initial geometry, mass and stiffness. Use refinement to expose sensitivity. Neither resolution establishes material calibration, bending accuracy or convergence.

### Reproducing the initial dispatches

The first engine smoke inputs had only radial spokes to each hub and a straight axial chain. This left one infinitesimal axial sliding motion per tank. Cross-station braces now remove all three. Elimination on the gradients of half squared rest lengths gives ranks 372 → 375 and 723 → 726 at a 10⁻⁸ m pivot threshold, leaving six rigid motions per connected ship. The regression checks identical nodes and original bond prefixes. The original coarse head-on 500 and fine offset 250 scene SHA-256 prefixes were `93af8a81` and `8fb6b682`. The current prefixes are `b9a4e2e3` and `d168462d`. To reproduce the initial files separately, run from the checkout root with the same `d` as above.

```sh
python3 -B "$d/generate.py" --legacy-dir target/legacy-metal-parts
```

## Surface gaps and orientation

Each row in [the clearance audit](gaps.csv) samples 96 axial midpoints and 72 horizontal diameters spaced 2.5° apart. For a line at y along (cos θ, 0, sin θ), its pass radius is the minimum over **all** original ship spheres of hypot(y − yᵢ, xᵢ sin θ − zᵢ cos θ) − rᵢ. A smaller projectile traverses the entire line without contact. The two counts below are misses out of 6,912 for projectile **radii** of 0.25 m and 0.75 m. The final column measures the greatest distance from either nominal surface endpoint to the nearest sphere surface over 13,824 points. The sampled maxima are lower bounds on worst gaps. This survey omits skew trajectories and deformation.

| Level | Section | Misses 0.25 / 0.75 m | Max pass radius, m | Max surface gap, m |
|---|---|---:|---:|---:|
| Coarse | Fairing | 3,306 / 860 | 1.208 | 1.850 |
| Coarse | S-IVB | 4,608 / 3,744 | 3.344 | 3.997 |
| Coarse | S-II | 3,456 / 2,268 | 2.078 | 3.462 |
| Coarse | S-IC | 3,446 / 2,428 | 2.076 | 3.403 |
| Fine | Fairing | 1,590 / 15 | 0.830 | 1.100 |
| Fine | S-IVB | 2,304 / 432 | 0.902 | 1.621 |
| Fine | S-II | 864 / 0 | 0.558 | 1.963 |
| Fine | S-IC | 1,152 / 0 | 0.610 | 2.027 |

The two `saturn-*-probe.scene` files launch a 5 kg sphere of radius 0.25 m in −X at 500 m/s from (8, −85.61264, 0), 2.25 m above the S-IC center. On the coarse ship the closest approach still leaves **0.39467936 m** of clearance at hub 91. On the fine ship, the first sphere hit is **core node 168 at 12.290551 ms**, well after a continuous cylinder of radius 5.0292 m would be struck at 5.4416 ms. These are initial straight-line sweeps. Even exact continuous detection between spheres leaves a hole at the skin.

For a separate panel experiment the [coarse shot](generated/saturn-coarse-probe.scene) is node 127. Use the following outward winding for the facing triangle. Each listed bond goes from that row to the next, wrapping to the start. The opposite face is (89, 83, 84) on edges (380, 376, 384).

| ID | X, m | Y, m | Z, m | Bond |
|---|---:|---:|---:|---:|
| 87 | 3.822192 | −87.86264 | 0 | 387 |
| 85 | 2.7026978822 | −80.4194081785 | −2.7026978822 | 371 |
| 82 | 2.7026978822 | −80.4194081785 | +2.7026978822 | 373 |

The bead centers lie at radius 3.822192 m with sphere radius 1.207008 m. The triangle normal is approximately (0.988877624, 0.148731453, 0). At the shot's Y and Z the triangle crosses X = 3.483782311 m. The sphere first touches that flat triangle at 8.526812 ms, or 6.085644 ms if the triangle is offset outward by 1.207008 m along its normal. This offset is a modeling choice. The v1 scene has no continuous triangles or specified sheet thickness.

## Small controls

All names below refer to files in [generated](generated/) with extension `.scene`. Expectations are analytical references or intended observations. The fixture tests do not advance the solver.

| Files | Check |
|---|---|
| `pair`, `drop` | A 1 kg bead meets a 3 kg bead after 3 ms. Perfectly inelastic capture would give 62.5 m/s and 187.5 N·s. The separate 1 kg drop reaches the floor after 4 ms. |
| `bar`, `bar-crush`, `bar-snap` | A free undamped metre-long bond with μ = 0.75 kg and K = 750,000 N/m has ω = 1,000 s⁻¹. Unconstrained elastic first excursions of 4 mm compression, 80 mm compression and 200 mm extension isolate intact, yield and break thresholds. |
| `ring`, `ring-braced` | Identical 12 nodes approach the floor at 80 m/s, reaching it at 0.625 ms. The open prism has 24 independent constraints. Crossed side diagonals and cap links raise rank to 30 with 36 links. Check shortening, folding and fracture separately. |
| `open-return`, `release-return` | The lower bead drops faster. In the bonded case a 0.1 m extension occurs after π/6,000 s, before the floor. In a breaking mode, check the break, floor impulse and subsequent bead contact in that order. Suppress collisions only while the bond is active. An absent post-break contact warrants checking exclusions against the unbonded control. |
| `panel-node`, `panel-gap` | A 0.2 m projectile hits a 0.3 m bead in 3 ms. Aiming through the centroid of the unit equilateral triangle instead leaves 1/√3 − 0.5 = 0.07735 m of clearance. No membrane is implied by three edges. |
