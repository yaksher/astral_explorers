#include <metal_stdlib>
using namespace metal;

inline float hash2(float2 p){
    float3 q=fract(p.xyx*float3(.1031f,.1030f,.0973f));
    q+=dot(q,q.yzx+33.33f);
    return fract((q.x+q.y)*q.z);
}
inline float noise2(float2 p){
    float2 i=floor(p),f=fract(p); f=f*f*(3.f-2.f*f);
    return mix(mix(hash2(i),hash2(i+float2(1,0)),f.x),mix(hash2(i+float2(0,1)),hash2(i+1.f),f.x),f.y);
}
inline float band(float x,float r,float aa){return saturate(.5f+(r-abs(x))/aa);}
inline float repeat1(float x,float l){return l*(fract(x/l+.5f)-.5f);}
inline float glow(float2 p,float2 h){float2 d=p/h;return 1.f/(1.f+dot(d,d));}
inline float span1(float x,float a,float b,float aa){return saturate(.5f+(x-a)/aa)*saturate(.5f+(b-x)/aa);}
inline float3 lamp(float2 p,float r){
    return float3(1.f,.63f,.28f)*.22f*glow(p,float2(14,7)*r)
         + float3(.90f,.82f,.63f)*glow(p,float2(7,1.6f)*r);
}
inline float3 truss(float3 c,float2 p,float w,float period,float aa){
    float u=abs(p.x),k=abs(repeat1(p.y,period)),br=(k*4.f/period-1.f)*w;
    float3 dark=float3(.034f,.052f,.073f),edge=float3(.26f,.32f,.36f);
    float brace=min(abs(p.x-br),abs(p.x+br));
    c=mix(c,dark,band(u,w,aa)*band(brace,w*.15f,aa));
    c=mix(c,edge,.39f*band(u,w,aa)*band(brace-w*.09f,w*.028f,aa));
    c=mix(c,dark,band(u,w,aa)*band(k,w*.095f,aa));
    c=mix(c,dark,band(u-w,w*.19f,aa));
    c=mix(c,edge,band(u-.88f*w,w*.035f,aa));
    return mix(c,edge*.45f,band(u-1.12f*w,w*.024f,aa));
}
// One jittered point per unit cube, keeping only a thin spherical shell.
// Both the cell and the radius test are independent of the eye and lens.
inline uint starSeed(int3 cell){
    uint3 c=uint3(cell);
    uint h=c.x*0x8da6b343u^c.y*0xd8163841u^c.z*0xcb1ab31fu^0x92e91dabu;
    h=(h^(h>>16))*0x7feb352du;
    h=(h^(h>>15))*0x846ca68bu;
    return h^(h>>16);
}

inline float3 stars(float3 dir,float3 forward,float focal,float height){
    // Work in drawable pixels. Project points back through the actual lens
    // so that even at the corners of a wide view the cores remain round.
    const float radius=40.f;
    float3 p=radius*dir;
    float depth=dot(dir,forward);
    if(depth<=0.f||focal<=0.f)return 0.f;
    float range=focal/depth;
    float scale=clamp(sqrt(height/900.f),1.f,2.f);
    float support=min(3.f*scale,.04f*range);
    // Normalizing two screen rays at most 'support' apart can move their
    // tips by at most support/(range-support). Include the shell thickness
    // in quadrature. Usually only one or two cells per axis can contribute.
    float span=(radius+1.f)*support/(range-support);
    float reach=sqrt(.31f*.31f+span*span);
    int3 lo=int3(floor(p-reach)),hi=int3(floor(p+reach));
    float3 color=0.f;
    for(int z=lo.z;z<=hi.z;++z)
    for(int y=lo.y;y<=hi.y;++y)
    for(int x=lo.x;x<=hi.x;++x){
        int3 cell=int3(x,y,z);
        uint h=starSeed(cell);
        float3 jitter=(float3(uint3(h,h>>10,h>>20)&1023u)+.5f)/1024.f;
        float3 star=float3(cell)+jitter;
        if(abs(dot(star,star)-radius*radius)>24.f)continue;
        float3 delta=star-p;
        float3 projected=delta-dir*(dot(delta,forward)/depth);
        float k=focal/dot(star,forward);
        float d2=dot(projected,projected)*k*k;
        if(d2>=support*support)continue;
        // Many faint pinpoints, a few larger bright stars. A pixel-sized
        // minimum filter keeps a moving star visible between sample centres.
        uint light=(h^(h>>13))*0x9e3779b9u;
        float power=float(light>>16)/65535.f;
        power*=power;
        power*=power*power;
        float sigma=scale*(.56f+.26f*power);
        float core=exp(-.5f*d2/(sigma*sigma));
        float tint=float(light&65535u)/65535.f;
        float3 rgb=mix(float3(.74f,.85f,1.f),float3(1.f,.84f,.67f),tint);
        rgb+=.13f*(1.f-abs(2.f*tint-1.f));
        color+=rgb*(.09f+.97f*power)*core*(1.f-smoothstep(.72f,1.f,d2/(support*support)));
    }
    // Reduce the contribution of unresolved stars in very wide lenses.
    return color*saturate(range/(360.f*scale));
}

// Distances to the three far faces of an axis-aligned box. The inner
// service gantry is open, so a camera outside it sees through the near side.
inline float3 farFaces(float3 eye,float3 dir,float3 lo,float3 hi){
    bool3 positive=dir>=0.f;
    return (select(eye-lo,hi-eye,positive))/max(abs(dir),float3(.000001f));
}

float3 bayFloor(float2 p,float aa,float angle){
    float3 gold=float3(.85f,.554f,.137f);
    float x=abs(p.x),z=p.y;
    float d=length(p);
    float2 joints=abs(fract(p/4.f+.5f)-.5f)*4.f;
    float3 c=mix(float3(.11f,.146f,.18f),float3(.32f,.38f,.417f),smoothstep(1.f,43.f,d));
    c+=.056f*(noise2(p*float2(2.f,.7f))-.5f)+.023f*hash2(floor(p/4.f));
    c*=1.f-.31f*band(min(joints.x,joints.y),.038f,aa);
    c+=.054f*band(min(joints.x,joints.y)-.066f,.02f,aa);
    // Recessed bogie tracks leading to the shutter, with reflective paint.
    c-=.081f*band(x-8.1f,.39f,aa);
    c+=.128f*band(abs(x-8.1f)-.33f,.052f,aa);
    c=mix(c,gold*.75f,band(x-7.1f,.105f,aa));
    c=mix(c,gold*.74f,band(x-9.8f,.5f,aa)*band(repeat1(z+x,1.27f),.27f,aa));
    c+=float3(.109f,.069f,.027f)*glow(float2(x-12.f,repeat1(z,21.f)),float2(.42f,6.f));
    c+=float3(.129f,.164f,.18f)*glow(float2(x-4.3f,z+26.f),float2(2.62f,18.f))*(1.f-angle);
    c=mix(c,gold*.72f,band(d-5.83f,.065f,aa));
    float2 footing=abs(p)-float2(12.47f,15.5f);
    float shade=glow(footing,float2(3.72f,1.97f))+glow(footing.yx,float2(3.72f,1.97f));
    c*=1.f-.75f*glow(p,float2(4.74f,3.57f))-.42f*shade;
    return c;
}

float3 bayWall(float2 p,float aa,bool shutter){
    const float3 iron=float3(.065f,.09f,.117f),steel=float3(.24f,.301f,.34f);
    const float3 sky=float3(.7f,.824f,.9f),gold=float3(.85f,.554f,.137f);
    float u=abs(p.x),v=p.y;
    float3 c=iron*(1.62f+.081f*sin(9.3f*u));
    c*=1.f-.34f*band(repeat1(v,5.f),.18f,aa);
    if(shutter && u<29.f && v<23.f){
        float rib=repeat1(v,2.84f);
        c=mix(float3(.097f,.142f,.175f),float3(.273f,.327f,.363f),saturate(.83f+.009f*v-u*.029f));
        c*=.975f+.02f*sin(v*11.f)+.066f*hash2(floor(p/float2(6.f,2.84f)));
        c-=band(rib,.073f,aa)*.064f+band(repeat1(u,6.f),.041f,aa)*.036f;
        c+=band(rib+.129f,.036f,aa)*.048f;
        c*=1.f-.26f*band(u,.32f,aa)-.2f*smoothstep(24.f,29.f,u);
        c=mix(c,steel,band(u-28.f,.2f,aa));
        c=mix(c,gold*.71f,band(u-28.44f,.096f,aa));
    }else{
        float lights=shutter?24.f:18.f;
        float frame=span1(v,lights,30.5f,aa)*(1.f-band(repeat1(u,2.72f),.137f,aa))
                    *(1.f-band(repeat1(v-24.f,2.27f),.088f,aa));
        c=mix(c,sky*(.6f+.31f*hash2(floor(p/float2(2.72f,2.27f)))),frame);
        c+=sky*.135f*glow(float2(u-12.f,v-26.f),float2(22,6));
        c+=.069f*band(repeat1(u,.58f),.058f,aa)*(1.f-frame);
        float column=repeat1(u-32.f,12.f);
        float cat=repeat1(v-3.2f,6.67f);
        if(!shutter||u>=29.f){
            c=truss(c,float2(column,v),1.13f,6.2f,aa);
            c=mix(c,iron*.57f,band(cat,.37f,aa));
            c=mix(c,gold*.69f,max(band(cat-1.49f,.067f,aa),band(repeat1(u,1.71f),.059f,aa)*span1(cat,.3f,1.51f,aa)));
        }
    }
    c=mix(c,iron*.83f,band(v-23.28f,.72f,aa));
    c+=steel*.45f*band(v-23.94f,.094f,aa);
    c+=lamp(float2(repeat1(p.x-8.4f,16.8f),v-23.16f),.076f);
    float beam=p.x+.52f*v+9.f;
    float shafts=.17f*band(beam,4.5f,5.f)+.097f*band(beam-8.8f,2.f,4.f)+.065f*band(beam+10.f,3.1f,4.f);
    c+=sky*shafts*smoothstep(1.f,26.f,v)*(1.f-smoothstep(31.f,46.f,v))*(.73f+.27f*noise2(float2(beam*.37f,2.f)));
    return c;
}

float3 serviceGantry(float3 c,float2 p,float aa,float beamHeight){
    const float3 iron=float3(.065f,.09f,.117f),steel=float3(.24f,.301f,.34f);
    const float3 gold=float3(.95f,.62f,.13f);
    float x=abs(p.x),y=p.y;
    if(x>8.51f){
        float rise=y-2.7f-(p.x<0.f?2.21f:0.f);
        float tier=repeat1(rise,6.5f);
        c=mix(c,iron*.39f,band(repeat1(x-9.7f,.4f),.037f,aa)*span1(x,9.54f,11.f,aa));
        c=mix(c,steel*.81f,band(x-10.49f,.13f,aa));
        c+=.18f*band(x-10.39f,.026f,aa);
        c=truss(c,float2(x-12.16f,y),1.29f,6.35f,aa);
        c=mix(c,iron*.48f,band(x-14.f,.39f,aa));
        c=mix(c,steel*.88f,band(abs(x-14.f)-.32f,.057f,aa));
        c+=.147f*band(repeat1(y,.34f),.04f,aa)*band(x-14.f,.31f,aa);
        c=mix(c,gold*.87f,band(x-10.77f,.041f,aa));
        float rail=max(band(tier-1.33f,.036f,aa),band(tier-.91f,.027f,aa));
        rail=max(rail,band(repeat1(x-8.84f,.94f),.041f,aa)*span1(tier,.29f,1.35f,aa));
        c=mix(c,gold*.96f,rail*span1(x,8.81f,15.5f,aa));
        c=mix(c,iron*.55f,band(tier,.36f,aa)*span1(x,8.69f,15.5f,aa));
        c=mix(c,steel,band(tier-.29f,.047f,aa)*span1(x,8.68f,15.5f,aa));
        c=mix(c,gold,band(tier,.2f,aa)*band(x-9.7f,1.01f,aa)*band(repeat1(x-tier,.49f),.121f,aa));
        // A single task light under alternate landings.
        c+=lamp(float2(x-11.34f,repeat1(rise+.377f,13.f)),.053f);
        c=mix(c,iron*.64f,span1(y,0.f,.84f,aa)*band(x-12.47f,2.18f,aa));
        c=mix(c,gold*.81f,band(y-.59f,.168f,aa)*band(x-12.47f,2.01f,aa)*band(repeat1(x+y,.76f),.19f,aa));
    }
    c=truss(c,float2(y-beamHeight,p.x),.91f,4.75f,aa);
    return c;
}

float3 hangar(float3 eye,float3 dir,float pixel,float length){
    // Keep the rollout rails on the same north–south axis as the craft (Z).
    bool horizontal=length<0.f;
    float roof=horizontal ? max(21.f,-length*.55f+8.f) : max(46.f,length+17.f);
    float3 hi=horizontal ? float3(max(40.f,-length*3.f),roof,max(53.f,-length*2.5f)) : float3(68.f,roof,76.f);
    float3 walls=farFaces(eye,dir,float3(-hi.x,0,-hi.z),hi);
    float depth=min(walls.x,min(walls.z,walls.y));
    float3 point=eye+dir*depth;
    float3 c;
    if(depth==walls.y){
        float aa=depth*pixel/max(.097f,abs(dir.y));
        if(dir.y<0.f){
            c=bayFloor(point.xz,aa,-dir.y);
            if(horizontal){
                float2 grid=abs(fract(point.xz*.2f+.5f)-.5f)*5.f;
                c=mix(float3(.21f,.26f,.29f),float3(.29f,.36f,.39f),1.f-band(min(grid.x,grid.y),.042f,aa));
                float stripe=band(abs(point.x)-7.f,.12f,aa);
                float dashed=band(point.x,.075f,aa)*band(repeat1(point.z,3.8f),1.f,aa);
                c=mix(c,float3(.88f,.64f,.25f),max(stripe,dashed)*.83f);
            }
        }else{
            float u=point.x,z=point.z;
            c=float3(.112f,.16f,.21f)-.048f*band(repeat1(u,1.4f),.18f,aa);
            float slots=band(repeat1(u-8.f,19.f),5.3f,aa)*(1.f-band(repeat1(z,3.f),.21f,aa))*(1.f-band(repeat1(u,2.f),.14f,aa));
            c=mix(c,float3(.64f,.77f,.85f)*(u<0.f?.9f:.63f),slots);
            c=truss(c,float2(repeat1(z,8.f),u),1.26f,6.5f,aa);
        }
    }else{
        bool shutter=depth==walls.z;
        float aa=depth*pixel/max(.126f,abs(shutter?dir.z:dir.x));
        c=bayWall(float2(shutter?point.x:point.z,point.y),aa,shutter);
    }
    c+=.036f*(noise2((point.xz+point.y)*.21f)-.5f)+.023f*(noise2((point.xz-point.y)*1.23f)-.5f);
    float3 gantry=farFaces(eye,dir,float3(-15.5f,0,-15.5f),float3(15.5f,roof,15.5f));
    float t=min(gantry.x,gantry.z);
    if(!horizontal&&t>0.f&&t<depth){
        float3 hit=eye+t*dir;
        bool end=t==gantry.z;
        float u=end?hit.x:hit.z;
        if(abs(u)<=15.5f){
            float aa=t*pixel/max(.095f,abs(end?dir.z:dir.x));
            c=serviceGantry(c,float2(u,hit.y),aa,max(length+4.7f,22.8f));
        }
    }
    return c;
}

// The stellar disc is a depth-tested mesh. Measure the surrounding halo in
// projected stellar radii to keep it attached through the map's zoom range.
inline float3 corona(float3 dir,constant float* s){
    float3 center=airCenter(s);
    if(airStyle(s)!=WorldSun || dot(dir,center)<=0.f)return 0.f;
    float edge=max(0.f,length(cross(dir,center))/airRadius(s)-1.f);
    float glow=.49f*exp(-20.f*edge)+.32f*exp(-3.9f*edge);
    return float3(1.f,.59f,.24f)*glow;
}

// A filtered radial opacity profile. The difference of clamped ramps
// conserves the coverage of narrow ringlets even below one pixel.
inline float annulus(float r,float a,float b,float width){
    return saturate(.5f+(r-a)/width)-saturate(.5f+(r-b)/width);
}
inline float4 ringDust(int body,float3 hit,float width){
    float r=length(hit);
    if(r<1.f||r>2.65f)return float4(0.f);
    float stripes=.12f*sin(85.f*r+sin(29.f*r)*2.f)*(1.f-smoothstep(.02f,.06f,width))
                 +.1f*sin(372.f*r)*(1.f-smoothstep(.004f,.017f,width))
                 +.09f*sin(1288.f*r+cos(136.f*r))*(1.f-smoothstep(.001f,.005f,width));
    if(body==WorldSaturn){
        float c=.19f*annulus(r,1.23f,1.53f,width);
        float b=1.45f*annulus(r,1.53f,1.936f,width);
        float a=.57f*annulus(r,2.011f,2.27f,width)-.52f*annulus(r,2.21f,2.22f,width);
        float tau=c+b+a+.25f*annulus(r,2.323f,2.336f,width)+.027f*annulus(r,1.13f,2.34f,width);
        float warm=.5f+.28f*sin(38.f*r)+.2f*cos(17.f*r);
        float3 ice=mix(float3(.79,.79,.77),float3(1,.87,.67),warm);
        return float4(ice*(.95f+stripes*.5f),tau*(1.f+stripes));
    }
    if(body==WorldUranus){
        float tau=.16f*annulus(r,1.63f,1.73f,width)+.37f*annulus(r,1.747f,1.77f,width)
            +.45f*annulus(r,1.82f,1.85f,width)+.94f*annulus(r,1.99f,2.024f,width);
        return float4(.63f,.77f,.82f,tau);
    }
    if(body==WorldNeptune){
        float arcs=smoothstep(.62f,1.f,hit.x/r)*(.65f+.3f*cos(33.f*hit.y));
        float tau=.17f*annulus(r,1.7f,1.75f,width)+.19f*annulus(r,2.13f,2.19f,width)
            +(.25f+arcs)*annulus(r,2.526f,2.55f,width);
        return float4(.67f,.71f,.83f,tau);
    }
    return float4(.96f,.78f,.60f,.09f*annulus(r,1.712f,1.806f,width)
                   +.02f*annulus(r,1.35f,2.5f,width)*(1.f+stripes));
}
inline float3 ringPole(constant float* s){
    float angle=2.f*fract(-s[87]);
    return float3(0,-sin(angle),cos(angle));
}
inline float3 inertialDirection(float3 ray,constant float* s){
    if(chartView(s))return ray;
    float3x3 basis=flightBasis(s);
    return basis*ray;
}
// Distances and the camera-relative centre are in radii.
inline float3 rings(float3 background,float3 ray,float depth,constant float* s){
    if(s[87]>=0.f)return background;
    float3 dir=inertialDirection(ray,s);
    float3 center=float3(s[88],s[89],s[90]);
    float3 pole=ringPole(s);
    float slope=dot(dir,pole);
    if(abs(slope)<.00001f)return background;
    float t=dot(center,pole)/slope;
    if(t<=0.f||t*s[91]>=depth)return background;
    float3 hit=t*dir-center;
    float width=clamp(t/(s[chartView(s)?18:34]*abs(slope)),.00003f,.5f);
    float4 dust=ringDust(int(-s[87]),hit,width);
    if(dust.a<=0.f)return background;
    float3 sun=inertialDirection(chartSun(s),s);
    // The penumbra widens with distance behind the planet. Include the
    // projected pixel footprint when the rings are seen nearly edge-on.
    float behind=-dot(hit,sun);
    float penumbra=.012f+.013f*max(0.f,behind)+.5f*width;
    float shadow=smoothstep(0.f,.2f,behind)
                 *(1.f-smoothstep(1.f-penumbra,1.f+penumbra,length(cross(hit,sun))));
    float opening=dot(sun,pole);
    float light=.39f+.54f*sqrt(abs(opening))+.12f*saturate(dot(sun,dir));
    if(slope*opening>0.f)light*=.63f;
    float alpha=1.f-exp(-dust.a/max(.16f,abs(slope)));
    return mix(background,dust.rgb*light*(1.f-.87f*shadow),alpha);
}
inline float ringShadow(float3 ray,float depth,float pixel,constant float* s){
    float3 pole=ringPole(s);
    float3 sun=inertialDirection(chartSun(s),s);
    float3 p=inertialDirection(ray,s)*(depth/s[91])-float3(s[88],s[89],s[90]);
    float slope=dot(sun,pole);
    float day=dot(p,sun);
    if(abs(slope)<.0001f||day<=0.f)return 1.f;
    float t=-dot(p,pole)/slope;
    if(t<=0.f)return 1.f;
    float3 hit=p+sun*t;
    float r=length(hit);
    if(r<1.f||r>2.65f)return 1.f;
    // A soft source projects a wider footprint on distant bands. This
    // effective angular spread includes diffusion in the cloud tops.
    float spread=.009f*t;
    float footprint=pixel/s[91];
    float width=clamp(sqrt(spread*spread+footprint*footprint)/abs(slope),.006f,.16f);
    float3 offset=hit*(.5f*width/r);
    int body=int(-s[87]);
    // Filter transmitted light. Averaging optical depth instead would
    // let a narrow opaque ring darken the entire footprint.
    float3 tau=float3(ringDust(body,hit-offset,width).a,ringDust(body,hit,width).a,
                      ringDust(body,hit+offset,width).a);
    float direct=dot(exp(-tau/max(.16f,abs(slope))),float3(.25f,.5f,.25f));
    return mix(1.f,direct,.94f*smoothstep(0.f,.16f,day));
}

float3 flightSky(float3 dir,float pixel,constant float* s,SkyLight air){
    float3 space=0.f;
    bool inAir=airKey(s)==int(s[10])&&airDepth(s)>0.f;
    float height=inAir?s[12]/airDepth(s):1.f;
    if(height>.23f){
        float3 forward=float3(s[23],s[24],s[25]);
        space=stars(inertialDirection(dir,s),inertialDirection(forward,s),s[34]/pixel,s[1]/pixel)
             *smoothstep(.23f,.53f,height);
    }
    float d=length(dir-float3(s[39],s[40],s[41]));
    space+=airStyle(s)==WorldSun ? corona(dir,s) : float3(1.f,.929f,.718f)*(.31f/(1.f+501.f*d*d));
    return throughAir(rings(space,dir,1.e20f,s),air);
}

inline float3 chartSky(float2 p,float pixel,constant float* s,SkyLight air){
    if(airKey(s)<0)return float3(.024f,.035f,.055f); // isolated terrain capture
    float3 view=float3(p.x-s[16],s[17]-p.y,s[18]);
    float3x3 basis=chartBasis(s);
    float3 ray=normalize(view);
    float3 sky=basis*ray;
    float3 space=stars(sky,float3(s[25],s[26],s[27]),s[18]/pixel,s[1]/pixel);
    space+=corona(ray,s);
    space=rings(space,sky,1.e20f,s);
    float range=length(airCenter(s));
    return throughAir(space,air,smoothstep(0.f,.003f*airRadius(s),range-airRadius(s)));
}

float3 scenery(float2 p,constant float* s,SkyLight air){
   float2 size=max(float2(s[5],s[6]),float2(1));
   float2 uv=(p-float2(s[3],s[4]))/size;
   float aa=max(.00025f,abs(dfdy(uv.y)));
   float pixel=max(.00001f,abs(dfdy(p.y)));
   if(any(uv<0.f)||any(uv>1.f))return float3(.043f,.056f,.072f);
   if(!chartView(s)){
       float3 eye=float3(s[20],s[21],s[22]);
       float3 dir=flightRay(p,s);
       if(s[2]<.5f)return saturate(hangar(eye,dir,aa*size.y/s[34],s[42]));
       return saturate(flightSky(dir,pixel,s,air));
   }
   return chartSky(p,pixel,s,air);
}
