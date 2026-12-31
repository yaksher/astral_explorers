# Dove Jet cold departure and short hop

The [default Dove](../../examples/ducted-jet.craft) keeps the 16%
forward fill, empty aft tank, fixed JT8D-17, S-duct, 4° wing incidence
and 3° stabilators. Moving the mirrored main wing 2 cm forward gives it
more nose-up leverage during rotation. The separate Dove Jet Roll
example is unchanged.

## Combined flight

At `ef21a49a` the neutral departure cleared a metre in 410.58 m.
At 10.5 s the aircraft was 3.23 m clear with 0.89° pitch. The
controlled departure cleared a metre in 301.41 m, then climbed to
11.45 m after another 120 ticks. On the [recorded hop](short-hop.kmr)
the peak was 1.69 m at tick 533. The 4 cm cue came at 10.267 s and
X = 222.11 m. The returning wheel reached pavement at 10.27895 s,
X = 228.54 m, Z = 64.89 m, closing at 2.08 m/s. The jet rolled off
the end of the 480 m strip and stopped at X = 780.13 m on tick 1,539,
with 99.2367% fuel. All 13 parts were intact.

With 180 idle ticks before takeoff, the wheel returned at X = 221.35 m.
At 15% and 17% fill on immediate starts, it returned at 226.25 and
239.86 m. All three landed on the strip and rolled beyond it. At 17%
only 14 cm of pavement remained at first contact.

Before the [hinge interval correction](ramp-hinge/README.md),
the same controller on `281eab45` also peaked at tick 533. The first
wheel touched at 10.27046 s and X = 227.95 m. The jet stopped on tick
1,533 at X = 773.18 m. The following development trials predate the
combined engine changes.

## Departure

From the hangar press **Enter** and **Z**. Keep **S** and **W**
released for the neutral run. The [desktop checks](acceptance.rs)
require less than 465 m to the first metre, more than 3 m clearance at
10.5 s and pitch from 0° up to, but excluding, 10°. Distance is the
sum of horizontal speed divided by 60 through the first tick above 1 m.

| Engine and wing station | First metre, m | Height at 10.5 s, m | Horizontal m/s | Pitch |
| --- | ---: | ---: | ---: | ---: |
| Instant power, −96 cm | 427.91 | 3.47 | 112.83 | 0.45° |
| Signed axis, −96 cm | 443.83 | 1.67 | 101.39 | −0.51° |
| Corrected first cast, −96 cm | 443.63 | 1.67 | 101.38 | −0.50° |
| Corrected, −97 cm | 423.05 | 2.46 | 101.27 | 0.18° |
| **Corrected, −98 cm** | **410.58** | **3.23** | **101.16** | **0.89°** |
| Corrected, −99 cm | 402.87 | 3.95 | 101.04 | 1.63° |
| Corrected, −98 cm after 180 idle ticks | 410.62 | 3.23 | 101.16 | 0.89° |

Controls used `bcb2e0d8`, `77abdb12` and `db204478` respectively.
The corrected first cast accounts for the loaded wheel timestep. At
both −96 and −98 cm the cold turbine delivered 0.76 kN at the first
tick, 19.60 kN at 0.5 s and 64.20 kN at 5 s. Fuel at 10.5 s was
923.00 kg in both cases. Only the −98 cm or farther forward stations
passed both neutral gates in the centimetre sweep. A copy with
`2,90,-96,m2` in place of `2,90,-98,m2` restores the original station.

For the controlled climb, start tapping **S** or **W** above 62 m/s
to hold 3–4° up. The controller targets 3.4°. On the corrected engine
the original wing cleared a metre after 302.76 m. The new wing did so
after 300.05 m and stayed above it for the next two seconds, reaching
11.34 m at 97.32 m/s and 3.65° pitch. Cutting power stopped fuel use.

## Touchdown and rollout

Use the unchanged [short-hop controller](../../examples/short_hop.rs).
Rotate as above, target level at 5 cm clearance and cut power at 15 cm.
When clearance drops below 4 cm after exceeding 60 cm, target 2.46°,
then centre the stick below 10 m/s. This 4 cm cue precedes tyre contact.
These are precise simulated inputs. The strip ends at X = 240 m.

| Stock fill | Peak, m | 4 cm cue, s | Cue X, m | Stop, s | Fuel remaining |
| --- | ---: | ---: | ---: | ---: | ---: |
| Instant power, −96 cm | 1.63 | 8.667 | 206.13 | 24.100 | 99.2381% |
| Signed axis, −96 cm | 1.62 | 10.233 | 220.99 | 25.692 | 99.2323% |
| Corrected, −96 cm | 1.64 | 10.250 | 221.96 | 25.642 | 99.2326% |
| **Corrected, −98 cm** | **1.65** | **10.200** | **216.96** | **25.575** | **99.2387%** |

At the cue the aircraft was moving horizontally at 69.95 m/s. The
returning wheel impact event followed at 10.2121 s, X = 223.38 m and
Z = 64.91 m, closing at 2.08 m/s. These are the event coordinates
rotated with Earth at contact. The tyres reached pavement, then the jet
rolled beyond it to rest at X = 774.62 m. All 13 parts stayed attached
with zero impact damage and no fuel use after cutoff.

With 180 idle ticks before **Z**, wheel contact was at X = 224.31 m.
With 15% and 17% forward fill on separate immediate starts, it was at
225.43 and 239.17 m respectively. All three stopped without damage and
replayed exactly. The 17% run had less than a metre of strip to spare
at contact and needed pilot input for takeoff. It cleared only 4 cm at
10.5 s with the stick neutral.

## Reproduce

Use the shared build lock from [AGENTS.md](../../AGENTS.md). Pass a fresh
output path to the recorder to keep the mission reference intact.

```sh
cargo test --profile play --frozen --bin astral-explorers survey_acceptance -- --nocapture
cargo test --profile play --frozen --lib spool_runway_cast -- --nocapture
mkdir -p dist/31-prop-departure
cargo run --profile play --frozen --example short_hop -- dist/31-prop-departure/short-hop.kmr
```

Two temporary runs at `db204478` plus this trim peaked on tick 531
and stopped on tick 1,535. Both produced identical suspended snapshots
on replay and byte-identical KMRs (SHA-256
`463764c607085bc9987553717eee072615044a5a4ef791f0d7959f1cba62eeca`).
This hash uses the pre-integration model 457 header. Regenerate for
the integrated catalogue and model.
