"""Create append fragments only. Never write to a source checkout."""
from collections import defaultdict
import hashlib
import shutil
import sys
from schema import BASE, HERE, PLAN, ROOT, TREE, declarations, parse, require, sources, split, walk

SOURCE = "12e58d53bde705db904a17c33af4fa3b02ecb1bfe66bf182c1a15c5736561bf2"


def pin(src):
    raw = b''.join(k.encode()+b'\0'+v.encode()+b'\0' for k, v in sorted(src.items()))
    require(hashlib.sha256(raw).hexdigest() == SOURCE, "source drift")


def inventory(src):
    types = declarations(src)
    graph, unknown = walk(src, ['debris.Debris'])
    require(not unknown, str(unknown))
    rows = ['module.type\tkind\tvariant\tfields in source order (! means serde skip)']
    for key in sorted(graph):
        kind, body = types[key]
        require('#[cfg' not in body, key)
        for variant, fields in graph[key].items():
            items = ' | '.join(f'{name}: {ty}' for name, ty in fields.items())
            rows.append(f'{key}\t{kind}\t{variant or "-"}\t{items or "-"}')
    return '\n'.join(rows)+'\n'


def visitor(key, kind, variants):
    ty = key.split('.')[1]
    out = [f'impl crate::restore::Exact for {ty} {{',
           '    fn same(&self, b: &Self, c: &mut crate::restore::Check) {']
    if key == 'structure.Structure':
        out.append('        c.interior(&*self.stacks, &*b.stacks);')
    if key == 'transient.PreparedTree':
        out.append('        c.interior(self, b);')
    if kind == 'enum':
        out.append('        match self {')
    for var, fields in variants.items():
        tag = key+('::'+var if var else '')
        def pattern(side):
            name = 'Self'+('::'+var if var else '')
            if not fields:
                return name
            named = ', '.join(f'{field}: {side}{i}' for i, field in enumerate(fields))
            return name+' { '+named+' }'
        if var:
            out.extend([f'            {pattern("x")} => {{',
                        f'                let {pattern("y")} = b else {{ panic!("{tag} variant") }};',
                        '                c.leaves += 1;'])
        else:
            out.extend([f'        let {pattern("x")} = self;', f'        let {pattern("y")} = b;'])
        for i, field in enumerate(fields):
            out.append(('                ' if var else '        ')+
                       f'c.child("{tag}.{field}", {i}, x{i}, y{i});')
        if var:
            out.append('            }')
    if kind == 'enum':
        out.append('        }')
    return '\n'.join(out+['    }', '}'])+'\n'


def render(src):
    pin(src)
    require(inventory(src) == (HERE/'fields.tsv').read_text(), 'field inventory drift')
    types = declarations(src)
    graph, unknown = walk(src, ['debris.Debris'])
    require(not unknown, str(unknown))
    parts = defaultdict(str)
    parts['append/src/lib.rs'] = 'mod restore;\n'
    parts['new/src/restore.rs'] = (HERE/'exact.rs').read_text()
    for key in sorted(graph):
        kind = types[key][0]
        if kind != 'type':
            mod = key.split('.')[0]
            parts['append/src/'+mod+'.rs'] += visitor(key, kind, graph[key])
    for mod, template in [('debris','serial'), ('intercraft','refine'), ('contact','shape'),
                          ('transient','owners')]:
        parts['append/src/'+mod+'.rs'] += (HERE/(template+'.rs')).read_text()
    parts['append/src/structure.rs'] += 'pub(crate) use transient::RestoreFactors;\n'
    # Every Flight field is a separate integration obligation. A roster pass
    # alone must never clear the complete-world gate.
    envelope = parse(*types['flight.Flight'])['']
    rows = ['flight_field\ttype\tcheck']
    for name, ty in envelope.items():
        check = {'time':'exact', 'debris':'exact + alias gate',
                 'companions':'count only, contents OPEN'}.get(name, 'OPEN')
        rows.append(f'{name}\t{ty}\t{check}')
    parts['envelope.tsv'] = '\n'.join(rows)+'\n'
    open_rows = ['owner\tfield\ttype\tcheck']
    for key in ('intercraft.Workspace', 'companion.Companion', 'companion.InertHull',
                'manifold.History', 'manifold.Handoff', 'intercraft/rest.Supports',
                'terrain/edits.Terrain', 'terrain/edits.Journal', 'terrain/edits.Grid'):
        raw = split(types[key][1][1:-1])
        fields = parse(*types[key])['']
        require(len(fields) == len(raw), key)
        for (name, ty), attr in zip(fields.items(), raw):
            require('#[cfg' not in attr.replace('#[cfg(test)]', ''), key+'.'+name)
            status = 'OPEN (test only)' if '#[cfg(test)]' in attr else 'OPEN'
            open_rows.append(f'{key}\t{name}\t{ty}\t{status}')
    parts['obligations.tsv'] = '\n'.join(open_rows)+'\n'
    parts['inputs.sha256'] = ''.join(
        hashlib.sha256(text.encode()).hexdigest()+f'  src/{mod}.rs\n'
        for mod, text in sorted(src.items()))
    for name in parts:
        if name.endswith('.rs'):
            parts[name] = f'\n// UNCOMPILED private restoration check for {BASE}\n'+parts[name]
    return dict(parts)


def write(label):
    require(label.isascii() and label.isalnum(), 'fresh alphanumeric label required')
    dest = ROOT/'target'/'restore'/label
    require(dest.resolve() == dest and not dest.exists(), 'unsafe path or existing output')
    parts = render(sources())
    manifest = [f'base {BASE}', f'src {TREE}', f'plan {PLAN}', 'UNCOMPILED, envelope OPEN']
    manifest.extend(hashlib.sha256(text.encode()).hexdigest()+'  '+name
                    for name, text in sorted(parts.items()))
    parts['pins.txt'] = '\n'.join(manifest)+'\n'
    amount = sum(len(text.encode()) for text in parts.values())
    require(amount < 512*1024 and shutil.disk_usage(ROOT).free > 1025*1024**2, 'space guard')
    dest.mkdir(parents=True)
    for name, text in parts.items():
        path = dest/name
        path.parent.mkdir(parents=True, exist_ok=True)
        with path.open('x') as f:
            f.write(text)
    print(len(parts), 'files,', amount, 'bytes. UNCOMPILED. Flight envelope OPEN.')


if __name__ == '__main__':
    require(len(sys.argv)==2, 'usage: generate.py LABEL')
    write(sys.argv[1])
