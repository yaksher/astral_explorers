#include <metal_stdlib>
using namespace metal;
struct Raster { float4 p [[position]]; float2 uv; float4 color; };
struct Shape { packed_float2 p; uint color; };
struct Letter { packed_float2 p; packed_float2 uv; uint color; };
float4 decodeColor(uint c) {return float4((c>>24)&255,(c>>16)&255,(c>>8)&255,c&255)/255.f;}
vertex Raster bgVertex(uint vid [[vertex_id]]) {
    float2 uv=float2((vid<<1)&2,vid&2);
    return {float4(uv*float2(2,-2)+float2(-1,1),0,1),uv,float4(1)};
}
constexpr sampler skyFilter(coord::normalized,filter::linear,address::clamp_to_edge);
// Straddle the interpolation knots in both axes with a symmetric pair.
// Apply the same footprint to radiance, column mass and cloud transmission.
inline float4 readSky(float2 uv,texture2d<float> field,float focus){
    if(focus<=0.f)return field.sample(skyFilter,uv,level(0.f));
    float2 delta=(.24f*focus)/float2(field.get_width(),field.get_height());
    return .5f*(field.sample(skyFilter,uv-delta,level(0.f))
               +field.sample(skyFilter,uv+delta,level(0.f)));
}
inline SkyLight sampleSky(float2 uv,texture2d<float> sky,texture2d<float> skyCloud,float focus=0.f){
    float4 field=readSky(uv,sky,focus);
    return {field.rgb,exp(-rayleigh*field.a)*readSky(uv,skyCloud,focus).r};
}

inline SkyLight sampleBackdrop(float2 uv,texture2d<float> sky,texture2d<float> skyCloud,
                               constant float* s){
    float focus=skyFocus(s);
    SkyLight air=sampleSky(skyUV(uv,s,focus),sky,skyCloud,focus);
    float depth=airDepth(s),radius=airRadius(s);
    if(depth<=0.f || radius<=0.f)return air;
    bool map=chartView(s);
    float2 p=uv*float2(s[0],s[1]);
    float3 ray=map?normalize(float3(p.x-s[16],s[17]-p.y,s[18])):flightRay(p,s);
    float3 center=airCenter(s);
    float along=dot(ray,center);
    float footprint=along*s[1]/(float(sky.get_height())*s[map?18:34]);
    if(footprint<=.09f*depth)return air;
    float h=length(cross(ray,center))-radius;
    // Approximate the half-opacity tangent at two scale heights for the
    // thinner columns and four for dense haze. Use the true fragment ray
    // even when the entire rim fits between adjacent sky texel centres.
    int body=airStyle(s);
    float edge=(body==WorldEarth||body==WorldMars?.2f:.4f)*depth;
    float width=max(.26f*depth,.56f*footprint);
    float thin=limbFilter(along,radius,depth,min(footprint,.1f*radius));
    float uncovered=thin*smoothstep(-width,width,h-edge);
    return {air.radiance*(1.f-uncovered),mix(air.transmission,float3(1.f),uncovered)};
}

// Estimate the density integral up to a low surface with Simpson's rule.
// The midpoint of the chord is below the mean height of its endpoints.
inline float surfaceMass(float d,float eye,float hit){
    float mid=max(0.f,.5f*(eye+hit)-d*d/(8.f*valeRadius));
    return d*(airDensity(eye)+4.f*airDensity(mid)+airDensity(hit))/6.f;
}

inline SkyLight surfaceAir(float mass,float4 light,float distance,float eye,float hit){
    float3 haze=light.rgb*light.rgb;
    float3 transmission=exp(-rayleigh*mass);
    if(eye<35.f && mass>0.f){
        // A peak can interrupt a sky ray even well above the cloud deck.
        // Fade out the short-chord estimate as the air gets too thin for
        // three samples.
        float near=1.f-smoothstep(18.f,35.f,eye);
        float clipped=mix(mass,min(mass,surfaceMass(.001f*distance,eye,hit)),near);
        float3 front=exp(-rayleigh*clipped);
        // Shorten the clear-air contribution, preserving the light from
        // foreground clouds. Below cloud base the near crossing is clear.
        float clear=mix(1.f,light.a,smoothstep(cloudBase-valeRadius,cloudTop-valeRadius,eye));
        float3 share=(1.f-front)/max(1.e-6f,1.f-transmission)*(surfaceExposure(clipped)/surfaceExposure(mass));
        haze*=mix(float3(1),share,clear);
        transmission=front;
    }
    return {haze,transmission*light.a};
}
inline SkyLight sampleSurface(float2 uv,texture2d<float> sky,texture2d<float> surface,
                              float distance,float eye,float hit,float focus=0.f){
    return surfaceAir(readSky(uv,sky,focus).a,readSky(uv,surface,focus),distance,eye,hit);
}
inline SkyLight sampleHaze(float2 uv,texture2d<float> surface,float distance,float eyeHeight,float depth){
    float4 column=surface.sample(skyFilter,uv,level(0.f));
    // Avoid projecting a horizon-length column onto nearby peaks.
    float scale=.08f*depth;
    float share=1.f-exp(-distance/max(1.f,scale+eyeHeight*1000.f));
    share=mix(share,1.f,smoothstep(.05f*depth,.8f*depth,eyeHeight*1000.f));
    return {column.rgb*column.rgb*share,float3(mix(1.f,column.a,share))};
}
fragment float4 bgFragment(Raster in [[stage_in]],constant float* s [[buffer(0)]],
                           texture2d<float> sky [[texture(0)]],texture2d<float> skyCloud [[texture(4)]]) {
    SkyLight air={float3(0),float3(1)};
    if(s[2]>.5f)air=sampleBackdrop(in.uv,sky,skyCloud,s);
    return float4(scenery(in.uv*float2(s[0],s[1]),s,air),1);
}
vertex Raster shapeVertex(uint vid [[vertex_id]],constant float2 &size [[buffer(1)]],device const Shape *shapes [[buffer(0)]]){
    Shape v=shapes[vid];
    return {float4(float2(v.p)/size*float2(2,-2)+float2(-1,1),0,1),float2(0),decodeColor(v.color)};
}
vertex Raster fontVertex(uint vid [[vertex_id]],constant float2 &size [[buffer(1)]],device const Letter *letters [[buffer(0)]]){
    Letter v=letters[vid];
    return {float4(float2(v.p)/size*float2(2,-2)+float2(-1,1),0,1),float2(v.uv),decodeColor(v.color)};
}
fragment float4 shapeFragment(Raster in [[stage_in]]){return in.color;}
fragment float4 fontFragment(Raster in [[stage_in]],texture2d<float> font [[texture(0)]]){
    constexpr sampler ss(coord::normalized,filter::linear,address::clamp_to_edge);
    return float4(in.color.rgb,in.color.a*font.sample(ss,in.uv).r);
}

struct Thumbnail {float x,y,size; uint before,page;};
struct ThumbnailRaster {float4 p [[position]]; float2 uv; uint page [[flat]];};
vertex ThumbnailRaster thumbnailVertex(uint id [[vertex_id]],constant Thumbnail &icon [[buffer(0)]],
                                       constant float2 &size [[buffer(1)]]){
    float2 uv=float2(id&1,id>>1);
    float2 p=float2(icon.x,icon.y)+uv*icon.size;
    return {float4(p/size*float2(2,-2)+float2(-1,1),0,1),uv,icon.page};
}
fragment float4 thumbnailFragment(ThumbnailRaster in [[stage_in]],texture2d_array<float> art [[texture(0)]]){
    constexpr sampler ss(coord::normalized,filter::linear,mip_filter::linear,address::clamp_to_edge);
    return art.sample(ss,in.uv,in.page);
}

// Positions are model-local metres. Both camera and craft translations are
// rebased before conversion to float on the CPU.
struct HullVertex { packed_float3 pos, normal; uint color, part; uint logical, slot; };
struct HullRaster {
    float4 position [[position]];
    float3 normal;
    float3 eye;
    float4 color;
    float4 light; // material, selection amount, incandescence, burn flag
    float4 skin; // rest position and incident flow normal to the posed face
    uint page [[flat]]; // one-based diffuse texture layer, or zero for vertex paint
    float4 thermal; // material coordinates relative to centre, local chord ratio
    float4 lowZ [[flat]];
    float4 highZ [[flat]];
};
float3 readAxis(constant float* s, uint i) {return float3(s[i],s[i+1],s[i+2]);}
inline float3 rotateFin(float3 v,float3 axis,float sn,float cs) {
    return v*cs+cross(axis,v)*sn+axis*(dot(axis,v)*(1.f-cs));
}
struct MemberPose { float4 rotation, shift; };
float3 memberRotate(float3 v,float4 q) {
    return v+2.f*cross(q.xyz,cross(q.xyz,v)+q.w*v);
}
// Rotate local up to the daylight direction, without a pole at noon.
// The two transverse coordinates are constant along a ray to the sun.
inline float3 shadowPoint(float3 p,float3 sun,float radius) {
    float z=dot(p,sun);
    float2 plane=p.xz-sun.xz*((p.y+z)/(1.f+sun.y));
    return float3(plane,z)/radius;
}

vertex HullRaster vehicleVertex(uint vid [[vertex_id]], uint instance [[instance_id]],
                                device const HullVertex *vertices [[buffer(0)]],
                                constant float *s [[buffer(2)]],
                                device const MemberPose *members [[buffer(3)]]) {
    // drawSubmeshes appends packed poses after the ordinary scene.
    // Only the editor overlay uses the thirteen nonzero hover layers.
    uint layer=instance<14u ? instance : 0u;
    uint pose=instance<14u ? 56u : 92u+12u*(instance-14u);
    HullVertex v=vertices[vid];
    if(layer && v.logical+1u!=uint(s[74]))
        return {float4(0,0,-1,1),float3(0),float3(0),float4(0),float4(0),float4(0),0u,float4(0),float4(0),float4(0)};
    float3 p=v.pos, n=v.normal;
    bool track=v.part==0x40000001u;
    bool deck=v.part==0x40000000u || track;
    bool facility=v.part==0x40000003u;
    bool casting=s[2]<0.f;
    if(casting && (deck || facility))
        return {float4(0,0,-1,1),float3(0),float3(0),float4(0),float4(0),float4(0),0u,float4(0),float4(0),float4(0)};
    bool floating=(v.part & 0x10000000u)!=0u;
    // A mesh with moving fins starts with four unindexed hinge records,
    // already transformed with the engine's full editor pose.
    // The tunnel uses the same station commands as flight. Ordinary
    // assembly frames clear the angles to zero.
    if(s[2]<=1.f && !floating && (v.part & (1u<<27))!=0u) {
        uint station=(v.part>>25)&3u;
        float3 axis=vertices[station].normal;
        float3 pivot=vertices[station].pos;
        float angle=s[14+station],sn=sin(angle),cs=cos(angle);
        p=pivot+rotateFin(p-pivot,axis,sn,cs);
        n=rotateFin(n,axis,sn,cs);
    }
    // The shared stroke and count precede this draw's member poses.
    uint slot=v.slot;
    uint count=uint(members[0].shift.w);
    // Gimballed bells use a secondary pose. The
    // physical slot still identifies the engine for heat and picking.
    uint bell=v.part & 0x1fffffu;
    uint poseSlot=((v.part & (1u<<21))!=0u && bell<count) ? bell : slot;
    bool hasPose=!deck && !facility && slot<count;
    float tag=hasPose ? members[slot+1u].shift.w : 0.f;
    // Rotate the leg about its bearing before flexing the whole mount.
    // The level foot follows the ankle's translation only.
    if((v.part & (1u<<22))!=0u && (uint(tag)&1u)!=0u) {
        uint hinge=vid-((v.part>>8)&255u);
        float3 radial=vertices[hinge].normal, up=vertices[hinge+1].normal;
        float4 leg=members[0].rotation;
        if((v.part & (1u<<23))!=0u) {
            p+=radial*leg.z+up*leg.w;
        } else {
            float3 pivot=vertices[hinge].pos, axis=normalize(cross(up,radial));
            p=pivot+rotateFin(p-pivot,axis,leg.x,leg.y);
            n=rotateFin(n,axis,leg.x,leg.y);
        }
    }
    float2 heat=float2(0.f);
    float4 thermal=float4(0.f), lowZ=float4(0.f), highZ=float4(0.f);
    float exposed=0.f;
    if(hasPose) {
        MemberPose m=members[poseSlot+1u];
        // A fast tractor blade is replaced by one depth-tested exposure.
        // The physical slot (not the secondary pose) still carries heat.
        if((v.part&(1u<<29))!=0u && m.shift.w==1.f)
            return {float4(0,0,-1,1),float3(0),float3(0),float4(0),float4(0),float4(0),0u,float4(0),float4(0),float4(0)};
        p=memberRotate(p,m.rotation)+m.shift.xyz;
        n=memberRotate(n,m.rotation);
        // Crew fabric bends continuously across two bones. Only the
        // garment tag interprets the unused selection word as a blend.
        if(v.part==0x40000004u) {
            uint joint=v.logical&65535u;
            if(joint<count) {
                MemberPose other=members[joint+1u];
                float weight=float(v.logical>>16)*(1.f/65535.f);
                p=mix(p,memberRotate(v.pos,other.rotation)+other.shift.xyz,weight);
                n=mix(n,memberRotate(v.normal,other.rotation),weight);
            }
        }
        float code=fract(tag);
        heat.y=step(.5f,code);
        heat.x=32768.f*(code-.5f*heat.y);
        uint field=uint(tag)>>1u;
        if(field!=0u && !casting) {
            // Animated bells and hinges keep the parent material field.
            // Project the original assembly vertex into the part before
            // any motion. Sweep and taper follow the installed wing.
            uint base=count+1u+3u*(field-1u);
            MemberPose a=members[base];
            MemberPose b=members[base+1u];
            MemberPose temperatures=members[base+2u];
            float3 d=float3(v.pos)-a.rotation.xyz;
            float z=dot(d,b.shift.xyz);
            float span=saturate(z+.5f);
            thermal=float4(dot(d,a.shift.xyz),dot(d,b.rotation.xyz)+span*a.rotation.w,
                           z,mix(1.f,a.shift.w,span));
            lowZ=temperatures.rotation;
            highZ=temperatures.shift;
            heat.x=-1.f;
        }
        // Flow in posed hull axes, before the draw's rotation and scale.
        exposed=dot(n,members[0].shift.xyz);
    }
    float3x3 axes=float3x3(readAxis(s,pose+3),readAxis(s,pose+6),readAxis(s,pose+9));
    float3 delta=deck ? readAxis(s,71)+p : readAxis(s,pose)+axes*p;
    if(casting){
        float3 q=shadowPoint(delta+readAxis(s,20),readAxis(s,39),s[42]);
        float4 clip=float4(q.x,-q.y,.5f+.5f*q.z,1.f);
        return {clip,float3(0),float3(0),float4(clip.z,1,0,1),float4(0),float4(0),0u,float4(0),float4(0),float4(0)};
    }
    float3 normal=deck ? n : axes*n;
    float depth=dot(delta,readAxis(s,23));
    float2 xy=float2(dot(delta,readAxis(s,26)),dot(delta,readAxis(s,29)));
    float2 size=float2(s[0],s[1]);
    float2 center=float2(s[32],s[33])/size*float2(2,-2)+float2(-1,1);
    float4 clip=float4(center*depth+xy*(2*s[34])/size,.1f,depth);
    if(layer){
        // Stage hover uses the hull's exact projection. Draw the blue fill
        // first, then twelve silhouettes offset by two UI points. Constant
        // reversed depth blends each sample once, including hidden faces.
        bool fill=layer==1u;
        if(!fill){
            float a=float(layer-2u)/6.f;
            clip.xy+=float2(cospi(a),sinpi(a))*4.f*depth/size;
        }
        // Normalize w explicitly. A rounded z/w can let some back faces
        // pass the strict depth test again, darkening patches of the fill.
        if(depth>.1f)clip=float4(clip.xy/depth,fill ? 1.f : .5f,1.f);
        float4 color=fill ? float4(.015f,.38f,1.f,.52f) : float4(.32f,.88f,1.f,1.f);
        return {clip,normal,-delta,color,float4(1,0,0,0),float4(0),0u,float4(0),float4(0),float4(0)};
    }
    uint part=v.logical;
    float selectAmount=s[2]!=0.f ? 0.f : (float(part)==s[11]) ? .56f :
                       (float(part)==s[69]) ? .42f : (float(part)==s[70] ? .18f : 0.f);
    // The inspector selects a single physical slot, including a ring copy.
    if(s[2]==1.f && !deck && s[70]==float(slot+1u)) selectAmount=.27f;
    // The VAB appends blocked hardware after the opaque craft. Reserve a
    // band of reversed depth for it so even coincident faces stay visible.
    if(s[2]==0.f && part==0xffffffffu) {
        clip.z=.45f*depth+.5f*clip.z;
        selectAmount=-1.f;
    }
    float material=floating?-1.f:(track?-2.f:0.f);
    if(facility || (deck && !track))material=-.25f;
    if(v.part==0x40000002u)material=.25f; // Yaktoron helmet lamps
    uint page=(v.part & (1u<<24))!=0u ? (v.part>>8)&255u : 0u;
    float4 color=decodeColor(v.color);
    if(page){
        float2 uv=float2(as_type<short2>(v.color))*(1.f/1024.f);
        float soot=1.f-.21f*float((v.part>>25)&3u);
        color=float4(uv,soot,1.f);
    }
    return {clip,normal,-delta,color,float4(material,selectAmount,heat),float4(v.pos,exposed),page,thermal,lowZ,highZ};
}

// MAX blending retains the most sunward depth and a coverage channel.
// A filtered texel at the silhouette contains depth times coverage, so
// compare against the weighted receiver depth before accumulating shade.
fragment float4 shadowFragment(HullRaster in [[stage_in]]){
    return in.color;
}
inline float hullShadow(float3 delta,float aa,constant float *s,texture2d<float> casters){
    float3 sun=readAxis(s,39);
    float radius=s[42];
    if(s[2]!=1.f || radius<=0.f || sun.y<=0.f)return 0.f;
    float3 p=delta+readAxis(s,20);
    float3 q=shadowPoint(p,sun,radius);
    if(any(abs(q.xy)>=1.f) || q.z>=1.f)return 0.f;
    float2 uv=.5f+.5f*q.xy;
    float receiver=.5f+.5f*q.z+.00035f;
    // Approximate the solar disc at the receiver. Limit the footprint
    // of very oblique pixels so a narrow wing still casts a distinct line.
    float texel=1.f/float(casters.get_width());
    float spread=(.32f*aa+.00465f*max(0.f,-p.y)/max(.1f,sun.y))*(.5f/radius);
    float stepSize=clamp(spread,.68f*texel,5.f*texel);
    float total=0.f;
    for(int j=-1;j<=1;j++){
        for(int i=-1;i<=1;i++){
            float2 tap=casters.sample(skyFilter,uv+float2(i,j)*stepSize,level(0.f)).rg;
            total+=tap.y*step(receiver*tap.y,tap.x);
        }
    }
    return total*(.58f/9.f)*smoothstep(0.f,.13f,sun.y)*(1.f-smoothstep(.7f,124.f,s[13]));
}

// All positions are relative to the camera. Reuse one projection for
// the main deck and the additional retained chassis in a paired run.
inline float roverShadow(float3 r, float2 heading, float2 slope, uint mask) {
    float2 along=normalize(heading+float2(1.e-6f,0));
    float2x2 local=float2x2(along,float2(-along.y,along.x));
    float2 q=abs((r.xz-r.y*slope)*local);
    float pen=.07f+.12f*abs(r.y);
    float frame=1.f-smoothstep(-pen,pen,max(q.x-.8f,q.y-.47f));
    float2 side=r.xz*local;
    float2 under=abs(side);
    float ao=(1.f-smoothstep(.1f,1.f,length(under*float2(1.f,1.25f))))*saturate(1.52f+r.y);
    float tires=(1.f-smoothstep(.09f,.255f,length((under-float2(.57f,.615f))*float2(1.f,1.6f))))*saturate(2.f+2.25f*r.y);
    uint wheel=(side.x>0.f?0u:2u)+(side.y>0.f?1u:0u);
    if(mask&(1u<<wheel)) tires=0.f;
    return max(frame*.52f,max(tires*.76f,ao*.72f));
}

// Planck spectra integrated against the CIE 1931 2° observer at 1 nm
// (doi:10.25039/CIE.DS.xvudnb9b), converted to linear sRGB, clipped
// and peak-normalized. Sample every 200 K from 800 K, then every 1000 K
// from 2600 K. Separate the hue from the display's limited dynamic range.
constant float3 thermalRGB[20]={
    float3(1,0,0), float3(1,.0086f,0), float3(1,.0575f,0), float3(1,.1078f,0),
    float3(1,.1582f,0), float3(1,.2080f,0), float3(1,.2567f,.0081f),
    float3(1,.3041f,.0282f), float3(1,.3499f,.0533f), float3(1,.3939f,.0828f),
    float3(1,.5879f,.2822f), float3(1,.7406f,.5272f), float3(1,.8591f,.7784f),
    float3(.9852f,.9370f,1), float3(.8140f,.8327f,1), float3(.7058f,.7620f,1),
    float3(.6323f,.7114f,1), float3(.5796f,.6736f,1), float3(.5404f,.6445f,1),
    float3(.5102f,.6214f,1)
};
inline float3 incandescentSurface(float3 paint,float above800,float emissivity){
    float u=min(19.f,min(above800/200.f,9.f+(above800-1800.f)/1000.f));
    uint i=min(18u,uint(u));
    float3 spectrum=mix(thermalRGB[i],thermalRGB[i+1u],u-float(i));
    // Approximate the display transfer with gamma 2. Add self-light
    // independent of the sun and roll off reflections as exposure rises.
    float stops=above800/480.f;
    float light=1.f-exp2(-stops*stops);
    return sqrt(paint*paint*(1.f-.73f*light)+spectrum*(light*emissivity));
}

// Nearest point on each luminous segment. The range window makes the
// softened inverse-square falloff meet zero without a ring at its edge.
inline float3 localIrradiance(float3 p,float3 n,constant float4 *lights){
    float3 sum=float3(0);
    for(uint j=0;j<uint(lights[0].x);j++){
        float4 a=lights[1+3*j], span=lights[2+3*j];
        float3 toLight=a.xyz-p;
        toLight+=span.xyz*saturate(-dot(span.xyz,toLight)*span.w);
        float d2=dot(toLight,toLight),q=d2*a.w;
        if(q>=1.f)continue;
        float4 color=lights[3+3*j];
        if(color.w>0.f){
            float3 hot=incandescentSurface(float3(0),color.w,1.f);
            color.rgb=hot*hot;
        }
        float cosTheta=dot(n,toLight)*rsqrt(max(.0001f,d2));
        // A large bright emitter wraps around the near-facing edge.
        float diffuse=saturate(.23f+.77f*cosTheta);
        float falloff=(1.f-q)*(1.f-q)/(1.f+36.f*q);
        // Hot gas also lights the underside through scattering around
        // the jet, especially when the bells are recessed in a cluster.
        float indirect=color.w>0.f?.04f:.135f;
        sum+=color.rgb*(falloff*(indirect+diffuse));
    }
    return sum;
}

// The base shader returns display RGB. Add reflected energy in linear
// space, rolling off the highlights without flattening the material.
inline float3 lightSurface(float3 base,float3 reflectance,float3 incident){
    float3 energy=incident*(.13f+.87f*saturate(reflectance));
    return sqrt(base*base+(1.f-saturate(base*base))*(energy/(1.f+energy)));
}

inline float4 shadeHull(HullRaster in,constant float* s,bool course) {
    float3 n=normalize(in.normal),v=normalize(in.eye);
    float3 sun=readAxis(s,39);
    float diffuse=saturate(dot(n,sun));
    float hemi=.5f+.5f*n.y;
    float3 ambient=mix(float3(.19f,.18f,.18f),float3(.39f,.47f,.59f),hemi);
    float3 bounce=float3(.31f,.4f,.53f)*saturate(dot(n,float3(.85f,.15f,-.5f)));
    float3 lighting=ambient+bounce+float3(.83f,.77f,.68f)*diffuse;
    float highlight=pow(saturate(dot(n,normalize(sun+v))),42.f);
    float edge=pow(1.f-saturate(abs(dot(v,n))),3.f);
    // The interpolated visor material tag can round away from 0.25.
    if(in.light.x>.125f && in.light.x<.375f) {
        // Narrow softbox inside the visor. Retain directional and rim light.
        float fill=.58f+.23f*saturate(dot(n,v));
        return float4(in.color.rgb*(fill+.32f*lighting)+.08f*highlight+.06f*edge,in.color.a);
    }
    if(course || in.light.x < -1.5f) {
        // Project the frame and ball on the actual receiving surface.
        // Use the same camera-relative coordinate system as the rigid draws.
        float2 p=-in.eye.xz-readAxis(s,71).xz;
        float2 slope=sun.xz/max(sun.y,.12f);
        uint mask=uint(s[17]);
        float shadow=roverShadow(-in.eye-readAxis(s,56),readAxis(s,59).xz,slope,mask);
        float2 heading=float2(s[88],s[89]);
        if(dot(heading,heading)>0.f)
            shadow=max(shadow,roverShadow(-in.eye-readAxis(s,68),heading,slope,mask>>4));
        if(mask>>8) {
            for(uint i=0;i<8;i++) {
                if(mask&(256u<<i)) {
                    uint code=uint(s[74+i]);
                    float2 center=float2(code&4095u,code>>12)*float2(.02f,.008f)-float2(25,16);
                    shadow=max(shadow,.61f*(1.f-smoothstep(.11f,.315f,length(p-center))));
                }
            }
        }
        float3 ball=-in.eye-readAxis(s,14);
        shadow=max(shadow,.52f*(1.f-smoothstep(.225f,.38f,length(ball.xz-ball.y*slope))));
        float2 seams=abs(fract((p+1.45f)*.25f)-.5f)*4.f;
        float aa=clamp(.65f*length(fwidth(p)),.001f,.35f);
        float score=1.f-smoothstep(.004f,.011f+aa,min(seams.x,seams.y));
        float grain=.075f*(noise2(p*4.2f)-.5f)+.045f*(noise2(p*51.f)-.5f)*(1.f-smoothstep(.013f,.04f,aa));
        float3 surface=in.color.rgb*lighting+.055f*highlight;
        surface*=1.f+grain-.22f*score*min(1.f,.013f/aa);
        return float4(surface*(1.f-shadow),1.f);
    }
    float3 c=in.color.rgb*lighting+.34f*highlight+float3(.15f,.22f,.33f)*edge;
    if(in.light.y<0.f) {
        float shade=dot(saturate(c),float3(.21f,.72f,.07f));
        float3 red=float3(.77f+.32f*shade,.025f+.11f*shade,.04f+.07f*shade);
        return float4(red+float3(.22f,.12f,.08f)*edge,.56f+.34f*edge);
    }
    if(in.light.x<-.5f) {
        float grey=dot(saturate(c),float3(.21f,.72f,.07f));
        c=float3(.86f,.91f,.98f)*(.13f+.43f*grey+.15f*edge);
    }
    if(in.light.w>0.f) {
        float ash=dot(c,float3(.21f,.72f,.07f));
        c=ash*float3(.25f,.20f,.16f)+.09f*edge;
    }
    float heat=in.light.z;
    if(heat<0.f) {
        // Interpolate kelvin at the eight cell centres, then apply the
        // incandescence threshold. A cold face emits no borrowed light.
        float chord=max(in.thermal.w,.001f);
        float3 p=in.thermal.xyz/float3(min(chord,1.f),chord,1.f);
        float3 uvw=saturate(.5f+2.f*p);
        float4 xy=mix(in.lowZ,in.highZ,uvw.z);
        float2 x=mix(xy.xy,xy.zw,uvw.y);
        heat=max(0.f,mix(x.x,x.y,uvw.x)-800.f);
    }
    // Take derivatives before neighboring pixels diverge at the terminator.
    float footprint=length(fwidth(in.skin.xyz));
    if(in.skin.w>0.f){
        // A patchy melt front anchored in the material, including as
        // the hull tumbles or shrinks. Average away subpixel grain.
        float3 p=in.skin.xyz;
        float2 uv=p.xy+p.z*float2(.63f,-.74f);
        float mottling=(noise2(uv*3.4f)-.5f)*(1.f-smoothstep(.07f,.24f,footprint));
        float veins=(noise2((p.yz+p.x*.7f)*13.f)-.5f)*(1.f-smoothstep(.02f,.09f,footprint));
        float flux=saturate(in.skin.w)*(1.f+.87f*mottling+.58f*veins);
        // Optical temperature above 800 K, with retained heat as a floor.
        heat=max(heat,(2530.f+1530.f*in.color.g)*pow(flux,.8f));
    }
    if(heat>0.f){
        // Brighter paint reflects more light. Keep fittings and seams
        // legible even on a sunless face, without shifting the spectrum.
        float reflectance=dot(in.color.rgb,float3(.21f,.72f,.07f));
        float emissivity=1.f-.26f*smoothstep(.3f,1.f,reflectance)+.12f*edge;
        c=incandescentSurface(c,heat,emissivity);
    }
    float3 tint=s[11]>=0.f ? float3(.44f,1.f,.66f) : float3(1.f,.66f,.13f);
    float highlightMask=in.light.x<-.5f ? .12f+1.8f*edge : 1.f+.95f*edge;
    c=mix(c,tint,saturate(in.light.y*highlightMask));
    return float4(c,in.color.a);
}

fragment float4 courseFragment(HullRaster in [[stage_in]],constant float* s [[buffer(0)]]) {
    return shadeHull(in,s,true);
}

fragment float4 vehicleFragment(HullRaster in [[stage_in]],constant float* s [[buffer(0)]],
                                constant float4 *lights [[buffer(1)]],
                                texture2d_array<float> albedo [[texture(5)]],
                                texture2d<float> casters [[texture(6)]]) {
    if(in.light.x>.5f)return in.color; // Stage selection overlay
    if(in.page){
        constexpr sampler tiles(coord::normalized,address::repeat,filter::linear,mip_filter::linear);
        float3 rgb=albedo.sample(tiles,in.color.xy,in.page-1u).rgb;
        in.color=float4(rgb*in.color.z,1.f);
    }
    float4 shaded=shadeHull(in,s,false);
    if(in.light.x<-.125f && in.light.x>-.375f){
        float aa=max(length(dfdx(in.eye)),length(dfdy(in.eye)));
        shaded.rgb*=1.f-hullShadow(-in.eye,aa,s,casters);
    }
    // The pilot inset also uses the hull shader in mode 1, but has
    // an independent camera. Only the world scene enables these lights.
    if(s[2]==1.f && s[68]>0.f && lights[0].x>0.f){
        float3 incident=localIrradiance(-in.eye,normalize(in.normal),lights);
        float3 paint=in.color.rgb*(1.f-.8f*in.light.w);
        shaded.rgb=lightSurface(shaded.rgb,paint,incident);
    }
    return shaded;
}

vertex Raster navVertex(uint id [[vertex_id]], constant float *s [[buffer(2)]]) {
    float2 uv=float2(id&1u,id>>1u)*2.f-1.f;
    float2 pixel=float2(s[80],s[81])+uv*float2(1,-1)*s[82];
    float2 xy=pixel/float2(s[0],s[1])*float2(2,-2)+float2(-1,1);
    return {float4(xy,0,1),uv,float4(1)};
}
fragment float4 navFragment(Raster in [[stage_in]],constant float *s [[buffer(0)]]) {
    if(dot(in.uv,in.uv)>1.f)discard_fragment();
    return float4(navball(in.uv,s),1.f);
}

