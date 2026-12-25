# Astral Explorers

## Understand the plan

1. Start with [README.md](README.md) for the playable mission, build instructions, engineering conventions and longer-term goals.
2. Read [ARCHITECTURE.md](ARCHITECTURE.md) for design decisions and subsystem boundaries. Its opening paragraphs distinguish the current MVP from the expanded prototype.
3. Consult [simulation rules](design/simulation.md) and [positions and precision](design/coordinates.md) when changing physics, trajectories or reference frames.

## Find remaining work

Use [WORK_PLAN.md](WORK_PLAN.md) for priorities, milestone order, task IDs, dependencies and exit checks. Read **Current priority** first. The MVP covers a single craft from assembly through landing on Lune. The M0–M6 backlog also includes later work such as intercraft physics and multiplayer.

Use the [task index](tracker/README.md) to find the relevant files, such as [task 32](tracker/32.md) for pilot controls, trajectory planning and warp. Read each task’s queue, evidence and gaps alongside the code, its work-plan exit check and the [validation criteria](design/validation.md).

- Mark the slice **Active** in the lead task’s queue before starting. Add a `## Queue` section when needed. Use the [queue search](tracker/README.md#find-work) to see work across tasks.
- Keep status, queue entries and verification in the affected `tracker/<ID>.md` files. Leave the shared index unchanged for routine updates.
- In the same commit as the feature or fix, record a reproducible check, the observed result and remaining gaps. For shared work, write the result once and link to it from the other affected tasks. Close completed queue entries and mark a task **Verified** only when its whole exit check passes.

[research/tasks.md](research/tasks.md) records the original literature review assignments. For the findings behind a decision, use the [physics synthesis](research/P-INDEX.md) or [language synthesis](research/L-INDEX.md).

## Keep commits atomic

Commit changes regularly as you work.

Each commit must cover one feature or fix and make sense on its own. Keep it as small as possible while including the code, tests and documentation needed for that change. Keep unrelated cleanup and other features in separate commits. Review the staged diff before committing.

## Backwards compatability
At the moment, the project is in not just a pre-1.0 state but a pre-version state. Correspondingly, backwards compatbility for things like save files is considered a complete non-issue and no effort should be made to support them.

For forward compatibility, save files should be versioned (for now, with a sequentially increasing number every time the format is changed, once we have a game version, with the corresponding version number as well). When we do support backward compatibility, it should be done via migration helpers which upgrade old saves to new formats, rather than continued support in the main body of the code.
