"""Neutral art-only seam proof using a single source AEM and temporary visual morphs."""
import argparse
import importlib.util
import tomllib
from pathlib import Path
import struct
import sys
import numpy as np
from PIL import Image, ImageDraw, ImageFont
from preview import SS, mesh_data, render_vertices

ROOT=Path(__file__).resolve().parent


def load_morph(path):
    spec=importlib.util.spec_from_file_location('art_seam',path)
    mod=importlib.util.module_from_spec(spec)
    sys.modules[spec.name]=mod
    spec.loader.exec_module(mod)
    return mod.morph_aem


def background(width,height):
    y=np.linspace(0,1,height*SS)[:,None,None]
    bg=np.array([43,48,55])[None,None,:]*(1-y)+np.array([25,29,34])[None,None,:]*y
    return np.broadcast_to(bg,(height*SS,width*SS,3)).copy().astype(np.uint8)


def render_panel(data,indices,tex,width,height,scale,y_center,focus=(0.,0.,0.),elevation=10):
    canvas=background(width,height);depth=np.full(canvas.shape[:2],-np.inf)
    render_vertices(data,indices,tex,20,width/2,canvas,depth,y_center=y_center,scale=scale,focus=focus,elevation=elevation)
    return Image.fromarray(canvas).resize((width,height),Image.Resampling.LANCZOS)


def placed(data,y_shift=0.,radial=1.):
    # Scene placement for a decorative visual illustration only. No
    # assembly/attachment query, authored assets or game state changes.
    out=data.copy();out[:,1]+=y_shift
    if radial!=1.:
        out[:,[0,2]]*=radial
        out[:,[3,5]]/=radial
        out[:,3:6]/=np.linalg.norm(out[:,3:6],axis=1,keepdims=True)
    return out


def pair(lower,upper,ids,height,radial=1.):
    a=placed(lower,-height/2);b=placed(upper,height/2,radial)
    return np.concatenate((a,b)),np.concatenate((ids,ids+len(a)))


def verify_morph(original,adjusted,indices,end,meta):
    old,old_ids=mesh_data(original);new,new_ids=mesh_data(adjusted)
    assert np.array_equal(old_ids,new_ids) and np.array_equal(indices,new_ids)
    affected=set()
    for run in meta[end]['runs']:
        affected.update(range(run['first'],run['first']+run['count']))
    unchanged=[i for i in range(len(old)) if i not in affected]
    assert np.array_equal(old[unchanged],new[unchanged])
    assert np.array_equal(old[:,1],new[:,1]) and np.array_equal(old[:,6:],new[:,6:])
    selected=new[sorted(affected)]
    assert np.allclose(np.hypot(selected[:,0],selected[:,2]),meta[end]['radius'],rtol=0,atol=2e-6)
    assert np.allclose(np.linalg.norm(new[:,3:6],axis=1),1.,atol=1e-5)
    for run in meta[end]['runs']:
        values=new[run['first']:run['first']+run['count']]
        if run['normal']=='radial':
            norm=values[:,[0,2]]/np.hypot(values[:,0],values[:,2])[:,None]
            assert np.allclose(values[:,[3,5]],norm,atol=1e-6)
            assert np.allclose(values[:,4],0.,atol=1e-7)
        elif run['normal']=='cap':
            assert np.allclose(values[:,3:6],(0.,1. if end=='upper' else -1.,0.),atol=1e-7)


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('--seam-tool',type=Path,default=ROOT.parents[2]/'tools'/'art_seam.py')
    args=p.parse_args()
    morph=load_morph(args.seam_tool)
    source=(ROOT/'model.aem').read_bytes();meta=tomllib.loads((ROOT/'seams.toml').read_text())
    tex=np.frombuffer((ROOT/'1.rgba').read_bytes(),dtype=np.uint8).reshape(512,512,4)
    original,ids=mesh_data(source);height=np.ptp(original[:,1]);radius=meta['upper']['radius']
    # Entirely explicit visual demo states; the general tool supplies the
    # temporary geometry, and no saved mesh variants are constructed.
    exposed=morph(source,meta,lower_flush=False,upper_flush=False)
    lower=morph(source,meta,lower_flush=False,upper_flush=True)
    upper=morph(source,meta,lower_flush=True,upper_flush=False)
    assert exposed==source
    verify_morph(source,lower,ids,'upper',meta);verify_morph(source,upper,ids,'lower',meta)
    single=mesh_data(exposed)[0]
    matched,paired_ids=pair(mesh_data(lower)[0],mesh_data(upper)[0],ids,height)
    mismatch,mismatch_ids=pair(single,single,ids,height,.76)
    # The demonstration uses aligned copies of the same tessellation.
    # Check the visible polygon rim coordinates coincide at their seam.
    a=mesh_data(lower)[0];b=mesh_data(upper)[0]
    at=a[np.isclose(a[:,1],height/2)][:,[0,2]]
    bt=b[np.isclose(b[:,1],-height/2)][:,[0,2]]
    assert np.allclose(at,bt,rtol=0,atol=2e-6)
    before,before_ids=pair(single,single,ids,height)
    width,height_out=1380,1040
    im=Image.new('RGB',(width,height_out),(28,32,38));draw=ImageDraw.Draw(im)
    try:
        big=ImageFont.truetype('DejaVuSans.ttf',29);label=ImageFont.truetype('DejaVuSans.ttf',19);small=ImageFont.truetype('DejaVuSans.ttf',15)
    except OSError: big=label=small=ImageFont.load_default()
    draw.text((32,22),'DECORATIVE CIRCULAR SEAMS',font=big,fill=(230,230,220))
    draw.text((32,58),'One source mesh · temporary visual morph only · neutral exterior proof',font=small,fill=(165,175,182))
    cols=[(single,ids,'EXPOSED','Authored rounded edge',height/2),
          (matched,paired_ids,'MATCHING','Flush visual seam',0.),
          (mismatch,mismatch_ids,'DIFFERENT SIZE','Rounded edges retained',0.)]
    for i,(data,indices,title,sub,focus_y) in enumerate(cols):
        x=20+i*460
        main_panel=render_panel(data,indices,tex,420,575,500/(2*height),287,elevation=8)
        im.paste(main_panel,(x,100))
        draw.text((x+10,681),title,font=label,fill=(228,228,214))
        draw.text((x+10,706),sub,font=small,fill=(164,180,184))
        inset=render_panel(data,indices,tex,420,260,300/(2*radius),130,focus=(0.,focus_y,0.),elevation=4)
        im.paste(inset,(x,740))
    im.save(ROOT/'seam-preview.png')
    # Close comparison isolates the actual interface at identical art scale,
    # making the removal of the bevel depression easy to inspect.
    proof=Image.new('RGB',(900,390),(28,32,38));d=ImageDraw.Draw(proof)
    d.text((20,17),'MATCHING DECORATIVE CIRCLES · CLOSE-UP',font=label,fill=(230,230,220))
    for i,(data,idx,text) in enumerate([(before,before_ids,'Before · authored rounding'),(matched,paired_ids,'After · temporary flush end')]):
        x=12+i*448
        panel=render_panel(data,idx,tex,428,275,310/(2*radius),137,focus=(0.,0.,0.),elevation=4)
        proof.paste(panel,(x,58));d.text((x+10,344),text,font=small,fill=(175,185,190))
    proof.save(ROOT/'seam-detail.png')
    assert (ROOT/'model.aem').read_bytes()==source
    print('Single input mesh; unchanged exposed state; exact affected-run position/normal and topology checks; preview images written.')

if __name__=='__main__': main()
