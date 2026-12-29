# Optional Apple silicon collision profile

This local experiment builds an instrumented trainer, a profile-guided
desktop release and an independent ordinary release. It leaves the usual
Cargo commands and app packages unchanged. The tool reads a pinned Git
commit, ignoring uncommitted game changes. It never installs a compiler,
downloads a component or uses a prior profile.

## Requirements

Use a trusted local commit, Apple silicon macOS, a working Metal development
environment, Python 3.11+, a real stable Rust toolchain directory with
adjacent rustc and cargo, its matching Rust llvm-tools distribution
(`llvm-profdata`, `llvm-ar`, `llvm-dis` and their libraries), and an offline
Cargo cache containing the locked dependencies. Tested with rustc 1.101.0
and LLVM 23.1.8. Use ordinary local Cargo configuration without target,
flag, linker, directory or build overrides. A different compiler can change
IR or diagnostic formats and requires a new audit. Reserve at least 3 GiB
free for one build. Keep the output directory private and previously
nonexistent. All ancestors must be trusted and the parent must exist.
Avoid percent signs in paths because LLVM expands them in profile names.

From the repository root with the two tool directories set explicitly,
choose a new destination for each attempt. This example selects the
original Moon practice release.

```sh
python3 -B tools/collision_pgo/test_build.py -v
python3 -Bu tools/collision_pgo/build.py \
  --revision b7be68861df16804e8f021db398f20d0155891eb \
  --rustc "$RUST_BIN/rustc" --llvm-bin "$LLVM_BIN" --output "$DEST"
```

Exit zero and the final `Verified build` line indicate build checks passed.
A failed or interrupted directory is diagnostic evidence only. Never
resume there. Preserve it and investigate the failure. The executable paths
under the destination are `trial/target/release/astral-explorers` and
`base/target/release/astral-explorers`. Use `source/content` with these
executables. For a local headless smoke test, use a new private home
and no imported catalogue.

```sh
mkdir "$DEST/mission-home"
HOME="$DEST/mission-home" ASTRAL_KSP_PARTS= ASTRAL_PHYSICS_THREADS=4 \
  ASTRAL_STOCK_PARTS="$DEST/source/content/parts.toml" \
  "$DEST/trial/target/release/astral-explorers" --mission
```

## Checks and limits

The wrapper logs each compiler argument, selecting the game by library
crate type and `src/lib.rs`. The main program shares its normalized crate
name. The training-only Saturn example enables Rust IR profiling with
the library under ThinLTO. It runs exactly 181 steps at each of 350 and
450 m/s with four configured workers. The merge explicitly lists those
two raw counter files. Driver-only records are counted separately.
Only the trial game library gets the profile-use flag. Compiler, source,
profile and input hashes are checked during the build. Both scored
arms use uninstrumented drivers, release settings and default features
with one Cargo job, locked offline dependencies and no incremental builds.

Inspect `versions.txt`, `tool.json`, `source.json`, `profile.json`,
`identity.csv`, `coverage.txt`, `raw/` and each arm's build log, compiler
arguments and IR extracts. Audit requires matching external inputs, linked
library paths and native objects, actual entry annotations on the hot
physics functions, matching control-flow hashes and explicit accounting for
missing counters with zero counts discarded. A source, compiler, feature or
build-flag change requires fresh training. A successful build still needs
simulation, save, replay, graphics and performance checks before use in a
release. See [23-profile-lunar](../../benchmarks/encounters/profile-lunar/README.md).
