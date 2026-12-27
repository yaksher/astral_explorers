# Conductor tickets and verification logs

[Work plan](../WORK_PLAN.md) · [Validation criteria](../design/validation.md) · [Playable build](../README.md)

[Conductor](../.conductor/tasks/) holds the live backlog. Each ticket describes one piece of work. The [task files](#tasks) record how much of each work-plan exit check has passed. A verified task can have new tickets.

## Find work

Read **Current priority** in the [work plan](../WORK_PLAN.md). In Conductor, open **Tickets** (⌘3) and search by ID, milestone or task label. For example, `task-32` finds shared work such as [23-wakes](../.conductor/tasks/23-wakes.json) even though the lead task is 23. Check the evidence and gaps in the affected logs before starting.

In a Conductor session, use `project_tasks` with `list`, `ready` or `show`, or run `"$CONDUCTOR_CTL" tasks --ready`. A ticket is ready when its status is `todo` and every dependency is `done`. A parent groups related work and has no effect on readiness.

Without Conductor, run this from the repository root to see unfinished tickets and their unmet dependencies.

```sh
python3 - <<'PY'
import json
from pathlib import Path

tickets = {p.stem: json.loads(p.read_text(encoding="utf-8"))
           for p in Path(".conductor/tasks").glob("*.json")}
for key, t in sorted(tickets.items()):
    state = t["status"]
    if state in ("done", "cancelled"):
        continue
    waiting = [d for d in t["dependencies"] if tickets[d]["status"] != "done"]
    if state == "todo":
        state = "waiting for " + ", ".join(waiting) if waiting else "ready"
    print(key, state, t["title"], sep=" | ")
PY
```

Keep [task 23](23.md) running and benchmark hot loops throughout. Favor contiguous batches that can use SIMD. Online play and Vulkan remain outside the initial mission.

## Ticket format

Conductor stores one UTF-8 JSON object in `.conductor/tasks/<id>.json` on the primary checkout. Workers in linked worktrees share that store. The app validates the graph, maintains timestamps and commits ticket changes automatically.

In Conductor, use `project_tasks` with action `save` and an `edits` array. Put related changes in one save. The tool takes `parent` for the on-disk `parentID` field. Use `project_dispatch` for assignments.

| Field | Convention |
|---|---|
| `id` | A stable string matching the filename stem, unique even when case is ignored. Start with an ASCII letter or digit. Use up to 80 letters, digits, hyphens or underscores. Preserve existing slice IDs such as [51-T33b](../.conductor/tasks/51-T33b.json). |
| `title`, `details` | Give the ticket a short, single-line title. In the details string include the scope, acceptance checks and repository-relative paths to evidence and specifications. |
| `status` | One of `todo`, `inProgress`, `blocked`, `review`, `done`, `cancelled`. |
| `labels` | Array of unique strings. Include the lead milestone (`M0`–`M6`) and a `task-<ID>` label for each affected work-plan task. Use workstream labels such as `W3` and validation IDs such as `T02` when applicable. |
| `dependencies` | Array of distinct ticket IDs, or `[]`. Each must be `done` before work starts. Already verified prerequisites without tickets stay in the work plan. |
| `parentID` | Optional ticket ID for grouping. All parent and dependency references must exist and together form an acyclic graph. |
| `assignee` | Optional Conductor thread ID. Omit when unassigned. |
| `createdAt`, `updatedAt` | UTC ISO 8601 timestamps with milliseconds, for example `2026-12-27T06:42:19.575Z`. |

For an offline edit, reload the latest file first, preserve `id` and `createdAt`, advance `updatedAt` and commit the JSON. For a new file set both timestamps to the creation time. Compare [a ticket with prerequisites](../.conductor/tasks/20.json) and [a child ticket](../.conductor/tasks/51-T33b.json).

## Tasks

### [M0 · Establish a reproducible headless build](../WORK_PLAN.md#m0--establish-a-reproducible-headless-build)

- [00 · Headless builds and the mission runner](00.md)
- [01 · Time, frames and command identity](01.md)
- [02 · World transactions and replay](02.md)
- [03 · Checkpoint restart and recovery](03.md)
- [04 · Desktop host and Metal rendering](04.md)

### [M1 · Prove the two physics foundations](../WORK_PLAN.md#m1--prove-the-two-physics-foundations)

- [10 · Orbital propagation and moving frames](10.md)
- [11 · Swept collisions and fast motion](11.md)
- [12 · Intercept search and warp limits](12.md)
- [13 · Parts, sockets and welds](13.md)
- [14 · Structural loads and failure](14.md)
- [15 · Rotating terrain and ground support](15.md)

### [M2 · Integrate contact, strain and flight](../WORK_PLAN.md#m2--integrate-contact-strain-and-flight)

- [20 · Contact and collision response](20.md)
- [21 · Fracture, staging and fragments](21.md)
- [22 · Forces, fuel and heat](22.md)
- [23 · Mission replay and performance](23.md)

### [M3 · Extend the playable mission to encounters](../WORK_PLAN.md#m3--extend-the-playable-mission-to-encounters)

- [30 · Flight rendering and instruments](30.md)
- [31 · Vehicle assembly and staging tools](31.md)
- [32 · Pilot controls, trajectories and warp](32.md)
- [33 · Live updates, saves and mission recordings](33.md)

### [M4 · Expand the playable physics](../WORK_PLAN.md#m4--expand-the-playable-physics)

- [40 · Joints, wheels and rovers](40.md)
- [41 · Water and shoreline contact](41.md)
- [42 · Aerodynamics and heating](42.md)
- [43 · Pilot programs and control leases](43.md)
- [44 · Tank failures and damage](44.md)

### [M5 · Prove cooperative play and visual quality](../WORK_PLAN.md#m5--prove-cooperative-play-and-visual-quality)

- [50 · Cooperative flight](50.md)
- [51 · Terrain, atmosphere and lighting](51.md)
- [52 · Physics module replacement](52.md)

### [M6 · Meet the full-prototype budget](../WORK_PLAN.md#m6--meet-the-full-prototype-budget)

- [M6 · Full prototype performance budget](M6.md)

## Record progress

1. Reuse an existing ticket or create one `todo` ticket for the slice. When ready, move it to `inProgress` before starting. If work stops, set `blocked` and describe what would unblock it. Add `deferred` for deliberately postponed work. Remove that label when resuming.
2. In the same commit as the feature or fix, add a descriptive heading and ticket ID to the lead task’s verification log. Record the command or procedure, observed result and remaining gaps. Link shared results from the other affected files. Open follow-up tickets for actionable gaps.
3. Send finished work to `review` and mark it `done` after acceptance. Keep the file so links and dependencies resolve. Use `cancelled` for abandoned work and revisit its dependents. Only `done` releases them.

Keep the work-plan status in `tracker/<ID>.md`. Use **Open** until there is verified progress, **Partial** for a working subset and **Verified** only when the entire exit check passes and the evidence is linked. Run `git grep '^\*\*Status\*\*' -- 'tracker/*.md'` to see these assessments.

The **Completed slices** sections and [delegation history](DELEGATION.md) preserve earlier work. Links above them identify tickets from the migration. Search Conductor for current work. Update the shared index only when the task list or workflow changes.
