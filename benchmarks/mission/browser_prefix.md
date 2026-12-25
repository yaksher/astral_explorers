# Saved-design live prefix lookup

Exact baseline `4e660edcfc1531e5226d099940eec57502ec855e`, independently of the prior directory scan/sort work. `Editor::browse` calls `Library::names` only when opening/reopening the browser, including after a successful rename. There is no per-frame file-list refresh to remove. The candidate keeps that fresh snapshot behavior and its exact title selection, moving list initialization into `List::new` without changing its operations.

The existing browser searches a sorted, printable-ASCII filename list linearly on each changed text prefix. For fewer than 64 names, retain the linear search; for larger lists keep the fast first-row check, then fold the prefix into a bounded stack buffer and use `partition_point` to find the first name not less than that prefix in case-fold order. A matching candidate is then checked by the existing `matches` predicate. This returns the exact same first matching row, including case-fold ties in either current ordering; no new directory cache, persistent index, extra heap allocation or changes to list sorting/refresh, key interpretation, load or rename behavior. Selection, scroll reveal and error reset remain in the original `type_prefix` path. No flight, physics, control or stored design data is read or changed.

## Source-linked neutral benchmark

With Rust 1.95:

```sh
python3 tools/test_saved_browser_prefix.py --tests-only
python3 tools/test_saved_browser_prefix.py --cpu 5
```

The script extracts exact actual `List`, `type_prefix`, `Scroll` (first/show-row), `List::new` where available, and read-only `Library::names` methods and builds a tiny independent Rust executable. The benchmark uses the original and candidate source in one release `-O` process, matching exact edit results. It times thread CPU for a full `type_prefix` call plus identical diagnostic state reset and resulting scroll/selection observation, not actual GUI draw or directory scan. Names are pre-sorted synthetic ASCII short names (`Design ######`) or long common-prefix names (`Astral Workshop Orbital Archive slot ######`). Queries are exact existing names in the first, middle and last rows, and a missing prefix, converted to uppercase. Five alternating pairs per case, 21 block samples per implementation, ten warmups; each block repeats the same edit 2,000 times for smaller lists, 200 for 4096, and 20 for 32768. Linux x86-64 CPU5 pinned. Raw [`browser_prefix_pairs.txt`](browser_prefix_pairs.txt): columns pair, before p50 ns, before p95 ns, after p50 ns, after p95 ns. These are synthetic list-size scaling diagnostics, not claims about typical directory sizes or whole UI speed.

Medians of per-pair p50 (µs):

| Names | filename style | first | middle | last | absent |
|---:|---|---:|---:|---:|---:|
| 32 | short | 0.048→0.049 | 0.285→0.286 | 0.530→0.528 | 0.085→0.077 |
| 32 | long | 0.059→0.053 | 0.121→0.114 | 0.186→0.178 | 0.181→0.178 |
| 256 | short | 0.048→0.047 | 1.770→0.157 | 3.533→0.155 | 0.602→0.034 |
| 256 | long | 0.059→0.051 | 0.628→0.346 | 1.161→0.350 | 1.145→0.305 |
| 4096 | short | 0.049→0.048 | 26.611→0.197 | 52.201→0.199 | 9.366→0.041 |
| 4096 | long | 0.054→0.051 | 8.708→0.480 | 17.531→0.486 | 17.980→0.434 |
| 32768 | short | 0.058→0.054 | 195.587→0.237 | 392.703→0.245 | 75.342→0.058 |
| 32768 | long | 0.058→0.057 | 75.284→0.608 | 149.939→0.594 | 141.244→0.533 |

Every middle, late and absent pair at 256+ entries improved (90/90 matched medians). At 4096, late short-name lookup is 262× faster and late long-name lookup 36× faster; 32768 stress case 1603×/252×. First-row and small-list medians are at nanosecond noise scale. Small/early p95 is mixed; large late/miss tails are substantially lower (e.g. 4096 short late 62.797→0.209 µs; 4096 long late 19.074→0.717 µs). No whole UI or filesystem latency claim.

## Correctness

Source-linked tests passed all three cases using exact production methods: first match vs linear across 0/1/63/64/65/256/4096 names, case variants and many prefix lengths; unchanged selection/scroll/error and editing semantics (no-match/backspace/stop bytes/maximum length); actual temporary-file reopen after an external rename (new listing observed, file bytes unchanged, old open snapshot remains old as previously specified). The new tests also live in the ordinary desktop test module for root integration via `cargo test --frozen --bin astral-explorers prefix_tests`. No full Cargo or native platform run on this isolated patch. No persistent directory data or stale-resource cache is introduced.
