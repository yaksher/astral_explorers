# Caravan Pusher cold departure

The [stock aircraft](../../examples/caravan-pusher.craft) moves the
mirrored wing pair **2 cm forward** on the forward tank. This puts lift
slightly farther ahead for rotation. The 8° wing incidence, 4° tail,
gear, engine, 2% forward fill and empty aft tank stay the same.

## Neutral climb

Open the [runway exercise](../../examples/caravan-pusher.md), press **Z**
and leave all sticks and assistance off. Count from the throttle command.
The [acceptance tests](acceptance.rs) sum horizontal speed divided by 60
up to the first tick above 1 m clearance. At 19 s the original limits
are less than 410 m to that crossing, more than 22 m clearance, more
than 42 m/s horizontally and under 16° pitch. The original hangar test
still compares live propeller phase and the replayed snapshot.

| Engine and wing station | First metre, m | Height at 19 s, m | Horizontal m/s | Pitch |
| --- | ---: | ---: | ---: | ---: |
| Instant power, 142 cm | 389.61 | 24.34 | 45.20 | 11.92° |
| Signed axis, 142 cm | 391.38 | 19.07 | 45.86 | 10.20° |
| Corrected first cast, 142 cm | 391.28 | 19.06 | 45.86 | 10.19° |
| Corrected, 141 cm | 404.97 | 21.13 | 45.10 | 12.08° |
| **Corrected, 140 cm** | **375.39** | **23.72** | **44.38** | **13.52°** |
| Corrected, 139 cm | 342.25 | 28.94 | 43.05 | 15.53° |
| Corrected, 140 cm after 180 idle ticks | 376.14 | 23.71 | 44.38 | 13.52° |

On the combined `281eab45` engines, the original 142 cm mount gave
19.09 m height at 19 s. The shipped 140 cm mount gave 23.72 m after
375.39 m to the first metre, at 44.38 m/s horizontally and 13.52°
pitch. With 180 idle ticks the result was 23.71 m after 376.14 m.
Both starts used neutral controls throughout.

The controls were `bcb2e0d8`, `77abdb12` and `db204478` in order.
On the original airframe the cold PT6A delivered 14.22 kW at the first
tick against 646.85 kW before startup was modelled. It reached 408.90 kW
at 0.75 s and 646.13 kW at 5 s. Shaft speed followed
`1900 × (1 − exp(−t / 0.75))` rpm. The pusher has an integral intake.
The loaded-wheel test compares the first cast with an explicit half
tick. Correcting the interval removed the sampling error but still
left the climb 2.94 m short. The 140 cm station was the first passing
centimetre. Increasing wing incidence or decreasing tail incidence by
one degree at the original station gave over 18° pitch and less than
41 m/s at 19 s.

Reproduce with the shared target and build lock from [AGENTS.md](../../AGENTS.md).
For the original station use `1,90,142,m2` in place of `1,90,140,m2` on
a copy of the craft. Keep the mirrored gear attachment unchanged.

```sh
cargo test --profile play --frozen --bin astral-explorers survey_acceptance::caravan -- --nocapture
cargo test --profile play --frozen --lib spool_runway_cast -- --nocapture
```

The wheels settled partway through an idle tick. After 180 idle ticks
the clock read 2.991667 s and the shaft was stopped. Each powered tick
then advanced 1/60 s. A sphere enclosing the full blade sweep around
the flexed hub stayed at least 0.53 m above the runway at those samples.
At 60 s the delayed climb reached 272.72 m clearance, 47.46 m/s forward
and 4.51 m/s up without damage. The suspended replay matched exactly.

The unassisted flight oscillates. In the immediate run vertical speed
fell to −1.61 m/s during the final 15 s. On a separate run, engage
**Stability** at the first tick above 1 m with pitch at least 4°
(tick 966, 16.10 s). From 60 to 120 s horizontal speed changed from
48.40 to 47.90 m/s and climb from 5.81 to 5.71 m/s. Terrain rose under
the flight. Vertical speed measures motion relative to the planet.

## Fuel and landing limits

For this sensitivity check change only tank 1 fill. Start a recorded
runway session with **Z**, cut with **X** on the first tick at or above
0.12 m clearance, keep all sticks neutral and run to rest. This is a
simulation probe that needs tick-level input. Use the returning wheel
impact event after liftoff for contact, with Earth rotation removed at
the event time. The pavement ends at X = 240 m.

| Fill | Mass, kg | Cut tick | Peak, m | Wheel X, m | Closing m/s | Stop time, s | Stop X, m |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1% | 2400.66 | 683 | 1.55 | 215.96 | 2.11 | 24.96 | 349.17 |
| 2% | 2464.82 | 738 | 0.20 | 116.88 | 0.41 | 25.39 | 370.27 |
| 3% | 2528.99 | 883 | 1.30 | 352.78 | 1.86 | 29.24 | 538.20 |

All three and the 180-idle-tick repeats stopped without lost parts,
impact, thermal or stress damage. Each suspended snapshot matched its
replay. Every rollout went beyond the strip. At 3% even the first
contact was on terrain. With the original wing station the same 3%
cut damaged the aircraft on both starts. With the new station, earlier
cuts at each whole centimetre from 1 through 9 still caused damage
at 3%. The 19 s neutral departure also depends on fill. At 1% it
pitched to 23.57° and slowed to 37.76 m/s, while at 3% it reached
only 9.11 m clearance. Use 2% for the stock exercise.
