# KMR v18 flight recordings

Use `Session::recorded(craft, start)` to capture a flight from launch for
debugging or testing. `Session::new` and `Session::from_snapshot` leave
recording off. [World and flight saves](FLIGHT.md) store the suspended
simulation directly, even when created during a recording. The limits
below apply only to KMR files.

A recording holds the initial designs and the command stream consumed
by one 60 Hz [pilot](../../src/pilot.rs). It contains no camera, display
cadence, worker timing, file paths or regenerated events. Use it with
the same simulation model. Changes to control or physics semantics
that invalidate a recording require a new model revision. An incompatible
wire layout requires the next format number.

```sh
RUSTC_WRAPPER= cargo test --frozen --no-default-features --lib recording::
```

## Layout

All integers and IEEE 754 values use little-endian byte order. A blob
has a u32 byte count followed by exactly that many bytes. There is no
padding. The whole file is limited to 64 MiB.

| Field | Type | Content |
|---|---|---|
| Magic and version | 4 bytes | `KMR\x12` |
| Units | 12 bytes | ASCII `m \|kg\|s \|rad` |
| Rate, model | 2 × u32 | 60 Hz. Model 465 for native parts only, model 466 when either vehicle uses imported hardware. Both use [dry floors for isolated spaceport impacts](../../tracker/20.md#landing-in-dry-impact-bowls-and-entering-connected-pools). |
| Part catalogue | u32 | IEEE CRC-32 of the stock manifest bytes loaded at launch, XOR with the CRC-32 of the local manifest when either vehicle uses imported hardware |
| Ticks | u32 | Number of running control ticks, at most 5,184,000 |
| Pilot, target | 2 blobs | UTF-8 craft designs (KSP7 radial, KSP8 with mirror groups, KSP9 with struts, KSP10 with configurable wings, KSP11 with gimbal limits, KSP12 with custom engines, KSP15 with adjustable tanks, adapters and boosters in decimal metres, KSP16 with an axial root index, KSP17 with custom airfoils, KSP18 with ailerons, KSP19 with configurable fuselages, KSP20 with deployable fairings, KSP21 with stack separator diameter in metres, charge in grams and reinforcement in percent, KSP22 with surface seats, KSP23 with deployment state, KSP24 with fuselage offsets, KSP25 with automatic or manual launch supports), each at most 512 KiB. Empty target for solo flight and the stock Saturn pair |
| Start | u8 + optional u8 | 0 seated pad, 1 orbit, 2 splash, 3 formation, 4 closing, 5 impact, 6 pad with manual boarding, 7 eastbound runway at idle, 8 armed docking approach, 9 meteor watch, 10 asteroid flyby, 11 powered station rendezvous, 12 hypervelocity (8 km/s), 13 Saturn V impact (500 m/s), 14 Saturn V impact (250 m/s), 15 vertical Moon impact, 16 angled Moon impact, 17 Moon landing. Only tag 1 is followed by a [body ID](../../src/system.rs) byte. |
| Edges | blob | At most 63 MiB less 64 bytes. See below |
| Checksum | u32 | IEEE CRC-32 over all preceding bytes |

An orbit start uses the body ID from the world catalogue. The decoder
rejects unknown IDs. Starts 3–5, 8, 11 and 12 include a target design.
Of those starts, only 11 launches the target as a second powered vehicle with its own
roster row. Both ports start armed, with 1.5 m clearance and a closing
speed of 0.075 m/s. Start 12 uses the same passive target layout as
start 5 and aims for an 8 km/s intercept after eight seconds of coasting.

Starts 13 and 14 reuse the stock lunar pilot design for both ships and
require an empty target blob. The two roster entries are the incoming
pilot followed by the parked ship. Setup settles the parked ship for one
1/60 s step, then places the inverted pilot a metre above it. The writer
starts paused at tick zero. An ordinary Pause edge releases it.

Starts 15 and 16 require the stock capsule and dry tank
(`KSP7 0 AaBa` with both tank propellants zero) and an empty target.
Both start paused at tick zero. Velocity relative to the rotating surface
is 8 km/s, measured straight into the local slope for 15 and split into
4.8 km/s normal and 6.4 km/s tangent for 16. The single practice vessel's
name distinguishes the approaches in a snapshot, including after breakup.

Start 17 requires [Eagle](../../src/flight/moon_landing.rs) alone and an
empty target. It opens paused at tick zero, with the engine ready at
zero throttle and the legs stowed. The pilot starts 120 m above the
[surveyed Moon](../../content/terrain/landing.md), tilted 10° and
descending at 6 m/s relative to the rotating ground.

The tick limit covers 24 hours of continuous control at 60 Hz.
Mission time can advance faster under warp or stop partway through a
tick. A pause consumes no ticks. An exhausted recording reports a
limit error and leaves the pilot in control.

## Command edges

Each edge starts with a u32 completed tick count and a u8 command tag.
Counts never decrease and must be at most the file's tick count.
The payload immediately follows the tag. Flags are u8 values 0 or 1.
Vectors are three f64 values in X, Y, Z order. Maneuver directions and
velocity changes use the same inertial axes as the simulation.

| Tag | Meaning | Payload |
|---:|---|---|
| 0–3 | Stage, cancel warp, resume node, toggle pause | None |
| 4 | Menu suspension | Flag |
| 5 | Change warp step | Up flag, physics flag |
| 6 | Select warp | Time-warp flag, u8 index into that mode's rates |
| 7–9 | No map action, warp to epoch, cancel | Tag 8 alone takes a finite nonnegative f64 in seconds |
| 10–14 | Gear, SAS, reaction control, priority, autopilot | None |
| 15 | Attitude hold | u8 selector below |
| 16–17 | Clear, set maneuver target | Tag 17 takes a vector in m/s with finite squared length |
| 18 | Cycle reference | None |
| 19 | Throttle | f64 from 0 to 1 inclusive |
| 20 | Sticks | Seven signed bytes in −1, 0, 1 for pitch, yaw, roll, throttle and translation X, Y, Z followed by two signed bytes in −127 to 127 for proportional yaw and pitch |
| 21 | Terrain | Complete TER v7 blob with its ordered excavations, including tag 2 troughs with a second endpoint of three f64 values |
| 22 | Pilot program | u64 expected topology revision and UTF-8 source blob up to 8,192 bytes |
| 23–26 | Board, exit for EVA, brake suit, grip or release a surface or rail | None |
| 27 | Name the initial vessel | Printable ASCII title blob, 1–48 bytes |
| 28 | Launch into the current world | Title blob, craft design blob, u32 model, u32 catalogue stamp, u8 orbit body (255 for pad, 254 for runway; no boarding on the runway), boarding flag |
| 29–31 | Select craft, delete craft, delete debris | u32 index in the corresponding list |
| 32 | Cull debris | u32 count to keep, oldest-first flag |
| 33 | Reduce manual physics warp due to load | u8 index from 0 to 3 on the physics ladder |
| 34 | Resolved suit input | Vector in hatch, local or grip axes, or direct canopy input. Squared length at most 3, plus rounding tolerance. |
| 35 | Docking port | u8 intent, 0 close, 1 arm, 2 release. Capture is a simulation event. |
| 36 | Fire | One shot along the bore of each ready cannon |
| 37 | Robotic joint | u32 permanent hardware ID (set bit 31 for Pivot pitch) then u8 goal, 0 to 100 percent or 255 to brake |
| 38 | Jettison payload fairing | No payload |
| 39 | Part control | u32 permanent hardware ID, u8 action and one value byte as defined below |
| 40 | Suit pace (`SuitPace`) | u8 selector, 0 walk, 1 trot, 2 gallop. Other values are invalid. |
| 41 | Jump (`Command::Jump`) | No payload |
| 42 | Pull the personal parachute (`Command::SuitChute`) | No payload |
| 43 | Log the current EVA survey site (`Command::LogSite`) | No payload. The writer checks support, motion and distance. Boarding files a completed pair. Solo only. |

For tag 39 the [flight writer](../../src/flight/part_control.rs) resolves the
hardware ID on the current craft at dispatch. If the part has separated,
the command has no effect. Landing gear moves as a symmetry group.

| Action | Meaning | Value |
|---:|---|---|
| 0 | Engine | 0 deactivate, 1 activate |
| 1–3 | Thrust limit, gimbal limit, control authority | 0 to 100 percent |
| 4 | Engine role | 0 main, 1 reaction, 2 shared |
| 5 | Fuel flow priority | Signed byte from −10 to 10 |
| 6 | Landing gear group | 0 retract, 1 deploy |
| 7–12 | Decouple, jettison fairing, arm parachute, arm charge, fire beam, fire cannon | 0 |
| 13 | Deployable assembly | 0 stow, 1 deploy |

On each flight tick, divide each proportional axis by 127, add it to the
matching digital axis and clamp the result to [−1, 1]. Positive yaw turns
right and positive pitch raises the nose. A release sends zero on both
proportional axes. EVA uses only the digital axes of tag 20.

With every ship clamped, an explicit time selection (tag 6) advances the
world at the selected rate, including 1×. Cancel warp (tag 1) restores
the idle pad clock. The tracking station uses these existing commands.

When recording, the writer emits tag 33 at the completed tick. It can only lower a
manual physics selection. During playback the same edge sets the rate
and shows the reason without measuring the replay machine's performance.

Fleet changes after naming require a suspended world. Selection exchanges
the chosen slot with the first. Deletion keeps the remaining order. An
empty roster retains terrain, time and debris until the next launch.
Each new design checks its own catalogue and model before replay.

Start 6 places a pilot on the access arm when the design has an eligible
command pod. The walk uses control ticks while mission time stays at zero.
During EVA, tag 20 supplies X, Y and Z from digital yaw, throttle and
pitch respectively. Tag 34 supplies those axes directly. The most recent
of the two commands applies. For walking and jetpack flight the desktop
resolves camera motion into right, up and outward axes at the hatch.
When the hatch is lost, the suit uses local east and up to orient those axes.
Only the launch pad provides an automatic ladder. It uses Y.

Tag 26 catches a reachable handrail, hull, building or steep terrain.
The simulation selects the support at the recorded tick. While gripping,
X moves sideways and Z moves toward the pilot's head along the surface.
The pilot carries these axes around edges, independent of camera rotation.
Y has no effect. The next grip command releases the hold. A free suit joins
the shared spacecraft simulation and leaves it on grip or boarding.

Tag 40 sets the pace on foot and while gripping, independently of direction.
Trot is the default. Suspension clears the held axes and restores trot.
Replay uses these commands to reconstruct stride and support changes.

Tag 41 starts a jump. In midair the pack uses the same X and Z axes as
walking. Y controls vertical thrust, with **Shift** for up and **Ctrl**
for down. Pressing **G** sends tag 26 to catch a surface within reach.

Tag 42 arms the personal parachute while the pilot is airborne. The
simulation determines when the canopy opens. An attempt to pull the
chute during blackout has no effect, even after the pilot wakes up.

With the canopy open, tag 34 carries direct line controls independent of
the camera. Positive X turns right (**D**) and negative X turns left (**A**).
Positive Z drives forward (**W**). Negative Z brakes or flares (**S**).
The canopy ignores Y. During a glide, the ordinary warp commands select
physics rates up to 16×. Each 60 Hz writer tick advances the selected number
of ordinary suit steps. Check the pilot and approach limits after each step.

Hold selectors 0 through 11 are inertial, stability, maneuver,
target, anti-target, prograde, retrograde, normal, anti-normal,
radial out, radial in and upright.

## Recording and replay

Record when the writer dispatches a command. Preserve FIFO order at
equal tick counts, including an input the controller ultimately ignores.
Re-evaluate that decision against the same state. An event such as a
cut or impact is an outcome and is never applied a second time.

[Recording::decode](../../src/recording.rs) checks layout, checksum,
commands and ordering before playback. Playback constructs the launch
state and dispatches all tick-zero commands. Each advance steps exactly
once and then drains that boundary's commands, including commands at
the final tick. A requested step while parked is an error. Read
`Flight::collision_starts()` on the writer before advancing again.

Clone a playback to restore a checkpoint in memory. Branching takes
control with only the consumed prefix. Resuming a KMR recording replays
the file from launch and can be cancelled every 64 ticks. Reconstruction
time therefore depends on the recorded flight. The tests cover all tags,
short and malformed inputs, a control program, fractional warp, terrain,
cuts, rendezvous, boarding, EVA, cancellation and branching.
