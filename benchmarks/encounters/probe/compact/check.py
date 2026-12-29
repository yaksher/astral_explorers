"""Python-only checks. Exercises the dry tree and bounded transport, never the game."""
import io
import json
import sys
from unittest.mock import patch

import archive as a
import plan as p
import preload as t
from archive import require, sha


def rejects(call, *args):
    try:
        call(*args)
    except (ValueError, FileNotFoundError):
        return
    raise AssertionError('unexpected acceptance: '+str(call))


def archive_checks():
    raw = b'control\n' * 4096
    member, ref = a.encode(raw)
    require(a.decode(member, ref) == raw, 'valid transport')
    rejects(a.decode, member, dict(ref, raw_sha256='0'*64))
    rejects(a.decode, member, dict(ref, packed_sha256='0'*64))
    rejects(a.decode, member, dict(ref, raw=a.RAW+1))
    rejects(a.decode, member, dict(ref, raw=10))
    rejects(a.encode, b'')
    rejects(a.verify, raw, '0'*64)
    # Even if outer metadata is recomputed, malformed members must fail.
    for bad in (b'', member[:-1], member+b'x', member+member, member[:-1]+bytes([member[-1]^1])):
        rejects(a.decode, bad, dict(ref, packed=len(bad), packed_sha256=sha(bad)))
    with patch.object(a, 'RAW', len(raw)-1):
        rejects(a.encode, raw)
        rejects(a.decode, member, ref)
    with patch.object(a, 'PACKED', len(member)-1):
        rejects(a.decode, member, ref)
        rejects(a.encode, raw)
    rejects(a.bounded, a.HISTORY/'missing-case.raw', a.RAW)
    rejects(a.bounded, a.HISTORY/'controls.csv', 5)
    require(a.histories() == json.loads((p.HERE/'histories.json').read_text()), 'archive pins')
    print('verified historical raw and compressed bytes, controls and negative streams')


def terrain_checks(trees, manifest):
    rows = json.loads(manifest)['terrain']
    require(len(rows) == 23 and sum(r['size'] for r in rows[:21]) == 45787516, 'maps')
    # One in-memory wire. All edits are to this synthetic copy alone.
    wire = io.BytesIO()
    for item, block in zip(rows, t.verified_blocks(p.SOURCE, rows), strict=True):
        require(wire.tell() == item['offset'], 'terrain offset')
        wire.write(block)
    require(wire.tell() == t.TOTAL, 'wire length')
    wire.seek(0)
    t.check_wire(wire, rows)
    rejects(t.check_wire, wire, rows[::-1])
    rejects(t.check_wire, wire, rows[:-1])
    wire.write(b'x')
    wire.seek(0)
    rejects(t.check_wire, wire, rows)
    wire.truncate(t.TOTAL-1)
    wire.seek(0)
    rejects(t.check_wire, wire, rows)
    wire.seek(0, 2)
    wire.write(block[-1:])
    wire.seek(0)
    t.check_wire(wire, rows)
    # Earth, Moon and Mars have the same size.
    width = rows[0]['size']
    wire.seek(0)
    earth, moon = wire.read(width), wire.read(width)
    require(earth != moon and width == rows[1]['size'], 'substitution fixture')
    wire.seek(0)
    wire.write(moon)
    wire.write(earth)
    wire.seek(0)
    rejects(t.check_wire, wire, rows)
    for tree in trees.values():
        require(b'terrain::preload();\n    compact_case::main()' in tree['src/lib.rs'], 'first operation')
        atlas, landing = tree[t.ATLAS], tree[t.LAND]
        require(atlas.count(b'Atlas::new(checked(') == 21 and
                atlas.count(b'=> &maps[') == 21 and landing.count(b'Tile::new(') == 2, 'map counts')
        require(b'include_bytes!' not in atlas+landing and b'unsafe' not in atlas+landing, 'preload')
        require(b'include_bytes!("../../../content/terrain/titan.sea")' in
                tree['src/terrain/atlas/titan.rs'].read_bytes(), 'Titan must remain embedded')
        require(atlas.split(b'impl Body {',1)[1] ==
                (p.SOURCE/t.ATLAS).read_bytes().split(b'impl Body {',1)[1], 'atlas math')
        original = (p.SOURCE/t.LAND).read_bytes().split(b'/// North-up,',1)[1]
        for slot in (b'REGION',b'DESCENT'):
            original = original.replace(slot+b'.',slot+b'.get().unwrap().').replace(b'&'+slot,slot+b'.get().unwrap()')
        require(landing.split(b'/// North-up,',1)[1] == original, 'tile math')
    rejects(t.replace_once, 'missing','hook','x')
    rejects(t.replace_once, 'hook hook','hook','x')
    print('verified eager terrain order, byte identities, accessors and wire faults')


def check_paths(name, out, trees, manifest):
    for invalid in ('../escape','/tmp/x','x/y','x..','.',name):
        rejects(p.destination, invalid)
    require(p.destination(name,False) == out, 'verify path')
    # Isolated filesystem traps. No writes through links, even to earlier outputs.
    p.reserve()
    trap = p.destination(sys.argv[2])
    trap.mkdir(mode=0o700)
    (trap/'broken').symlink_to(trap/'absent')
    (trap/'alias').symlink_to(out)
    with patch.object(p,'FOLDER',trap):
        rejects(p.destination, 'broken')
        rejects(p.destination, 'alias')
        rejects(p.destination, 'alias',False)
    with patch.object(p,'FOLDER',trap/'alias'):
        rejects(p.destination,'new')
    # An existing output, or a link even to an otherwise empty directory, fails.
    (trap/'empty').mkdir()
    (trap/'linked').symlink_to(trap/'empty')
    (trap/'occupied').mkdir()
    (trap/'occupied/file').touch()
    rejects(p.fresh_dir, trap/'linked')
    rejects(p.fresh_dir, trap/'occupied')
    p.fresh_dir(trap/'empty')
    rejects(p.check, out, trees, manifest+b'x')
    drift = {role:dict(files) for role,files in trees.items()}
    drift['observer']['src/debris.rs'] += b'x'
    rejects(p.check, out, drift, manifest)
    with patch.dict(p.PROGRAMS,{p.DRIVER:'0'*64}):
        rejects(p.verify_inputs)
    with patch.dict(p.DEPS,{'ordinary':'0'*64}):
        rejects(p.verify_inputs)
    require(not p.disk(1024*a.MIB)['above_floors'] and not p.disk(10**13)['execution_enabled'], 'gate')
    print('verified source and executable drift, confinement and disk refusal')


def check_roles(out, trees, manifest):
    data = json.loads(manifest)
    require(sha(manifest) == '9a49907ba23c64b9f958ebb6d4f8cb5c1e088d8806c0261817fc07e93271d83c',
            'expected dry plan')
    require(data['off'] == str(p.OFF) and data['excluded_control'] == str(p.POOL) and
            p.PROGRAMS[p.OFF] != p.PROGRAMS[p.POOL], 'control selection')
    argv = data['recipe']['argv']
    require(not data['recipe']['execution_enabled'] and argv.count('--extern') == 5 and
            argv.count('--emit=link') == 1 and argv[argv.index('-o')+1] == '@ROLE@/bin/saturn_crash'
            and not any(s in ' '.join(argv) for s in ('libastral','host.o','audio.o',
                                                       'incremental','save-temps'))
            and not any(s.startswith(('profile-generate','profile-use')) for s in argv), 'arguments')
    obs, census = trees['observer'], trees['census']
    require(b'ledger::claim()' in obs['src/debris_parallel.rs'] and
            b'AUDIT.lock()' in census['src/debris_parallel.rs'] and
            b'ledger::' not in census['src/debris_parallel.rs'], 'role separation')
    for role, files in trees.items():
        original = (out/('overlay' if role=='observer' else 'audit')/p.SYMBOL).read_bytes()
        require(files[p.SYMBOL].replace(b'pub(crate) fn main()', b'fn main()') == original and
                b'#[path = "common/crash_trace.rs"]' in original, 'fixture main')
        for name in ('examples/common/crash_trace.rs','examples/saturn-v.craft'):
            require((out/role/name).read_bytes() == (p.SOURCE/name).read_bytes(), 'example asset')
    print('verified exact recipe, hooks, separate census and off identities')


if __name__ == '__main__':
    require(len(sys.argv)==3, 'expected prepared name and a fresh test name')
    out = p.destination(sys.argv[1],False)
    names = p.verify_inputs()
    trees, manifest = p.layout(out,names)
    p.check(out,trees,manifest)
    require((trees,manifest) == p.layout(out,names), 'nondeterminism')
    check_roles(out,trees,manifest)
    terrain_checks(trees,manifest)
    archive_checks()
    check_paths(sys.argv[1],out,trees,manifest)
    print('offline checks passed')
