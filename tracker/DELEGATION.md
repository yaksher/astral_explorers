# Tracker tasks by Astra model

**6.2 Astra has 20 Easy assignments.** Two cover the outstanding checks for 04 and 12. The other 18 are independent pieces of the 13 Hard tasks owned by **6.3 Astra**. Each link opens the queue with the scope and acceptance checks.

## Easy · 6.2 Astra

For a first parallel batch, start **20-E1**, **23-E1**, **31-E1** and **50-E1**. They cover collision timing, profiling, assembly and LAN setup in separate files. Keep **51-E1** and **51-E2** sequential since both touch the terrain cache tests.

| Task | Assignment |
|---|---|
| [04 · Desktop host](04.md#queue) | Native Vulkan qualification on Windows and discrete GPU hardware |
| [12 · Intercept search and warp](12.md#queue) | Add controlled ships to the T02 warp tests |

Find available assignments from the repository root with `git grep -E '^- \*\*Next\*\* · \*\*Easy\*\*' -- 'tracker/*.md'`. Mark the chosen entry **Active** in its task file. If a test exposes a solver or platform bug, preserve the failing case for 6.3. Keep the [validation criteria](../design/validation.md) unchanged.

## Hard · 6.3 Astra

The middle column lists the Easy assignments split out for 6.2. Completing one closes that queue entry. The parent keeps its current status until its full [exit check](../WORK_PLAN.md) passes.

| Parent task | Easy · 6.2 Astra | Hard · 6.3 Astra |
|---|---|---|
| [11 · Swept collisions](11.md#queue) | `11-E1` Off-center thrust reversal | Bound motion under vibration and changing acceleration. Distinguish brief hits from tangencies. |
| [13 · Parts and welds](13.md#queue) | `13-E1` Wind tunnel hinge angles | Keep generated geometry, moving collision shapes, welds and stage clearances consistent. |
| [14 · Structural failure](14.md#queue) | `14-E1` Recent joint load peak | Track crushing, rupture and momentum through an impact. Evaluate separate equipment limits if needed. |
| [20 · Contact response](20.md#queue) | `20-E1` Two impacts at step boundaries | Maintain changing contact patches without repeated impulses or missed secondary hits. |
| [21 · Fracture and staging](21.md#queue) | `21-E1` Repeatable compression results | Conserve energy and momentum through coupled contacts and simultaneous cuts. |
| [23 · Mission performance](23.md#queue) | `23-E1` CPU profile validation<br>`23-E2` Vulkan window timing breakdown | Eliminate redundant advances, verify frame invariance and diagnose presentation stalls. |
| [31 · Assembly tools](31.md#queue) | `31-E1` Gear clearance after undo<br>`31-E2` Find a saved design by typing | Make parametric parts and mechanism clearances agree with flight through editing and staging. |
| [33 · Live updates and saves](33.md#queue) | `33-E1` Checkpoint image comparisons | Replace physical data coherently across mass, contacts, forecasts and replay. |
| [44 · Tank failures](44.md#queue) | `44-E1` Release energy differences | Account for energy through later deformation, separation and secondary releases. |
| [50 · Cooperative flight](50.md#queue) | `50-E1` Recent LAN addresses<br>`50-E2` LAN failure messages<br>`50-E3` Loopback agreement report | Preserve authority through docking, splitting and recovery on impaired links. |
| [51 · Terrain and lighting](51.md#queue) | `51-E1` Map convergence after camera cuts<br>`51-E2` Mixed terrain cache size | Validate eclipse lighting, exposure and seams against full-resolution T08 references. |
| [52 · Physics replacement](52.md#queue) | `52-E1` Restart latency summary | Retire jobs and callbacks safely and compare live module swaps with restart. |
| [M6 · Prototype budget](M6.md#queue) | `M6-E1` Validate recorded frame pairs | Meet simulation and rendering targets together and preserve results under overload. |

## Already verified

These models reflect the original exit checks. Use the [task queues](README.md#find-work) for follow-up work on verified IDs. Routine regression runs can go to 6.2.

| Model | Comparable completed tasks |
|---|---|
| Easy · 6.2 Astra | [00 · Headless builds](00.md) |
| Hard · 6.3 Astra | [01 · Time and frames](01.md), [02 · Transactions](02.md), [03 · Recovery](03.md), [10 · Orbits](10.md), [15 · Ground support](15.md), [22 · Forces and heat](22.md), [30 · Rendering](30.md), [32 · Pilot controls](32.md), [40 · Mechanisms](40.md), [41 · Water](41.md), [42 · Aerodynamics](42.md), [43 · Control leases](43.md) |
