# Flight hardware

The [stock manifest](../content/parts.toml) contains game presets. Dimensions are in metres, masses in kilograms, vacuum thrust in newtons and specific impulse in seconds. These models remain provisional. See the [proposed parts catalogue](parts.md) for the selection and the [hardware survey](../research/hardware/INDEX.md) for the underlying references.

## Saturn lunar stack

[Table 2.14 of NASA's launch vehicle study](https://ntrs.nasa.gov/api/citations/19920021714/downloads/19920021714.pdf#page=85) gives the stage weights, propellants, dimensions and engine counts. The manifest rounds converted stage totals, charging the engine section to its engine part and the remaining structure to the tank. The S-IVB includes the instrument unit. The engine packs represent installed propulsion including structure and plumbing. Each cluster counts as one throttle and gimbal command. Interstages have their own mass.

| Stage | Diameter | Propellant | Usable load | Installed propulsion | Vacuum rating |
|---|---:|---|---:|---|---:|
| S-IC | 10.06 m | Kerosene and liquid oxygen | 1,974 t | Five F-1s | 38.70 MN, 304 s |
| S-II | 10.06 m | Liquid hydrogen and oxygen | 447.3 t | Five J-2s | 5.15 MN, 423 s |
| S-IVB | 6.61 m | Liquid hydrogen and oxygen | 107.4 t | One J-2 | 1.03 MN, 426 s |
| Descent | 1.25 m | Storable pair | 6.2 t | One TRW LMDE | 45.04 kN, 311 s |

The 264 s sea-level F-1 rating sets liftoff thrust. Other pressure knots and the vacuum ratings above are gameplay estimates informed by the [Saturn V engine comparison](https://ntrs.nasa.gov/api/citations/20240002646/downloads/05-LV_Loads_Sizing.pdf#page=6) and [Apollo descent propulsion description](https://www.nasa.gov/wp-content/uploads/static/history/alsj/LM09_Main_Propulsion_ppMP1-22.pdf). During a burn pressure changes thrust at constant mass flow. All liquid pairs share the generic game mixture. Throttle limits, restart counts, residuals and boil-off are simplified. The instrument unit represents attitude control with the game's electric torque model.

The game mission flies a lightweight direct-descent craft. Its axial tank pack, reduction cone and landing arrangement are game adaptations. The extra reinforcement on large shells increases axial capacity with the cube of the bore above 2.5 m diameter. Small fittings on large hosts retain the smaller rating.
