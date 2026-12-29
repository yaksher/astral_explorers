#!/bin/sh
# Run before the window and after the last process. No file overwrites.
set -eu
date -u
uname -m
sysctl hw.model hw.physicalcpu hw.logicalcpu
uptime
top -l 2 -n 14 -s 1 -o cpu -stats pid,command,cpu,time
ps -A -o pid,pcpu,comm | grep -E 'cargo|rustc|saturn_crash|fast_work|astral|flight-tests' || true
date -u
