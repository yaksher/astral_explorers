#!/bin/bash
# Link the existing checkpoint probes to both actual libraries. No timed outputs.
set -euo pipefail
x=$1
python3 -B - "$x" <<'PY'
from pathlib import Path
import sys
x = Path(sys.argv[1])
spin = Path('benchmarks/encounters/strike/spin')
examples = (x/'source/examples').resolve()
s = (examples/'mission_replay.rs').read_text().split('    let rates = [24, 60, 120, 144];')[0]
s = s.replace('"common/thread_clock.rs"', f'"{examples}/common/thread_clock.rs"')
s = s.replace('"vernier.craft"', f'"{examples}/vernier.craft"')
s += """    for (label, case) in ["lune", "formation", "closing", "impact", "avoid"].iter().zip(cases) {
        let restores = replay(&case, 60, true);
        println!("verified {label} {} ticks {restores} restores", case.tape.ticks());
    }
    ground::check();
}
"""
s += f'mod ground {{ include!("{spin.resolve()}/resume.rs"); pub fn check() {{ main(); }} }}\n'
(x/'replay.rs').write_text(s)
link = (spin/'resume.sh').read_text().replace('$d/resume.rs', str(x/'replay.rs'))
link = link.replace('timeout -k 2 30 "$out/resume" "$out/$n"',
                    'timeout -k 2 135 "$out/resume" "$out/$n" | grep -v " ms p50=" > "$out/$n.log"')
(x/'link.sh').write_text(link)
PY
bash "$x/link.sh" "$x"
cmp benchmarks/encounters/strike/combined/states.sha "$x/states.sha"
for arm in base trial; do
    for n in 1 2 4 5; do
        p=$x/resume-$arm/$n
        cmp "$x/resume-base/1.log" "$p.log"
        grep ' ContactGroup ' "$p.log" | cmp - benchmarks/mission/contacts.txt
        for tape in "$p"/*.kmr; do cmp "benchmarks/mission/${tape##*/}" "$tape"; done
        echo "$arm $n"
        grep -E '^verified |^lune touchdown' "$p.log"
    done
done
