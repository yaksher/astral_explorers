#!/bin/sh
# Offline reductions only. Stock and deposition readers have separate builds.
set -eu
A=benchmarks/encounters/strike/audit
B=${1:?give the producer root}
O=${2:?give the audit output root}
test -x "$O/sample"
test -x "$O/blanket-reader/sample"

for k in stock refit wall blanket extras refit-extras; do
    echo "Checking $k"
    reader="$O/sample"
    extra=""
    stock=""
    case "$k" in
        stock) stock=--stock ;;
        blanket) reader="$O/blanket-reader/sample" ;;
        *extras) extra=--extras ;;
    esac
    out="$O/$k/reports"
    python3 -B "$A/review.py" "$reader" "$B/$k" "$O/$k" $extra $stock --verify "$A/$k/inputs.csv"
    python3 -B "$A/spans.py" "$reader" "$B/$k" "$out" $extra
    python3 -B "$A/ground_intervals.py" "$reader" "$B/$k" "$O/$k" $extra
    if [ -z "$extra" ]; then
        python3 -B "$A/support.py" "$reader" "$B/$k" "$out"
        if [ "$k" != blanket ]; then
            python3 -B "$A/incident.py" "$reader" "$B/$k/ground-normal" "$out/response.csv"
        fi
    fi
done
python3 -B "$A/rims.py" "$O/sample" "$B" "$O"
python3 -B "$A/lens.py" "$O/sample" "$B" "$O"
python3 -B "$A/compare.py" "$A" "$B/prior" "$B/prior-extras" "$O/prior.csv"
python3 -B "$A/compare.py" "$A" "$B/source-observed" "$B/source-phases" "$O/source.csv"
for k in stock refit wall blanket extras refit-extras; do
    diff -ru "$A/$k" "$O/$k/reports"
done
cmp "$O/rims.csv" "$A/rims.csv"
cmp "$O/prior.csv" "$A/prior.csv"
cmp "$O/source.csv" "$A/prior.csv"
