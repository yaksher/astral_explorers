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
| 31-apollo-ringsail | Apollo triple ringsail pack | payloads | pending | pending |
| 32-perseverance-battery | Perseverance lithium-ion battery pair | payloads | pending | pending |
| 33-sojourner-deck | Sojourner fixed solar deck | payloads | pending | pending |
| 34-hubble-sa3 | Hubble SA3 deployable solar wing | payloads | pending | pending |
| 35-mmrtg | Perseverance MMRTG | payloads | pending | pending |
| 36-hubble-wheels | Hubble four-wheel complement | payloads | pending | pending |
| 25-dragon | Crew Dragon IDSS vehicle face | fittings | pending | pending |
| 25-ida2 | IDA-2 station docking face and adapter | fittings | pending | pending |
| 37-surveyor | Surveyor I light landing leg | fittings | pending | pending |
| 38-eagle | Eagle deployable landing leg | fittings | pending | pending |
| later-sojourner-wheel | Sojourner drive wheel | optional/nonpicker | pending | pending |
| later-perseverance-wheel | Perseverance drive wheel | optional/nonpicker | pending | pending |
| later-nstar | Deep Space 1 NSTAR and xenon pack | optional/nonpicker | pending | pending |
| later-columbus | Columbus laboratory | optional/nonpicker | pending | pending |
| later-iss-oru | ISS lithium-ion battery ORU | optional/nonpicker | pending | pending |
| later-mastcam-z | Mastcam-Z stereo pair | optional/nonpicker | pending | pending |
| later-voyager-hga | Voyager high-gain antenna | optional/nonpicker | pending | pending |
| later-canadarm2 | Canadarm2 | optional/nonpicker | pending | pending |

Reproduce one batch: `python3 tools/art_payloads.py --batch N` (Python 3.11+, Pillow, NumPy). Each output directory contains one centered Y-up AEM1 mesh, one opaque 512² texture, and a neutral rendered preview. Atlas and shapes are original; not exact reproductions of real hardware. The model validator reads exported bytes and checks bounds, winding, indices, material and normals. Shared runtime activation and native in-game capture are separate.
