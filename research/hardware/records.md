# Hardware records

Each [assignment](README.md) produces a human report and a UTF-8 `parts.json` array. One object describes one variant at a declared assembly boundary. Use the same ID in supporting material. No executable code or catalogue entries are required.

## Common fields

Use the following **synthetic example** for structure only. Replace all placeholders. The example URL, numbers and model have no historical meaning.

```json
[
  {
    "id": "R1-example-a",
    "variant": "Example A, single engine, no mount",
    "program": "Example launcher",
    "region": "Example region",
    "era": "1960s",
    "status": "flown",
    "role": "liquid-rocket",
    "stock": ["Main"],
    "shortlist": false,
    "dry_kg": 100,
    "height_m": 1.4,
    "width_m": 0.9,
    "geometry": "Top flange to bell exit. One bell. Side duct at the flange.",
    "references": [
      {"key":"manual", "url":"https://example.org/manual", "locator":"Edition 2, table 3, page 6", "use":"ratings"},
      {"key":"drawing", "url":"https://example.org/drawing", "locator":"Plate 7, side view, creator unknown, reference only", "use":"visual"}
    ],
    "evidence": [
      {"fields":["dry_kg","propellants","pressure"], "basis":"published", "refs":["manual"], "note":"At nominal power, sea-level and vacuum ratings."},
      {"fields":["height_m","width_m","geometry"], "basis":"estimated", "refs":["drawing"], "note":"Scale from flange diameter. Allow ±10% for perspective."}
    ],
    "propellants": ["example-fuel","example-oxidizer"],
    "pressure": [
      {"atm":0, "thrust_N":29419.95, "isp_s":300},
      {"atm":1, "thrust_N":24516.625, "isp_s":250}
    ],
    "limits": "No throttle data. Do not extrapolate beyond the measured range.",
    "game": {"recipe":"LF+OX", "notes":"Candidate for small launcher."}
  }
]
```

- IDs follow `Rn-lowercase-slug`. Use status `flown`, `tested` or `proposed`. Use `stock: []` for a new role. Give one canonical record to hardware that served several programs. Cross-link other records from the report.
- Use metres, kilograms, seconds, newtons, watts and kelvin. The pressure axis alone uses standard atmospheres for [the catalogue](../../src/craft/catalog/isp.rs). Supply the original units, exact edition, publication date and conversion in the report. Include condition, precision, estimate range and plausible alternatives. Never average incompatible versions.
- Give dry mass with exclusions, overall axial height and maximum width. Add depth, mount diameters, loaded and usable propellant mass, total wet mass, deployed envelopes and other applicable values under explicit unit-bearing names. All geometry is full-size. Describe the local origin, top and bottom sockets, radial contact patches and clearances. Use a photo with scale, annotated profile, side and end views or section stations where possible.
- Each reference needs a local key, direct URL, precise locator and use of `ratings`, `visual` or `both`. Give title, author, access date and visual rights in the report. For each fact group cite reference keys and use `published`, `digitized`, `derived`, `estimated` or `unknown`. Record the method and uncertainty in `note`. Use dotted paths for individual curve points with a different basis from the whole curve. Preserve conflicts. Reserve `null` for unknown values and explain each gap. Zero is a measured value.
- Put simulation proposals only under `game`. The existing [configuration](../../src/craft/config.rs) splits the default liquid load 45:55 by mass. This is a game rule. Preserve actual oxidizer-to-fuel mass ratios, chemical names, energy and power units in the evidence. For now suggest generic liquid fuel (LF) and oxidizer (OX) for bipropellants, LF with ambient air for jets, a single feed for monopropellant jets, and isolated solid charge for solids. Flag any needed behavior separately from data accepted by [Spec](../../src/craft/catalog/spec.rs).

## Rocket curves

Use role `liquid-rocket`, `solid`, `monopropellant`, `bipropellant-rcs` or `cold-gas`. Supply `propellants` and `pressure` as in the example. Use separate series for different throttle or nozzle modes. Each point describes **ambient static pressure**, thrust and specific impulse at the same reference power. Keep chamber and feed pressure separate. Record throttle floor, ignition limits, restart count, gimbal range, burn duration, mixture ratio by mass and flow where available.

1. Prefer measured curves or matched published endpoints. Store vacuum first when applicable, then increasing ambient pressure (1 atm = 101325 Pa). If only one valid point exists, keep it. An unsupported sea-level firing of a vacuum engine stays unavailable. Document any suggested game cutoff or extrapolation in `game`.
2. If a game estimate is needed, interpolate between like-mode endpoints and label it. At constant total propellant flow, `F = mdot × 9.80665 × Isp`. Check the implied kg/s at every point. Explain different inferred flows before using a shared curve. Preserve measured thrust even when the game approximation disagrees. Never infer a throttle curve from a pressure sweep.
3. For a solid, add `burn` as ordered objects with `time_s` and `thrust_N`. State reference pressure, time origin, ignition, peak, plateau, tail and burnout. Include time-dependent Isp only when supported. Integrate adjacent samples by trapezoids, compare N·s with reported total impulse and compare impulse divided by consumed mass and standard gravity with effective Isp. Explain discrepancies and sampling error. Distinguish peak, average and rated thrust. For custom sizing preserve the normalized profile and state how total impulse and duration change within the observed size range.
4. Store digitized data alongside the exact figure, axes, scale, method and reading uncertainty. For absent data leave an empty series with a reason in `limits`. A single steady rating cannot establish a time history.

## Air-breathing engines

Use role `airbreathing` and give `propellants` and `air` points with `mode`, `mach`, `altitude_m` and `thrust_N` or `power_W`. Add static pressure, temperature, inlet mass flow in kg/s, fuel flow in kg/s, thrust-specific fuel consumption (TSFC) and intake ID when known. Identify standard day or actual conditions, net versus gross thrust, installed losses, dry versus augmented power and whether inlet losses are already included. Document minimum start speed, oxygen requirement, spool lag and speed or altitude cutoffs.

Keep shaft power separate from thrust. For TSFC in kg/(N·s), fuel flow = net thrust × TSFC. A fuel-only equivalent Isp of `1 / (9.80665 × TSFC)` excludes ingested air. Label its basis. Keep incompatible conditions in separate series. For role `intake` include capture area, duct shape, recovery by Mach or a documented estimate and intended partner engines. Specify static operation separately from ram airflow.

## Storage and presets

R3 supplies `R3/storage.csv` in UTF-8 with this header. Use one row per material and condition. Quote cells containing commas. Resolve `source` to a URL and exact table or page in R3's report. Give ranges, pressure basis, formulation, phase and known uncertainties. Leave missing cells blank with an explanation in `notes`.

```csv
id,material,role,phase,temperature_K,pressure_abs_Pa,density_kg_m3,storage_class,insulation,boiloff,compatibility,game_resource,source,notes
```

Cover storable and cryogenic liquids, freeze and vapor constraints, long-coast loss, pressurization, volume allowance, materials or co-storage constraints and whether each limitation matters at game timescales. Avoid inferring stored density from an unrelated reference temperature. Keep gases, monopropellants and solids distinct.

Use role `tank` and provide `top_diameter_m`, `bottom_diameter_m`, `height_m`, `contents` and `skin`. Link storage IDs and proposal values separately. Compare the outer frustum volume `π h (Dtop² + Dtop Dbottom + Dbottom²) / 12` with the capacity implied by constituent masses and stored densities. Explain endcaps, intertank space, insulation, voids, residuals and unusable volume. For mixed loads sum each constituent volume. Calibrate dry mass and usable capacity against a cylinder and a taper. Keep the player controls to the two diameters, height and contents. A skin belongs to its named preset. Treat booster casing dimensions and solid load separately from liquid tank contents.

## Checking a packet

Run `python3 research/hardware/check.py R3` with your own ID. Use `--all` after merging. The checker inspects record structure, shared evidence keys, basic numerical invariants, the R3 header and required handoff paths. Human review covers the content of the sources, historical accuracy, units, visual rights, uncertainty and gameplay. A passing check cannot certify any of those.
