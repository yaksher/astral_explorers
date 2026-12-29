"""Inventory of declarations, from Git objects only. Deliberately pin the grammar input."""
from collections import defaultdict
from pathlib import Path
import re
import subprocess

BASE = "4078fbfcd03e6b4f4e0fced4ee103f73a124cc91"
TREE = "555781314adf91e255c6d3046e7fbaf99765d6ff"
PLAN = "31f3925a71636216f538e054e9ced043fb52ef585266c67d8503b6423e5c6831"
HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[3]


def require(ok, msg):
    if not ok:
        raise ValueError(msg)


def git(*args, data=None):
    return subprocess.check_output(['git', *args], cwd=ROOT, input=data)


def sources():
    import hashlib
    require(git('rev-parse', BASE+':src').decode().strip()==TREE, 'source drift')
    plan = git('show', BASE+':benchmarks/encounters/probe/visibility/plan.md')
    require(hashlib.sha256(plan).hexdigest()==PLAN, 'plan drift')
    rows = git('ls-tree','-r',BASE,'src').decode().splitlines()
    blobs = {line.split()[3]:line.split()[2] for line in rows if line.endswith('.rs')}
    data = git('cat-file','--batch',data=''.join(h+'\n' for h in blobs.values()).encode())
    offset, result = 0, {}
    for name,h in blobs.items():
        end = data.index(b'\n',offset)
        oid,kind,n = data[offset:end].decode().split()
        require((oid,kind)==(h,'blob'),name)
        offset = end+1+int(n)
        result[name[4:-3]] = data[end+1:offset].decode()
        offset += 1
    return result


def split(text):
    level = start = 0
    parts = []
    for i,c in enumerate(text+','):
        if c in '({[<':
            level += 1
        elif c in ')}]>':
            level -= 1
        elif c==',' and not level:
            if text[start:i].strip():
                parts.append(text[start:i].strip())
            start = i+1
    require(level==0,text)
    return parts


def fields(text):
    style = text[:1]
    fs = {}
    for i,t in enumerate(split(text[1:-1])):
        skip = '#[serde(skip)]' in t
        t = re.sub(r'#\[[^\]]+\]\s*','',t)
        t = re.sub(r'^pub(?:\([^)]*\))?\s+', '', t)
        if style=='{':
            k,_,v=t.partition(':')
            require(k.isidentifier() and v, t)
        else:
            k,v=str(i),t
        require(k not in fs,k)
        fs[k] = ('!' if skip else '') + ' '.join(v.split())
    return fs


def declarations(src):
    types = {}
    for mod,text in src.items():
        cleaned = re.sub(r'//[^\n]*','',text)
        for m in re.finditer(r'(?m)^(?:pub(?:\([^)]*\))?\s+)?(struct|enum|type) (\w+)\s*([({=;])',cleaned):
            kind,name,style = m.groups()
            start = m.end()-1
            if style=='=':
                value = cleaned[start+1:cleaned.index('\n',start)].strip().removesuffix(';')
            elif style==';':
                value=''
            else:
                level = 1
                end=start+1
                while level and end<len(cleaned):
                    c = cleaned[end]
                    level += (c in '({')-(c in ')}')
                    end+=1
                value = cleaned[start:end]
            types[mod+'.'+name] = (kind,value)
    # Body is emitted by the system! macro from a closed variant list.
    body=src['system'].split('\nsystem! {',1)[1].split('\n}',1)[0]
    types['system.Body']=('enum','{'+','.join(re.findall(r'(?m)^    (\w+) \{',body))+'}')
    return types


def parse(kind,text):
    if kind=='type':
        return {'':{'0':text}}
    if kind=='struct':
        return {'':fields(text)}
    out={}
    for var in split(text[1:-1]):
        var = re.sub(r'#\[[^\]]+\]\s*','',var)
        m = re.fullmatch(r'(\w+)\s*(.*)',var,re.S)
        name,body=m.groups()
        require(not body or body[0] in '({=', var)
        out[name] = fields(body) if not body.startswith('=') else {}
    return out


BUILTIN = set('bool u8 u16 u32 u64 u128 i8 i16 i32 i64 i128 usize isize f64 f32 String str Vec Box Option Arc OnceLock Weak Range NonZeroU16 static POINTS'.split())
LINK = {
    ('contact','Piece'):'encounter.Piece',('panels','Section'):'panels/section.Section',
    ('craft','Pose'):'craft/transform.Pose',('craft','Mount'):'craft/transform.Mount',
    'Instance':'craft.Instance', 'Recovery':'recovery.Recovery',
    'Hull':'contact.Hull', 'Body':'system.Body', 'Parked':'ground.Parked',
    ('debris','History'):'feedback.History',('thermal','Link'):'thermal/grid.Link',
    ('transient','Stack'):'structure.Stack',('transient','Block'):'tree_solve.Block',
    ('structure','Spring'):'transient.Spring',('wall','Panel'):'craft/weld.Panel',
    ('airframe','Shell'):'fairing_air.Shell',('airframe','Panel'):'panels.Panel',
}


def walk(src,roots):
    declarations_by_key = declarations(src)
    names = defaultdict(list)
    for key in declarations_by_key:
        names[key.split('.')[1]].append(key)
    todo = list(roots)
    paths, unknown = {}, {}
    while todo:
        key=todo.pop()
        if key in paths:
            continue
        mod=key.split('.')[0]
        kind,text=declarations_by_key[key]
        variants=parse(kind,text)
        paths[key]=variants
        for fs in variants.values():
            for v in fs.values():
                for t in re.findall(r'\b[A-Za-z_]\w*(?:::\w+)*',v):
                    typ=t.split('::')[-1]
                    if typ in BUILTIN:
                        continue
                    target=LINK.get((mod,typ),LINK.get(typ))
                    if not target and mod+'.'+typ in declarations_by_key:
                        target=mod+'.'+typ
                    if not target and len(names[typ])==1:
                        target=names[typ][0]
                    if target:
                        todo.append(target)
                    else:
                        unknown[key+' '+t] = names[typ]
    return paths, unknown
