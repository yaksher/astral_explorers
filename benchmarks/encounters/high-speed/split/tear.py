"""Probe three retry rules in one throwaway executable, including real split_wall."""
from pathlib import Path
import os
import subprocess
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent/'pair'))
from probe import prepare, replace


def export(dest):
    src = prepare(dest)/'src'
    transient = src/'transient.rs'
    marker = '        let refine = coupled.is_none() && initial > 0. && !stack.joints.iter().any(|j| j.reseated);'
    replace(transient,marker,'''        let mode = std::env::var("FAST_ARM").unwrap();
        let refine = coupled.is_none() && initial > 0. && match mode.as_str() {
            "stock" => false,
            "v2" => true,
            "guard" => !stack.joints.iter().any(|j| j.reseated),
            _ => unreachable!(),
        };''')
    marker = "                    let closing = -spring.orientation * next.translation.dot(j.normal);"
    replace(transient,marker,'''                    let next = if mode=="v2" && j.reseated {
                        next - j.rest(state)
                    } else { next };
''' + marker)
    # Keep actual simulation and diagnostics. Replace test verdicts
    # because the historical alternatives fail the final assertions.
    text = transient.read_text()
    begin = text.index('            assert_eq!(s.damage, 1.);', text.index('fn t04_fast_pair_fixed'))
    end = text.index('        }\n    }\n}',begin)
    text = text[:begin]+'''            eprintln!("SEAM,{reversed},{reseated},{d},{limit},{h},{spent},{},{},{},{}",
                s.damage,s.pulse_work,s.pulse_loss,pending[0].joules);
''' + text[end:]
    begin = text.index('        assert_eq!(s.damage, 1.);', text.index('fn t04_fast_pair_one_reseated'))
    end = text.index('        bincode::serialize(&frame)',begin)
    text = text[:begin]+'''        eprintln!("MIXED,{budget},{},{},{},{},{},{}",
            s.damage,times.len(),times[0],s.pulse_work,s.pulse_loss,pending[0].joules);
''' + text[end:]
    transient.write_text(text.replace('    assert_eq!(run(0.), run(1.));','    eprintln!("MATCH,{}",run(0.)==run(1.));'))
    with (src/'intercraft/fast_pair.rs').open('a') as f:
        f.write((HERE/'tear.rs').read_text())


def run(binary, dest):
    with dest.open('x') as f:
        for arm in ('stock','v2','guard'):
            for test in ('inspect_real_tear','t04_fast_pair_'):
                result = subprocess.run([binary.resolve(),test,'--test-threads=1','--nocapture'],
                                        env=dict(os.environ, FAST_ARM=arm,ASTRAL_PHYSICS_THREADS='1'),
                                        check=True,timeout=20,stderr=subprocess.PIPE,text=True)
                assert result.stderr
                for line in result.stderr.splitlines():
                    print(arm,line,sep=',',file=f)


if __name__=='__main__':
    if len(sys.argv)==2:
        export(Path(sys.argv[1]))
    else:
        run(*map(Path,sys.argv[1:]))
