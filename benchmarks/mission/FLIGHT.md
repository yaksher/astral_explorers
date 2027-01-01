# Flight checkpoints

Press **Esc** in flight or on the map, then click **Save Flight**. Wait for the saved
generation number. To load from a new launch or a later point in a
flight, open the menu and click **Load Flight**. The replacement stays in the menu.
Close it with **Esc**. If the pilot was paused or waiting at a maneuver
node, the ordinary pause or node controls still apply. Closing the menu
before a load completes cancels that request.

Loading restores the fleet and any walk or spacewalk in progress.
**Revert to Start** retries from the loaded state, including any practice
target. **Restart Scenario** repeats a fresh practice run from its initial
conditions. Each scenario has a manual save under `scenarios/<activity>`
in the flight directory. Formation, slow and fast approaches share the
rendezvous slot. Docking and station docking have their own slots.
**Revert to VAB** leaves the current bay design and the previously
parked world intact.
The **Home** manual slot lives in `Flight/v44/model465` under the game’s data
directory. On macOS this is `~/Library/Application Support/Astral Explorers`.
On iOS the game uses the app container’s Application Support directory
under `Astral Explorers`. Both flight and world slots use the current
[stock model revision](FORMAT.md#layout). Older model directories stay on
disk. Use **New World** to create a slot for the current model.

## Solo world

**New World** publishes an empty world before opening the space center.
**Load World** lists worlds with a checkpoint for the current model.
**Home** uses `World/v29/model465`. Other worlds use a `world-<name>`
subdirectory in each of the world and manual flight directories. For
example, the world **Horizon** keeps its fleet and its manual save in
separate `world-Horizon` folders. A failed load keeps the active
world available through **Resume**.

**Return to Space Center** saves the suspended fleet. A new launch or pilot change
runs on a copy. Returning to the center commits the copy, including changes
to other ships. Confirming a deletion or cull in the tracking station
commits it immediately. Pausing the tracking clock, leaving the station
or taking control also saves the new world time. The storage thread
publishes before replacing the live world. Failure leaves the previous
world and any active flight intact.

**Reset World** writes an empty generation, clearing the fleet and the
mission log. Manual saves, design files, other worlds and rover runs
stay independent. World v28 directories remain untouched on disk.

### Optional solo missions

At the space center choose **Missions** or press **M**. Click a mission
or use **1–3** or the arrow keys to read a briefing. Press **Enter** to
accept the next mission, then **Enter** again to open its assembly room.
Use any design. All parts and sandbox flights stay available.

1. **Runway climb.** Take off from the runway on Earth. In the Plane
   Hangar try **Load → Examples → Wren Trainer**. Press **Z** for full
   power and keep the controls centred. Return while airborne at least
   100 m above the ground.
2. **Earth orbit.** Launch a new craft from the pad or runway. Return
   in a bound Earth orbit with periapsis above 150 km and apoapsis
   inside Earth's sphere of influence. Try Saturn V with **Pilot** on.
   Return in the 185 km parking orbit before the transfer burn.
3. **Moon landing.** Launch again from Earth and return with your craft
   safely landed on the Moon. The [guided Saturn V flight](../../README.md#try-the-guided-lunar-flight)
   can complete the full descent.

Use **Esc → Return to Space Center** while the goal is met. Each
successful world save records the result for that launch. Open
**Missions** again to review the craft, attempt number and flight time
or to retry a missed goal with a new launch. If the runway is occupied,
use the tracking station to move or delete the parked aircraft.
Reverting discards the abandoned flight. Loading a manual save ends
eligibility for that attempt and leaves the world's mission log intact.
Piloting an existing craft, debug deployments, scenarios and multiplayer
cannot earn credit.

## Fast startup and recovery

Each `.kms` file contains a complete save. To copy a world or manual
flight, copy `0.kms` and `1.kms` if present, keeping their names. They
hold alternating generations. The [KMS v1 reader](../../src/checkpoint.rs)
checks the generation and CRC-32 and decodes the newest intact payload.
A short write or failed checksum allows fallback to the previous generation.
A locked directory, unreadable file, oversized record or incompatible
payload with a valid checksum reports an error.

Restoring a snapshot advances no physics and runs no commands. Normal solo
play uses `Session::new` and keeps no command history. Debugging and tests
can opt into [KMR v18 recording](FORMAT.md) with `Session::recorded`.
Saving a recorded session omits the log. Loading always leaves recording off.

## What a save contains

Opening the menu asks the physics writer to suspend the flight and
neutralize held controls. A save request follows that command on the
same FIFO. The writer copies the suspended session on request. The
storage thread handles file I/O, validates the snapshot and starts the
replacement flight writer on load. The main thread installs the new
mission at a frame boundary.

A [KSS v55 snapshot](../../src/recording/snapshot.rs) captures the fleet,
debris, terrain edits, mission clock, warp setting, pilot and vessel roster.
It preserves solver state, gimbal and hinge angles, damage, stores, sleeping pilot programs and any
EVA in progress. Each craft retains its automatic speed reference between
the [navball switch altitudes](../../README.md#read-the-instruments).
Custom panels retain their section coordinates and baked aerodynamic response.
Natural bodies keep their remaining mass, temperature and breakup state.
A restored fragment continues to ablate without splitting a second time.
Each custom engine retains its nozzle settings, mass,
pressure curve and mixture, including on a released stage. Tank splits
stay fixed when fuel networks separate. The terrain journal is
shared across ships. Part codes resolve through the current catalogue
and pilot code recompiles from source. Host timing, search buffers and
transient workspaces start fresh.

A manual save also stores the [display](../../src/flight_save.rs). This
includes the view, both cameras, map trail, exhaust history, focus, parent orbit
display mode, maneuver nodes and selection, burn cue, translation key
layout and instrument switches. Forecasts and instrument histories
rebuild. Pointer drags, file requests and debug timers do not carry over.
Graphics preferences stay with the app.

## Layout and limits

KMS v1 starts with the four bytes `KMS\x01` and a little-endian u64
generation. The payload follows. A little-endian u32 CRC-32 over all
preceding bytes ends the file.

- [World v29 (KMW)](../../src/world.rs) contains `KMW\x1d`, a little-endian
  u16 byte count, the [mission log](../../src/contracts.rs) encoded with
  bincode default options (up to 256 bytes) and an optional KSS snapshot.
  A reset has an empty log and no snapshot. The first mission can be
  accepted before a craft exists. Deleting the last craft retains the
  simulation, including terrain, time and debris, and all mission records.
- [Manual flight (KFS v44)](../../src/flight_save.rs) contains `KFS\x2c` followed
  by two blobs in order, the KSS snapshot and the display. Each blob starts
  with its own little-endian u32 byte count.

### KSS v55

Each crew can carry a [field survey](../../src/astronaut/survey.rs).
An unfinished walk saves site A and the distance walked on dry ground.
A complete pair records both sites and whether the pilot has filed them.
Each reading keeps its body, rotating surface direction, elevation and slope.
If the assigned pod is lost, a surviving walker keeps the readings and can
still move, but cannot add distance or file the report. LAN checkpoints
use ALC v13 for the same crew layout. The site command is solo only.

#### KSS v54

Each airbreathing engine stores its normalized drive as an additional
64-bit float alongside the governor state. This includes engines on
released stages. ALC v12 introduced the same data in
[LAN checkpoints](../../src/lan/checkpoint.rs). A cold engine starts at zero and a running
engine resumes at the saved drive, even during spool-down.

#### KSS v53

Since v53, detached landing gear keeps its contact geometry in the saved hull.
A rolling tyre and the nonrolling metalwork have distinct link types.
ALC v11 introduced the same hull in [LAN checkpoints](../../src/lan/checkpoint.rs).

#### Saved state

Each vessel stores a 64-bit appearance seed after its launch time. Pilot
switches move the seed with the roster entry. Flight forces and control
inputs are independent of this value.

Skewed shell records carry both transverse offsets. The flight keeps launch fittings and the runway hold state until ignition. Each part carries its deployment state in every reachable stage.

An [EVA pilot](../../src/astronaut.rs) keeps the current motion, stride
phase, pace, position, velocity and facing. While gripping, the saved
support identifies the hull, a space center structure or terrain. A grip
with no surface selected holds the hatch rail. The supported suit retains
its orientation, including on a ceiling. Suspending the flight clears the
[movement input](FORMAT.md#command-edges) and resets the requested pace to
trot. The snapshot retains the pilot's last gait until the next tick.
On resume the pilot keeps the grip until released.

During atmospheric EVA the snapshot preserves suit heating, pilot blackout
and personal parachute deployment. The [canopy controller](../../src/astronaut/canopy.rs)
retains heading, turn, pitch, flare strength and how much of the flare
is still available. The simulation recomputes the aerodynamic forces on
the next tick.

The snapshot preserves [individual part settings](FORMAT.md#command-edges)
including engine roles, thrust and steering limits, fuel flow priorities
and each adjustable separator's diameter, charge and reinforcement.
When [landing gear groups](../../src/flight/gear_groups.rs) move independently,
each group retains its own stroke.

A moving landing assembly stores its next obstruction in either direction. A blocked one keeps the direction of the pending command so it can continue when a joint moves the obstacle or a stage separates.

Each [tank wall](../../src/craft/weld.rs) stores its radius at mid-height and the change in radius per metre toward the nose. The latter is zero for a cylinder. After a weld breaks, the bearing calculation uses those dimensions to recover the clearance at both ends of the overlap.

When a pressure disk releases a rim that still overlaps the other hull, the [contact history](../../src/manifold.rs) stores the accepted time, body slots and both contact features. A matching projection in the next update can extend the recorded impulse and loss. A clear gap or a change of participants ends that connection. The saved identity is independent of the cached velocity estimates.

Each aerodynamic side stores forward and reverse wake thresholds and two directional masks for assemblies with up to 64 parts. The simulation rebuilds neither table on restore. Each thermal store retains eight temperatures in material coordinates, the peak and accumulated damage. The snapshot includes internal conductances and the four pairs of cells at each live fitting. The entire snapshot is limited to 256 MiB. Its fields appear in this order.

| Field | Encoding |
|---|---|
| Magic and version | Four bytes `KSS\x37` |
| Simulation model | Little-endian u32, [model ID](FORMAT.md#layout) 465 for stock or 466 with imported hardware |
| Catalogue stamp | Little-endian u32, stock manifest CRC-32 combined by XOR with the local manifest CRC-32 if imported parts are in use |
| Practice design | Little-endian u32 byte count followed by UTF-8 craft text up to 512 KiB. Practice flights retain the launch design. Other flights use zero bytes. |
| Suspended state | `(Run, Vec<Vessel>)` encoded with bincode 1.3 `DefaultOptions::new()`, little-endian with variable-length integers |

The loader checks the schema, simulation model, catalogue, suspension,
warp and vessel roster. The world slot also requires a fleet that can be
edited and rejects practice flights. Increment the KSS version when
changing the snapshot layout independently of the model.

### Manual display

The display can occupy 256 KiB with up to 1,024 map samples and 4,096
maneuver nodes. Integers use fixed widths and floating point values are
little-endian f64. Trail samples cannot extend past the saved mission time.
The [map pose](../../src/chart_pose.rs) starts with one byte for parent orbits.
Value 0 draws each parent orbit in its own frame. Value 1 uses the frame
that rotates with the focused child's orbit. The loader rejects other values.

The [exhaust history](../../src/trail_fx.rs) follows the map. A byte of 0
means no sample clock. A byte of 1 precedes the last observation time and
a u32 count of up to 384 parcels in deposition order. Each parcel uses 15
f64 values for time, duration, center, half-length vector, wind, radius,
opacity, smoke fraction and lifetime. The renderer derives the texture
seed from the time and rebuilds the incomplete interval at the nozzle.
The maximum history occupies 46,093 bytes. Only manual flights store it.

The final display byte stores help, data, joint loads, air forces and fine pitch/yaw in bits 0 through 4 respectively. The upper three bits must be zero. Fine steering changes the input sent to the simulation. Recordings and LAN already carry those proportional inputs.

The flight, camera and trail store one [body ID](../../src/system.rs) per primary. Map focus values 0–3 select Self, Trajectory, System and Node. Node includes a zero-based u32 index independent of the selected burn. Value 4 follows the current target vessel. Values 5 and up select a body by its ID plus five. The map camera stores the requested angles and zoom and starts settled. The external flight camera resumes a zoom or frame change in progress. The loader rejects unknown IDs.

```sh
RUSTC_WRAPPER= cargo test --frozen --bin astral-explorers mission::files::
RUSTC_WRAPPER= cargo test --frozen --bin astral-explorers mission::save::
RUSTC_WRAPPER= cargo test --frozen --bin astral-explorers mission::world::
RUSTC_WRAPPER= cargo test --frozen --no-default-features --lib recording::snapshot::
```

## World restore timing

```sh
RUSTC_WRAPPER= cargo test --frozen --release --bin astral-explorers \
  profile_world_restore -- --ignored --nocapture
```

The [probe](../../src/world_tests.rs) creates 3,000 single-pod craft in
orbit and saves the fleet to both slots in a temporary directory. It times
the same restore function the game uses at startup and prints the first
restore, 15 more samples and their median. The timings exclude fleet
creation, saving, renderer startup and drawing. To profile an existing
nonempty world, set
`ASTRAL_WORLD_COPY` to a directory containing its World v29 slot files.

## Live flight timing

```sh
RUSTC_WRAPPER= ASTRAL_EXPLORERS_RELOADS=100 cargo test --frozen --release \
  --bin astral-explorers t09_live_flight_reloads -- --ignored --nocapture
```

The [live probe](../../src/flight_file_tests.rs) uses impact, avoidance
and lunar recordings to prepare three starting snapshots outside the timed
loop. It measures **load** and **save** in a temporary directory with a
live writer. After each operation it checks the displayed pose and the
checkpoint bytes returned by the writer. Request and publish measure
caller work on opposite sides of the file job. Total time includes
scheduling. The test polls without waiting for a display refresh and
excludes rendering. A player sees the result on the next menu frame.

### Historical KFS v2 timing

The [archived measurements](reloads.csv.gz) used the earlier replay-based
loader on an M3 Max with 36 GiB on macOS 27.2.1 (26B131), Rust 1.95.0,
release build. All 801 operations matched. Times are milliseconds.

| Operation | Count | Request p99 | Publish p99 | Total p50 | Total p95 | Max total |
|---|---:|---:|---:|---:|---:|---:|
| Save | 300 | 0.0154 | 0.0128 | 3.980 | 4.736 | 7.797 |
| Cached load | 300 | 0.0222 | 0.0144 | 0.127 | 0.198 | 0.283 |
| Impact from disk | 100 | 0.0135 | 0.0159 | 9.800 | 9.949 | 10.193 |
| Avoidance from disk | 100 | 0.0111 | 0.0139 | 0.834 | 0.868 | 0.911 |

One uncached load of the lunar mission took 4,024.757 ms for 1,289,236
ticks. The request took 0.0247 ms and publication took 0.0101 ms.
This is a single observation. The test also repeated 100 warm loads
and saves for that mission. Resident memory started at 8.38 MiB,
reached 11.19 MiB and ended at 11.16 MiB. The readings are process
samples after each verification and exclude transient peaks. These
recordings use default views. The separate menu tests exercise a live
map with two burns, terrain edits, camera switches, stage cuts, a
parked warp and a different craft in the editor.

## Fresh process frames

`recording` takes a KMR file and an optional `--tick N`. It plays through
the commands on that boundary and keeps the trail flown so far. Omit the
tick to use the end. The optional `--save-flight DIR` writes a paused KFS
checkpoint into an explicit directory. `saved-flight DIR` loads the
latest snapshot. Both normally close the menu to show the same
flight view. Use `--menu` to inspect the pause controls instead.

Use the current recording rather than stale absolute landing ticks:

```sh
cargo build --frozen --release --bin astral-explorers
python3 benchmarks/mission/checkpoint_images.py target/release/astral-explorers
python3 benchmarks/mission/checkpoint_images.py target/release/astral-explorers --case lune-map --case lune-end
```

Set `ASTRAL_EXPLORERS_PANEL=1` on the reference Mac to repeat at the
full panel size. The runner verifies the KMR v18 CRC, rate and tick bound
before doing any capture, and selects the final two lunar ticks relative
to the current recording endpoint. The saved-flight process and recording
process must both produce the same complete KFR and PNG bytes. The older
absolute tick selections below are historical only.

The following zsh commands reproduced 13 pairs of identical KFR frame
records and identical PNG bytes at 3456 × 2234, 4× MSAA, on the M3 Max.
Each pair uses two separate processes. They cover both Kestrel cuts,
Lune entry, the start of the late debris contacts, the last controlled
step, landing and both ships on the approach, collision and miss paths.

```zsh
set -e
RUSTC_WRAPPER= cargo build --frozen --release --bin astral-explorers
bin=target/release/astral-explorers
root=$(mktemp -d)
export ASTRAL_EXPLORERS_PANEL=1
compare_flight_checkpoint() {
    local tape=$1 tick=$2
    shift 2
    local p="$root/$tape-$tick"
    ASTRAL_EXPLORERS_RECORD_FRAME="$p.kfr" "$bin" --capture "$p.png" \
        recording "benchmarks/mission/$tape.kmr" --tick "$tick" "$@" --save-flight "$p"
    ASTRAL_EXPLORERS_RECORD_FRAME="$p-copy.kfr" "$bin" --capture "$p-copy.png" \
        saved-flight "$p"
    cmp "$p.kfr" "$p-copy.kfr"
    cmp "$p.png" "$p-copy.png"
}
compare_flight_checkpoint lune 0
compare_flight_checkpoint lune 21662 --camera chase 1.4 --aero
compare_flight_checkpoint lune 65843 --loads
compare_flight_checkpoint lune 994604 --map 77 38 4 --node 16600 1 2 3 --focus-node
compare_flight_checkpoint lune 1287862
compare_flight_checkpoint lune 1289305 --camera locked 0.8
compare_flight_checkpoint lune 1289306
compare_flight_checkpoint formation 145 --map
compare_flight_checkpoint closing 31
compare_flight_checkpoint impact 7
compare_flight_checkpoint impact 68
compare_flight_checkpoint avoid 19 --map 43 39 2 --node 50 35 -8 4
compare_flight_checkpoint avoid 234
```
