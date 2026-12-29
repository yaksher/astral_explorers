#!/bin/bash
# Put only this candidate's files in a disposable 745014cf export.
set -euo pipefail
[ ! -e "$1/.git" ] && [ -f "$1/Cargo.toml" ] || exit 1
git archive "${2:-da99c757e98f0ca870d13290200e7152faed7723}" src/ground.rs src/ground/spin.rs src/contact.rs src/debris.rs | tar -xf - -C "$1"
