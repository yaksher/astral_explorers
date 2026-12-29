#!/bin/bash
# Offline archive verification. Does not run the simulation.
set -euo pipefail
d=$(cd "$(dirname "$0")" && pwd)
mkdir "$1"
out=$(cd "$1" && pwd)
for arm in prefix claim; do
  reports="$d"
  if [ "$arm" = claim ]; then reports="$d/claim"; fi
  mkdir "$out/$arm"
  tar -xf "$reports/rows.tar.xz" -C "$out/$arm"
  cmp "$out/$arm/identity.csv" "$reports/identity.csv"
  python3 -B "$d/analyze.py" "$out/$arm" "$out/$arm/review"
  for table in summary blocks effect; do
    cmp "$out/$arm/review/$table.csv" "$reports/$table.csv"
  done
  echo "$arm release rows match"
done
