"""Neutral original-art contact sheets rendered from the catalogue AEM/RGBA assets."""
from pathlib import Path
from math import ceil,sin,cos,radians
import argparse,sys
import numpy as np
from PIL import Image,ImageDraw,ImageFont
from generate_airframes import RECORDS
ROOT=Path(__file__).resolve().parent
sys.path.insert(0,str(ROOT.parent/'SIC'))
from preview import mesh_data,render_vertices,SS

def font(size):
    try:return ImageFont.truetype('DejaVuSans.ttf',size)
    except OSError:return ImageFont.load_default()

def tile(record):
    folder=ROOT/record;data,ids=mesh_data((folder/'model.aem').read_bytes());tex=np.frombuffer((folder/'1.rgba').read_bytes(),dtype=np.uint8).reshape(512,512,4)
    width,height=402,326
    y=np.linspace(0,1,height*SS)[:,None,None];bg=np.array([47,52,59])[None,None,:]*(1-y)+np.array([26,30,35])[None,None,:]*y
    canvas=np.broadcast_to(bg,(height*SS,width*SS,3)).copy().astype(np.uint8);depth=np.full(canvas.shape[:2],-np.inf)
    family=RECORDS[record][1]
    # Civil aircraft body artworks are displayed horizontally for legibility;
    # the AEM source keeps its common Y-up catalogue art coordinates.
    if family in ('loft','prop'):
        data=data.copy()
        data[:,[0,1]]=data[:,[1,0]]*np.array([1.,-1.])
        data[:,[3,4]]=data[:,[4,3]]*np.array([1.,-1.])
    yaw=23 if family!='plate' else 22;elevation=15 if family!='plate' else 30
    yaw_r,el=radians(yaw),radians(elevation);view=np.array([sin(yaw_r)*cos(el),sin(el),cos(yaw_r)*cos(el)]);right=np.cross([0.,1.,0.],view);right/=np.linalg.norm(right);up=np.cross(view,right)
    pos=data[:,:3];focus=(pos.max(axis=0)+pos.min(axis=0))*.5;proj=pos-focus
    w=np.ptp(proj@right);h=np.ptp(proj@up);scale=min(320/max(w,.01),270/max(h,.01))
    render_vertices(data,ids,tex,yaw,width/2,canvas,depth,y_center=height/2,scale=scale,focus=focus,elevation=elevation)
    return Image.fromarray(canvas).resize((width,height),Image.Resampling.LANCZOS)

def sheet(ids,path):
    cols=3;rows=ceil(len(ids)/cols);im=Image.new('RGB',(1260,98+rows*390),(27,31,36));d=ImageDraw.Draw(im)
    d.text((24,18),'CIVILIAN CATALOGUE  /  ORIGINAL EXTERIOR ART',font=font(24),fill=(231,229,217));d.text((24,49),'Normalized decorative silhouettes · neutral rendered model proofs',font=font(14),fill=(160,171,180))
    for j,record in enumerate(ids):
        x=18+(j%cols)*414;y=80+(j//cols)*390
        image=tile(record);im.paste(image,(x,y));d.text((x+8,y+333),record,font=font(16),fill=(228,224,209));d.text((x+8,y+357),RECORDS[record][0],font=font(13),fill=(160,175,181))
    im.save(ROOT/path)
if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('output');p.add_argument('ids',nargs='+',choices=list(RECORDS));a=p.parse_args();sheet(a.ids,a.output)
