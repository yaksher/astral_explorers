#!/bin/bash
# Reuse the single pinned nonincremental test recipe. Stop before building.
set -euo pipefail
old=benchmarks/encounters/rim-tick
d=dist/20-rim-coast
git diff --exit-code 60f61e1161de818a31152292e19b080f9fd9298f -- "$old"
python3 -B "$old/check.py"
sed 's/rim-tick/rim-coast/g' "$old/prepare.sh" | bash
