# Full-view neutral fixture correction

The original test-only native empty-sky fixture set `Scene[0..2]` but omitted
the `Canvas::scene` chart rectangle at words 3–6. The native terrain still
rendered and sampled the selected fields, but `scenery()` clipped the entire
star/ring background except a nominal 1×1 rectangle. Therefore the original
nine-pair terrain/field/cache/resize comparisons were real, but the prior
software wall timing and screenshots were **not full-background tests**.
Do not cite those timings as full-viewport performance results.

Correct the source fixture to use `[2,0,0,1440,900]` as Scene words 2–6,
exactly a full neutral viewport. For the corrective run, all six original
frozen geometry packets were retained; `correct_packet_clip.py` patches only
the rectangle words in a separate copy of the original binary and verifies
both complete SHA-256 values. No game, physical trajectory or authority
calculation. Corrected packet SHA-256
`691822ab3befc569d5839172227f62e37dcbafd641c37a0ecbc83642e3f1f251`.
The native test driver also releases the current host's added UI residency
ranges during teardown, matching the ordinary cleanup (no UI draws in fixtures).

Rebuild the source-linked native host test against exact latest
`7fc60da58b79fd9738d5936f333e719ac1de7570`. Reuse the previously generated
production neutral shaders; `sky`, `scenery`, `terrain`, `clouds`, `trees`,
`atmosphere` and translator sources are unchanged; the only difference in
`pipeline.metal` is unrelated to `bgFragment` or any scene draw exercised
here. No vehicle/effect draws. Same pinned sole Mesa25.0.7 llvmpipe CPU Vulkan
and validation layer, SDL offscreen, CPU4. Run `native-probe
--sole-qualified-llvmpipe quality` at 1× and 4× with the corrected packets.
All 9 complete full-view frame pairs at **each** sample count matched
byte-for-byte, including Earth/Moon cache retention, Mercury, resize while
empty, Saturn and ambiguous/forced fallback. Uncertified and injected optional
allocation failure tests still passed. Four saved PNG pairs exact. Visual
review confirms an actual visible star field behind the Moon, and wide Saturn
ring arcs with the planetary shadow in the resized frame (the original
screenshots lacked the background). No validation errors reported. Exact
[1× log](full-view-quality-1.log), [4× log](full-view-quality-4.log),
[corrected packet and PNG hashes](full-view-sha256.txt). Raw corrected packet
is reproducible from the fixed original and the small correction script;
actual PNGs retained separately. No ordinary renderer or experimental gate
changes, no dynamics, no added timing. Hardware GPU/Metal/physical display
and actual native desktop CLI remain unverified.
