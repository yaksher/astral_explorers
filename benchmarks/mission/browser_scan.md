# Saved-design browser directory scan

Exact upstream baseline `4e660edcfc1531e5226d099940eec57502ec855e` still uses a lowercase String key per name; the independently approved deterministic case-tie variant `8fecb315b4b907772c6a161f12f6e4e214f4cf68` uses a direct ASCII comparator and exact spelling ties. These are separate comparisons. The candidate preserves the latter ordering, including exact original spelling, while changing only `Library::names()` and its sort helper.

`DirEntry.file_name()` already owns its OS string. Convert it into the owned UTF-8 String and truncate the `.craft` suffix only after the same validation and regular-entry check, avoiding another per-name allocation. For fewer than 64 names use the approved direct comparator without a temporary key array. Larger lists use a single cached zero-padded 48-byte ASCII fold key per entry, then compare original spelling only within equal-fold runs. The zero padding preserves lexical order because NUL/control characters and non-ASCII names are excluded by the existing validator. The 64-name threshold is a conservative way to avoid allocating a key array for a small browser, rather than a fitted optimum; both sort paths are exact at 63/64/65 and with maximum-length names. Owned strings can retain six unused suffix bytes per name. No caching across directory reads, no file actions, new filesystem permissions, selection semantics or format changes.

## Reproduce

With the Rust 1.95 toolchain, run:

```sh
python3 tools/test_saved_browser_scan.py --tests-only
python3 tools/test_saved_browser_scan.py --baseline main --cpu 5
python3 tools/test_saved_browser_scan.py --baseline prior --cpu 5
```

Use `--candidate REF` to reproduce the exact isolated patch from a later checkout. The probe extracts the actual source `validate`, `Library::folder`, `Library::names` and sort functions from each exact commit into a tiny standalone release diagnostic. Both implementations scan the same temporary directory containing 32/256/4096 ordinary .craft filenames, an additional 25% unrelated files, a directory, hidden/non-ASCII names and a symlink where supported. Short names use `Design #####`; long names share a long human-readable prefix. All valid names are distinct in folded order so main and prior exact lists agree; the separate source-linked correctness test covers spelling ties. Every case checks full returned name equality, with no craft decoding or simulation. The timer uses thread CPU, seven alternating-order pairs, each with 15 per-operation block samples and three warmups. Allocation/reallocation calls and requested byte sizes are counted in separate untimed scans via a global allocator wrapper; requested bytes are **not** retained capacity, RSS or peak memory. No claim about an overall UI frame, cold disk, or native Mac/Windows latency.

## Final exact source-linked pairs

Linux x86-64, core 5, Rust `-O`, 7 matched pairs. Median of per-pair p50 CPU, time in µs. Signs count the paired blocks where candidate median is lower.

| names | prior type | exact main p50 before→after | improved pairs | approved deterministic comparator p50 before→after | improved pairs |
|---:|---|---:|---:|---:|---:|
| 32 | short | 9.828→9.264 (−5.7%) | 7/7 | 9.855→9.033 (−8.3%) | 7/7 |
| 256 | short | 71.314→65.430 (−8.3%) | 7/7 | 76.021→61.831 (−18.7%) | 7/7 |
| 4096 | short | 1190.147→1091.924 (−8.3%) | 7/7 | 1461.348→1020.060 (−30.2%) | 7/7 |
| 32 | long | 12.153→15.404 (+26.8%) | 1/7 | 15.960→14.730 (−7.7%) | 7/7 |
| 256 | long | 84.610→80.082 (−5.4%) | 7/7 | 163.505→77.642 (−52.5%) | 7/7 |
| 4096 | long | 1426.724→1354.610 (−5.1%) | 6/7 | 3718.845→1349.147 (−63.7%) | 7/7 |

The 32-long-name regression against original main is explicit: ~3.3 µs absolute, and the candidate is faster than the approved deterministic tie comparator. Prior-comparator p95 improved in all medians, 6–7/7 paired signs; original-main p95 is mixed (32-long regression, 32/256/4096 short 4–5/7 improved, 256/4096 long 5–6/7 improved). Raw blocks and tails: [`browser_scan_main.txt`](browser_scan_main.txt), [`browser_scan_prior.txt`](browser_scan_prior.txt).

Allocation/reallocation event counts exactly 159→94, 1170→658, 18454→10262 for 32/256/4096 compared to main, and 126→94, 913→658, 14357→10262 compared to approved direct comparator. Requested bytes decline versus main in all cases, but larger lists increase versus the prior no-key array comparator: 4096 short 424,501→588,341 bytes (+38.6%); 4096 long 805,428→842,292 (+4.6%). The temporary contiguous key array trades bytes for significantly lower repeated prefix-comparison CPU. Small lists use no key array and reduce requested bytes versus both baselines.

An earlier owned-filename-only probe eliminated one allocation per valid filename but was not adopted alone because timing was mixed (256 long names regressed, see [`browser_scan_owned_only.txt`](browser_scan_owned_only.txt)). Fixed keys with separately sorted ties and the small-list direct comparator were adopted after alternative measurements; no speedup attributed to a changed sort order.

Two source-linked tests passed on the exact candidate: both sort paths, 63/64/65 boundary, case-distinct/prefix and 48-byte names against a lowercase+exact reference; an actual 72+name temporary directory listing retains exact filenames and original file bytes and filters invalid entries. Case-insensitive filesystems may refuse separate aliases; pure order test does not depend on that capability. Full Cargo/native application tests were not run in this isolated slice.
