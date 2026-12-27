# Astra delegation history

Use [Conductor](README.md#find-work) for current assignments and [ticket status](README.md#ticket-format). The tables preserve the original model split. If a check uncovers a defect, save the smallest failing case, keep the [acceptance criteria](../design/validation.md) intact and link the follow-up ticket to the evidence.

## Easy · 6.2 Astra

The task logs record all 22 assignments in this batch as completed.

| Replay and frame timing | Flight and contact physics | Assembly and damage inspection | Saves, multiplayer and scenery |
|---|---|---|---|
| [`23-E4` Check replay event ticks offline](23.md#completed-slices) | [`12-E1` Two remote ships meet under warp](12.md#completed-slices) | [`13-E2` Reset pending welds](13.md#completed-slices) | [`33-E2` Cancel a load while paused](33.md#completed-slices) |
| [`M6-E2` Report presentation gaps and recovery](M6.md#completed-slices) | [`11-E2` Rotating tip in moving frames](11.md#completed-slices) | [`13-E3` Inspect a strut by hovering](13.md#completed-slices) | [`33-E3` Explain storage errors](33.md#completed-slices) |
| [`04-E2` Report actual frame draw counts](04.md#completed-slices) | [`20-E2` Two-cart impulse accounting](20.md#completed-slices) | [`31-E3` Name both rendezvous designs](31.md#completed-slices) | [`50-E4` Restore automatic host detection](50.md#completed-slices) |
| [`52-E2` Reject stale frame revisions on restart](52.md#completed-slices) | [`23-E3` Trace crash work per tick](23.md#completed-slices) | [`31-E4` Choose an orbit by keyboard](31.md#completed-slices) | [`50-E5` Identify the targeted LAN ship](50.md#completed-slices) |
| [`04-E1` Detect mirrored Vulkan output](04.md#completed-slices) | [`14-E3` Rank rebound outliers](14.md#completed-slices) | [`14-E2` Distinguish dents from shortening](14.md#completed-slices) | [`51-E3` Tree heading across the sprite seam](51.md#completed-slices) |
|   | [`44-E2` Audit a single energy report](44.md#completed-slices) | [`21-E2` Show selected debris mass](21.md#completed-slices) |   |

Of the two earlier follow-ups, [native Vulkan qualification](../.conductor/tasks/04.json) needs a Windows MSVC host and discrete GPU testing. The [off-center thrust reversal](11.md#off-center-steady-thrust-reversal) regression now runs with the powered sweep correction.

## Hard · 6.3 Astra

The links below connect the original integration work to its Conductor tickets. Check the [work plan](../WORK_PLAN.md) for the full exit criteria.

| Conductor ticket | Completed assignments | Hard · 6.3 Astra |
|---|---|---|
| [11 · Swept collisions](../.conductor/tasks/11.json) | `11-E2` | Bound motion under vibration and changing acceleration. Distinguish brief hits from tangencies. |
| [13 · Parts and welds](../.conductor/tasks/13.json) | `13-E2`, `13-E3` | Keep generated geometry, moving collision shapes, welds and stage clearances consistent. |
| [14 · Structural failure](../.conductor/tasks/14.json) | `14-E2`, `14-E3` | Track crushing, rupture and momentum through an impact. Evaluate separate equipment limits if needed. |
| [20 · Contact response](../.conductor/tasks/20.json) | `20-E2` | Maintain changing contact patches without repeated impulses or missed secondary hits. |
| [21 · Fracture and staging](../.conductor/tasks/21.json) | `21-E2` | Conserve energy and momentum through coupled contacts and simultaneous cuts. |
| [23 · Mission performance](../.conductor/tasks/23.json) | `23-E3`, `23-E4` | Eliminate redundant advances, verify frame invariance and diagnose presentation stalls. |
| [31 · Assembly tools](../.conductor/tasks/31.json) | `31-E3`, `31-E4` | Make parametric parts and mechanism clearances agree with flight through editing and staging. |
| [33 · Live updates and saves](../.conductor/tasks/33.json) | `33-E2`, `33-E3` | Replace physical data coherently across mass, contacts, forecasts and replay. |
| [44 · Tank failures](../.conductor/tasks/44.json) | `44-E2` | Account for energy through later deformation, separation and secondary releases. |
| [50 · Cooperative flight](../.conductor/tasks/50.json) | `50-E4`, `50-E5` | Preserve authority through docking, splitting and recovery on impaired links. |
| [51 · Terrain and lighting](../.conductor/tasks/51.json) | `51-E3` | Validate eclipse lighting, exposure and seams against full-resolution T08 references. |
| [52 · Physics replacement](../.conductor/tasks/52.json) | `52-E2` | Retire jobs and callbacks safely and compare live module swaps with restart. |
| [M6 · Prototype budget](../.conductor/tasks/M6.json) | `M6-E2` | Meet simulation and rendering targets together and preserve results under overload. |

## Original exit checks

The model assignments below reflect the original scope. See the [task logs](README.md#tasks) for current verification, including the expanded [ground support checks](../.conductor/tasks/15.json).

| Model | Comparable tasks |
|---|---|
| Easy · 6.2 Astra | [00 · Headless builds](00.md) |
| Hard · 6.3 Astra | [01 · Time and frames](01.md), [02 · Transactions](02.md), [03 · Recovery](03.md), [10 · Orbits](10.md), [15 · Ground support](15.md), [22 · Forces and heat](22.md), [30 · Rendering](30.md), [32 · Pilot controls](32.md), [40 · Mechanisms](40.md), [41 · Water](41.md), [42 · Aerodynamics](42.md), [43 · Control leases](43.md) |
