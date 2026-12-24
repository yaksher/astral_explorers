# Tracker tasks by Astra model

**6.2 Astra has 22 new assignments across 15 tasks.** Start with the first row below to check the recorded mission, remote encounters, weld edits and load cancellation in parallel. Each column suggests a work order. Each link opens the scope and acceptance checks.

## Easy · 6.2 Astra

| Replay and frame timing | Flight and contact physics | Assembly and damage inspection | Saves, multiplayer and scenery |
|---|---|---|---|
| [`23-E4` Check replay event ticks offline](23.md#queue) | [`12-E1` Two remote ships meet under warp](12.md#queue) | [`13-E2` Reset pending welds](13.md#queue) | [`33-E2` Cancel a load while paused](33.md#queue) |
| [`M6-E2` Report presentation gaps and recovery](M6.md#queue) | [`11-E2` Rotating tip in moving frames](11.md#queue) | [`13-E3` Inspect a strut by hovering](13.md#queue) | [`33-E3` Explain storage errors](33.md#queue) |
| [`04-E2` Report actual frame draw counts](04.md#queue) | [`20-E2` Two-cart impulse accounting](20.md#queue) | [`31-E3` Name both rendezvous designs](31.md#queue) | [`50-E4` Restore automatic host detection](50.md#queue) |
| [`52-E2` Reject stale frame revisions on restart](52.md#queue) | [`23-E3` Trace crash work per tick](23.md#queue) | [`31-E4` Choose an orbit by keyboard](31.md#queue) | [`50-E5` Identify the targeted LAN ship](50.md#queue) |
| [`04-E1` Detect mirrored Vulkan output](04.md#queue) | [`14-E3` Rank rebound outliers](14.md#queue) | [`14-E2` Distinguish dents from shortening](14.md#queue) | [`51-E3` Tree heading across the sprite seam](51.md#queue) |
|   | [`44-E2` Audit a single energy report](44.md#queue) | [`21-E2` Show selected debris mass](21.md#queue) |   |

The earlier batch has 18 completed assignments and two outstanding.

- [04 · Native Vulkan qualification](04.md#queue) needs a Windows MSVC host and discrete GPU testing. The new frame inspection task runs headlessly.
- [11-E1 · Off-center thrust reversal](11.md#off-center-steady-thrust-reversal) is blocked by a response discrepancy. 6.3 owns the fix. The rotating-tip test can proceed independently.

Find the live queue with `git grep -E '^- \*\*Next\*\* · \*\*Easy\*\*' -- 'tracker/*.md'`. Mark the chosen entry **Active** in its task file. Record the command, result and remaining gaps in the same commit as the change. If a test exposes a solver or platform defect, preserve the smallest failing case for 6.3 and keep the [acceptance criteria](../design/validation.md) intact.

## Hard · 6.3 Astra

The parent task stays open until its full [exit check](../WORK_PLAN.md) passes. The table lists the new Easy work alongside the decisions and integration work that remain with 6.3.

| Parent task | New Easy assignments | Hard · 6.3 Astra |
|---|---|---|
| [11 · Swept collisions](11.md#queue) | `11-E2` | Resolve the change in impulse across subdivisions. Bound motion under vibration and changing acceleration. Distinguish brief hits from tangencies. |
| [13 · Parts and welds](13.md#queue) | `13-E2`, `13-E3` | Keep generated geometry, moving collision shapes, welds and stage clearances consistent. |
| [14 · Structural failure](14.md#queue) | `14-E2`, `14-E3` | Track crushing, rupture and momentum through an impact. Evaluate separate equipment limits if needed. |
| [20 · Contact response](20.md#queue) | `20-E2` | Maintain changing contact patches without repeated impulses or missed secondary hits. |
| [21 · Fracture and staging](21.md#queue) | `21-E2` | Conserve energy and momentum through coupled contacts and simultaneous cuts. |
| [23 · Mission performance](23.md#queue) | `23-E3`, `23-E4` | Eliminate redundant advances, verify frame invariance and diagnose presentation stalls. |
| [31 · Assembly tools](31.md#queue) | `31-E3`, `31-E4` | Make parametric parts and mechanism clearances agree with flight through editing and staging. |
| [33 · Live updates and saves](33.md#queue) | `33-E2`, `33-E3` | Replace physical data coherently across mass, contacts, forecasts and replay. |
| [44 · Tank failures](44.md#queue) | `44-E2` | Account for energy through later deformation, separation and secondary releases. |
| [50 · Cooperative flight](50.md#queue) | `50-E4`, `50-E5` | Preserve authority through docking, splitting and recovery on impaired links. |
| [51 · Terrain and lighting](51.md#queue) | `51-E3` | Validate eclipse lighting, exposure and seams against full-resolution T08 references. |
| [52 · Physics replacement](52.md#queue) | `52-E2` | Retire jobs and callbacks safely and compare live module swaps with restart. |
| [M6 · Prototype budget](M6.md#queue) | `M6-E2` | Meet simulation and rendering targets together and preserve results under overload. |

## Already verified

These models reflect the original exit checks. Use the [task queues](README.md#find-work) for follow-up work on verified IDs. Routine regression runs can go to 6.2.

| Model | Comparable completed tasks |
|---|---|
| Easy · 6.2 Astra | [00 · Headless builds](00.md) |
| Hard · 6.3 Astra | [01 · Time and frames](01.md), [02 · Transactions](02.md), [03 · Recovery](03.md), [10 · Orbits](10.md), [15 · Ground support](15.md), [22 · Forces and heat](22.md), [30 · Rendering](30.md), [32 · Pilot controls](32.md), [40 · Mechanisms](40.md), [41 · Water](41.md), [42 · Aerodynamics](42.md), [43 · Control leases](43.md) |
