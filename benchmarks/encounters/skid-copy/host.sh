#!/bin/bash
# Keep only process names and whole-host readings. Never record arguments.
set -euo pipefail
date -u
/usr/sbin/sysctl hw.model hw.logicalcpu hw.activecpu
/usr/bin/pmset -g therm
/usr/bin/pmset -g batt
/usr/bin/pmset -g | grep -E 'lowpowermode|powermode|Active Profiles|Power'
df -k .
/usr/bin/top -l 5 -s 1 -n 0 | grep 'CPU usage'
/bin/ps -A -o pcpu=,ucomm= | LC_ALL=C sort -rn | awk 'NR<=15 || $2 ~ /^(rustc|cargo|skid_time|saturn_crash|astral-explorers|ld|clang)$/'
date -u
