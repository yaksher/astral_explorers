# Playable civilian hardware guide

Find each preset by its tile label in the bay or hangar. Sizes below are game envelopes in metres. The first two values are axial height and width. A third value gives the radial mounting depth or deployed span where specified. Tapers list their top and bottom widths. These are fitted game articles, often simplified from a complete vehicle. The [stock manifest](../content/parts.toml) supplies the dimensions and ratings. The [hardware survey](../research/hardware/INDEX.md) and [rating tables](../research/hardware/catalogue/ratings.md) document the reference boundaries and estimates.

Liquid rockets and tanks share the game's LF and Ox resources. Stock
bipropellant engines use family-specific O/F ratios. The custom engine editor
selects kerosene, methane or hydrogen and changes the draw ratio to 2.27, 3.4
or 5.5 kg of Ox per kg of LF respectively. Mixed tanks retain their mass
capacity and load according to connected engine flow, or their surveyed
ratio when no dual-resource engine is connected. Fuel-only thrusters and
turbines draw LF, turbines also require ambient air, and solid motors carry
an isolated charge. The model does not enforce chemical compatibility.
See the [propellant reference](propellants.md).

The [launch](../research/hardware/catalogue/launch.toml),
[spacecraft](../research/hardware/catalogue/spacecraft.toml) and
[tank](../research/hardware/catalogue/tanks.toml) records give reference
ratios and estimates. For example, F-1 uses 2.27, J-2 uses 5.5 and RS-25
uses 6 kg of Ox per kg of LF. The manifest records this as
`oxidizer_ratio`. Unspecified tank ratios fall back to 45% LF and 55% Ox
when no dual-resource engine sets the loading.


## Launch and spacecraft propulsion

Multi-engine mounts use coupled throttle and steering. The two Saturn five-engine mounts steer their four outboard chambers, with the centre chamber fixed. **J-2** is the bare engine, rated at 1,023 kN and 424.9 s in vacuum. **S-IVB J-2** includes the stage-width frame and a 4 kW alternator. The short LMDE is a game installation for smaller landers. Solid motor traces and some pressure curves are estimates. The **NSTAR unit** carries 81.5 kg of xenon and requires 2.5 kW at full thrust in vacuum. Its rated thrust is 92 mN. [Launch records](../research/hardware/catalogue/launch.toml) · [Spacecraft records](../research/hardware/catalogue/spacecraft.toml)

| Selector label | Reference | Game size (m) | Propellant reference |
|---|---|---|---|
| 5 × F-1 | Saturn S-IC five F-1 mount (sic-five) | 5.59816 × 10.0584 | RP-1 + LOX |
| 5 × J-2 | Saturn S-II five J-2 mount (sii-five) | 3.3782 × 10.0584 | LH₂ + LOX |
| S-IVB J-2 | Saturn S-IVB J-2 and frame (sivb-single) | 3.3782 × 6.61416 | LH₂ + LOX |
| J-2 | Rocketdyne J-2 engine (08-j2) | 3.3782 × 2.05105 | LH₂ + LOX |
| LMDE | TRW lunar descent engine, short installation (16-dps) | 0.86 × 1.25 | Aerozine 50 + NTO |
| PSOM-XL | PSLV-XL strap-on (09-psom-xl) | 12 × 1 | Solid |
| P120C | Ariane 6 / Vega-C booster (10-p120c) | 13.5 × 3.4 | Solid |
| GR-1 | GPIM GR-1 (11-gr1) | 0.135 × 0.052 | ASCENT → LF |
| MR-80B | Mars landing engine (14-mle) | 0.4105 × 0.21 | Hydrazine → LF |
| R-4D | Apollo R-4D service-module thruster (one nozzle) | 0.3404 × 0.1651 | MMH + NTO |
| Surveyor | Surveyor vernier (13-surveyor) | 0.4 × 0.2 | Hydrazine-family storable pair (MMH + NTO survey proxy) |
| Rutherford | Electron Rutherford (01-rutherford) | 0.65 × 0.3 | RP-1 + LOX |
| 9 × Ruth. | Electron nine-engine mount (electron-nine) | 0.65 × 1.2 | RP-1 + LOX |
| Ruth. Vac | Electron Rutherford Vacuum (05-rutherford-vac) | 1.05 × 0.55 | RP-1 + LOX |
| Merlin 1D | Falcon 9 Merlin 1D (02-merlin) | 2.2 × 0.99 | RP-1 + LOX |
| 9 × M1D | Falcon 9 nine-engine mount (falcon-nine) | 2.2 × 3.7 | RP-1 + LOX |
| MVac | Falcon 9 Merlin Vacuum (07-merlin-vac) | 3.9 × 3.1 | RP-1 + LOX |
| RL10 | Centaur RL10A-3-3 (06-rl10) | 1.78384 × 1.03 | LH₂ + LOX |
| 2 × RL10 | Centaur twin mount (centaur-twin) | 1.78384 × 3.048 | LH₂ + LOX |
| RS-25 | Shuttle main engine (03-rs25) | 4.2672 × 2.292 | LH₂ + LOX |
| F-1 | Saturn V F-1 (04-f1) | 5.59816 × 3.6449 | RP-1 + LOX |
| LM APS | Apollo LM ascent engine (15-aps) | 1.1938 × 0.81 | Aerozine 50 + NTO |
| AJ10-137 | Apollo service propulsion engine (17-sps) | 3.9116 × 2.46 | Aerozine 50 + NTO |
| LM DPS | TRW LM descent engine (16-dps) | 2.413 × 1.65 | Aerozine 50 + NTO |
| NSTAR unit | [Deep Space 1 NSTAR ion engine][r2] | 0.92 × 0.6 | Xenon |

## Tanks and fuselage storage

Storage dimensions describe the fitted shell or bundle. Cylindrical tanks can be resized. [Tank records](../research/hardware/catalogue/tanks.toml)

| Selector label | Reference | Game size (m) | Propellant reference |
|---|---|---|---|
| S-IC | Saturn V S-IC stage shell (18-sic) | 36.46424 × 10.0584 | RP-1 + LOX |
| S-II | Saturn V S-II stage shell (19-sii) | 21.43252 × 10.0584 | LH₂ + LOX |
| S-IVB | Saturn V S-IVB shell with instrument unit (19-sivb) | 15.5194 × 6.61416 | LH₂ + LOX |
| LM tanks | Apollo LM descent storage, axial game bundle | 5.6 × 1.25 | Aerozine 50 + NTO |
| Electron core | Rocket Lab Electron first stage (18-electron) | 9.6 × 1.2 | RP-1 + LOX |
| Electron upper | Rocket Lab Electron upper stage (18-electron-upper) | 2.2 × 1.2 | RP-1 + LOX |
| Falcon core | Falcon 9 first stage (18-falcon) | 40 × 3.7 | RP-1 + LOX |
| Falcon upper | Falcon 9 upper stage (18-falcon-upper) | 11.2 × 3.7 | RP-1 + LOX |
| 1.25 m core | Electron-style small core (18-game-small) | 9.6 × 1.25 | RP-1 + LOX |
| 2.5 m core | Falcon-style core (18-game-medium) | 12 × 2.5 | RP-1 + LOX |
| Centaur D-1A | Centaur D-1A (19-centaur) | 7.36 × 3.05 | LH₂ + LOX |
| 2.5 m upper | Compact Centaur-style transfer stage (19-game-medium) | 5 × 2.5 | LH₂ + LOX |
| ASCENT tank | GPIM single-fluid pack (20-gr1) | 0.3 × 0.22 | ASCENT → LF |
| Service RCS tank | Apollo service RCS pack (20-rcs) | 0.9 × 0.55 | MMH + NTO |
| Surveyor tank | Surveyor vernier pack (20-surveyor) | 0.55 × 0.65 | Hydrazine-family storable pair (MMH + NTO survey proxy) |
| Mars descent tank | Perseverance descent stage tank group (20-mars) | 0.75 × 1.65 | Hydrazine → LF |
| LM ascent tank | Apollo LM ascent side tanks (20-lm-ascent) | 1.4 × 3.9 | Aerozine 50 + NTO |
| LM descent deck | Apollo LM descent platform (20-lm-descent) | 2.1 × 4.27 | Aerozine 50 + NTO |
| Service tank | Apollo service propellant section (20-service) | 4 × 3.91 | Aerozine 50 + NTO |
| Dove LF fuselage | Dove fuselage proxy ([40-dove-lf][airframes]) | 1.2 × 1.9 | Aviation fuel → LF |
| ATR LF fuselage | ATR 72-600 fuselage proxy ([40-atr-lf][airframes]) | 1.9 × 2.95 | Aviation fuel → LF |

## Jets, turboprop and intakes

Turbines require LF and air. Ghost and JT8D-17 use separate intakes; HF120, PW1524G and Caravan prop have integral intakes. The ducts are game proxies. [Jet records](../research/hardware/catalogue/jets.toml)

| Selector label | Reference | Game size (m) | Propellant reference |
|---|---|---|---|
| Ghost | [de Havilland Ghost turbojet][r6] | 3.314 × 1.346 | Aviation fuel → LF + ambient air |
| JT8D-17 | [Pratt & Whitney JT8D family][r6] | 3.045 × 1.25 | Aviation fuel → LF + ambient air |
| HF120 | GE Honda HF120 (41-hf120) | 1.95 × 0.91 | Aviation fuel → LF + ambient air |
| PW1524G | Pratt & Whitney geared fan (42-pw1524g) | 4.15 × 2.48 | Aviation fuel → LF + ambient air |
| Comet | [de Havilland Comet root intake][r6] | 1.04 × 0.57 × 0.57 | Ambient air |
| S-duct | [Boeing 727 inlet reference][r6], game dorsal duct | 2.45 × 1.12 × 1.12 | Ambient air |
| Caravan prop | [PT6A-140, Grand Caravan EX nose and propeller][r6] | 2.05 × 2.6 | Aviation fuel → LF + ambient air |

## Fittings, docking and landing

These fittings are dry. **PSLV rail** and **PSLV spring** approximate the PSOM-XL release fittings in a compact game installation. Their estimated masses are 25 and 50 kg. The spring adds 2 kJ of outward release energy. **Surveyor gear** and **Eagle gear** are passive deployable landing supports. Their sizes describe the packed mounts. The [landing gear dimensions](hardware.md#landing-gear) give their deployed footprints. [Fitting records](../research/hardware/catalogue/fittings.toml)

| Selector label | Reference | Game size (m) |
|---|---|---|
| S-IC ring | Saturn S-IC to S-II skirt (22-sic) | 4.6 × 10.0584 |
| S-II ring | Saturn S-II to S-IVB separation ring (22-sii) | 1.55 × 6.61416 |
| S-II cone | Saturn S-II to S-IVB tapered transition (22-sii) | 3.86 × 6.61416 / 10.0584 |
| SLA | Saturn spacecraft–LM adapter, game taper | 5.85 × 4.27 / 6.61416 |
| LM ring | Direct-descent stack ring, game spring separator | 0.2 × 4.27 |
| NDS port | NASA Docking System exterior analogue | 0.38 × 1.6 |
| PSLV rail | PSLV-XL radial booster release rail | 1.6 × 0.58 × 0.34 |
| PSLV spring | PSLV-XL spring-assisted release fitting | 1.6 × 0.58 × 0.34 |
| Atlas nose | Atlas V large payload fairing (24-atlas-lpf), closed cover | 12.0137 × 4.191 |
| Electron nose | Electron standard fairing (24-electron), closed cover | 2.5 × 1.2 |
| LVSA | Artemis I launch vehicle stage adapter (21-lvsa) | 8.4 × 5 / 8.4 |
| Lightband | Mk II Motorized Lightband (22-lightband) | 0.0563372 × 0.432308 |
| Falcon ring | Falcon 9 interstage (22-falcon) | 4.6 × 3.7 |
| Electron ring | Electron pneumatic interstage (22-electron) | 1.25 × 1.2 |
| Booster mounts | Space Shuttle booster attachment set (23-shuttle) | 31 × 1.6 × 2 |
| Dragon port | Crew Dragon IDSS vehicle face (25-dragon) | 0.5 × 1.75 |
| IDA-2 port | International Docking Adapter IDA-2 (25-ida2) | 1.0668 × 2.3876 |
| Surveyor gear | Surveyor light leg (37-surveyor) | 0.35 × 1.25 |
| Eagle gear | Apollo Eagle deployable leg (38-eagle) | 0.35 × 4.27 |

## Airframe panels and wheels

These parts are dry. Panel depth denotes semispan where applicable. The
**Sojourner wheel** and **Perseverance wheel** have electric drives and brakes.
Their dimensions give height × tread width × mounting depth. [Airframe records](../research/hardware/catalogue/airframes.toml) · [Rover wheel records](../research/hardware/catalogue/reserve.toml)

| Selector label | Reference | Game size (m) |
|---|---|---|
| S-IC fin | Saturn S-IC fixed fin (39-sic-fin), 16° sweep | 3.5 × 0.381 × 3.53 |
| Skyhawk wing | Cessna Skyhawk main wing (43-skyhawk-wing) | 1.62 × 0.195 × 4.93 |
| 737 wing | Boeing 737-100 wing (44-737-wing) | 4.65 × 0.56 × 12 |
| Cub rudder | Piper J-2 Cub rudder (45-cub-rudder) | 0.91 × 0.075 × 1.05 |
| Archer stabilator | Piper Archer tailplane (46-archer-stabilator) | 0.92 × 0.105 × 1.53 |
| Shuttle elevon | Space Shuttle orbiter elevon (47-shuttle-elevon) | 2.8 × 0.32 × 8.87 |
| Caravan gear | Grand Caravan EX single-wheel main leg (48-caravan-gear) | 0.64 × 0.32 × 1.15 |
| Dash 8 gear | Dash 8-400 twin-wheel main leg (48-dash8-gear) | 0.88 × 0.76 × 2.35 |
| Sojourner wheel | Sojourner rover drive wheel | 0.13 × 0.065 × 0.23 |
| Perseverance wheel | [Perseverance rover drive wheel](https://science.nasa.gov/mission/mars-2020-perseverance/rover-components/) | 0.525 × 0.3356 × 0.875 |

The Sojourner wheel weighs 0.3 kg and provides 0.35 N m at a nominal tread speed of 1 cm/s. The Perseverance wheel weighs 12 kg and provides 130 N m at 4.22 cm/s. The latter speed follows NASA’s published 152 m/hour on flat, hard ground. Torque and mounting depth are game estimates. Each wheel mounts independently. See the [survey rover walkthrough](../examples/survey-rover.md) for driving controls.

Aircraft gear dimensions give length along the fuselage × overall axle width ×
deployed radial reach. Each Caravan leg has one tyre with a 0.295 m loaded
radius. Each Dash 8 leg has two with 0.39 m loaded radius. The game applies
rolling resistance and dry braking friction to the instantaneous normal load.
Brakes engage at zero throttle. Tire rotation, steering and suspension travel
are not simulated. The geometry and friction values are estimates.

## Command, recovery, power and payloads

Command capsules, recovery packs and electrical hardware are separate articles. **Eagle cabin** is the command module. The side-mounted ringsail is a dry Mercury recovery pack with the same 40 kg mass as the axial pack. Canopy dimensions describe the packed article. The Hubble wing is fixed in its deployed position. Other payloads use their fitted envelopes. [Payload records](../research/hardware/catalogue/payloads.toml)

| Selector label | Reference | Game size (m) |
|---|---|---|
| Friendship 7 | Mercury Friendship 7 (28-friendship7), command capsule | 2.261 × 1.905 |
| Columbia CM | Apollo 11 Columbia (29-columbia), command module | 2.718 × 3.912 |
| Eagle cabin | Apollo Eagle (30-eagle-cabin), command cabin | 3.7592 × 4.2926 |
| MarCO core | MarCO 6U CubeSat (26-marco), solar probe | 0.366 × 0.243 |
| Voyager bus | Voyager 2 electronics bus (27-voyager-bus) | 0.8 × 1.8 |
| Dove front | de Havilland Dove cockpit ([40-dove-cockpit][airframes]), command | 3.15 × 1.9 |
| ATR front | ATR 72-600 cockpit ([40-atr-cockpit][airframes]), command | 4.2 × 2.95 |
| Dove cabin | de Havilland Dove cabin ([40-dove-cabin][airframes]), passenger | 2.15 × 1.9 |
| ATR cabin | ATR 72-600 cabin ([40-atr-cabin][airframes]), passenger | 2.45 × 2.95 |
| Rover cells | Perseverance lithium-ion battery pair (32-perseverance-battery) | 0.22 × 0.38 |
| Solar deck | Sojourner fixed solar array (33-sojourner-deck) | 0.55 × 0.03 × 0.4 |
| Solar wing | Hubble SA3 solar wing (34-hubble-sa3), fixed in game | 2.6 × 0.12 × 7.1 |
| Power module | Perseverance MMRTG (35-mmrtg) | 0.66 × 0.64 |
| Single ringsail | Mercury recovery pack (31-mercury-ringsail) | 0.33 × 0.57 |
| Side ringsail | Mercury side-mounted ringsail pack | 0.57 × 0.57 × 0.33 |
| Triple ringsail | Apollo recovery pack (31-apollo-ringsail) | 0.46 × 1.15 |
| Hubble wheels | Hubble reaction wheel complement (36-hubble-wheels) | 0.55 × 1.45 |
| Columbus lab | [ISS Columbus laboratory][r4] | 6.871 × 4.477 |
| Station ORU | [ISS lithium-ion battery orbital replacement unit][r5] | 0.5334 × 1.0414 |
| Mastcam-Z | [Perseverance Mastcam-Z housing][r5] | 0.19 × 0.4 × 0.28 |
| Voyager dish | [Voyager high-gain antenna][r5] | 1.35 × 3.7 |
| Canadarm2 | [Canadarm2 maintenance arm][r5] | 9 × 1.5 × 1.2 |

## Electrical ratings

One EC is one kJ and one EC/s is one kW. Battery capacities are usable game allowances. Solar ratings are at 1 AU with ideal tracking. Output follows inverse-square distance and drops to zero in eclipse. The Sojourner deck delivers 16 W at Mars, the Hubble wing 2.5 kW near Earth, and the MMRTG supplies 110 W in shadow. Each Columbus lab draws an estimated 2 kW for lights, circulation and control. Its 13.5 kW payload ceiling is not an automatic load. Crew seats have no continuous life-support load. Wheel draw follows torque demand. [Electrical model](hardware.md#electrical-hardware)

| Selector label | Battery capacity | Generation |
|---|---|---|
| Friendship 7 | 9 kWh | — |
| Columbia CM | 3.36 kWh | — |
| Eagle cabin | 16.576 kWh | — |
| MarCO core | 0.048 kWh | 35 W solar at 1 AU |
| 5 × F-1 | — | 15000 W at full thrust |
| 5 × J-2 | — | 8000 W at full thrust |
| S-IVB | 0.833333 kWh | — |
| S-IVB J-2 | — | 4000 W at full thrust |
| Rover cells | 1.44 kWh | — |
| Solar deck | — | 37.15 W solar at 1 AU |
| Solar wing | — | 2500 W solar at 1 AU |
| Power module | — | 110 W continuous |
| Station ORU | 12 kWh | — |

[r2]: ../research/hardware/R2/report.md
[r4]: ../research/hardware/R4/report.md
[r5]: ../research/hardware/R5/report.md

[airframes]: ../research/hardware/catalogue/airframes.toml
[r6]: ../research/hardware/R6/report.md
