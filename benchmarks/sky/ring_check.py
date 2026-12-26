#!/usr/bin/env python3
"""Qualify the existing neutral ring-light and display-exposure shader on Vulkan.

The probe uses tools/vulkan_shaders.py's actual production source translation;
only its synthetic test entry is new. No vehicle or simulated trajectory.
Run `python3 -B benchmarks/sky/ring_check.py OUT` with glslangValidator, C
compiler, SDL3 headers/libs and an SDL Vulkan device available. Optional SDL
paths: ASTRAL_DEPS_ROOT, ASTRAL_DEPS_LIBDIR (same as the normal native setup).
"""
import argparse
import importlib.util
import math
import os
from pathlib import Path
import re
import shlex
import statistics
import struct
import subprocess

ROOT=Path(__file__).resolve().parents[2]
HERE=Path(__file__).resolve().parent
W,H=256,8
BG=(.07,.11,.17)


def build(out):
    # Import only the production converter; never compile a copied lighting function.
    spec=importlib.util.spec_from_file_location('astral_vulkan_shaders',ROOT/'tools/vulkan_shaders.py')
    shaders=importlib.util.module_from_spec(spec);spec.loader.exec_module(shaders)
    entry=(HERE/'ring_probe.metal').read_text()
    entry=re.sub(r'//[^\n]*','',entry)
    m=re.search(r'kernel\s+void\s+sceneryProbe\s*\(',entry)
    end=shaders.close(entry,m.end()-1)
    body=entry[entry.index('{',end):].strip()
    shaders.entries['sceneryProbe']=('kernel','void',entry[m.end():end],body)
    hlsl=out/'sceneryProbe.comp.hlsl';hlsl.write_text(shaders.shader('sceneryProbe'))
    spirv=out/'sceneryProbe.spv'
    subprocess.run([os.environ.get('GLSLANG_VALIDATOR','glslangValidator'),'-D','-V','-g0','--target-env','vulkan1.0','--auto-sampled-textures','--auto-map-bindings','--auto-map-locations','-S','comp','-e','main','-o',str(spirv),str(hlsl)],check=True)
    binary=out/'ring-probe'
    flags=[]
    if root:=os.environ.get('ASTRAL_DEPS_ROOT'):
        flags+=['-I'+str(Path(root)/'include')]
    if lib:=os.environ.get('ASTRAL_DEPS_LIBDIR'):
        flags+=['-L'+lib,'-Wl,-rpath,'+lib]
    subprocess.run(shlex.split(os.environ.get('CC','cc'))+['-O2','-Wall','-Wextra','-Werror','-std=c11',str(HERE/'ring_probe.c'),'-o',str(binary)]+flags+['-lSDL3'],check=True)
    subprocess.run([str(binary),str(spirv),str(out/'probe.f32')],check=True)


def clamp(x,lo=0.,hi=1.): return max(lo,min(hi,x))
def smooth(a,b,x):
    t=clamp((x-a)/(b-a)); return t*t*(3-2*t)

def annulus(r,a,b,width):
    # Independent double precision difference-of-ramp reference.
    return clamp(.5+(r-a)/width)-clamp(.5+(r-b)/width)


def dust(r,width):
    if not 1.<=r<=2.65: return (0.,0.,0.,0.)
    stripes=.12*math.sin(85*r+2*math.sin(29*r))*(1-smooth(.02,.06,width))
    stripes+=.1*math.sin(372*r)*(1-smooth(.004,.017,width))
    stripes+=.09*math.sin(1288*r+math.cos(136*r))*(1-smooth(.001,.005,width))
    tau=.19*annulus(r,1.23,1.53,width)+1.45*annulus(r,1.53,1.936,width)
    tau+=.57*annulus(r,2.011,2.27,width)-.52*annulus(r,2.21,2.22,width)
    tau+=.25*annulus(r,2.323,2.336,width)+.027*annulus(r,1.13,2.34,width)
    warm=.5+.28*math.sin(38*r)+.2*math.cos(17*r)
    ice=tuple((a+(b-a)*warm)*(.95+stripes*.5) for a,b in zip((.79,.79,.77),(1.,.87,.67)))
    return (*ice,tau*(1+stripes))


def composited(i,reverse):
    x=(i+.5)/W*5.2-2.6
    length=math.hypot(x,4); slope=4/length
    ux,uz=(1/math.sqrt(1.01),.1/math.sqrt(1.01))
    if reverse: ux,uz=-ux,-uz
    r=abs(x); width=clamp(length/(900*slope),.00003,.5)
    *rgb,tau=dust(r,width)
    if tau<=0: return (*BG,1.)
    behind=-x*ux
    penumbra=.012+.013*max(0.,behind)+.5*width
    shadow=smooth(0.,.2,behind)*(1-smooth(1-penumbra,1+penumbra,abs(x*uz)))
    light=.39+.54*math.sqrt(abs(uz))+.12*clamp((ux*x+uz*4)/length)
    if slope*uz>0: light*=.63
    alpha=1-math.exp(-tau/max(.16,slope))
    return (*(b*(1-alpha)+c*light*(1-.87*shadow)*alpha for b,c in zip(BG,rgb)),1.)


def transmitted(day,r,t,opening,pixel):
    if day<=0 or t<=0 or not 1<=r<=2.65:return 1.
    width=clamp(math.hypot(.009*t,pixel)/abs(opening),.006,.16)
    light=sum(w*math.exp(-dust(r+dx*width,width)[3]/max(.16,abs(opening)))
              for dx,w in ((-.5,.25),(0.,.5),(.5,.25)))
    return 1.-.94*(1.-light)*smooth(0.,.16,day)


def surface_shadow(i):
    z=-(i+.5)/W;x=math.sqrt(1-z*z)
    sx,sz=.916515139,.4;norm=math.hypot(sx,sz);sx/=norm;sz/=norm
    t=-z/sz
    shadow=transmitted(x*sx+z*sz,abs(x+sx*t),t,sz,.005)
    day=.4*(i+.5)/W-.2
    across=math.sqrt(1-day*day)
    radius=across*math.hypot(.3/.2,math.sqrt(.91))
    distance=across*.3*math.sqrt(.96)/.2-day
    return shadow,transmitted(day,radius,distance,.2,.0005),day,1.


def transfer(i):
    mass=(i+.5)/W*160.;c=(i+.5)/W*2.
    def roll(x):
        excess=max(x-.68,0.); return x-excess*excess/(.32+excess)
    return (3.+11.*smooth(30.,130.,mass),roll(c),roll(c*.5),roll(c*.25))


def reference(row,i):
    if row==0:return composited(i,False)
    if row in (1,6,7):return (*BG,1.)
    if row==2:return composited(i,True)
    if row==3:return surface_shadow(i)
    if row==4:return dust(1.+(i+.5)/W*1.65,.012)
    return transfer(i)


def lum(rgb): return sum(a*b for a,b in zip(rgb,(.2126,.7152,.0722)))


def verify(path):
    raw=path.read_bytes()
    if len(raw)!=W*H*16:raise ValueError('unexpected probe size')
    data=list(struct.iter_unpack('<4f',raw)); groups=[]
    # Threshold accounts for float shader vs double oracle arithmetic, including
    # high-frequency sine terms in dust. Fixed exposure reference is tighter.
    limits=(.0015,0.,.0015,.002,.002,.00002,0.,0.)
    for row,limit in enumerate(limits):
        errors=[]
        for i in range(W):
            actual=data[row*W+i]; expected=reference(row,i)
            if not all(math.isfinite(v) for v in actual):raise ValueError(f'nonfinite row {row} sample {i}')
            if limit==0:
                expected=struct.unpack('<4f',struct.pack('<4f',*expected))
            errors.extend(abs(a-b) for a,b in zip(actual,expected))
        maximum=max(errors); groups.append(maximum)
        if maximum>limit:raise ValueError(f'row {row} error {maximum:.7g} > {limit:g}')
        print(f'row {row}: max channel error {maximum:.8g} (limit {limit:g})')
    # Explicit contrasting cases: no all-clear or all-dark implementation can pass.
    lit=[lum(data[i]) for i in range(W) if 1.62<(i+.5)/W*5.2-2.6<1.85]
    shade=[lum(data[i]) for i in range(W) if -1.85<(i+.5)/W*5.2-2.6<-1.62]
    reverse_lit=[lum(data[2*W+i]) for i in range(W) if -1.85<(i+.5)/W*5.2-2.6<-1.62]
    reverse_shade=[lum(data[2*W+i]) for i in range(W) if 1.62<(i+.5)/W*5.2-2.6<1.85]
    if not (statistics.mean(shade)<.55*statistics.mean(lit) and statistics.mean(reverse_shade)<.55*statistics.mean(reverse_lit)):
        raise ValueError('ring umbra contrast/reversal rejected')
    attenuation=[data[3*W+i][0] for i in range(W)]
    if min(attenuation)>.55 or max(attenuation)!=1.:
        raise ValueError('expected both shadowed and clear sphere points')
    sunset=[data[3*W+i][1] for i in range(W)]
    step=max(abs(b-a) for a,b in zip(sunset,sunset[1:]))
    if min(sunset[:W//2])!=1. or sunset[-1]>.15 or step>.02:
        raise ValueError('discontinuous shadow or attenuation on the dark side')
    print(f'terminator maximum adjacent step {step:.6f}')
    gains=[data[5*W+i][0] for i in range(W)]
    if gains[0]!=3. or gains[-1]!=14. or any(a>b for a,b in zip(gains,gains[1:])):
        raise ValueError('surface exposure endpoint/monotonicity failure')
    print('ring luminance shade/lit (reverse shade/lit):',f'{statistics.mean(shade):.6f}/{statistics.mean(lit):.6f}',f'({statistics.mean(reverse_shade):.6f}/{statistics.mean(reverse_lit):.6f})')
    print(f'sphere ring shadow range {min(attenuation):.6f} to {max(attenuation):.6f}; exposure {gains[0]:.1f} to {gains[-1]:.1f}')
    print(f'{W*H} RGBA32F shader probes passed (no simulated movement or game state)')


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('out',type=Path);p.add_argument('--verify-only',action='store_true');args=p.parse_args()
    out=args.out.resolve();out.mkdir(parents=True,exist_ok=True)
    if not args.verify_only:build(out)
    verify(out/'probe.f32')

if __name__=='__main__': main()
