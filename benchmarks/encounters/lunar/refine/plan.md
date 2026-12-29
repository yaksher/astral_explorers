# 20-lunar-refine · Frozen experimental plan

Set before the first detector execution, on `46429f2d`. Offline only.
The detector receives shapes, a bounded rigid incoming motion, a terrain
reader, bounds and a budget. No case identifiers, reference angles, crossing
times, patch answers, sparse answers or responses enter its search.

* Count individual field evaluations, including revisits unless cached by
  material identity and epoch. Per approach budgets are **20**, **320**,
  **5,120** and **81,920**. The first allows four five-read patch evaluations.
  The final tier is a diagnostic ceiling. Keep the same tiers on flat and
  shifted cases. Use an explicit tiny budget and unsupported-input tests too.
* Use a 12 ms horizon, the previously bounded duration of the unforced
  coast. Use one common search goal of **40 µs** with a 1 µm arithmetic
  allowance in each signed bound. A diagnostic bracket does not meet T02
  unless time width ≤1 µs and local separation ≤1 mm independently.
  Preserve the old patch limit of 0.18 mm as a separate comparison.
* Start from all solids, including filled caps and sides. Use sound
  lower bounds on space-time cells. Only split possible earliest cells.
  Require a negative upper witness and a globally excluded prefix for a
  bracket. A positive certificate through the horizon is required for clear.
  A tie, tangent, initial overlap or exhausted budget without a decision
  stays unresolved. Never translate the craft or apply support.
* Test both exact frozen launches, a half-cell material phase, and opposite
  ±0.1 mrad rigid tilts around the initial right axis about the COM. Compare
  with the independent full-solid references and both sparse layouts at
  both phases. Add level supported, near-level clear, separating and
  grazing controls, including exact contact. Use deterministic repeated
  and permuted input checks. Fast, edited and unbounded inputs are outside
  scope and require explicit fallback.
* Report costs, active features, time frontier, unresolved widths, memory
  and control failures. No wall time, response design, fixtures, production
  changes, deployment or compiler work. If modest budgets cannot prune
  enough, preserve the negative result and stop.
