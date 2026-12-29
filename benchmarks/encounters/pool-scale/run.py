"""Single reserved launch sequence. Do not invoke for evidence replay."""
from datetime import datetime
from host import *
import shutil
import time


def check():
    controls(root)
    assert identify()==json.loads((here/'identity.json').read_text())
    assert shutil.disk_usage(root).free>1200*1024**2
    print('verified',flush=True)


if __name__=='__main__':
    check()
    if sys.argv[1:]==['check']:
        sys.exit()
    assert len(sys.argv)==3 and sys.argv[1]=='reserved'
    start = datetime.fromisoformat(sys.argv[2]).timestamp()
    end = start+100
    path = root/'series'
    assert (path/'preflight.log').stat().st_size
    (path/'runs').mkdir()
    delay = start-time.time()
    assert 0<=delay<=100
    time.sleep(delay)
    try:
        for item in rows(here/'order.csv'):
            assert shutil.disk_usage(root).free>1152*1024**2
            assert time.time()<end-5
            print('launch',*item.values(),time.time(),flush=True)
            launch(path/'runs'/item['launch'],item['case'],item['workers'],False,end-time.time()-3)
            print('ok',item['launch'],time.time(),flush=True)
    finally:
        check()
    assert time.time()<=end
    print('complete',time.time(),flush=True)
