"""Decode only the impact-only TER7 subset of these fixtures."""
import math
import struct

def read(p):
    data = p.read_bytes()
    assert data[:4] == b"TER\x07"
    n=struct.unpack_from("<I",data,4)[0]
    cuts=[]
    for i in range(n):
        body, x, y, z, r, h, k = struct.unpack_from("<B5dB", data, 8+42*i)
        assert k==1, "Only impact cuts supported"
        cuts.append(((x,y,z), r,h))
    assert 8+42*n==len(data)
    return cuts

def smooth(a,b,x):
    t = min(1.,max(0.,(x-a)/(b-a)))
    return t*t*(3.-2.*t)

def layers(point,cuts,blanket=False):
    for c,r,h in cuts:
        x=math.dist(point,c)/r
        bowl=h*max(0.,1.-x*x)**2
        scale,end=(.28*.43214/1.23214,2.5) if blanket else (.28,1.5)
        rim=h*scale*smooth(.68,1.,x)*(1.-smooth(1.,end,x))
        yield x,bowl,rim
