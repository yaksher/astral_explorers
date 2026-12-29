# Reproducing the three-way strike comparison

Use the repository root. The measured runtime was
`25136534195e54fc415ea2ce9c08ab4260d4bd85`. The later desktop regressions
in `d1f699d7` are test-only. The two offline evidence deltas came from
`8e5d361a` and `01ef9e64`. Their rejected runtime parents are absent, as
are the scheduler, retry, blanket and extrapolated-contact experiments.
The source retains the original orbital propagator and thermal paths.

Use a fresh output path, cached locked Cargo dependencies, Python 3.11+
(the audit needs at least 3.10 and these build checks use
`hashlib.file_digest`), Bash and GNU timeout. These commands were checked
with Homebrew Python on Apple silicon.

```sh
export PATH=/opt/homebrew/bin:$PATH CARGO_BUILD_JOBS=1 CARGO_INCREMENTAL=0
export CARGO_NET_OFFLINE=true RUSTC_WRAPPER= ASTRAL_KSP_PARTS=
rev=25136534195e54fc415ea2ce9c08ab4260d4bd85
d=benchmarks/encounters/strike
p="$d/combined"
x=target/strike-integration
bash "$p/build.sh" "$x" "$rev"
python3 -B "$p/compare.py" check "$x"
python3 -B "$p/compare.py" identity "$x"
```

The three arms use separate exports and fresh targets **for each of the
two executables**. Base is `745014cf`. Wall starts with the entire combined
commit, restores only contact, ground and debris from `4348c9c2` and omits
the new spin module. The build script checks those are exactly the four
spin paths and reconstructs the actual combined files using the reviewed
[overlap resolution](../spin/wall.sh). Final includes both `da99c757`
and `969b1b7d`. The smaller controls expose only the frozen scene constructors
and the reach helper with the [existing fixture driver](../../high-speed/work/fixture.py).
Each recorded source digest is SHA-256 of the sorted Python JSON map
of exported input paths to SHA-256 after fixture setup, excluding the
generated target and compiler output. Cargo's actual executable path,
freshness, features and optimization level and the spin and wall paths
in the dependency file are checked separately.

For each build, run the two parked stacks at 500 and 250 m/s for 181
requests and the flying control at 120 m/s for 1,200. Use one additional
process per arm for the fixed sequence of eight small-pair and eight
ground bursts. At each of 1, 4, 2 and 5 physics workers compare state
digests against each arm's own history and require equal nonclock columns
from a second call. Require exact wall and final equality, and compare the
large cases independently with the previous [per-tick reference](../../high-speed/work/ticks.csv).
The 71 smaller rows have their own epochs, work counts and hit histories.
Baseline differences are confined to the post-interruption normal strike.

## Timings

Reserve exclusive host time and inspect load and process samples before
starting. Keep every other build, profile, test and GPU task stopped.
Run **only** the clock command during measurement. Each executable performs
one full unscored warmup per input, then 60 scored processes per input.
Random seed 230453 shuffles workloads within blocks and assigns each of
the six arm orders exactly ten times per workload. All processes use four
physics workers. The launch order log and output for every process remain
available, including warmups. Every clocked process must reproduce the
appropriate arm's nonclock columns. Probe output and trace clocks are
excluded from estimates.

```sh
sh "$d/bed/preflight.sh" > "$x/before.log"
python3 -B "$p/compare.py" clock "$x"
sh "$d/bed/preflight.sh" > "$x/after.log"
python3 -B "$p/compare.py" identity "$x"
python3 -B "$p/reduce.py" pack "$x" "$x/raw.zip"
python3 -B "$p/reduce.py" read "$x/raw.zip" "$x/reduced"
```

To recheck the saved measurements without any builds or timings, run
`python3 -B "$p/reduce.py" read "$p/raw.zip" target/strike-results`.
The reducer checks the complete order, warmups, worker controls, row
counts, tick indices and nonclock histories before computing nearest-rank
tails and order-stratified paired savings. Both comparisons use the same
final observation in a given block. Intervals are 2.5 and 97.5 percentiles
of 10,000 whole-block bootstrap draws of median percentage savings.
Maximum is the single worst observation over all 60 runs. Counts use
strict comparisons against 16.67 and 33.33 ms as displayed. The short
strikes have only three to five calls per process, so p95 and p99 both
equal the burst peak.

## Untimed checks

```sh
bash "$p/resume.sh" "$x"
python3 -B "$d/audit/controls.py" "$x/pairs" --collect
bash "$p/geometry.sh" "$x/bed" /path/to/bed-output "$rev"
bash "$d/loads/profile.sh" target/loads-follow "$rev"
python3 -B "$p/phase_summary.py" target/loads-follow/phase | cmp - "$p/phases.csv"
```

The original [profile export](profile.zip) contains the phase tables,
control rows and nine observer traces. [Ground checkpoint comparisons](ground-controls.csv),
[full Run digests](states.sha) and [shadow digests](shadow.sha) list the
corresponding results. [Test program hashes](checks.sha) identify the
actual binaries in the retained verification tree. [Tape hashes](tapes.txt)
give the file followed by the baseline and refreshed SHA-256 values.
Check all four measurement archives and the final tank script with
`(cd "$p" && shasum -a 256 -c archive.sha)`.

For the second argument of the geometry script use a complete
[bed reproduction](../bed/reproduce.sh) at the producer revision,
or the retained `/private/tmp/astral-20-strike-bed-745014cf-08b/target/bed`.
Only stock, plain, extras and the reference observer are reused there.
The new candidate exports are private and the reference is read-only.
The [408-input check](../audit/compare.py) verifies all fields against
the nominal and shifted pins before any prior geometry results are used.
The pair check copies the current checkout, so run it against the
combined source with no newer runtime edits. The shadow compares each
recorded lunar pose and wall check with clearance disabled and enabled.
The phase profile separately exports a new reference and a diagnostic
version of the exact same commit.

## Practice and recording regression commands

The six [normal recording fixtures](../../../mission/README.md#strike-practice-and-node-warp)
were regenerated with the frozen release examples. The following commands
also include the desktop-only regression added after the runtime commit.
Use a separate command for each test invocation. The synthetic imported
catalogue setup is described in the [save log](../../../../tracker/33.md#high-speed-recordings-and-saves).

```sh
export CARGO_TARGET_DIR="$PWD/$x/headless"
cargo test --frozen --release --no-default-features --lib --tests -- --test-threads=1
cargo test --frozen --release --no-default-features --lib million_ -- --include-ignored --test-threads=1 --nocapture
ASTRAL_KSP_PARTS="$PWD/$x/catalogue/parts.toml" cargo test --frozen --release --no-default-features --lib -- --ignored installed_lan_join_checks_the_imported_joint_model installed_catalogue_is_required_only_for_tapes_using_local_hardware --test-threads=1

export CARGO_TARGET_DIR="$PWD/$x/desktop" CARGO_INCREMENTAL=1
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_PROFILE_TEST_OPT_LEVEL=1
mkdir "$x/live"
ASTRAL_FLASH_TEST_FRAMES="$PWD/$x/live" cargo test --frozen --bin astral-explorers -- saturn_strike reversible_on_the_same_live --test-threads=1 --nocapture
cargo test --frozen --lib --bin astral-explorers -- --test-threads=1
cargo test --frozen --bin astral-explorers -- --ignored lan_cannot_send_a_solo_step t10_menu_host_join_park_leave_and_rejoin_the_same_ship --test-threads=1
ASTRAL_PHYSICS_THREADS=1 python3 -B "$d/scene/verify.py"
for n in 2 4 5; do
    mkdir "$x/scene-$n"
    (cd "$x/scene-$n" && ASTRAL_PHYSICS_THREADS=$n "$CARGO_TARGET_DIR/strike-check/compare" --exact compare_parked)
    cmp "$x/scene-$n/parity.csv" "$CARGO_TARGET_DIR/strike-check/parity.csv"
done
```

The native frame replay commands use the UI frames that the tests
recorded on the **same** paused writer. For the Saturn pair the file
prefix is the speed and the request count is one. For Rendezvous the
prefix is the completed request count, 480.

```sh
cargo build --frozen --bin astral-explorers
app="$CARGO_TARGET_DIR/debug/astral-explorers"
"$app" --capture "$x/picker.png" scenarios --saturn
for speed in 500 250; do
    "$app" --capture "$x/$speed.png" saturn "$speed" --tick 1 --paused
    "$app" --capture "$x/$speed-hidden.png" saturn "$speed" --tick 1 --paused --hide-flashes
done
for tag in 500 250 480; do
    for view in shown hidden restored; do
        "$app" --replay-frame "$x/live/$tag-$view.kfr" "$x/live/$tag-$view.png"
    done
    cmp "$x/live/$tag-shown.kfr" "$x/live/$tag-restored.kfr"
    cmp "$x/live/$tag-shown.png" "$x/live/$tag-restored.png"
done
```

For the six separate clock captures use the local MoltenVK installation.
For the two LAN commands allow loopback sockets. These optional tests ran
outside the performance windows.

```sh
export CARGO_PROFILE_TEST_OPT_LEVEL=0 CARGO_PROFILE_DEV_OPT_LEVEL=0 CARGO_INCREMENTAL=0
export CARGO_TARGET_DIR="$PWD/$x/visual" SDL_VIDEODRIVER=offscreen
export VK_DRIVER_FILES=/usr/local/share/vulkan/icd.d/MoltenVK_icd.json
mkdir -p target/warp-check
for scene in pilot map station; do
    for scale in 70 120; do
        ASTRAL_WARP_CAPTURE=$scene ASTRAL_WARP_SCALE=$scale cargo test --frozen --features vulkan --bin astral-explorers capture_million_warp -- --ignored --test-threads=1
    done
done
export CARGO_TARGET_DIR="$PWD/$x/lan"
cargo test --frozen --no-default-features --features server --test headless_server -- --ignored --test-threads=1
cargo test --frozen --no-default-features --features server --lib t10_only_a_clock_brake -- --ignored --test-threads=1
```

## Isolated tank near miss

Reuse the same verified fast_work executables and stock controls.
Run the trace check before reserving a second window. A new process
runs 75 repeats of this one scene at four workers in each arm of each
of 30 blocks. Seed 454075 shuffles the six orders five times each.
Trace calls, warmups and timed calls are retained separately. Only
repeats 5–74 enter the warm estimates. The first repeat and repeats
1–4 show startup independently. All times for this reduction are µs.

```sh
python3 -B "$p/tank_clear.py" check "$x" "$x/tank-clear"
sh "$d/bed/preflight.sh" > "$x/preflight-tank.log"
# During the separate reserved slot only
python3 -B "$p/tank_clear.py" clock "$x" "$x/tank-clear"
sh "$d/bed/preflight.sh" > "$x/postflight-tank.log"
python3 -B "$p/compare.py" identity "$x"
python3 -B "$p/tank_clear.py" pack "$x/tank-clear" "$x/tank.zip"
python3 -B "$p/tank_clear.py" read "$x/tank.zip" "$x/tank-reduced"
```

For offline verification substitute [tank-clear/raw.zip](tank-clear/raw.zip)
in the final command. The reducer checks 1,125 trace rows for exact
state and work matches and all 33,750 timing rows for nonclock parity.
The same whole-block bootstrap method applies to the isolated series.

The **final confirmation** uses the same verified release files and the
same script with `--long` on each command and independent paths
`$x/tank-long`, `$x/tank-long.zip` and `$x/tank-long-reduced`. Before
measurement we fixed seed 453405, ten of each order, 60 triples and 405
repeats per process. Run in its own window. Check 6,075 trace rows
and 364,500 measured or warmup rows. The 400 retained repeats in each
process yield 2,000 calls. A bootstrap draw samples 60 whole triples.
The [second archive](tank-long/raw.zip) can be reduced offline with
`python3 -B "$p/tank_clear.py" read "$p/tank-long/raw.zip" target/tank-long-results --long`.
No data from the original suite or the shorter confirmation enter these
estimates.
