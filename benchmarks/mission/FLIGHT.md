# Flight checkpoints

Press **Esc** in flight or on the map, then click **Save Flight**. Wait for the saved
generation number. To load from a new launch or a later point in a
flight, open the menu and click **Load Flight**. The replacement stays in the menu.
Close it with **Esc**. If the pilot was paused or waiting at a maneuver
node, the ordinary pause or node controls still apply. Closing the menu
before a load completes cancels that request.

Loading restores the fleet and any walk or spacewalk in progress.
**Revert to Start** retries from the loaded state. **Revert to VAB**
leaves the current bay design and the previously parked world intact.
The manual flight slot lives in `~/Library/Application Support/Astral Explorers/Flight/v15/model199`.

KFS v15 adds the part of capsule shortening caused by a floor impact.
It uses a new manual flight directory. Older flight saves remain in their
original directories and cannot be loaded by this build. The solo world
format is unchanged.

## Solo world

**Return to Space Center** publishes the current suspended fleet in
`~/Library/Application Support/Astral Explorers/World/model199`. The game restores
this world on startup. A new launch or pilot change runs on a copy.
Returning to the center commits the copy, including changes to other
ships. A deletion or cull in the tracking station commits immediately
after confirmation. The storage thread publishes before replacing the
live world. Failure leaves the previous world and any active flight intact.

Each rotating KMS slot wraps `KMW`, version byte 1 and the KMR v6 input
recording. **Reset World** publishes an empty generation containing only
the four-byte header. The manual save, design files, ground exports and
rover runs stay independent. The world uses the same recording limits
and disk cache as a manual save. Only a manual save includes the
cockpit and map display settings.

## Fast startup and recovery

Each successful nonempty save also writes a disposable snapshot beside
its slot (`0.kmc` or `1.kmc`). The game selects and validates the KMS
slot first. It can then restore the fleet directly if the snapshot's
version, generation, complete recording and checksum match. A reset
always opens an empty world. A stale snapshot cannot select a slot or
override a damaged save.

Keep the `.kms` files when copying a world. Including the matching
`.kmc` files saves replay time. A missing or damaged cache triggers
one replay from launch and a cache rebuild. Disk write failures and
snapshots over 256 MiB leave the recording usable through replay.

[KMC v1](../../src/recording/cache.rs) stores the accepted simulation
and roster, including solver history and the controller clock. The
terrain journal is shared across ships. Part codes resolve through the
current catalogue and pilot code recompiles from source. Host timing,
search buffers and transient workspaces start fresh. Bump the cache
version for layout changes that do not already change the model.

## What a save contains

A pause sends a suspension command to the single physics writer, which
neutralizes held controls. Save requests travel through the same FIFO.
The writer copies the session only on request. Neither command history
nor performance counters have to be serialized for a normal display
update. File I/O, validation, replay and starting a replacement writer
run on the storage thread. The main thread polls one private receiver
and replaces the entire mission together at a frame boundary.

- The [KMR v6 recording](FORMAT.md) stores the initial designs, later fleet edits, the
  departure (including the body for an orbit start), the complete prefix
  of control ticks, commands, terrain edits and program source. Replay
  also reconstructs the solver history and any sleeping pilot program.
- The [boundary check](../../src/flight_state.rs) compares the replayed
  craft and debris with the original writer. It includes SI samples,
  attitude, angular momentum, coast epochs, topology, last collision
  and collision count, control state, mass, per-part stores, damage,
  gear, loads and terrain. KFS v15 checks axial shortening, both local components of each shell
  offset, four fin strokes, the section byte and a floor byte per folded profile.
  The floor byte counts 1/128 strokes at the base of a capsule. Other parts use zero.
  The section byte is 0 for a whole part, 1 for a fore half and 2 for an aft half. A booster uses three of the four bytes. It also checks the dynamics, parts and
  stores of other vessels and the release epoch of each debris body. While a pilot is outside, the check includes
  the EVA motion, boot position and velocity, facing, stride, thrust,
  suit mass and suit dynamics in an `EVA` block before the terrain.
  Seated runs omit that block. The check never feeds those readings
  back as forces or reissues impacts.
- The [display](../../src/flight_save.rs) stores the view, both cameras,
  sampled trail, focus, parent orbit display mode, maneuver nodes and selection, burn cue,
  translation key layout and instrument switches. Forecasts and
  instrument histories rebuild. Pointer drags, file requests and debug
  timers do not carry over. Graphics preferences stay with the app.

After a successful save or load, the current mission caches the latest
manual save in addition to the state used for reverts. Even a cache hit rereads the
current generation, checks the whole input log for equality, compares
the boundary and decodes the display. If both caches miss, replay
reports progress every 64 control ticks. Recovery time depends on
flight duration and complexity.

## KFS v15 layout and limits

A [KMS v1 slot](../../src/checkpoint.rs) wraps the three bytes `KFS` and
version byte 15, followed by three length-prefixed blobs in the order
above. The lengths are little-endian u32. KMR is bounded at 64 MiB and
24 hours of 60 Hz control ticks. The checked state can occupy at most
1 MiB. The display can occupy 256 KiB with up to 1,024 trail samples
and 4,096 maneuver nodes. Integers use fixed widths and floating point
values are little-endian f64. The state blob begins with mission seconds. It checks retained battery charges and parachute state against the replay.
The [map pose](../../src/chart_pose.rs) starts with one byte for parent orbits.
Value 0 draws each parent orbit in its own frame. Value 1 uses the frame
that rotates with the focused child's orbit. The loader rejects other values.

The flight, camera and trail store one [body ID](../../src/system.rs) per primary. Map focus values 0–3 select Self, Trajectory, System and Node. Node includes a zero-based u32 index independent of the selected burn. Value 4 follows the current target vessel. Values 5 and up select a body by its ID plus five. The map camera stores the requested angles and zoom and starts settled. The external flight camera resumes a zoom or frame change in progress. The loader rejects unknown IDs.
A recording limit stops further saves without stopping play.

The files `0.kms` and `1.kms` alternate. A short write or failed
checksum can fall back to the previous generation. A locked directory,
unreadable file, incompatible schema or catalogue, impossible replay or
different physical boundary reports an error and leaves the current
mission in place. Checkpoints require the same simulation model.
There is no conversion of earlier formats.

```sh
RUSTC_WRAPPER= cargo test --frozen --bin astral-explorers mission::files::
RUSTC_WRAPPER= cargo test --frozen --bin astral-explorers mission::save::
```

## Live flight timing

```sh
RUSTC_WRAPPER= ASTRAL_EXPLORERS_RELOADS=100 cargo test --frozen --release \
  --bin astral-explorers t09_live_flight_reloads -- --ignored --nocapture
```

The [measurement rows](reloads.csv.gz) are from an M3 Max with 36 GiB
on macOS 27.2.1 (26B131), Rust 1.95.0, release build. A live mission
uses its own temporary directory. In each scene the probe checks the
visible pose, requests a checkpoint back from the new writer and compares
the entire record with the original. All 801 operations matched. These
runs exclude rendering. The test polls for completion without waiting
for a display refresh. A player sees the result on the next menu frame.

Times are milliseconds. Request and publish measure caller work on
opposite sides of the file job. Total elapsed time includes scheduling.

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
checkpoint into an explicit directory. `saved-flight DIR` reconstructs
the latest checkpoint. Both normally close the menu to show the same
flight view. Use `--menu` to inspect the pause controls instead.

Use the current recording rather than stale absolute landing ticks:

```sh
cargo build --frozen --release --bin astral-explorers
python3 benchmarks/mission/checkpoint_images.py target/release/astral-explorers
python3 benchmarks/mission/checkpoint_images.py target/release/astral-explorers --case lune-map --case lune-end
```

Set `ASTRAL_EXPLORERS_PANEL=1` on the reference Mac to repeat at the
full panel size. The runner verifies the KMR v6 CRC, rate and tick bound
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
