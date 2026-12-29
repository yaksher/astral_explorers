#!/bin/bash
# Additional untimed checks on the distant rejection. Use the finished
# spin + wall controls as references, with fresh targets for all new code.
set -euo pipefail
d=benchmarks/encounters/strike/spin
x=$1
y=$2
revision=$3
mkdir "$y"
for role in guard-original guard-range tests trial-small trial-saturn shadow; do
    mode=saturn
    case "$role" in trial-small|shadow) mode=small;; esac
    p="$y/$role"
    bash "$d/export.sh" "$p" "$mode"
    if [ "$role" = guard-original ]; then
        bash "$d/install.sh" "$p"
    else
        bash "$d/install.sh" "$p" "$revision"
    fi
    case "$role" in
        guard-*)
            python3 -B "$d/distance.py" "$p"
            bash "$d/distance.sh" "$p" > "$p.log" 2>&1 ;;
        tests) bash "$d/tests.sh" "$p" > "$p.log" 2>&1 ;;
        shadow) python3 -B "$d/profile.py" "$p" shadow > "$p/fields.csv" ;;
    esac
done
for mode in saturn small; do
    ln -s "$(cd "$x/base-$mode" && pwd)" "$y/base-$mode"
done
bash "$d/wall.sh" "$x/base-small" "$y/bed" "$x/114f2fb7.patch" "$revision"
cp "$x/bed/base-small/control-1.csv" "$y/bed/base-small/"
bash "$d/build.sh" "$y/trial-saturn" saturn_crash > "$y/trial-saturn.build" 2>&1
for prefix in "" /bed; do
    z="$y$prefix"
    ref="$x$prefix"
    for arm in trial-small shadow; do
        bash "$d/build.sh" "$z/$arm" fast_work > "$z/$arm.build" 2>&1
    done
    WORKERS="1 2 4 5" bash "$d/control.sh" "$z/trial-small"
    cmp "$z/trial-small/control-1.csv" "$ref/base-small/control-1.csv"
    WORKERS="1 2 4 5" bash "$d/verify_shadow.sh" "$z/shadow" > "$z/shadow-sums.txt"
    bash "$d/resume.sh" "$z" "$ref/resume-base/1" > "$z/resume.log"
    cmp "$z/states.sha" "$ref/states.sha"
done
python3 -B "$d/run.py" check "$y" "$y/check-1-4" 1 4
python3 -B "$d/run.py" check "$y" "$y/check-2-5" 2 5
