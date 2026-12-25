# Playable civilian hardware guide

Use the tile label to find a preset in the bay or hangar. The dimensions are the stock **game** envelope in metres, given as axial length × width. Tapers show top and bottom widths separately. The research links lead to the reference boundary, dimensions, and provenance, including where the artwork represents only an exterior. [Stock manifest](../content/parts.toml) · [Hardware survey](../research/hardware/INDEX.md) · [Dimension and rating tables](../research/hardware/catalogue/ratings.md)

The propellant column describes each reference family. **LH₂** is liquid hydrogen, **LOX** is liquid oxygen, **MMH** is monomethylhydrazine and **NTO** is nitrogen tetroxide. Stock bipropellant rockets and tanks share the same **LF + Ox** gameplay resources, with a default split of 45% LF and 55% Ox by mass. Monopropellant thrusters draw LF, and solids use an isolated charge. Custom liquid engine presets change the ratio through the engine editor. The game abstracts fuel chemistry and tank compatibility. [Propellant storage reference](propellants.md)

## Launch and spacecraft propulsion

The [launch][launch] and [spacecraft][spacecraft] records list historical versions and reference ratings. Each multi-engine selector is one installed mount with coupled throttle and steering. Carrier dimensions include the mounting frame. The recessed **LMDE** is a game installation for smaller landers. **LM DPS** is the full-size option in the direct-descent demo. The R-4D selector represents one nozzle from the service-module quad reference. Solid thrust traces and parts of the liquid pressure curves are game estimates. [Hardware model notes][hardware]

| Selector label | Civilian reference | Game size (m) | Propellant |
|---|---|---|---|
| 5 x F-1 | Saturn S-IC five F-1 mount (sic-five) | 5.66 × 10.06 | RP-1 + LOX |
| 5 x J-2 | Saturn S-II five J-2 mount (sii-five) | 3.59 × 10.06 | LH₂ + LOX |
| J-2 | Saturn S-IVB J-2 mount (sivb-single) | 3.37 × 6.61 | LH₂ + LOX |
| LMDE | TRW lunar descent engine, short installation (16-dps) | 0.86 × 1.25 | Aerozine 50 + NTO |
| PSOM-XL | PSLV-XL strap-on (09-psom-xl) | 12 × 1 | Solid |
| P120C | Ariane 6 / Vega-C booster (10-p120c) | 13.5 × 3.4 | Solid |
| GR-1 | GPIM GR-1 (11-gr1) | 0.135 × 0.052 | ASCENT → LF |
| MR-80B | Mars landing engine (14-mle) | 0.4105 × 0.21 | Hydrazine → LF |
| R-4D | Apollo service-module RCS quad (12-sm-quad) | 0.3404 × 0.1651 | MMH + NTO |
| Surveyor | Surveyor vernier (13-surveyor) | 0.4 × 0.2 | Hydrazine-family storable pair (MMH + NTO survey proxy) |
| Rutherford | Electron Rutherford (01-rutherford) | 0.65 × 0.3 | RP-1 + LOX |
| 9 x Ruth. | Electron nine-engine mount (electron-nine) | 0.65 × 1.2 | RP-1 + LOX |
| Ruth. Vac | Electron Rutherford Vacuum (05-rutherford-vac) | 1.05 × 1.2 | RP-1 + LOX |
| Merlin 1D | Falcon 9 Merlin 1D (02-merlin) | 2.2 × 0.99 | RP-1 + LOX |
| 9 x M1D | Falcon 9 nine-engine mount (falcon-nine) | 2.2 × 3.7 | RP-1 + LOX |
| MVac | Falcon 9 Merlin Vacuum (07-merlin-vac) | 3.9 × 3.7 | RP-1 + LOX |
| RL10 | Centaur RL10A-3-3 (06-rl10) | 1.78384 × 1.03 | LH₂ + LOX |
| 2 x RL10 | Centaur twin mount (centaur-twin) | 1.78384 × 3.048 | LH₂ + LOX |
| RS-25 | Shuttle main engine (03-rs25) | 4.2672 × 2.292 | LH₂ + LOX |
| F-1 | Saturn V F-1 (04-f1) | 5.59816 × 3.6449 | RP-1 + LOX |
| LM APS | Apollo LM ascent engine (15-aps) | 1.1938 × 0.81 | Aerozine 50 + NTO |
| AJ10-137 | Apollo service propulsion engine (17-sps) | 3.9116 × 2.46 | Aerozine 50 + NTO |
| LM DPS | TRW LM descent engine (16-dps) | 2.413 × 1.65 | Aerozine 50 + NTO |

## Tanks and fuselage storage

The [tank records][tanks] report capacity estimates and assembly boundaries. Cylindrical tank presets can be resized. The two compact core tanks and the compact upper tank scale the reference family for the game. The closed cylinder or taper stands in for internal compartments and mounting clearances. [Tank geometry and storage rules][hardware]

| Selector label | Civilian reference | Game size (m) | Propellant |
|---|---|---|---|
| S-IC | Saturn V S-IC stage shell (18-sic) | 36.4 × 10.06 | RP-1 + LOX |
| S-II | Saturn V S-II stage shell (19-sii) | 21.22 × 10.06 | LH₂ + LOX |
| S-IVB | Saturn V S-IVB shell with instrument unit (19-sivb) | 14.61 × 6.61 | LH₂ + LOX |
| LM tanks | Apollo LM descent storage, axial game bundle | 5.6 × 1.25 | Aerozine 50 + NTO |
| Electron core | Rocket Lab Electron first stage (18-electron) | 9.6 × 1.2 | RP-1 + LOX |
| Electron upper | Rocket Lab Electron upper stage (18-electron-upper) | 2.2 × 1.2 | RP-1 + LOX |
| Falcon core | Falcon 9 first stage (18-falcon) | 40 × 3.7 | RP-1 + LOX |
| Falcon upper | Falcon 9 upper stage (18-falcon-upper) | 11.2 × 3.7 | RP-1 + LOX |
| 1.25 m core | Electron-style small core (18-game-small) | 9.6 × 1.25 | RP-1 + LOX |
| 2.5 m core | Falcon-style core (18-game-medium) | 12 × 2.5 | RP-1 + LOX |
| Centaur D-1A | Centaur D-1A (19-centaur) | 7.36 × 3.05 | LH₂ + LOX |
| 2.5 m upper | Compact Centaur-style transfer stage (19-game-medium) | 5 × 2.5 | LH₂ + LOX |
| ASCENT tank | GPIM single-fluid pack (20-gr1) | 0.5 × 0.22 | ASCENT → LF |
| Service RCS tank | Apollo service RCS pack (20-rcs) | 0.9 × 0.55 | MMH + NTO |
| Surveyor tank | Surveyor vernier pack (20-surveyor) | 0.55 × 0.65 | Hydrazine-family storable pair (MMH + NTO survey proxy) |
| Mars descent tank | Perseverance descent stage tank group (20-mars) | 0.75 × 1.65 | Hydrazine → LF |
| LM ascent tank | Apollo LM ascent side tanks (20-lm-ascent) | 1.4 × 3.9 | Aerozine 50 + NTO |
| LM descent deck | Apollo LM descent platform (20-lm-descent) | 2.1 × 4.27 | Aerozine 50 + NTO |
| Service tank | Apollo service propellant section (20-service) | 4 × 3.91 | Aerozine 50 + NTO |
| Dove LF fuselage | Dove fuselage proxy ([40-dove-lf][airframes]) | 1.2 × 1.9 | Aviation fuel → LF |
| ATR LF fuselage | ATR 72-600 fuselage proxy ([40-atr-lf][airframes]) | 1.9 × 2.95 | Aviation fuel → LF |

## Jets, turboprop and intakes

Turbines use generic LF and air in the game. The Ghost and JT8D-17 consume duct capacity. HF120, PW1524G and Caravan prop have integral intakes. Comet and S-duct are game inlet proxies. The Caravan prop uses a low-speed thrust approximation. [Installed jets][jets] · [Jet and duct model][hardware]

| Selector label | Civilian reference | Game size (m) | Propellant |
|---|---|---|---|
| Ghost | [de Havilland Ghost turbojet][r6] | 3.314 × 1.346 | Aviation fuel → LF + ambient air |
| JT8D-17 | [Pratt & Whitney JT8D family][r6] | 3.045 × 1.25 | Aviation fuel → LF + ambient air |
| HF120 | GE Honda HF120 (41-hf120) | 1.95 × 0.91 | Aviation fuel → LF + ambient air |
| PW1524G | Pratt & Whitney geared fan (42-pw1524g) | 4.15 × 2.48 | Aviation fuel → LF + ambient air |
| Comet | [de Havilland Comet root intake][r6] | 1.04 × 0.57 | Ambient air |
| S-duct | [Boeing 727 inlet reference][r6], game dorsal duct | 2.45 × 1.12 | Ambient air |
| Caravan prop | [PT6A-140, Grand Caravan EX nose and propeller][r6] | 2.05 × 2.6 | Aviation fuel → LF + ambient air |

## Fittings, docking and landing

All entries in this group are dry. The [fittings records][fittings] distinguish complete real structures from the game's rings, adapters and stowed stacks. **S-II ring** and **S-II cone** split one transition. **Surveyor gear** and **Eagle gear** show their packed game mounts. The [landing gear dimensions](hardware.md#landing-gear) give their deployed footprints. Docking variants share the game's capture and alignment rules. [Docking and berthing history][docking]

| Selector label | Civilian reference | Game size (m) |
|---|---|---|
| S-IC ring | Saturn S-IC to S-II skirt (22-sic) | 4.6 × 10.06 |
| S-II ring | Saturn S-II to S-IVB separation ring (22-sii) | 1.55 × 6.61 |
| S-II cone | Saturn S-II to S-IVB tapered transition (22-sii) | 3.86 × 6.61 / 10.06 |
| SLA | Saturn spacecraft–LM adapter, game taper | 5.85 × 4.27 / 6.61 |
| LM ring | Direct-descent stack ring, game spring separator | 0.2 × 4.27 |
| NDS port | NASA Docking System exterior analogue | 0.38 × 1.25 |
| LVSA | Artemis I launch vehicle stage adapter (21-lvsa) | 8.4 × 5 / 8.4 |
| Lightband | Mk II Motorized Lightband (22-lightband) | 0.2 × 0.432308 |
| Falcon ring | Falcon 9 interstage (22-falcon) | 4.6 × 3.7 |
| Electron ring | Electron pneumatic interstage (22-electron) | 1.25 × 1.2 |
| Booster mounts | Space Shuttle booster attachment set (23-shuttle) | 31 × 1.6 |
| Dragon port | Crew Dragon IDSS vehicle face (25-dragon) | 0.5 × 1.75 |
| IDA-2 port | International Docking Adapter IDA-2 (25-ida2) | 1.0668 × 2.3876 |
| Surveyor gear | Surveyor light leg (37-surveyor) | 0.35 × 1.25 |
| Eagle gear | Apollo Eagle deployable leg (38-eagle) | 0.35 × 4.27 |
| Atlas nose | Atlas V large payload fairing (24-atlas-lpf), closed cover | 12.0137 × 4.191 |
| Electron nose | Electron standard fairing (24-electron), closed cover | 2.5 × 1.2 |

## Airframe panels and wheels

All entries in this group are dry. The first two dimensions come from the stock envelope. The third is panel semispan or the gear envelope depth. The [airframes records][airframes] separate flight articles from exterior proxies. Dash 8 gear uses the shared rolling-contact model. The rover wheels roll and brake passively. [Aviation survey][r6] · [Rover survey][r5]

| Selector label | Civilian reference | Game size (m) |
|---|---|---|
| S-IC fin | Saturn S-IC fixed fin (39-sic-fin) | 3.5 × 0.381 × 3.53 |
| Skyhawk wing | Cessna Skyhawk main wing (43-skyhawk-wing) | 1.62 × 0.195 × 4.93 |
| 737 wing | Boeing 737-100 wing (44-737-wing) | 4.65 × 0.56 × 12 |
| Cub rudder | Piper J-2 Cub rudder (45-cub-rudder) | 0.91 × 0.075 × 1.05 |
| Archer stabilator | Piper Archer tailplane (46-archer-stabilator) | 0.92 × 0.105 × 1.53 |
| Shuttle elevon | Space Shuttle orbiter elevon (47-shuttle-elevon) | 2.8 × 0.32 × 8.87 |
| Caravan gear | Grand Caravan EX main gear (48-caravan-gear) | 1.15 × 0.32 × 0.64 |
| Dash 8 gear | Dash 8-400 landing gear (48-dash8-gear) | 2.35 × 0.76 × 0.88 |
| Sojourner wheel | Sojourner rover wheel | 0.65 × 0.24 × 1.05 |
| Perseverance wheel | Perseverance rover wheel | 0.65 × 0.24 × 1.05 |

## Command, recovery, power and payloads

All entries in this group are dry. The [payload records][payloads] provide the historical envelopes, which can differ from the fitted game parts below. The Mercury, Columbia and Eagle passenger shells use the same generic cabin dimensions. The **Eagle cabin** label also appears on the playable command module. Hover the tile for its full title and role. The science hardware uses fixed attachments, while electrical and canopy parts reuse the common power and recovery models. The **NSTAR unit** serves as dry payload and **Canadarm2** is carried folded. [Crew survey][r4] · [Science and station survey][r5]

| Selector label | Civilian reference | Game size (m) |
|---|---|---|
| Mercury cabin | Mercury Friendship 7 exterior (28-friendship7), passenger shell | 2.3 × 2.5 |
| Columbia cabin | Apollo 11 Columbia exterior (29-columbia), passenger shell | 2.3 × 2.5 |
| Eagle cabin | Eagle cabin exterior (30-eagle-cabin), passenger shell | 2.3 × 2.5 |
| Dove front | de Havilland Dove cockpit ([40-dove-cockpit][airframes]), command | 3.15 × 1.9 |
| Dove cabin | de Havilland Dove cabin ([40-dove-cabin][airframes]), passenger | 2.15 × 1.9 |
| ATR front | ATR 72-600 cockpit ([40-atr-cockpit][airframes]), command | 4.2 × 2.95 |
| ATR cabin | ATR 72-600 cabin ([40-atr-cabin][airframes]), passenger | 2.45 × 2.95 |
| Rover cells | Perseverance lithium-ion battery pair (32-perseverance-battery) | 0.33 × 1.25 |
| Solar deck | Sojourner fixed solar array (33-sojourner-deck) | 1.85 × 0.82 |
| Solar wing | Hubble SA3 solar wing (34-hubble-sa3), fixed in game | 1.85 × 0.82 |
| Power module | Perseverance MMRTG (35-mmrtg) | 0.74 × 1.25 |
| MarCO core | MarCO 6U CubeSat (26-marco), solar probe | 0.366 × 0.243 |
| Voyager bus | Voyager 2 electronics bus (27-voyager-bus) | 0.8 × 1.8 |
| Friendship 7 | Mercury Friendship 7 (28-friendship7), command capsule | 2.261 × 1.905 |
| Columbia CM | Apollo 11 Columbia (29-columbia), command module | 2.718 × 3.912 |
| Eagle cabin | Apollo Eagle (30-eagle-cabin), command cabin | 3.7592 × 4.2926 |
| Single ringsail | Mercury recovery pack (31-mercury-ringsail) | 0.33 × 0.57 |
| Triple ringsail | Apollo recovery pack (31-apollo-ringsail) | 0.46 × 1.15 |
| Hubble wheels | Hubble reaction wheel complement (36-hubble-wheels) | 0.55 × 1.45 |
| Columbus lab | [ISS Columbus laboratory][r4] | 6.871 × 4.477 |
| Station ORU | [ISS lithium-ion battery orbital replacement unit][r5] | 0.5334 × 1.0414 |
| Mastcam-Z | [Perseverance Mastcam-Z housing][r5] | 0.19 × 0.4 |
| Voyager dish | [Voyager high-gain antenna][r5] | 1.35 × 3.7 |
| Canadarm2 | [Canadarm2 maintenance arm][r5] | 9 × 1.5 |
| NSTAR unit | [Deep Space 1 NSTAR exterior][r2] | 0.92 × 0.6 |

[launch]: ../research/hardware/catalogue/launch.toml
[spacecraft]: ../research/hardware/catalogue/spacecraft.toml
[tanks]: ../research/hardware/catalogue/tanks.toml
[fittings]: ../research/hardware/catalogue/fittings.toml
[payloads]: ../research/hardware/catalogue/payloads.toml
[airframes]: ../research/hardware/catalogue/airframes.toml
[jets]: ../research/hardware/catalogue/jets.toml
[r2]: ../research/hardware/R2/report.md
[r4]: ../research/hardware/R4/report.md
[r5]: ../research/hardware/R5/report.md
[r6]: ../research/hardware/R6/report.md
[docking]: ../research/hardware/INDEX.md#dedicated-civil-docking-and-berthing-history
[hardware]: hardware.md
