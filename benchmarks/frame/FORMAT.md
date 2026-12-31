# KFR v25

A [recording](../../src/render.rs) describes one complete draw at the point
where the client hands its geometry to the renderer. It has no pointers,
GPU objects, native integer widths or simulation dependencies. Use the same
scene shader revision, procedural textures, fonts and font atlas layout for
image comparisons. The record contains glyph corners and atlas coordinates,
so replay does not need text shaping, UI layout or input devices.

Decode a file without a window or Metal on the checking machine.

```sh
cargo run --frozen --release --no-default-features --example frame_info -- target/scene.kfr
```

All scalars are little endian. Every floating-point value is IEEE binary32
and must be finite. There is no padding. The first four bytes are ASCII
`KFR` and a binary version byte (25). The last four bytes hold IEEE CRC-32
of all preceding bytes. The fixed header begins at offset 4.

| File offset | Field | Representation |
|---|---|---|
| 4 | Color and depth output size in pixels | width, height as two u32 |
| 12 | UI viewport in points | width, height as two floats |
| 20 | Retained mesh revision local to this draw | u64 |
| 28 | Main mesh prefix to draw | u32 index count |
| 32 | Main pose block prefix | u32 record count |
| 36 | Scene uniforms in [shader order](../../native/pipeline.metal) | 92 floats |

Fifteen counted batches follow at offset 404. Each starts with its own u32
element count, even when empty. Entries have the following field order.
Colors are packed u32, red in bits 24–31 and alpha in bits 0–7.

| Batch | Stride | Fields |
|---|---:|---|
| Shapes | 12 | x, y, color |
| Glyphs | 20 | x, y, u, v, color |
| Hull vertices | 40 | local position (3), normal (3), color, u32 flags, u32 logical part ID, u32 physical slot |
| Indices | 4 | u32 vertex index |
| Subdraws | 64 | u32 first index and count, origin (3), axis columns (9), u32 first pose and count |
| Member poses | 32 | block header, physical and auxiliary poses, then sparse temperature fields |
| Terrain | 32 | view position (3), normal (3), material, signed i16 biome and packed u16 cover/scar |
| Trees | 32 | view position (3), up (3), height, u32 style |
| Tree sprites | 32 | same layout as trees |
| Effects | 56 | camera-relative center (3), age in seconds, normal (3), scale, direction (3), air, u32 kind and seed |
| Hull albedo | 1 | Raw bytes of consecutive 512 × 512 RGBA8 texture layers, row-major with origin at top left |
| Thumbnails | 20 | top-left x, y, square side length, u32 shape vertex offset, u32 page index |
| Thumbnail pixels | 1 | Consecutive 128 × 128 premultiplied RGBA8 pages, row-major with origin at top left |
| Pilot portrait | 20 | top-left x and y, width, height, u32 shape vertex offset |
| Pilot portrait draws | 64 | same layout as subdraws, with both pose table fields zero |

Positions are metres, except screen coordinates in points with top-left
origin, +X right and +Y down. The scene's first two floats give its own
layout extent before UI scaling. Local axes are right-handed. Projection
uses camera-relative offsets, +Z forward and reversed depth with a clear
value of zero. Hull draws use indexed triangle lists. Each 9 × 9 terrain
grid uses the same 384 indices. Shapes use triples and glyph quads use six
vertices. Each nonempty pose block starts with eight floats. The first
four encode the stroke of a single landing ring. Lanes 4–6 hold the unit
direction of travel relative to the air, in posed hull space, multiplied by the
square root of the vapor contribution from entry wake 10. This vector
is zero without ablation and remains independent of wake visibility.
The last lane gives the number of poses N. The draw's record count
includes the header, all N poses and any temperature fields.

Each pose contains a quaternion xyzw, translation (3) and effects tag.
Symmetry copies share a logical part ID and have distinct physical slots.
Additional poses for independent legs, rotors, ailerons and steerable
bells follow the physical members. Hull flag bit 21 selects the zero-based
pose index in bits 0–20 when the index is less than N. Otherwise the shader uses
the physical slot. Heat and selection always use the physical slot.

Bit 29 marks only live tractor blades. A tag of exactly 1 on their
secondary pose means the frame includes a swept rotor (kind 16).
Skip the flagged triangles in both opaque and shadow draws. The
spinner shares this pose but has no blade flag.

Bit 0 of the integer part of the tag enables gear motion. The fraction
includes 0.5 for scorch. Uniform heat adds (T − 800) / 32768 with T
clamped to 800–12600 K. A member with a peak above 800 K and a spread
of at least 0.5 K uses twice its one-based field index in place of
that temperature term. Fields occur in physical slot order. Each adds
three records starting at block index 1 + N + 3 × (field index − 1).

| Record | First four floats | Last four floats |
| --- | --- | --- |
| 0 | Material center (3), sweep offset / root chord | X axis / width (3), tip / root chord |
| 1 | Y axis / length (3), zero | Z axis / depth (3), zero |
| 2 | Kelvin for regions 0–3 | Kelvin for regions 4–7 |

The axes point along the installed part in the undeformed mesh. The
center and length account for shortened and torn shells. Sweep and taper
default to 0 and 1. For a wing, length is the root chord and depth is
the span. Adjust the chord center for sweep and scale the local thickness
and chord by the taper before sampling. Region index bits 0, 1 and 2
select positive X, Y and Z respectively. Cell centers lie at ±0.25
along each normalized axis. The shader clamps to the outer centers,
interpolates kelvin trilinearly, then applies the 800 K emission threshold.

A leg using the header stroke locates its hinge and up direction using
two preceding unindexed records. Their normal lengths carry the linkage scale.
That scales the header’s ankle displacement for level feet. Normalize the
cross product of these directions before rotating the strut.
In flight, a hull with multiple landing rings uses bit 21 instead. Each
ring gets four pairs of poses, one rotation about each bearing and one
translation for its level foot. Retractable wheels translate with their
own physical member poses.

Terrain vertices keep their 32-byte stride. Nonnegative biome values
encode Vale's climate on a 0–32767 scale. The final u16 packs tree cover
(or the second palette weight on other surfaces) in the high byte and impact
scar intensity in the low byte. Both are UNORM8, with scar intensity 0 for
undisturbed ground and 1 at the center. Other surfaces use the negative of
a packed terrain key. The key has the body ID in
bits 7–14 and the [terrain style](../../src/system.rs) in bits 0–6. Vale's key is 0.

Scenes with a sky use slot 7 for the fraction of a 48-day simulated
weather cycle. The sky and terrain shadow passes use the same phase.
Pausing freezes this value. It advances with simulation time during warp.

Flight and map scenes store the selected atmospheric center relative to
the camera in slots 35–37 and its radius in 38. Flight uses the local
east, up and south axes. The map uses camera axes. Slots 39–41 hold the
unit vector toward Solis in local axes for flight and inertial axes for
the map. The atmosphere key and depth in metres use 11 and 19 in
flight, 42 and 29 on the map. Flight slot 10 selects the primary's
terrain key and slot 69 supplies gravity for effects. Map slots 43–49
give the selected globe's camera-relative center in inertial axes,
key, sine and cosine of its spin angle, and radius. A focused solid body
has priority if its disc covers the pivot and its apparent radius spans
at least eight pixels. Otherwise the largest visible globe supplies the
material, slope texture and shadow receiver. Map slot 50 gives
the tangent of the terrain split angle after lens adjustment. A zero
selects the default half-degree estimate for slope filtering. The
height grids and their derived slopes live with the executable. The road course
uses 88 and 89 for the second driver's heading.

In map mode (2), the vehicle pose block at 56–67 instead describes
[eclipses](../sky/eclipse.md) on that globe. The three groups of four
floats each give a center in inertial axes relative to the globe and
a radius, all in units of slot 49. The first group gives the Sun and
the others give up to two blockers. A zero radius disables that group.
Without a possible eclipse the entire block is zero.

In mode 1, slots 68 and 83 switch local lighting and heat distortion on
(1) or off (0). The renderer derives its light uniforms from the recorded
exhaust and hot parts. No separate list of light sources is stored.

For flight and the Space Center (mode 1), slot 13 gives the craft's
ground clearance in metres, or zero at the apron origin. Slot 42 gives
the half-width in metres of the local shadow map. Zero disables the pass.
Both hosts project the posed hulls along the sun vector about the local
origin, adding the eye in slots 20–22 to camera-relative positions.
The 1,024 × 1,024 RG16Float target stores the maximum sunward depth
and coverage. Replays regenerate it from the recorded draws.

The launch deck (`0x40000000`) and facility meshes (`0x40000003`,
including runway paint) receive craft shadows without casting them.
Facilities keep their picking IDs in the logical field and follow their
own rigid draw transform. The deck uses its offset in slots 71–73.
Exhaust is recorded solely in the effects batch.

Bit 24 of a hull vertex's flags word selects textured paint. Bits 8–15
hold a one-based array layer and bits 25–26 give a soot level from 0 to 3.
On these vertices the color word stores signed 16-bit U and V coordinates
in its low and high halves, respectively, at 1,024 steps per repeat.
Metal generates mipmaps from the captured base layers. A frame of a
locally imported craft includes its mesh and diffuse maps.

Draw thumbnails in order, inserting each square before the indicated
shape vertex. Offsets count vertices from zero, advance only at triangle
boundaries and can equal the total shape vertex count. Multiple draws can
share an offset or a page. The page index starts at zero. A frame permits
up to 512 draws and 512 pages. The renderer generates mipmaps during upload.
Assembly captures can include imported thumbnails even with an empty craft.
**Keep recordings with imported assets local.**

A frame can draw one pilot portrait. Its rectangle uses UI points and
its shape vertex offset follows the thumbnail ordering rules. The portrait
draws reuse the hull index and vertex batches. Their transforms are relative
to the portrait camera. The renderer clips the model to the inset viewport
and reserves the upper half of the reversed depth range for its geometry.

The effects batch starts with up to 384 trail particles, then up to 64
ordinary effects and up to 128 exhaust and wash records combined,
followed by up to 4,096 windward samples.
The records use the hull's east, up and south axes.
Explosions (kind 0) carry a characteristic plume size in
metres based on the release and body radius. Fragment bursts (1)
carry part radius in metres. An explosion with a unit direction is a short muzzle flash
along the mounted axis. For a shot, air stores the fourth root of the
static pressure in atmospheres, clamped to 0–1 at the muzzle at discharge.
The shader uses this confinement for a brief solid motor exhaust pulse.
Ordinary explosions use zero direction and relative air density.
Sparks (2) carry scrape intensity, a surface normal and the
direction of travel. A sustained fire (3) emits five puffs around the
tank center for up to 0.6 s. A leak (4) emits a jet and seven puffs
along the puncture normal for up to 0.45 s. Both use tank radius in
metres. A heat beam (5) uses the center for its start, direction for
the displacement to its endpoint in metres and scale for its half width.
It draws a single strip with independent endpoint depths.
A contact patch carries its outward normal and a severity scale. Dust (8)
throws fine grains. Metal (9) adds hot streaks along the contact plane.
An entry wake (10) carries the surviving section radius in metres and
a nonzero displacement opposite the velocity relative to the local air.
Air is shock light strength. Normal X encodes the contribution from
ablated material. Both range from zero to one. Sparks and ash vanish
when no mass leaves the body. The animation clock wraps every 128 seconds.
A surface explosion (11) has a stationary ground source, a local up
normal and a plume size in metres. It throws ejecta into the visible
hemisphere even in vacuum. Only air sustains the rising smoke.
An exhaust record (12) starts at the center of a posed exit plane.
Direction gives the unobstructed downstream displacement in metres.
Normal X is the square root of the delivered thrust fraction. Normal Y
gives the travel to the ground in metres, with zero for free expansion.
Normal Z holds the signed pressure mismatch (exit minus ambient divided by
their sum), or zero when shock cells are disabled.
Scale gives the exit radius in metres. Air gives pressure
confinement from 0 to 1, with lower values allowing wider expansion.
The seed's low four bits select the family. Codes 0–9 are Kerosene,
F1, Merlin, MerlinVac, Hydrogen, Methane, Solid, Storable, Turbine
and Ion. Code 10 is the luminous ramjet or scramjet exhaust. This uses
the same v25 layout. Earlier readers reject family 10. Values 11–15
remain invalid. [Packet generation](../../src/exhaust_fx.rs)

A ground wash record (13) combines nearby jets on one hull into one
thrust-weighted ground footprint. Scale gives the spread in metres,
normal Y the initial expansion fraction and direction Y the relative
nozzle height. Air gives relative air density. The exhaust and wash
clocks wrap at 128 seconds.

A hot part (14) carries its posed center, half-length vector in direction
and radius in scale. For nonuniform heat the center is weighted by the
squared excess above 800 K, and the half-length shrinks toward the hot end.
Air holds the root mean square of the positive excess divided by 11800 K.

Each atmospheric trail particle (15) covers part of a past burn. Center
is the advected midpoint, direction points from the midpoint to the
newer end in metres, and scale is the current radius. Age counts from
the newer end of the interval. Normal X holds the smoke fraction, normal
Y the interval duration in seconds (at most 0.5), and air the remaining
opacity. The seed selects the noise field. These records replay directly
without the history used to generate them.

A swept rotor (16) is one ordinary effect. Center is the posed shaft
pivot, normal is its unit axis and direction points along the first
blade at the center of the exposure. Scale gives the radius in metres,
seed is the blade count (2 or 3), and air gives the shutter width as a
fraction of one blade pitch, greater than zero and at most 1. Age is zero.
The record layout is unchanged. Older readers reject kind 16.

For a transonic cloud (7) or plasma sample (6), the normal points along
the air-relative velocity. The air field is optical strength from 0 to 1
and simulation age wraps every 256 seconds. Each center sits just upstream
of the first visible surface along a ray through the [posed hull](../../src/entry_fx.rs). Scale gives the
grid spacing in metres. The low and high 16 bits of the seed give column
and row. Direction is the downstream wake displacement in metres at a
plasma edge and zero on the interior. Condensation occurs only on exposed
edges. Its nonzero displacement follows the local outward direction and
the Mach-dependent sweep. Empty rays carry no sample.

When distortion is active, an initial draw projects the hot jets over a
snapshot of the opaque world with six faces per jet, starting at vertex 192.
The trail prefix uses a single quad per particle before ordinary effects,
exhaust and wash use up to 32 quads each.
A final draw expands each plasma sample to a light spot and an optional
wake strip, or a condensation sample to one widening strip.
All effects test against the scene depth and never write it.
[Effects shader](../../native/effects.metal)

The reader limits files to 128 MiB and checks sizes before reserving each
batch. It verifies indices, draw and pose spans, ordered field references,
field sizes, temperatures in 0–12600 K, extra shader reads for fins and
gear, and expanded instance work before submission. The same checks run
on encoding. An incompatible version or a nonempty trailing payload fails.

## Local model inputs

The [local mesh reader](../../src/imported_mesh.rs) consumes one AEM1 file
per part. The four ASCII bytes `AEM1` precede three little-endian u32 counts
for vertices, indices and maps. These arrays follow without padding.

- Each vertex holds eight binary32 values for the part-local position in
  metres, unit normal and UV, followed by a u32 map index. The origin is
  halfway between the stack sockets, with +Y toward the nose. The renderer
  places that origin half a part height below the upper socket.
- Each triangle holds three u32 vertex indices, all using the same map.
  Zero in the vertex map field selects plain hull paint. Positive indices
  start at one.
- Each map entry holds a u32 ID. The file `<id>.rgba` in the mesh directory
  supplies one layer of the hull albedo batch described above.

The assembly and its detached hardware share maps. The renderer uploads a
new array only when the set of installed models changes. It keeps the native
texture alive until queued draws finish.

## First stage over Earth

The [first-stage sample](lune-stage1.kfr.gz) records the full panel at the
first cut in the Saturn mission. Earth fills the lower part of the chase
view. The force markers, instruments, separated stage and crew portrait
are part of the draw.

Inspect the sample from the repository root. The headless build needs
neither the desktop feature nor a GPU.

```sh
mkdir -p target
gzip -dc benchmarks/frame/lune-stage1.kfr.gz > target/lune-stage1.kfr
cargo run --release --frozen --no-default-features --example frame_info -- target/lune-stage1.kfr
```

Expect KFR25, 3456 × 2234 pixels, 1728 × 1117 points, 123,246 hull
vertices, 23 subdraws, 719 terrain patches, 2,579 effects and 612
glyphs. The uncompressed record is 16,911,108 bytes with CRC-32
`403357c8`. Decode and encode times vary by machine.

To draw it, build the desktop executable as in
[desktop capture and replay](#desktop-capture-and-replay) and run

```sh
target/release/astral-explorers --replay-frame target/lune-stage1.kfr target/replay.png
```

To regenerate the original bytes use revision `a4bcf689` with its
[stock recording](../mission/lune.kmr), default scale and the Metal
release build on macOS. Use that revision's shaders and fonts for a
pixel comparison. Changes to the producer can alter a new capture even
if the file format stays the same.

```sh
ASTRAL_EXPLORERS_PANEL=1 ASTRAL_EXPLORERS_RECORD_FRAME=target/recaptured.kfr \
    target/release/astral-explorers --capture target/recaptured.png \
    recording benchmarks/mission/lune.kmr --tick 9112 --camera chase 1.4 --aero
cmp target/lune-stage1.kfr target/recaptured.kfr
cmp target/replay.png target/recaptured.png
```

## Desktop capture and replay

```sh
set -e
export RUSTC_WRAPPER=
cargo build --frozen --release --bin astral-explorers
bin=target/release/astral-explorers
ASTRAL_EXPLORERS_PANEL=1 ASTRAL_EXPLORERS_RECORD_FRAME=target/scene.kfr "$bin" --capture target/scene.png track 8.6 pair
"$bin" --replay-frame target/scene.kfr target/replay.png
cmp target/scene.png target/replay.png
ASTRAL_EXPLORERS_PROFILE=360 "$bin" --replay-frame target/scene.kfr target/profile.png >target/replay.csv
```

Without `ASTRAL_EXPLORERS_PANEL=1`, a normal capture is 1440 × 900 in pixels and
points. The panel setting uses 3456 × 2234 pixels and 1728 × 1117 points.
Replay takes both sizes from the file. Profiling always needs a panel-size
record. For a profiled capture, only the last complete frame is recorded.
The host transfers ownership of its arrays after the GPU run and writes
once. No recording or file checks run in the live draw loop. A KFR holds
the scene's shader clock and draw inputs. It cannot resume simulation.

All 22 original and replayed KFR v1 PNG pairs matched byte for byte on the M3 Max.
We used both output sizes for `bay`, `flight 45`, `flight 117`, `map 540`,
`track 8.6 pair` and `rendezvous 30`. Ten additional panel captures covered
`bay --welds`, `bay --jets`, `bay --wind`, `entry 52`, `splash 12`, `jets 1`,
`flight 1096`, `flight 16572`, `map --rendezvous 90` and
`track 2.78 ramp --menu`. For occasional hardware rounding variation,
see [first-frame controls](../restart/README.md#first-correct-metal-frame).

## Repeated readback

Use the offscreen replay path to check repeatability on one GPU. For a
moving capture, record the last frame at the end of the profiling run.

```sh
ASTRAL_EXPLORERS_PROFILE=360 ASTRAL_EXPLORERS_RECORD_FRAME=target/ascent.kfr "$bin" --capture target/ascent.png flight 45 >target/ascent.csv
MTL_DEBUG_LAYER=1 ASTRAL_EXPLORERS_VERIFY_REPLAY=1000 "$bin" --replay-frame target/ascent.kfr target/repeat.png
```

`ASTRAL_EXPLORERS_VERIFY_REPLAY` accepts 2 to 36,000 frames. It requires a replay
without profiling. Each draw uses the same scene data, cycles the normal
upload slots and waits for GPU completion. A single reusable readback is
compared against the first resolved BGRA8 image, including alpha. The first
difference stops the process with a nonzero status before PNG encoding.
The diagnostic gives the zero-based frame index, number of changed channels,
largest byte difference and first location in top-left pixel coordinates.
Even a change of one level fails. Readback and comparison are excluded from
the normal frame loop and timing measurements.
