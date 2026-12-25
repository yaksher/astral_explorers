# Civilian payload, fitting and reserve exterior art coverage

Original decorative meshes only, normalized fictional visual ratios. No actual dimensions, internal mechanisms, active hardware functions or runtime/manifest changes. Reserve entries are optional/nonpicker; uncertain/function-specific details are intentionally omitted. Docking faces are abstract fascia, landing-leg silhouettes static, MMRTG/NSTAR sealed generic outer housings. No seam metadata is inferred for these non-stock assets.

| ID | Catalogue name | Scope | Vertices | Triangles |
|---|---|---|---:|---:|
| 26-marco | MarCO 6U CubeSat | payloads | 630 | 800 |
| 27-voyager-bus | Voyager 2 electronics bus | payloads | 768 | 1000 |
| 28-friendship7 | Mercury Friendship 7 | payloads | 1064 | 1568 |
| 29-columbia | Apollo 11 Columbia command module | payloads | 885 | 1264 |
| 30-eagle-cabin | Eagle lunar cabin | payloads | 882 | 1120 |
| 31-mercury-ringsail | Mercury single ringsail pack | payloads | 856 | 1248 |
| 31-apollo-ringsail | Apollo triple ringsail pack | payloads | 1848 | 2688 |
| 32-perseverance-battery | Perseverance lithium-ion battery pair | payloads | 630 | 800 |
| 33-sojourner-deck | Sojourner fixed solar deck | payloads | 504 | 640 |
| 34-hubble-sa3 | Hubble SA3 deployable solar wing | payloads | 630 | 800 |
| 35-mmrtg | Perseverance MMRTG | payloads; sealed abstract exterior only | 1320 | 1920 |
| 36-hubble-wheels | Hubble four-wheel complement | payloads | 2238 | 3232 |
| 25-dragon | Crew Dragon IDSS vehicle face | fittings; blank decorative fascia; no mating design | 1056 | 1536 |
| 25-ida2 | IDA-2 station docking face and adapter | fittings; blank decorative fascia; no mating design | 1056 | 1536 |
| 37-surveyor | Surveyor I light landing leg | fittings; static exterior silhouette | 516 | 704 |
| 38-eagle | Eagle deployable landing leg | fittings; static exterior silhouette | 642 | 864 |
| later-sojourner-wheel | Sojourner drive wheel | optional/nonpicker | 1056 | 1536 |
| later-perseverance-wheel | Perseverance drive wheel | optional/nonpicker | 1056 | 1536 |
| later-nstar | Deep Space 1 NSTAR and xenon pack | optional/nonpicker; generic sealed housing; propulsion details omitted | 792 | 1152 |
| later-columbus | Columbus laboratory | optional/nonpicker | 918 | 1312 |
| later-iss-oru | ISS lithium-ion battery ORU | optional/nonpicker | 504 | 640 |
| later-mastcam-z | Mastcam-Z stereo pair | optional/nonpicker | 906 | 1248 |
| later-voyager-hga | Voyager high-gain antenna | optional/nonpicker | 633 | 944 |
| later-canadarm2 | Canadarm2 | optional/nonpicker; static posed art; no articulation | 1446 | 2080 |

Reproduce one batch: `python3 tools/art_payloads.py --batch N` (Python 3.11+, Pillow, NumPy). Each output directory contains one centered Y-up AEM1 mesh, one opaque 512² texture, and a neutral rendered preview. Atlas and shapes are original; not exact reproductions of real hardware. The model validator reads exported bytes and checks bounds, winding, indices, material and normals. Shared runtime activation and native in-game capture are separate.
