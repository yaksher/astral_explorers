# Torn-shell wall check

The measured prior-pose gate in `114f2fb7e55cec6a4513878ef84916c0f3174f6f`
reduced the deepest nominal fore rim sample from **210.996 to 20.450 mm**.
The separate 130.473 mm oblique patch excursion persists. The ten extra
starts include an oblique case with **160.478 mm** of radial submergence.
There is no evidence here that the continuous peak stays below 300 mm.

## Identities

All arms use [the same material grid](witnesses.md) and the same ordinary
clock. The final eight nominal and ten additional captures and the
intermediate measured-prior trial each matched the 408 [pinned
inputs](prior.csv) of the refitted-rim trial. This includes every pose,
epoch, event, terrain snapshot and tick state. The only excluded CSV is
the producer's separate optional derived grid `rays.csv`. That is why
the [refit](refit/summary.csv) and [refit-extras](refit-extras/summary.csv)
tables also describe these two independently matched arms. A changed
capture requires a fresh reduction.

Against stock, six paths changed. The normal case and five extra starts
are marked below. All 18 paths retained the same first response time,
free bracket, interruption count, publication count and final time for
each respective case. All 186 ordinary publication rows match the stock requested and achieved
clock, interruption and work-limit flags, mass and debris count. Each
world pose accounts for 1,050 kg. Both slow
controls, both misses, Earth breakup and the short intact Earth strike
matched stock. The separately built final candidate matched all four
files in each of 14 small-pair runs. This transfers the [prior conditional
pair checks](../../high-speed/checks/deadline/) to those paths alone.

| Input | Stock deepest radial grid point (mm) | Measured prior (mm) | Path changed |
|---|---:|---:|---|
| Normal, 8 m | 210.996 | 20.450 | yes |
| Normal, 7.8 m | 211.231 | 24.959 | yes |
| Normal, 8.2 m | 211.159 | 10.882 | yes |
| Normal, 8.9 m | 212.583 | 10.724 | yes |
| Normal with 0.15 m trough | 210.935 | 20.405 | yes |
| Steep, 6.4 m | 47.351 | 7.895 | yes |
| Oblique, 4.8 m | 129.408 | 129.408 | no |
| Oblique, 4.6 m | 119.336 | 119.336 | no |
| Oblique, 5 m | 133.100 | 133.100 | no |
| Oblique, 5.7 m | 160.478 | 160.478 | no |
| Shallow, 3.2 m | 26.192 | 26.192 | no |

The phase offsets are launch gaps. Normal and tangential speeds in m/s
are (8000, 0), (6400, 4800), (4800, 6400) and (3200, √53,760,000)
respectively for normal, steep, oblique and shallow. For the [additional
miss](extras/summary.csv) the gap is 595 m. The earlier independent
whole-pass estimate gives at least 14.658 m of clearance, with the same
unforced lunar and relief assumptions as the ordinary clear control.
The seeded trough is 8 m long with 1 m half-width. Its 8,737 stock and
8,066 trial solid poses each use both the unfiltered field and the
substrate with shallow skids removed. In each run the two grid minima
differ at 442 poses by up to 55.522 mm. The deepest site agrees on
both surfaces. Both views also pass the conditional deadline test.

## Translation, wear and return

The [fine scan](rims.csv) starts from each 4,096-angle minimum across
two rims and inspects ±1 angular bin in 1/1,024-bin increments. The
three previous poses in the candidate each clear 0.18 mm on the whole
surface under the [slope envelope](README.md#what-is-bounded). The
corresponding incoming motions all have negative rim witnesses on
unchanged beds and positive patch gaps. These are real continuous
entries if the body path is continuous. Ring IDs are local to one pose.

| Step | Epoch (ms) | Previous fine gap (mm) | Incoming fine gap (mm) | Patch (mm) | Outgoing fine gap (mm) |
|---|---:|---:|---:|---:|---:|
| Aft 911 | 5.804240 | 9.706 | −0.977 | 7.246 | within 0.0001 of zero |
| Fore 996 | 6.260320 | 7.202 | −20.453 | 188.699 | 78.751 |
| Returning aft 3312 | 35.831459 | 6.196 | −2.117 | 5.018 | 0.000121 |

The [first endpoint trial](wall/response.csv) left the aft rim 0.639 mm
below lunar terrain at step 912. The refined search reduces that residual to
the numerical allowance. At 912 the 4,096-angle scan is +9.76 nm
and local refinement gives −2.54 nm. Both lie inside the arithmetic
allowance. A positive sampled value alone cannot establish clearance.

At [996 to 997](refit/response.csv) the measured COM shift is 20.453 mm.
Applying only that shift to the incoming geometry moves the 1,077-site
minimum from −20.450 to +0.0026 mm. With the observed additional relative
centre change of 29.527 mm and original radii, the minimum is +36.534 mm.
Both radii also decrease by 34.141 mm. The actual outgoing minimum is
+78.759 mm. Both aft responses retain dimensions and move by the COM
shift alone, first 0.977 mm and later 2.117 mm. The return occurs
**after** the 34.326175 ms two-tick deadline of the original contact.
It is a separate entry. The next edit at step 3317 follows that response.

## How much is covered

The [scalar displacement test](README.md#what-is-bounded) gives conditional
positive clearance at both deadlines for the five nominal fast runs and
every additional hit except the 8.2 m aft two-tick check. The [original
open row](refit-extras/recovery.csv) brackets 34.350522 ms with steps
3188 and 3189, reaching 7.364 mm from 3188. Its search stopped at the
resolution limit. The terrain remains on revision 4. Applying the
[two-endpoint calculation](README.md#between-observations) with separate
439.758 m/s and 609.377 rad/s bounds gives 2.648 mm centre uncertainty,
2.792 mm rotational displacement and 5.443 mm total reach after padding.
Keeping the full slope charge for all four edits leaves a conditional
lower bound of **5 mm**. The same search floor was met by all 14
[stock](stock/lens.csv), [trial](refit/lens.csv), [shifted stock](extras/lens.csv)
and [shifted trial](refit-extras/lens.csv) aft checks including both
trough beds. The assumptions about unrecorded speeds remain unproved.

The general conditional radial check clears 85,204 of 111,267 nominal
stock intervals, with 283 more bounded below 300 mm submergence.
25,447 remain inconclusive and 333 lack usable motion samples. On the
nominal candidate 84,824 of 110,804 clear and another 280 meet the
conditional ceiling. 25,367 remain inconclusive plus the same 333
missing advances on the landing path. Compare [stock](stock/sweep.csv)
and [candidate](refit/sweep.csv). The reduced interval count follows an earlier
response. All requested publication epochs still agree, including time
lost to the same first interruption.

The separate external-pair test examined 143,332 nominal and 537,727
additional stock intersections, compared to 142,939 and 540,385 trial
intersections. Exactly the same [68 nominal](refit/unresolved.csv) and
[226 additional](refit-extras/unresolved.csv) raw interval results
remain open byte for byte. No new sampled external overlap or unresolved
pair interval appeared. The 333 missing ground advances are single-owner
and carry no external pairs.

## Rejected wider deposit

The [all-impact profile](blanket/summary.csv) produced radial samples of
84.573 mm normal and 26.197 mm oblique. Its new [footprint](blanket/support.csv)
adds 143.591 mm, 74.455 mm and 0.936 mm to the first normal crater at
1.75, 2 and 2.45 times the lip radius respectively, well beyond stock
support. A foot with 50 mm clearance at either of the first two sites
would be buried. The measured-prior candidate uses the stock profile.

## Recheck

Use the same 745014cf runtime checkout as the [stock commands](README.md#reproduce-from-retained-inputs)
with these audit scripts. Use a fresh private output under that checkout's
`target`. The producer's [source and experiments](../bed/) own the observer
and patches. B may instead name the retained `target/strike-audit/raw`
copy here. Preserve the named subfolders. The script verifies every
input and generated grid before comparing the reduced tables. A pinned
grid in O can be reused if its complete manifest matches.

```sh
A=benchmarks/encounters/strike/audit
B=/private/tmp/astral-20-strike-bed-745014cf-08b/target/bed
O="$PWD/target/audit-trial-recheck"
P=/private/tmp/astral-11-strike-audit-745014cf-155/target/strike-audit/blanket.patch
python3 -B "$A/build.py" "$O"
python3 -B "$A/trial.py" "$O/blanket-reader" "$P"
sh "$A/run_trials.sh" "$B" "$O"
python3 -B "$A/controls.py" "$O/source-pairs" --collect --candidate 114f2fb7e55cec6a4513878ef84916c0f3174f6f
(cd "$A" && python3 -B -m unittest -q)
(cd benchmarks/encounters/high-speed/checks && python3 -B -m unittest -q)
```

For P, use the member `blanket.patch` in the [producer’s archive](../bed/variants.zip).
The separate reader accepts only its pinned digest.
Stock and final nominal input sets were also independently resampled
from scratch and matched their grid hashes and reduced tables. The candidate command verifies baseline inputs and applies the
source diff solely inside a fresh observer directory, checking reverse
applicability. The captured candidate diff SHA-256 is
`b3ea198a56059483124eda4b68d2a3481db2e59b883be1cd093fd1281727079a`.
The [pair check](controls.py) can run on the retained folder without
either option. No benchmark uses timings from these observer builds.
