"""Relink stock and changed Metal host against exactly the same Rust objects."""
from pathlib import Path
import json
import subprocess

root = Path(__file__).resolve().parents[3]
lab = root/'target/metal'
source = lab/'source'
source.mkdir(exist_ok=True)
link = json.loads((lab/'link.json').read_text())
stock = subprocess.check_output(['git','show','f3ccbff8:native/host.m'],cwd=root).decode()
trial = (root/'native/host.m').read_text()

def build(name, text):
    host = source/(name+'.m')
    host.write_text(text)
    obj = source/(name+'.o')
    subprocess.run(['clang','-O3','-fobjc-arc','-fmodules-cache-path=target/module-cache',
                    '-fblocks','-Inative','-c',host,'-o',obj],check=True,cwd=root)
    repl = {'HOST_OBJECT':obj,'EXECUTABLE':lab/name}
    subprocess.run(['ld',*(repl.get(a,a) for a in link)],check=True,cwd=root)

if __name__=='__main__':
    build('stock',stock)
    build('trial',trial)

def probe(text, candidate, verify=False):
    opening = '    char *dst=buf.contents;' if candidate else '    if(bytes)memcpy(buf.contents,p.shapes,bytes);'
    end = '    BOOL outside=p.scene[2]!=0;'
    assert text.count(opening)==text.count(end)==1
    code = '''
    size_t sceneryBytes=p.patchCount*81*32+(p.treeCount+p.spriteCount)*32;
    size_t moved=sceneryBytes;
'''
    if candidate:
        text = text.replace('    metal_store_scenery(', '    moved=metal_store_scenery(')
    if not verify:
        code += '    uint64_t startCopy=clock_gettime_nsec_np(CLOCK_THREAD_CPUTIME_ID);\n'
    text = text.replace(opening,code+opening)
    if verify:
        extra = '''
    uint64_t elapsed=0;
    // Match every bound region to its incoming CPU packet. Padding is not drawn.
    if((p.patchCount && memcmp(dst,p.terrain,p.patchCount*81*32)) ||
       (p.treeCount && memcmp(dst+layout.trees,p.trees,p.treeCount*32)) ||
       (p.spriteCount && memcmp(dst+layout.sprites,p.sprites,p.spriteCount*32)) ||
       (poseBytes && memcmp(dst+layout.poses,p.flex,poseBytes)) ||
       (shapeBytes && memcmp(dst+layout.shapes,p.shapes,shapeBytes)) ||
       (glyphBytes && memcmp(dst+layout.glyphs,p.letters,glyphBytes)) ||
       (effectBytes && memcmp(dst+layout.effects,p.effects,effectBytes)))abort();
'''
    else:
        extra='    uint64_t elapsed=clock_gettime_nsec_np(CLOCK_THREAD_CPUTIME_ID)-startCopy;\n'
    extra += r'''
    fprintf(stderr,"transfer,%d,%llu,%zu,%zu,%zu,%zu,%zu,%zu,%zu,%zu,%zu,%zu,%llu\n",
        idx,(unsigned long long)p.sceneryRevision,p.patchCount,p.treeCount,p.spriteCount,
        p.shapeCount,p.letterCount,flexCount,p.effectCount,sceneryBytes,moved,total,
        (unsigned long long)elapsed);
'''
    return text.replace(end,extra+end)

if __name__=='__main__':
    build('verify',probe(trial,True,True))
    build('copy-stock',probe(stock,False))
    build('copy-trial',probe(trial,True))
    build('forced',probe(trial.replace('idx,p.sceneryRevision,layout','idx,0,layout'),True,True))
