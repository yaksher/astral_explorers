# Astral Explorers

## Understand the plan

1. Start with [README.md](README.md) for the playable mission, build instructions, engineering conventions and longer-term goals.
2. Read [ARCHITECTURE.md](ARCHITECTURE.md) for design decisions and subsystem boundaries. Its opening paragraphs distinguish the current MVP from the expanded prototype.
3. Consult [simulation rules](design/simulation.md) and [positions and precision](design/coordinates.md) when changing physics, trajectories or reference frames.

## Find remaining work

Read **Current priority** in [WORK_PLAN.md](WORK_PLAN.md) first. It defines the M0–M6 milestones, work-plan IDs, dependencies and exit checks. Keep the single-craft lunar mission playable while expanding the prototype.

[Conductor tickets](.conductor/tasks/) are the source of truth for outstanding work. [Find a ready ticket](tracker/README.md#find-work), then read the affected [task logs](tracker/README.md#tasks), code, work-plan exit check and [validation criteria](design/validation.md).

- Create or update one [ticket](tracker/README.md#ticket-format) per slice in `.conductor/tasks/<id>.json`. Use the milestone and `task-<ID>` labels, include every affected task, and state the scope, acceptance checks and evidence paths in `details`. Use `parentID` for grouping and `dependencies` for prerequisites.
- In Conductor use `project_tasks` to find ready tickets and save edits. It commits them separately on the primary checkout. When every dependency is `done`, move the ticket from `todo` to `inProgress` before starting. Record blockers with `blocked`, submit finished work for `review` and mark it `done` once accepted. Keep closed tickets for their IDs and links.
- In the feature or fix commit, [record verification](tracker/README.md#record-progress) in `tracker/<ID>.md` with the ticket ID, reproducible check, observed result and remaining gaps. Write shared evidence once and link to it from the other affected logs. Mark a work-plan task **Verified** only when its whole exit check passes. Put new work in Conductor and leave the shared index unchanged for routine updates.

[research/tasks.md](research/tasks.md) records the original literature review assignments. For the findings behind a decision, use the [physics synthesis](research/P-INDEX.md) or [language synthesis](research/L-INDEX.md).

## Share Cargo build artifacts

All agents use the primary checkout’s `target` directory. Conductor worktrees on the project Mac inherit that setting. In each build shell, run this from a linked worktree or the primary checkout before entering any temporary source copy.

```sh
common_dir="$(git rev-parse --path-format=absolute --git-common-dir)" || exit 1
unset CARGO_BUILD_TARGET_DIR CARGO_BUILD_BUILD_DIR
export CARGO_TARGET_DIR="$(dirname "$common_dir")/target"
```

Read compiled binaries from `$CARGO_TARGET_DIR`. Check scripts for overrides that would start a separate cache. Coordinate builds that replace the same executable and copy any pinned binary before another build can overwrite it. Give apps, reports and captures their own task paths. Never run `cargo clean` or delete the shared directory as worktree cleanup.

## Keep temporary files small

Use the project’s worktree directory for new checkouts. For small jobs, start with `git worktree add --no-checkout` and set sparse paths before checkout. Keep large builds, source copies, captures and benchmark data out of `/tmp` and `/private/tmp`. Use the shared Cargo target above. Save required outputs and evidence in a durable, task-specific location outside the build cache.

Scope disposable scratch to one job and clean it up on success or failure. Before handoff, check for active users, preserve unfinished work and evidence, remove your own unused intermediates and report the location and size of anything retained. Never sweep a whole temporary directory or a worktree’s `target` directory.

## Keep commits atomic

Commit changes regularly as you work.

Each commit must cover one feature or fix and make sense on its own. Keep it as small as possible while including the code, tests and documentation needed for that change. Keep unrelated cleanup and other features in separate commits. Review the staged diff before committing.

## Backwards compatability
At the moment, the project is in not just a pre-1.0 state but a pre-version state. Correspondingly, backwards compatbility for things like save files is considered a complete non-issue and no effort should be made to support them.

For forward compatibility, save files should be versioned (for now, with a sequentially increasing number every time the format is changed, once we have a game version, with the corresponding version number as well). When we do support backward compatibility, it should be done via migration helpers which upgrade old saves to new formats, rather than continued support in the main body of the code.
