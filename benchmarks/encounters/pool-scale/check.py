"""Sample only our untimed --trace children with Darwin proc_pidinfo."""
from host import *
import ctypes as ct
import time
import shutil

pidinfo = ct.CDLL('/usr/lib/libproc.dylib',use_errno=True).proc_pidinfo
pidinfo.argtypes = [ct.c_int,ct.c_int,ct.c_uint64,ct.c_void_p,ct.c_int]


def observe(p,n,path):
    ids = (ct.c_uint64*128)()
    info = ct.create_string_buffer(112)  # proc_threadinfo, 2 u64, 8 i32, 64 name bytes
    found = set()
    end = time.monotonic()+30
    while p.poll() is None and time.monotonic()<end:
        size = pidinfo(p.pid,6,0,ids,ct.sizeof(ids))
        if size<=0:
            continue
        assert size%8==0 and size<ct.sizeof(ids)
        names = []
        for thread in ids[:size//8]:
            if pidinfo(p.pid,5,thread,info,len(info))==112:
                names.append(info.raw[48:].split(b'\0')[0].decode())
        found.add((size//8,*sorted(names)))
        time.sleep(.004)
    (path/'pool.json').write_text(json.dumps(sorted(found)))
    expected = tuple(f'debris-{i}' for i in range(n)) if n>1 else ()
    assert any(tuple(x for x in group[1:] if x.startswith('debris-'))==expected
               and len(group)==group[0]+1 for group in found),found
    assert all(x in expected for group in found for x in group[1:] if x.startswith('debris-'))


if __name__=='__main__':
    assert identify()==json.loads((here/'identity.json').read_text())
    (root/'refs').mkdir()
    for case in cases:
        shutil.copyfile(prior/'run1/4'/(case+'.csv'),root/'refs'/(case+'.csv'))
    for case in cases:
        for n in (1,4,6,8):
            path = root/'checks'/case/str(n)
            launch(path/'trace',case,n,True,60,observe)
            print(case,n,(path/'trace/pool.json').read_text(),flush=True)
            launch(path/'work',case,n,False,60)
    assert identify()==json.loads((here/'identity.json').read_text())
    print('verified')
