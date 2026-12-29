"""Check each deterministic field and endpoint, retaining even discrepant output."""
import math
from capture import *

def frame(out, ref, replay):
    for file in ['frame.kfr','frame.png']:
        assert (out/file).read_bytes() == (ref/file).read_bytes(), (out,file)
    png = (out/'frame.png').read_bytes()
    assert struct.unpack_from('>II',png,16) == (3456,2234)
    if replay:
        assert (out/'replay.png').read_bytes() == png
        print(out.relative_to(root),digest(out/'frame.kfr'),digest(out/'frame.png'))

def timeline(out, case, replay=False):
    ref = root/'checks/base'/case/'timeline'
    frame(out, ref, replay)
    log = (out/'frames.csv.err').read_text()
    assert 'Apple M3 Max offscreen output 3456x2234, scene 3456x2234, depth 3456x2234, 4x MSAA' in log
    assert 'thermal state 0, low power 0' in log
    steps, hosts = rows(out/'steps.csv'), rows(out/'frames.csv')
    fixture = rows(helper/f'{case}.csv')
    assert len(steps) == len(hosts)+30 == cases[case]+30 == len(fixture)+29
    for i, row in enumerate(steps,-30):
        exact = fixture[max(0,i+1)]
        assert int(row['frame']) == i
        assert all(row[key] == exact[key] for key in row if key not in
                   ('frame','step_ns','step_cpu_ns')), (out,i,row,exact)
        assert int(row['step_ns']) > 0 and int(row['step_cpu_ns']) > 0
    for i, (row, expected) in enumerate(zip(hosts,rows(ref/'frames.csv'),strict=True)):
        assert int(row['frame']) == i and int(row['in_flight']) == 1
        assert all(math.isfinite(float(v)) for v in row.values())
        assert all(float(row[k]) == 0 for k in ['visible','target_ms','presented_ms','interval_ms'])
        assert all(float(row[k]) > 0 for k in ['callback_ms','gpu_ms','end_to_end_ms','callback_cpu_ms'])
        assert row['patches'] == expected['patches'], (out,i,row['patches'],expected['patches'])
        if abs(float(row['end_to_end_ms'])-33.33)>0.000001:
            assert int(row['hitch']) == (float(row['end_to_end_ms'])>33.33)
    return steps[30:], hosts

if __name__ == '__main__':
    identity()
    for arm in arms:
        path = root/'checks'/arm
        mission = (path/'mission/mission.txt').read_bytes()
        assert mission == (root/'checks/base/mission/mission.txt').read_bytes()
        assert b'Moon   Landed' in mission
        for case in cases:
            p = path/case
            timeline(p/'timeline',case,True)
            frame(p/'direct',root/'checks/base'/case/'direct',True)
            if case in ('500','250'):
                scene = root/'scene'/arm/case
                frame(scene,root/'scene/base'/case,True)
                # Direct paused practice and replay display different HUD shapes/glyphs.
                def scene_data(directory):
                    raw = (directory/'frame.kfr').read_bytes()
                    assert raw[:4] == b'KFR\x19'
                    start = 404
                    for stride in (12,20):
                        start += 4 + stride*struct.unpack_from('<I',raw,start)[0]
                    return raw[:404],raw[start:-4]
                assert scene_data(scene) == scene_data(p/'direct')
            if case != 'lune':
                assert (p/'timeline/frame.png').read_bytes() == (p/'direct/frame.png').read_bytes()
                a,b = [(p/name/'frame.kfr').read_bytes() for name in ['timeline','direct']]
                assert a[:20] == b[:20] and a[28:-4] == b[28:-4]  # except resident mesh revision and CRC
