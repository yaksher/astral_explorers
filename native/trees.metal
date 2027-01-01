// A tree is rooted at a camera-relative point. Its local Y follows the
// planet, with yaw measured around that axis relative to the sight line.
struct Tree {
    packed_float3 view, up;
    float height;
    uint style; // 2 bits for species, 8 for yaw, 8 for tint, 8 for fade
};

// Each crown joins six uneven shoulders to a high and low point. Offsets
// and dimensions are in tree heights. The trunk runs into the first crown.
struct Crown {
    float3 center;
    float radius, bottom, top, brightness;
};
constant Crown crowns[] = {
    // Round, branching broadleaf
    {{-.119f,.612f,-.028f},.209f,.392f,.829f,.86f},
    {{ .112f,.693f, .057f},.201f,.437f,.871f,.97f},
    {{-.024f,.797f,-.031f},.213f,.554f,1.00f,1.09f},
    // Spreading savanna umbrella
    {{-.177f,.744f, .023f},.226f,.579f,.879f,.85f},
    {{ .151f,.786f, .075f},.243f,.624f,.918f,.97f},
    {{-.008f,.861f,-.116f},.239f,.687f,1.00f,1.06f},
    // Layered evergreen
    {{-.005f,.252f,-.014f},.223f,.194f,.672f,.81f},
    {{ .011f,.463f, .006f},.182f,.401f,.862f,.94f},
    {{-.004f,.674f,-.003f},.126f,.606f,1.00f,1.10f},
    // Tall tropical cluster
    {{-.084f,.736f, .031f},.228f,.661f,.924f,.81f},
    {{ .118f,.782f,-.058f},.216f,.686f,.947f,.96f},
    {{ .018f,.885f, .049f},.175f,.729f,1.00f,1.08f}
};
constant float3 foliage[] = {
    {.192f,.395f,.151f}, {.371f,.439f,.157f},
    {.101f,.288f,.192f}, {.109f,.387f,.201f}
};
constant float2 treeHex[] = {
    {1,0},{.5f,.8660254f},{-.5f,.8660254f},{-1,0},{-.5f,-.8660254f},{.5f,-.8660254f}
};
inline float2 treeTurn(float2 p,float2 cs){
    return float2(p.x*cs.x+p.y*cs.y,p.y*cs.x-p.x*cs.y);
}
inline float3 shoulder(Crown crown,uint layer,uint corner){
    float2 p=treeHex[corner];
    if(layer==1)p=treeTurn(p,float2(.8660254f,.5f));
    float r=crown.radius*((corner+layer)&1u?.91f:1.06f);
    return crown.center+r*float3(p.x,.18f*treeHex[(corner*2+layer)%6].y,p.y*.90f);
}

// This same triangle list supplies the close mesh and all eight side views.
struct TreeFace { float3 a,b,c,color; };
inline TreeFace treeFace(uint kind,uint tri){
    uint part=tri/12, i=(tri/2)%6, j=(i+1)%6;
    TreeFace f;
    if(part==0){
        float h=crowns[3*kind].center.y;
        float2 a=treeHex[i], b=treeHex[j];
        float2 lean=kind==3?float2(.041f,-.024f):float2(0);
        float2 base=.033f*(tri&1u?b:a);
        float2 tip=lean+.016f*a;
        f.a=float3(base.x,-.06f,base.y);
        f.b=float3(tip.x,h,tip.y);
        f.c=tri&1u?float3(lean.x+.016f*b.x,h,lean.y+.016f*b.y):float3(.033f*b.x,-.06f,.033f*b.y);
        f.color=float3(.308f,.204f,.124f);
    }else{
        uint layer=part-1;
        Crown crown=crowns[3*kind+layer];
        bool top=tri&1u;
        f.a=crown.center;
        f.a.y=top?crown.top:crown.bottom;
        if(!top)f.a.xz*=.45f;
        f.b=shoulder(crown,layer,top?j:i);
        f.c=shoulder(crown,layer,top?i:j);
        f.color=foliage[kind]*crown.brightness;
    }
    float3 n=normalize(cross(f.b-f.a,f.c-f.a));
    f.color*=.76f+.17f*n.y+.32f*saturate(dot(n,float3(-.48f,.77f,-.42f)));
    return f;
}

// Orthographic atlas with transparent gutters. The 8x8 group stays within
// a 64x96 view. Project each face once per group before depth testing.
constant float2 treeSpan=float2(1.04f,1.32f);
kernel void bakeTrees(texture2d<float,access::write> atlas [[texture(0)]],
                      uint2 id [[thread_position_in_grid]],uint lane [[thread_index_in_threadgroup]]){
    threadgroup TreeFace faces[48];
    if(lane<48){
        TreeFace f=treeFace(id.y/96,lane);
        float angle=float(id.x/64)*(M_PI_F*.25f);
        float2 cs=float2(cos(angle),sin(angle));
        f.a.xz=treeTurn(f.a.xz,cs);
        f.b.xz=treeTurn(f.b.xz,cs);
        f.c.xz=treeTurn(f.c.xz,cs);
        faces[lane]=f;
    }
    threadgroup_barrier(mem_flags::mem_threadgroup);
    float2 uv=(float2(id%uint2(64,96))+.5f)/float2(64,96);
    float2 p=(uv-.5f)*treeSpan+float2(0,.5f);
    float nearest=1.f;
    float4 color=0.f;
    for(uint i=0;i<48;++i){
        TreeFace f=faces[i];
        float3 b=f.b-f.a,c=f.c-f.a;
        float det=b.x*c.y-b.y*c.x;
        if(det>=-1e-7f)continue;
        float2 d=p-f.a.xy;
        float2 w=float2(d.x*c.y-d.y*c.x,b.x*d.y-b.y*d.x)/det;
        if(min(w.x,w.y)<0.f||w.x+w.y>1.f)continue;
        float z=f.a.z+dot(w,float2(b.z,c.z));
        if(z<nearest){
            nearest=z;
            color=float4(f.color,1.f);
        }
    }
    atlas.write(color,id);
}

struct TreeRaster {
    float4 position [[position]];
    float3 paint;
    float2 atlas;
    float3 air;
    float fade;
    float4 daylight [[flat]]; // root relative to Earth, unshadowed light
};
inline TreeRaster treeProject(Tree tree,float3 p,float3 paint,float2 atlas,constant float* s){
    float3 v=float3(tree.view)+tree.height*p;
    float2 size=float2(s[0],s[1]);
    float2 center=float2(s[32],s[33])/size*float2(2,-2)+float2(-1,1);
    float4 clip=float4(center*v.z+v.xy*(2.f*s[34])/size,.1f,v.z);
    float3 sun=readAxis(s,39)*float3x3(readAxis(s,26),readAxis(s,29),readAxis(s,23));
    float day=.28f+.82f*smoothstep(-.13f,.82f,dot(sun,float3(tree.up)));
    float tint=float((tree.style>>10)&255u)/255.f-.5f;
    paint*=1.f+float3(.53f,.27f,-.21f)*tint;
    // Use the same root for the mesh and its rotating billboard.
    float3 root=tree.view.x*readAxis(s,26)+tree.view.y*readAxis(s,29)+tree.view.z*readAxis(s,23);
    return {clip,paint,atlas,float3(clip.xy*float2(.5f,-.5f)+.5f*v.z,v.z),float(tree.style>>18)/255.f,
            float4(root-airCenter(s),day)};
}
inline float3 treeRight(float3 up,float3 ray){
    float3 side=cross(up,ray);
    return dot(side,side)<1e-9f?float3(1,0,0):normalize(side);
}
vertex TreeRaster treeVertex(uint vid [[vertex_id]],uint index [[instance_id]],
                             device const Tree *trees [[buffer(0)]],constant float* s [[buffer(2)]]){
    Tree tree=trees[index];
    TreeFace f=treeFace(tree.style&3u,vid/3);
    float3 p=vid%3==0?f.a:(vid%3==1?f.b:f.c);
    float yaw=float((tree.style>>2)&255u)*(M_PI_F/128.f);
    p.xz=treeTurn(p.xz,float2(cos(yaw),sin(yaw)));
    float3 up=tree.up, right=treeRight(up,tree.view);
    return treeProject(tree,right*p.x+up*p.y+cross(right,up)*p.z,f.color,0.f,s);
}
vertex TreeRaster billboardVertex(uint vid [[vertex_id]],uint index [[instance_id]],
                                  device const Tree *trees [[buffer(0)]],constant float* s [[buffer(2)]]){
    Tree tree=trees[index];
    float3 up=tree.up, ray=normalize(float3(tree.view)), right=treeRight(up,ray);
    // Pivot at the crown to keep the image legible looking down from above.
    float3 vertical=mix(up,cross(ray,right),smoothstep(.45f,.97f,abs(dot(ray,up))));
    float2 uv=float2(vid==1||vid==2||vid==4,vid==2||vid==4||vid==5);
    uv=mix(float2(.064f,.043f),float2(.936f,.957f),uv);
    float2 q=(uv-.5f)*treeSpan;
    float3 p=up*.65f+vertical*(q.y-.15f)+right*q.x;
    uint azimuth=(((tree.style>>2)+16u)>>5)&7u;
    float2 tex=(float2(azimuth,tree.style&3u)+uv)/float2(8,4);
    return treeProject(tree,p,1.f,tex,s);
}
inline float3 treeColor(TreeRaster in,float3 paint,constant float *s,texture2d<float> sky,
                        texture2d<float> surface,texture3d<float> noise,texturecube<float> weather){
    float height=s[12]*.001f;
    float focus=skyFocus(s);
    float2 uv=skyUV(in.air.xy/in.air.z,s,focus);
    SkyLight air=sampleSurface(uv,sky,surface,in.air.z,height,height,focus);
    float day=in.daylight.w;
    if(airStyle(s)==WorldEarth&&day>.28f){
        float visible=surfaceCloudShadow(in.daylight.xyz,0.f,s,noise,weather);
        day=sqrt(mix(.28f*.28f,day*day,visible));
    }
    return throughAir(paint*day,air);
}
fragment float4 treeFragment(TreeRaster in [[stage_in]],constant float *s [[buffer(0)]],texture2d<float> sky [[texture(0)]],
                             texture2d<float> surface [[texture(1)]],texture3d<float> noise [[texture(2)]],
                             texturecube<float> weather [[texture(7)]]){
    return float4(treeColor(in,in.paint,s,sky,surface,noise,weather),1);
}
fragment float4 billboardFragment(TreeRaster in [[stage_in]],constant float *s [[buffer(0)]],texture2d<float> sky [[texture(0)]],
                                  texture2d<float> surface [[texture(1)]],texture3d<float> noise [[texture(2)]],
                                  texturecube<float> weather [[texture(7)]],texture2d<float> atlas [[texture(3)]]){
    constexpr sampler linear(coord::normalized,filter::linear,mip_filter::linear,address::clamp_to_edge);
    float4 tile=atlas.sample(linear,in.atlas);
    if(tile.a<.12f)discard_fragment();
    return float4(treeColor(in,in.paint*tile.rgb/tile.a,s,sky,surface,noise,weather),tile.a*in.fade);
}
