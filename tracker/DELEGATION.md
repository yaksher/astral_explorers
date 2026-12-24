# Tracker tasks by Astra model

**Easy** means I would delegate the work to **6.2 Astra** with little expected loss in quality. **Hard** means I would give **6.3 Astra** responsibility for the result. These estimates reflect the remaining gaps, [exit checks](../WORK_PLAN.md) and [validation criteria](../design/validation.md). Check the [task queues](README.md#find-work) before picking up any work.

## Easy · 6.2 Astra

Two unfinished tasks have well-defined checks. If a check fails, save the smallest reproducer and hand the underlying fix to 6.3.

| Task | Assignment |
|---|---|
| [04 · Desktop host](04.md) | Run the [native Vulkan checks](../native/vulkan/README.md#reproduce-on-linux-and-windows) on Windows with MSVC and on discrete GPU hardware. Record the driver, display, capture and replay results. Check resize, focus and minimization on a real display. A cross-build or offscreen run leaves presentation unverified. |
| [12 · Intercept search and warp](12.md) | Extend the [T02 warp tests](../src/warp_fixture.rs) to larger [piloted formations](../src/fleet.rs). Vary the number of controlled ships, since the existing 1,000-body cases use debris. Compare first contact against the reference across warp schedules and check that changing a ship’s path invalidates a cached clearance. |

## Hard · 6.3 Astra

Each row assigns the remaining task to 6.3. The last column gives a smaller assignment that 6.2 can complete independently.

| Task | What 6.3 owns | Easy handoff to 6.2 |
|---|---|---|
| [11 · Swept collisions](11.md) | Distinguish a brief impact from a near miss when vibration or acceleration changes within a tick. | Repeat existing grazing and thin-target tests under translated origins. |
| [13 · Parts and welds](13.md) | Keep generated geometry, moving surfaces, welds and stage clearance consistent through assembly and flight. | Add stock wing and fin variants using [existing profiles](../content/parts.toml) and test catalogue loading. |
| [14 · Structural failure](14.md) | Trace excess rebound through crumpling and contact. The deferred question of separate acceleration limits for equipment also belongs here. | Record whole-wreck velocity before and after impact for matched fuel loads. |
| [20 · Contact response](20.md) | Carry sliding contact across adjacent rings without applying a second kick or suppressing a real second hit. | Reduce the failing slide to a replay with contact times, ring IDs and impulses. |
| [21 · Fracture and staging](21.md) | Preserve loads, energy and momentum through simultaneous contacts and cuts beyond the isolated pair cases. | Compare peak force, impulse and dissipated energy across [compression runs](../examples/compression_perf.rs). |
| [23 · Mission performance](23.md) | Reduce repeated world advances without changing crash outcomes, check frame invariance through flight and diagnose presentation stalls. | Compare [crash traces and timings](../benchmarks/encounters/README.md#measuring-crash-ticks) at releases 69, 98, 105 and 144. Summarize [missed frames](../benchmarks/mission/FRAMES.md#reproduce) by flight phase. |
| [31 · Assembly tools](31.md) | Make adjustable parts and mechanism clearance agree with flight geometry through edits and staging. | Extend the [gear preview tests](../src/editor/legs.rs) for a blocked path, release and undo. |
| [33 · Live updates and saves](33.md) | Replace physical part data without publishing inconsistent mass, contacts, forecasts or replay state. | Replay the [mission branches](../benchmarks/mission/README.md) from a clean checkout and compare restored frames. |
| [44 · Tank failures](44.md) | Reconcile energy across later ticks as damaged parts deform and separate. | Compare [release energy reports](../benchmarks/encounters/README.md#heat-from-tank-failures) and flag the first differing tick. |
| [50 · Cooperative flight](50.md) | Preserve control authority and one event history through docking, splitting and recovery on impaired links. | Run the [loopback check](../examples/lan_loopback.rs) and compare event cursors across peers. |
| [51 · Terrain and lighting](51.md) | Validate eclipse lighting, exposure and patch seams against full-resolution T08 references. | Collect the [existing sky captures](../benchmarks/sky/README.md) and report per-view errors. |
| [52 · Physics replacement](52.md) | Drain jobs and callbacks before retiring old code. Compare swap latency and memory use with a clean restart. | Measure the [checkpoint restart baseline](../benchmarks/restart/README.md) including time to the first correct frame. |
| [M6 · Prototype budget](M6.md) | Meet the combined simulation and rendering budget without changing outcomes or hiding missed deadlines. | Tabulate timings, missed deadlines and recovery times by [workload](../design/validation.md#frame-budget). |

## Already verified

These IDs have no pending assignment of their own. For comparable work, the original exit checks suggest the following split. Either group’s documented regression runs can go to 6.2.

| Model | Comparable completed tasks |
|---|---|
| Easy · 6.2 Astra | [00 · Headless builds](00.md) |
| Hard · 6.3 Astra | [01 · Time and frames](01.md), [02 · Transactions](02.md), [03 · Recovery](03.md), [10 · Orbits](10.md), [15 · Ground support](15.md), [22 · Forces and heat](22.md), [30 · Rendering](30.md), [32 · Pilot controls](32.md), [40 · Mechanisms](40.md), [41 · Water](41.md), [42 · Aerodynamics](42.md), [43 · Control leases](43.md) |
