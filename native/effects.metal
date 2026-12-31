// A frame contains compact, already advected bursts. Generate their particles
// analytically from simulation age, so pausing, skipping frames and replaying
// a draw never require a particle buffer or a second clock.
struct Effect {
    packed_float3 center; float age;
    packed_float3 normal; float scale;
    packed_float3 direction; float air;
    uint kind, seed;
};
enum Burst { Explosion, Fragments, Sparks, Fire, Leak, HeatBeam, PlasmaSample, VaporSample, DustKick, HullStrike, EntryWake, SurfaceBlast, RocketJet, GroundWash, HotPart, TrailParcel, RotorDisk };
enum Particle { Puff, Flash, Shard, Streak, Mist, Spray, Ribbon, Ionized, Condensed, PlasmaWake, Powder, Incandescent, IonTrail, Fireball, EjectaFan, WashCloud, BlastFront, Bloom, Refract, DustFront, Contrail, AblationVapor, BladeSweep, Exhaust };
constant float2 burstCorners[6]={float2(-1,-1),float2(1,-1),float2(1,1),
                                 float2(-1,-1),float2(1,1),float2(-1,1)};
struct EffectRaster {
    float4 clip [[position]];
    float2 uv;
    float4 tint;
    float2 variation [[flat]];
    uint shape [[flat]];
    float2 cells [[flat]];
    float4 eye [[flat]]; // camera in nozzle coordinates, free length or normalized focal length
};

inline EffectRaster hiddenEffect(){
    return {float4(0,0,-1,1),float2(0),float4(0),float2(0),Puff,float2(0),float4(0)};
}

// Three stable variates per quad, independent of the order of the bursts.
inline float3 particleRandom(uint seed,uint quad){
    uint h=seed+0x9e3779b9u*(quad+1u);
    h=(h^(h>>16))*2246822519u;
    h=(h^(h>>13))*3266489917u;
    h^=h>>16;
    return (float3(uint3(h,h>>10,h>>20)&1023u)+.5f)/1024.f;
}

// Perspective derivative in the same camera axes as the vehicle.
inline float2 effectMotion(float3 v,float3 center,float depth,float3 right,float3 up,float3 forward){
    float3 projected=v-center*(dot(v,forward)/depth);
    return float2(dot(right,projected),dot(up,projected));
}

// Space the ejecta around the local horizon, including distant impacts
// whose up direction differs from the observer's.
inline float3 ejectaTangent(float3 n){
    return normalize(cross(n,abs(n.z)<.9f?float3(0,0,1):float3(1,0,0)));
}

// Rasterize just the entry faces of a tapered box. Its coordinates are
// in exit radii, with X downstream. The fragment integrates a continuous
// volume, even when looking up the bell or across a cluster.
enum ExhaustFamily { Kero, Saturn, Merlin, VacuumMerlin, Hydrolox, Methalox, SolidMotor, Hypergolic, DryJet, Xenon, HotDuct };
inline float exhaustSlope(uint family,float confinement,bool shock){
    if(family==Xenon)return .14f;
    if(family==DryJet)return .19f;
    float expansion=1.f-confinement;
    return shock?.16f+.74f*expansion:.082f+.23f*expansion*expansion;
}

inline EffectRaster exhaustVertex(Effect e,uint face,float2 corner,constant float *s){
    float3 start=e.center,delta=e.direction;
    float len=length(delta);
    uint family=e.seed&15u;
    // Put the outer envelope behind the flame. Keep separate integration
    // domains so a wide vacuum fan cannot undersample the narrow core.
    bool refract=face>=32u;
    if(refract)face-=32u;
    bool shock=!refract && face<6u;
    if(face>=12u || len<.0001f || (shock && (family==DryJet || family==Xenon)))
        return hiddenEffect();
    face%=6u;
    float3 axis=delta/len;
    if(refract)len*=family==DryJet?2.35f:1.32f;
    float3 side=normalize(cross(axis,abs(axis.z)<.95f?float3(0,0,1):float3(1,0,0)));
    float3 other=cross(axis,side);
    float3 eye=-float3(dot(start,axis),dot(start,side),dot(start,other))/e.scale;
    // Stop at the local surface without compressing the mixing profile
    // into the small clearance between a bell and the launch deck.
    float span=(e.normal.y>0.f?min(len,e.normal.y):len)/e.scale;
    float slope=refract?.145f:exhaustSlope(family,e.air,shock);
    float eyeWidth=2.5f+slope*eye.x;
    float signFace=(face&1u)==0u?-1.f:1.f;
    bool inside=eye.x>=0.f && eye.x<=span && max(abs(eye.y),abs(eye.z))<=eyeWidth;
    float x=span*(.5f+.5f*(face<2u?signFace:corner.x));
    float w=2.5f+x*slope;
    float3 p=float3(x,w*corner);
    bool front=signFace*(eye.x-x)>0.f;
    if(face>=2u){
        p.yz=w*(face<4u?float2(signFace,corner.y):float2(corner.y,signFace));
        front=signFace*(face<4u?eye.y:eye.z)>eyeWidth;
    }
    if(front==inside)return hiddenEffect();
    float3 q=start+(axis*p.x+side*p.y+other*p.z)*e.scale;
    float depth=dot(q,readAxis(s,23));
    float2 xy=float2(dot(q,readAxis(s,26)),dot(q,readAxis(s,29)));
    float2 screen=float2(s[0],s[1]);
    float2 pivot=float2(s[32],s[33])/screen*float2(2,-2)+float2(-1,1);
    float4 clip=float4(pivot*depth+xy*(2.f*s[34])/screen,.1f,depth);
    float power=e.normal.x;
    // Signed spatial frequency and contrast. Compression reaches the
    // axis sooner in an overexpanded jet. Very thin air cannot sustain
    // a repeating shock system, even with a large pressure mismatch.
    float mismatch=e.normal.z;
    float spacing=4.8f+1.65f*abs(mismatch)+3.8f*max(0.f,mismatch);
    float strength=smoothstep(.02f,.21f,abs(mismatch))*smoothstep(.31f,.76f,e.air);
    float2 cells=float2((mismatch>0.f?1.f:-1.f)/spacing,strength);
    return {clip,p.xy,float4(p.z,span,power,e.air),float2(e.age,particleRandom(e.seed,0u).x),
            refract?Refract:Exhaust+family+(shock?16u:0u),cells,float4(eye,refract?s[34]/s[0]:len/e.scale)};
}

vertex EffectRaster effectVertex(uint vid [[vertex_id]],uint id [[instance_id]],
                                  device const Effect *bursts [[buffer(0)]],
                                  constant float *s [[buffer(2)]]){
    Effect e=bursts[id];
    uint i=vid/6;
    // Six extra faces per ordinary record in the distortion-only draw.
    if(i>=32u && (e.kind!=RocketJet || e.air<=.28f || (e.seed&15u)==Xenon))
        return hiddenEffect();
    // Several consecutive packets form a continuous leak or flame. Cull
    // the unused quads before doing any particle or projection math.
    if((e.kind==Fire && i>=5) || (e.kind==Leak && i>=8) || (e.kind==DustKick && i>=13))
        return hiddenEffect();
    if(e.kind==RotorDisk){
        if(i!=0u)return hiddenEffect();
        float2 uv=burstCorners[vid%6],size=float2(s[0],s[1]);
        float3 axis=e.normal,blade=e.direction,center=e.center;
        float3 radial=uv.x*blade+uv.y*cross(axis,blade);
        float3 view=-center/max(length(center),.001f);
        float facing=dot(view,axis);
        // Give the twisted airfoil its thin axial silhouette at grazing
        // incidence. A zero-thickness disk would vanish in profile.
        float width=max(.035f,abs(facing));
        radial+=axis*(facing-(facing<0.f?-width:width))*dot(radial,view);
        float3 end=center+radial*e.scale;
        float depth=dot(end,readAxis(s,23));
        float2 xy=float2(dot(end,readAxis(s,26)),dot(end,readAxis(s,29)));
        float2 pivot=float2(s[32],s[33])/size*float2(2,-2)+float2(-1,1);
        float4 clip=float4(pivot*depth+xy*(2.f*s[34])/size,.1f,depth);
        float light=.57f+.43f*saturate(readAxis(s,39).y);
        return {clip,uv,float4(e.air,float(e.seed),e.scale,width),float2(light,0),
                BladeSweep,float2(0),float4(0)};
    }
    if(e.kind==TrailParcel){
        // One soft capsule per deposition interval. Project both ends at
        // their own depths and retain round caps when viewed end-on.
        float3 center=e.center, delta=e.direction;
        float3 right=readAxis(s,26),up=readAxis(s,29),forward=readAxis(s,23);
        float depth=dot(center,forward);
        if(depth<.1f)return hiddenEffect();
        float2 motion=effectMotion(delta,center,depth,right,up,forward);
        float span=length(motion);
        float2 along=span>.0001f?motion/span:float2(1,0);
        float2 across=float2(-along.y,along.x);
        float2 corner=burstCorners[vid%6], size=float2(s[0],s[1]);
        float3 end=center+delta*corner.x;
        float2 xy=float2(dot(end,right),dot(end,up))+(along*corner.x+across*corner.y)*e.scale;
        float2 pivot=float2(s[32],s[33])/size*float2(2,-2)+float2(-1,1);
        float z=dot(end,forward);
        float4 clip=float4(pivot*z+xy*(2.f*s[34])/size,.1f,z);
        float3 sun=readAxis(s,39);
        float side=dot(sun,right)*across.x+dot(sun,up)*across.y;
        float2 uv=corner*float2(1.f+span/e.scale,1.f);
        return {clip,uv,float4(e.air,e.age,e.normal.x,span/e.scale),
                particleRandom(e.seed,0u).xy,Contrail,float2(side,sun.y),float4(e.normal.y,0,0,0)};
    }
    if(e.kind==HotPart){
        if(i>0u)return hiddenEffect();
        float3 right=readAxis(s,26),up=readAxis(s,29),forward=readAxis(s,23);
        float3 p=e.center;
        float depth=dot(p,forward);
        if(depth<.1f)return hiddenEffect();
        float2 axis=effectMotion(e.direction,p,depth,right,up,forward);
        float extent=length(axis);
        float2 along=extent>.0001f?axis/extent:float2(1,0);
        float2 corner=burstCorners[vid%6],size=float2(s[0],s[1]);
        float2 xy=float2(dot(p,right),dot(p,up));
        xy+=along*corner.x*(extent+2.1f*e.scale)+float2(-along.y,along.x)*corner.y*2.5f*e.scale;
        float2 pivot=float2(s[32],s[33])/size*float2(2,-2)+float2(-1,1);
        float4 clip=float4(pivot*depth+xy*(2.f*s[34])/size,.1f,depth);
        float3 light=incandescentSurface(float3(0),e.air*11800.f,1.f);
        float aspect=extent/e.scale;
        return {clip,corner,float4(light,0),float2(aspect,0),Bloom,float2(0),float4(0)};
    }
    if(e.kind==RocketJet)return exhaustVertex(e,i,burstCorners[vid%6],s);
    if(e.kind==GroundWash){
        float2 screen=float2(s[0],s[1]);
        float2 pivot=float2(s[32],s[33])/screen*float2(2,-2)+float2(-1,1);
        float2 corner=burstCorners[vid%6];
        float3 right=readAxis(s,26), up=readAxis(s,29), forward=readAxis(s,23);
        float3 a=particleRandom(e.seed,i);
        float3 b=particleRandom(e.seed^0x7e849b57u,i);
        float3 start=e.center;
        float r=e.scale;
        float air=sqrt(e.air);
        float focal=s[34];
        // Staggered billows rush away from the impact point. On
        // airless terrain only a low, short-lived dust skirt remains.
        float t=fract(a.z+(.25f+.0625f*floor(4.f*b.y))*e.age);
        float angle=(float(i)+.71f*b.x)*(M_PI_F/16.f);
        float3 wind=float3(sin(angle),0,cos(angle));
        float speed=(2.8f+2.5f*a.x)*(.74f+.26f*air);
        float spread=1.f-(1.f-t)*(1.f-t);
        float launch=e.normal.y;
        float reach=speed*spread*launch;
        float h=t*t*b.z*air*1.4f;
        float3 p=start+r*(wind*reach+float3(.12f*t,.025f+h,.23f*t)*launch);
        float rad=r*(.41f+(1.43f+.61f*b.y)*spread)*(.16f+.84f*launch);
        // Seat the near edge above the ground and roll away from
        // the viewer. Flat screen sprites intersect the launch deck
        // in a conspicuous straight line, especially during pitch.
        float2 away=length(forward.xz)>.01f?normalize(forward.xz):float2(1,0);
        float2 flank=float2(-away.y,away.x);
        p.xz+=rad*(flank*corner.x+away*corner.y*(.38f+.56f*abs(forward.y)));
        p.y+=rad*(1.f+corner.y)*(.15f+.53f*air);
        float z=dot(p,forward);
        float2 xy=float2(dot(p,right),dot(p,up));
        float4 clip=float4(pivot*z+xy*(2.f*focal)/screen,.1f,z);
        float alpha=(1.f-smoothstep(.45f,1.f,t))*(.27f+.52f*air);
        alpha*=smoothstep(0.f,.08f,t)*(1.f-smoothstep(.52f,1.f,e.direction.y));
        if(z<.1f || z<.22f*rad)clip=float4(0,0,-1,1);
        return {clip,corner,float4(alpha,air,t,e.age),a.xy,WashCloud,float2(0),float4(0)};
    }
    if(e.kind==EntryWake){
        // Hot compressed air supplies the bow light. Only material
        // leaving the surface supplies sparks and a persistent trail.
        float vapor=e.normal.x;
        // Two halos, the long wake, 19 sparks and ten faces of vapor.
        const uint vaporFaces=10u, firstVapor=32u-vaporFaces;
        float sparks=float(firstVapor-3u)*vapor;
        if(i>=3u && (vapor<=0.f || (i<firstVapor && float(i-3u)>=sparks)))return hiddenEffect();
        float3 right=readAxis(s,26), up=readAxis(s,29), forward=readAxis(s,23);
        float2 corner=burstCorners[vid%6], size=float2(s[0],s[1]);
        float2 pivot=float2(s[32],s[33])/size*float2(2,-2)+float2(-1,1);
        float3 start=e.center, delta=e.direction;
        float3 travel=-normalize(delta);
        float3 a=particleRandom(e.seed,i);
        float height=e.scale;
        float focal=max(1.f,s[34]);
        if(i<2u){
            // Keep the glow at hull depth so the incandescent facets
            // occlude it. Offset the luminous gas in the image plane.
            float z=dot(start,forward);
            float radius=max(height,1.9f*z/focal)*(i==0u?7.5f:1.95f);
            // Project the incoming flow so the bright shock leads the body
            // even at the edge of the field of view.
            float2 motion=effectMotion(travel,start,max(.1f,z),right,up,forward);
            float speed=length(motion);
            float2 axis=speed>.0001f?motion/speed:float2(1,0);
            float2 xy=float2(dot(start,right),dot(start,up))+radius*corner+motion*height*.47f;
            float4 clip=float4(pivot*z+xy*(2.f*s[34])/size,.1f,z);
            if(z<=.1f)clip=float4(0,0,-1,1);
            return {clip,corner,float4(e.air,float(i),vapor,saturate(speed)),float2(e.age,a.y),Incandescent,axis,float4(0)};
        }
        float3 tangent=normalize(cross(travel,abs(travel.y)<.8f?float3(0,1,0):float3(1,0,0)));
        float3 bitangent=cross(travel,tangent);
        if(i>=firstVapor){
            // The first few radii of shed material surround the hull.
            // Project both sides at their actual depth so the opaque
            // surface cuts the far side away as the camera turns.
            uint edge=(i-firstVapor+uint(corner.y>0.f))%vaporFaces;
            float angle=float(edge)*(2.f*M_PI_F/float(vaporFaces));
            float axial=corner.x<0.f?-.72f:5.5f;
            float2 radial=float2(cos(angle),sin(angle))*(1.15f+.16f*axial);
            float3 q=start+height*(radial.x*tangent+radial.y*bitangent-axial*travel);
            float z=dot(q,forward);
            float2 xy=float2(dot(q,right),dot(q,up));
            float4 clip=float4(pivot*z+xy*(2.f*s[34])/size,.1f,z);
            float2 view=float2(dot(start,tangent),dot(start,bitangent))/max(.1f,length(start));
            return {clip,radial,float4(axial,vapor,0,0),float2(e.age,particleRandom(e.seed,2u).y),
                    AblationVapor,view,float4(0)};
        }
        bool plume=i==2u;
        float phase=0.f;
        if(!plume){
            // Shed material at the shoulder of the hot cap, then peel
            // it outward and downstream as it cools. Change the release
            // point each cycle, independently of the particle speed.
            float cycle=a.x+e.age*(1.25f+floor(a.z*6.f)*.25f);
            phase=fract(cycle);
            float angle=6.283185f*particleRandom(e.seed^uint(floor(cycle)),i+32u).x;
            float3 across=tangent*cos(angle)+bitangent*sin(angle);
            float drift=height*(.88f+phase*(2.5f+6.7f*a.y));
            float lag=height*(phase*(6.f+49.f*a.z)-.48f);
            start+=across*drift-travel*lag;
            delta=(across*.13f-travel)*height*(1.2f+7.f*a.y)*smoothstep(0.f,.09f,phase);
        }
        float z=dot(start,forward), dz=dot(delta,forward);
        float2 xy=float2(dot(start,right),dot(start,up));
        float2 span=float2(dot(delta,right),dot(delta,up));
        float2 projected=span*z-xy*dz;
        float len=length(projected);
        float2 side=len>1e-7f?float2(-projected.y,projected.x)/len:float2(1,0);
        float u=corner.x*.5f+.5f;
        float depth=z+dz*u;
        float width=plume?max(height*(3.1f+3.f*vapor+u*(6.f+38.f*vapor)),3.6f*depth/focal):max(height*.058f,1.08f*depth/focal);
        xy+=span*u+side*(corner.y*width);
        float4 clip=float4(pivot*depth+xy*(2.f*s[34])/size,.1f,depth);
        if(!plume){
            float fade=saturate(sparks-float(i-3u))*(1.f-smoothstep(.02f,.97f,phase))*(.33f+.81f*a.x);
            float3 ember=mix(float3(1.95f,1.19f,.54f),float3(1.4f,.24f,.025f),sqrt(phase));
            return {clip,float2(-corner.x,corner.y),float4(ember,0.f)*fade,
                    float2(0),Streak,float2(0),float4(0)};
        }
        return {clip,float2(u,corner.y),float4(e.air,height,length(delta),vapor),
                float2(e.age,a.y),IonTrail,float2(0),float4(0)};
    }
    if(e.kind==HeatBeam){
        if(i>0)return hiddenEffect();
        // A single strip with independent endpoint depths. Let the
        // hardware near plane clip the strip even when the camera passes it.
        float3 right=readAxis(s,26), up=readAxis(s,29), forward=readAxis(s,23);
        float3 start=e.center, delta=e.direction;
        float z=dot(start,forward), dz=dot(delta,forward);
        float2 a=float2(dot(start,right),dot(start,up));
        float2 b=float2(dot(delta,right),dot(delta,up));
        float2 dir=b*z-a*dz;
        float len=length(dir);
        float2 side=len>1e-8f?float2(-dir.y,dir.x)/len:float2(1,0);
        float2 corner=burstCorners[vid%6], size=float2(s[0],s[1]);
        float t=.5f+.5f*corner.x, depth=z+dz*t;
        float width=max(e.scale,2.5f*depth/max(1.f,s[34]));
        float2 xy=a+b*t+side*(corner.y*width);
        float2 pivot=float2(s[32],s[33])/size*float2(2,-2)+float2(-1,1);
        return {float4(pivot*depth+xy*(2.f*s[34])/size,.1f,depth),
                corner,float4(0),float2(0),Ribbon,float2(0),float4(0)};
    }
    if(e.kind==PlasmaSample || e.kind==VaporSample){
        float3 center=e.center, path=e.direction;
        float3 right=readAxis(s,26), up=readAxis(s,29), forward=readAxis(s,23);
        float2 corner=burstCorners[vid%6], screen=float2(s[0],s[1]);
        float2 pivot=float2(s[32],s[33])/screen*float2(2,-2)+float2(-1,1);
        float2 grid=float2(e.seed&65535u,e.seed>>16);
        if(e.kind==VaporSample){
            // Two overlapping lobes along the Mach surface. Stretch each
            // downstream with the air and keep a round profile end-on.
            float span=length(path), outer=float(i);
            float3 aft=-float3(e.normal);
            center+=path*(.06f+.26f*outer)+aft*(span*(.7f+.42f*outer));
            float depth=dot(center,forward);
            if(depth<.1f)return hiddenEffect();
            float2 motion=effectMotion(aft,center,depth,right,up,forward);
            float stretch=length(motion);
            float2 along=stretch>.0001f?motion/stretch:float2(1,0);
            float2 across=float2(-along.y,along.x);
            float radius=span*(.23f+.19f*outer);
            float2 xy=float2(dot(center,right),dot(center,up));
            xy+=along*corner.x*(radius+1.1f*span*stretch)+across*corner.y*radius;
            float z=.1f*depth/max(.05f,depth-.5f*radius);
            return {float4(pivot*depth+xy*(2.f*s[34])/screen,z,depth),
                    corner,float4(e.air,e.age,outer,0),grid,Condensed,float2(0),float4(0)};
        }
        // Plasma fills the front with soft spots and sheds edge strips.
        float facing=abs(dot(float3(e.normal),center))*rsqrt(max(1.e-6f,dot(center,center)));
        float depth=dot(center,forward);
        float2 xy=float2(dot(center,right),dot(center,up));
        if(i==0u){
            if(dot(path,path)==0.f)return hiddenEffect();
            float3 axis=e.normal;
            float3 spread=path-axis*dot(path,axis);
            float3 offset=spread*(e.scale*1.38f/max(.00001f,length(spread)));
            center+=offset;
            xy+=float2(dot(offset,right),dot(offset,up));
            depth+=dot(offset,forward);
            float2 flow=effectMotion(path,center,max(.1f,depth),right,up,forward);
            float2 side=float2(-flow.y,flow.x)/max(1.e-6f,length(flow));
            float t=.5f+.5f*corner.x;
            depth+=t*dot(path,forward);
            xy+=t*float2(dot(path,right),dot(path,up));
            float width=2.55f*e.scale+t*.047f*length(path);
            xy+=side*corner.y*width;
            float z=.1f*depth/max(.05f,depth-.8f*e.scale);
            return {float4(pivot*depth+xy*(2.f*s[34])/screen,z,depth),
                    float2(t,corner.y),float4(e.air,e.age,length(path)/e.scale,0),grid,PlasmaWake,float2(0),float4(0)};
        }
        xy+=corner*(2.65f*e.scale);
        // Test the near part of the luminous volume against the skin.
        float z=.1f*depth/max(.05f,depth-1.1f*e.scale);
        return {float4(pivot*depth+xy*(2.f*s[34])/screen,z,depth),
                corner,float4(e.air,e.age,facing,0),grid,Ionized,float2(0),float4(0)};
    }
    bool ground=e.kind==SurfaceBlast, scrape=e.kind==Sparks || e.kind==HullStrike;
    bool fire=e.kind==Explosion || ground;
    bool muzzle=e.kind==Explosion && dot(float3(e.direction),float3(e.direction))>.5f;
    // Lay the ground sheet under the fireball so the far edge cannot
    // stripe across the rising plume. Keep the flash last and seeds stable.
    if(ground && i<=25u)i=i==0u?25u:i-1u;
    if(fire && !muzzle){
        if(i==12u)i=31u;
        else if(i==31u)i=12u;
    }
    uint shape=scrape?Streak:(i<8?Puff:(i==8?Flash:(i<19?Shard:Streak)));
    if(fire)shape=(i<21u || (ground && i<25u))?Shard:Streak;
    float t=e.age, r=clamp(e.scale,.12f,fire?28.f:8.f);
    float3 center=e.center, n=e.normal;
    float3 a=particleRandom(e.seed,i), b=particleRandom(e.seed,i+32);
    float3 ray=normalize(2.f*a-1.f);
    float gravity=s[69];
    float3 right=readAxis(s,26), up=readAxis(s,29), forward=readAxis(s,23);
    float2 axis=float2(1,0);
    float width, radius;
    float4 tint;
    float2 variation=b.xy;
    if(muzzle){
        // A short pulse through the same core and expanding shock volumes
        // as a solid motor. The bore stays in the frame of the shot.
        float3 bore=e.direction;
        float confined=e.air;
        float end=mix(.073f,.125f,confined);
        float pulse=1.f-smoothstep(.014f,end,t);
        if(i<12u){
            if(pulse<=0.f)return hiddenEffect();
            float reach=r*mix(5.4f,8.f,confined)*mix(.32f,1.f,smoothstep(0.f,.03f,t));
            e.scale=.42f*r;
            e.direction=bore*reach;
            e.normal=float3(pulse,0,0);
            e.seed=(e.seed&~15u)|SolidMotor;
            return exhaustVertex(e,i,burstCorners[vid%6],s);
        }
        if(i==12u){
            shape=Flash;
            width=radius=r*mix(3.f,2.1f,confined);
            tint=float4(1.7f,1.31f,.71f,.24f)*pulse*(1.f-smoothstep(.006f,.067f,t));
        }else{
            // Let the hot jet give way to a trail of smoke in air.
            shape=Puff;
            float u=t/.22f;
            float3 lateral=ray-bore*dot(ray,bore);
            float spread=mix(3.9f,1.2f,confined);
            float travel=(.22f+6.f*u)*(.45f+.95f*b.z);
            center+=r*(bore*travel+lateral*(.14f+spread*u));
            width=radius=r*(.35f+(1.f+spread)*u)*(.72f+.62f*b.x);
            float smoke=confined*(1.f-pulse);
            smoke=.32f*smoke*smoke*(1.f-smoothstep(.45f,1.f,u));
            tint=float4(0.f,smoke,b.z,t);
        }
    }else if(e.kind==DustKick || (e.kind==HullStrike && i<5)){
        // A short fan of fine ejecta at the actual contact, with the
        // surface velocity already carried by the source.
        shape=Powder;
        float u=t/.25f;
        float3 tangent=ray-n*dot(n,ray);
        float rise=t*(1.2f+3.3f*b.z)*sqrt(r)-.5f*gravity*t*t;
        center+=n*max(.025f,rise)+tangent*(.05f+u*(.55f+1.9f*b.y))*r;
        radius=width=r*(.14f+.44f*u)*(.7f+.5f*b.x);
        float alpha=(1.f-smoothstep(.08f,.25f,t))*(.58f+.21f*a.z);
        tint=float4(alpha,e.kind==HullStrike?1.f:0.f,b.z,t);
    }else if(e.kind==Fire){
        // A few tongues climb around the tank skin. Burning propellant
        // carries its oxidizer. Only air supports a rising column of soot.
        float3 side=ray-n*dot(ray,n);
        side*=rsqrt(max(.0001f,dot(side,side)));
        center+=r*(side*(.9f+.4f*t)+n*t*(2.6f+2.f*a.y));
        center.y+=.5f*gravity*t*t*e.air;
        radius=width=r*(.35f+.17f*b.x+.44f*t);
        center-=forward*radius*.32f;
        float heat=(.76f+.24f*a.x)*(1.f-smoothstep(.055f,.32f+.11f*b.y,t));
        float smoke=.32f*sqrt(e.air)*(1.f-smoothstep(.23f,.6f,t));
        tint=float4(heat,smoke,b.z,t);
    }else if(e.kind==Leak && i==0){
        // Overlap the next pulse to keep the jet joined to the puncture.
        shape=Spray;
        center+=n*r*.41f;
        float depth=max(.1f,dot(center,forward));
        float2 along=effectMotion(n,center,depth,right,up,forward);
        float speed=length(along);
        axis=speed>.001f?along/speed:axis;
        width=.078f*r;
        radius=.41f*r*speed+width*.2f;
        tint=float4(.52f,.73f,.86f,.84f)*(1.f-smoothstep(.08f,.15f,t));
    }else if(e.kind==Leak){
        // A narrow stream broadens into a cone of droplets. The expelled
        // material itself remains visible in vacuum and spreads faster.
        shape=Mist;
        float u=t/.45f;
        float distance=(.04f+u*(1.6f+1.7f*a.x))*r;
        float spread=distance*(.24f-.13f*e.air);
        center+=n*distance+(ray-n*dot(ray,n))*spread;
        radius=width=r*(.044f+.17f*u)+spread*(.28f+.43f*b.x);
        tint=float4(.55f*(1.f-smoothstep(.06f,.45f,t)),0.f,b.z,t);
    }else if(fire && i<12u){
        // The expanding gas has a hot core surrounded by rolling lobes.
        // Draw the far side first and the central glow last. A surface
        // vents upward and ejects a separate curtain of pulverized rock.
        shape=Fireball;
        float air=sqrt(e.air);
        // Let the luminous front outrun the lobes before the fire rolls up.
        float age=max(0.f,t-.052f);
        float onset=smoothstep(.052f,.16f,t);
        float cloud=1.f-exp2(-9.f*age);
        bool base=ground && i<5u;
        float lift=ground?.57f+(base?.2f:1.22f)*cloud:0.f;
        float shell=i<9u?1.f:.3f;
        float3 dir=ray;
        // Keep the hot core at the source while the outer cells spread.
        if(ground)dir+=n*(abs(dot(n,dir))-dot(n,dir))*.78f;
        float extent=(.27f+cloud*(ground?2.66f:1.66f))*(.74f+.45f*b.y);
        if(base)dir-=n*dot(n,dir);
        center+=r*(dir*shell*extent+n*lift);
        float rise=age*smoothstep(0.f,.34f,age)*sqrt(max(0.f,gravity)/9.81f);
        if(ground)center+=n*air*rise*(1.9f+r*(base?.25f:3.2f));
        else center.y+=air*(.5f*gravity*t*t+rise*(2.7f+r*3.2f));
        float grow=.31f+1.24f*cloud+.55f*air*age;
        radius=width=r*grow*(.72f+.52f*b.x)*(ground?1.64f:1.f);
        center-=forward*radius*(.21f+.3f*float(i)/11.f);
        float hotTime=(.34f+.21f*a.x+.38f*air)*(ground?1.24f:1.f);
        float heat=onset*(1.f-smoothstep(.09f,hotTime,age));
        if(base)heat*=.72f;
        float ash=air*onset*(1.f-smoothstep(.49f,1.23f+.37f*b.z,t));
        tint=float4(heat,ash,b.z,t);
    }else if(fire && i==12u){
        // Project the front over the source. Its radius expands most
        // rapidly in the first few frames, independent of the smoke.
        shape=BlastFront;
        float air=sqrt(e.air);
        float rate=32.f-9.f*air;
        float expansion=1.f-exp2(-rate*t);
        // Finish expanding at Flight::IMPACT_FLASH_RISE, before revealing
        // the excavated mesh. The shell then holds its radius as it fades.
        if(ground)expansion=saturate(expansion/(1.f-exp2(-rate*.09f)));
        float front=r*(.38f+(ground?5.8f:3.65f)*expansion);
        radius=width=front*1.65f;
        float shell=(.28f+.72f*air)*(1.f-smoothstep(.052f,.19f,t));
        tint=float4(1.f-smoothstep(.022f,.125f,t),shell,abs(dot(n,forward)),ground?1.f:0.f);
        variation=float2(dot(n,right),dot(n,up));
    }else if(ground && i<21u){
        // A radial fan lifts dense streaks of substrate. Align the long
        // axis of each plume to its projected path from the impact point.
        shape=EjectaFan;
        float theta=(float(i-13u)+.6f*a.z)*.78539816f;
        float3 tangent=ejectaTangent(n);
        float3 side=tangent*cos(theta)+cross(tangent,n)*sin(theta);
        float travel=t/(1.f+e.air*1.6f*t);
        float3 v=r*(side*(6.2f+10.4f*a.x)+n*(4.f+11.f*b.x));
        float3 span=travel*v-n*(.5f*gravity*t*t);
        center+=span*.56f;
        float depth=max(.1f,dot(center,forward));
        float2 along=effectMotion(span,center,depth,right,up,forward);
        float lengthOnScreen=length(along);
        axis=lengthOnScreen>.001f?along/lengthOnScreen:axis;
        width=r*(.37f+3.8f*travel)*(.78f+.56f*b.z);
        radius=width+.54f*lengthOnScreen;
        float rise=smoothstep(0.f,.09f,t);
        float fade=1.f-smoothstep(.21f,1.42f,t);
        tint=float4(rise*fade,1.f-smoothstep(.02f,.44f,t),b.z,t);
    }else if(ground && i>=25u && i<31u && e.air>0.f){
        // Air swept up by the blast lifts a low front of dust. Decelerate
        // as it sweeps up more material, leaving billows behind the edge.
        float air=sqrt(e.air);
        float spread=1.f-exp2(-3.6f*t);
        float reach=r*(1.3f+16.f*spread);
        float3 tangent=ejectaTangent(n), across=cross(tangent,n);
        if(i==25u){
            float alpha=air*smoothstep(.04f,.19f,t)*(1.f-smoothstep(.47f,1.55f,t));
            if(alpha<=0.f)return hiddenEffect();
            float2 uv=burstCorners[vid%6];
            float3 pos=center+n*(r*.36f)+1.22f*reach*(tangent*uv.x+across*uv.y);
            float depth=dot(pos,forward);
            float2 size=float2(s[0],s[1]),xy=float2(dot(pos,right),dot(pos,up));
            float2 pivot=float2(s[32],s[33])/size*float2(2,-2)+float2(-1,1);
            float4 clip=float4(pivot*depth+xy*(2.f*s[34])/size,.1f,depth);
            return {clip,uv,float4(alpha,spread,b.z,t),variation,DustFront,float2(0),float4(0)};
        }
        shape=Powder;
        float theta=(float(i-26u)+.52f*a.z)*1.2566371f;
        float3 side=tangent*cos(theta)+across*sin(theta);
        float settle=.5f*gravity*t*t;
        float lift=max(.06f*r,r*spread*(.74f+1.09f*a.x)-settle);
        center+=side*(reach*(.68f+.21f*b.z))+n*lift;
        radius=r*(.64f+(3.7f+1.9f*b.x)*spread);
        width=radius*(.25f+.39f*abs(dot(forward,n)));
        float alpha=air*smoothstep(.06f,.31f,t)*(1.f-smoothstep(.54f,1.58f,t));
        tint=float4(.83f*alpha,0.f,b.z,t);
    }else if(shape==Puff){
        // Small ruptures release cold dust and slivers of torn skin.
        float heat=0.f;
        float smoke=sqrt(e.air)*(1.f-smoothstep(.23f,1.2f*(.7f+.3f*b.z),t));
        float burst=1.f-exp2(-7.f*t);
        radius=r*.67f*(.45f+.53f*b.x+.54f*burst);
        width=radius;
        center+=ray*r*(.48f+burst*1.2f);
        center.y+=e.air*t*(1.9f+.5f*gravity*t);
        center-=forward*radius*.4f;
        tint=float4(heat,smoke*.36f,b.z,t);
    }else if(shape==Flash){
        float flash=1.f-smoothstep(.0f,.095f,t);
        radius=width=r*2.35f*(1.f+2.f*t);
        center-=forward*r*.72f;
        tint=float4(float3(1.f,.54f,.14f)*flash*.48f,0.f);
    }else if(shape==Shard){
        // Torn, tumbling slivers of skin catch the light as they turn.
        float travel=t/(1.f+t*e.air*.52f);
        if(ground){
            ray+=n*(.31f+abs(dot(ray,n))-dot(ray,n));
            center-=n*.5f*gravity*t*t;
        }
        center+=ray*r*(.65f+(3.f+6.f*b.x)*travel);
        float spin=b.y*6.28f+t*(7.f+14.f*a.z);
        axis=float2(cos(spin),sin(spin));
        radius=r*(.071f+.131f*b.y);
        width=radius*(.13f+.38f*abs(cos(spin*1.7f)));
        float glint=smoothstep(.1f,1.f,sin(spin*1.7f));
        float3 color=mix(float3(.09f,.11f,.14f),float3(.74f,.79f,.86f),glint);
        if(ground){
            width=radius*(.48f+.35f*a.x);
            color=mix(float3(.085f,.056f,.039f),float3(.54f,.41f,.29f),glint);
        }
        color+=float3(.9f,.23f,.02f)*(1.f-smoothstep(.0f,.26f,t));
        tint=float4(color,1.f)*(1.f-smoothstep(.6f,1.2f,t));
    }else{
        float3 v;
        float life;
        if(scrape){
            // Bias the shower against the slip and above the contact plane.
            float3 tangent=ray-n*dot(ray,n);
            if(e.kind==HullStrike){
                v=(tangent*(3.5f+12.f*b.x)+n*(1.4f+7.1f*b.z))*sqrt(r);
            }else{
                v=(float3(e.direction)*(4.f+8.f*b.x)+tangent*5.f+n*(.9f+3.9f*b.z))*sqrt(r);
            }
            center+=v*t+n*.018f;
            center.y-=.5f*gravity*t*t;
            v.y-=gravity*t;
            life=e.kind==HullStrike?.25f:.32f;
        }else{
            if(ground){
                ray+=n*(.31f+abs(dot(ray,n))-dot(ray,n));
                center-=n*.5f*gravity*t*t;
            }
            v=ray*r*(7.f+13.f*b.x);
            center+=v*(t/(1.f+e.air*t));
            life=fire?.77f:.5f;
        }
        // Project the velocity into the image plane. Keep the hot core
        // legible when its physical width drops below one screen sample.
        float depth=max(.1f,dot(center,forward));
        float2 along=effectMotion(v,center,depth,right,up,forward);
        float speed=length(along);
        axis=speed>.001f?along/speed:axis;
        float pixel=depth/max(1.f,s[34]);
        width=max(.033f*r,pixel*1.45f);
        radius=width+speed*(.005f+.014f*b.z)*(fire?1.72f:1.f);
        float k=t/(life*(.45f+.55f*b.y));
        float fade=(1.f-smoothstep(.36f,1.f,k))*saturate(.17f*r/pixel);
        tint=float4(1.7f,1.05f-.83f*k,.43f-.42f*k,0.f)*fade;
    }

    // Most billboards share a depth. Clip spent or near-eye
    // quads here, before smoke texture sampling and blending.
    float depth=dot(center,forward);
    float2 size=float2(s[0],s[1]);
    float2 corner=burstCorners[vid%6];
    float2 offset=axis*radius*corner.x+float2(-axis.y,axis.x)*width*corner.y;
    // Let the base of a cloud spread over the ground. A single depth
    // across the whole puff would slice it in half at the crater rim.
    if(ground && (shape==Fireball || shape==EjectaFan || shape==Powder)){
        float3 pos=center+right*offset.x+up*offset.y;
        float rise=dot(pos-float3(e.center),n);
        float trim=max(0.f,-rise);
        float3 nearSide=forward-n*dot(n,forward);
        center=pos+trim*(n-.67f*nearSide);
        depth=dot(center,forward);
        offset=float2(0);
    }
    float2 xy=float2(dot(center,right),dot(center,up))+offset;
    float2 pivot=float2(s[32],s[33])/size*float2(2,-2)+float2(-1,1);
    float4 clip=float4(pivot*depth+xy*(2.f*s[34])/size,.1f,depth);
    // Keep the lens glow soft over a nearby foreground rim. It still
    // occludes behind remote terrain or a camera-facing obstruction.
    if(shape==BlastFront)clip.z*=depth/max(.1f,max(.25f*depth,depth-radius*(ground?.95f:.55f)));
    if(depth<.1f || !any(tint.xy>0.f))clip=float4(0,0,-1,1);
    return {clip,corner,tint,variation,shape,float2(0),float4(0)};
}

// Distance to the far wall. The near wall is the rasterized surface.
// Clip each slab separately so near-axial views have no divisions by zero.
inline float exhaustExit(float3 p,float3 d,float span,float slope){
    float w=2.5f+slope*p.x;
    float2 hi=d.yz-slope*d.x, lo=-d.yz-slope*d.x;
    float t=d.x>0.f?(span-p.x)/d.x:(d.x<0.f?-p.x/d.x:1.e6f);
    if(hi.x>0.f)t=min(t,(w-p.y)/hi.x);
    if(hi.y>0.f)t=min(t,(w-p.z)/hi.y);
    if(lo.x>0.f)t=min(t,(w+p.y)/lo.x);
    if(lo.y>0.f)t=min(t,(w+p.z)/lo.y);
    return max(0.f,t);
}

// Sample the moving mixing layer at the ray's closest approach to the
// jet. In nearly axial views, weight the middle of the visible chord.
constexpr sampler refractionSampler(coord::normalized,address::clamp_to_edge,filter::linear);
inline float4 refracted(EffectRaster in,texture3d<float> noise,texture2d<float> background){
    float3 p=float3(in.uv,in.tint.x),eye=in.eye.xyz;
    float3 d=normalize(p-eye);
    float span=in.tint.y,slope=.145f;
    if(eye.x>=0.f && eye.x<=span && max(abs(eye.y),abs(eye.z))<=2.5f+slope*eye.x)p=eye;
    float chord=exhaustExit(p,d,span,slope);
    float crossRay=dot(d.yz,d.yz);
    float u=clamp(-dot(p.yz,d.yz)/max(.0001f,crossRay),0.f,chord);
    float3 q=p+d*mix(.5f*chord,u,smoothstep(.002f,.065f,crossRay));
    float x=max(q.x,0.f),r=length(q.yz)/(1.5f+.094f*x);
    float layer=smoothstep(0.f,1.9f,x)*(1.f-smoothstep(.41f,1.f,x/span));
    layer*=smoothstep(.28f,.92f,in.tint.w)*in.tint.z*(1.f-smoothstep(.35f,1.48f,r));
    if(layer<=.001f)return float4(0);
    // Two scales of eddies advect downstream with the simulation clock.
    // Displacements shrink with projected nozzle size and are bounded
    // even when the viewer is inside the jet.
    float age=in.variation.x;
    float3 uv=float3(q.yz*.145f,x*.071f)+float3(.125f*age,in.variation.y,-.875f*age);
    float2 roll=noise.sample(cloudSampler,uv,level(0.f)).rg-.5f;
    float3 eddy=uv*3.f+float3(.16f*roll,.5f*age);
    float2 fine=noise.sample(cloudSampler,eddy,level(0.f)).rg-.5f;
    float2 size=float2(background.get_width(),background.get_height());
    float radius=size.x*in.eye.w/max(1.f,length(q-eye));
    float2 offset=min(10.f,radius*.78f)*(.94f*roll+.56f*fine);
    float3 warped=background.sample(refractionSampler,(in.clip.xy+offset)/size,level(0.f)).rgb;
    return float4(warped,1.f)*layer;
}

inline float4 exhaustLight(EffectRaster in,texture3d<float> noise){
    bool outer=in.shape>=Exhaust+16u;
    uint family=(in.shape-Exhaust)&15u;
    float span=in.tint.y, power=in.tint.z, air=in.tint.w;
    float age=in.variation.x,phase=in.variation.y;
    float3 p=float3(in.uv,in.tint.x), eye=in.eye.xyz;
    float3 d=normalize(p-eye);
    float slope=exhaustSlope(family,air,outer);
    if(eye.x>=0.f && eye.x<=span && max(abs(eye.y),abs(eye.z))<=2.5f+slope*eye.x)p=eye;
    float distance=exhaustExit(p,d,span,slope);
    float nearWidth=2.5f+slope*p.x, farWidth=nearWidth+slope*distance*d.x;
    bool saturn=family==Saturn, solid=family==SolidMotor, turbine=family==DryJet;
    bool merlin=family==Merlin || family==VacuumMerlin;
    bool clean=family==Hydrolox || family==Methalox;
    float spread=1.f-air;
    float freeJet=spread*spread;
    // Clean-burning jets reveal the wave fronts through the flame.
    // Soot and incandescent solid particles veil most of that contrast.
    float contrast=clean?1.f:(saturn?.19f:(solid?.12f:(merlin?.79f:.6f)));
    float cells=contrast*in.cells.y*(1.f-smoothstep(.85f,.995f,abs(d.x)));
    float3 hot=float3(1.95f,1.38f,.70f);
    float3 fire=float3(1.30f,.32f,.035f);
    float3 shell=float3(.93f,.38f,.095f);
    float intensity=.84f;
    if(saturn){
        hot=float3(1.96f,1.24f,.48f);
        fire=float3(1.66f,.36f,.026f);
        shell=float3(1.38f,.30f,.035f);
        intensity=1.06f;
    }else if(merlin){
        hot=float3(2.24f,1.91f,1.26f);
        fire=float3(1.43f,.59f,.135f);
        shell=float3(1.f,.48f,.21f);
        intensity=family==Merlin?.96f:.62f;
    }else if(clean){
        hot=float3(1.01f,1.47f,2.14f);
        fire=float3(.21f,.47f,1.26f);
        shell=float3(.42f,.41f,1.f);
        intensity=family==Hydrolox?.34f:.82f;
    }else if(solid){
        hot=float3(2.2f,1.96f,1.53f);
        fire=float3(1.33f,.73f,.36f);
        shell=float3(.95f,.62f,.37f);
        intensity=1.28f;
    }else if(family==HotDuct){
        hot=float3(1.51f,1.41f,1.95f);
        fire=float3(.43f,.39f,.93f);
        shell=float3(.76f,.36f,.19f);
        intensity=.39f;
    }else if(family==Hypergolic){
        hot=float3(1.67f,1.44f,1.16f);
        fire=float3(.94f,.47f,.22f);
        intensity=.54f;
    }
    // More samples near the narrower end. The differential of this
    // remapping keeps the optical thickness independent of viewing angle.
    float3 radiance=float3(0);
    float extinction=0.f;
    for(uint j=0u;j<10u;j++){
        float u=(float(j)+.5f)*.1f;
        float denom=mix(farWidth,nearWidth,u);
        float3 q=p+d*(distance*u*nearWidth/denom);
        float ds=.1f*distance*nearWidth*farWidth/(denom*denom);
        float x=max(0.f,q.x), t=saturate(x/in.eye.w);
        // Blend the jet into the turbulent wash over the last few radii.
        float impingement=saturate((in.eye.w-span)*.2f);
        ds*=mix(1.f,smoothstep(0.f,min(10.f,.41f*span),span-x),impingement);
        float radial=length(q.yz);
        if(family==Xenon){
            float r=radial/(.82f+.105f*x);
            float beam=exp2(-2.6f*r*r)*(1.f-smoothstep(.0f,1.f,t));
            radiance+=mix(float3(.56f,1.04f,1.5f),float3(.13f,.24f,.87f),saturate(t*2.f))*beam*ds;
            continue;
        }
        // Two shearing scales of advected gas. Neither density nor color
        // is modulated by an axial stripe pattern or a strip coordinate.
        float3 uv=float3(q.yz*.16f,x*.055f)+float3(phase,.25f*age+phase,-1.75f*age);
        float2 roll=noise.sample(cloudSampler,uv,level(0.f)).rg-.5f;
        float mixIn=smoothstep(.01f,.31f,t);
        if(outer){
            // The pressure-dependent, limb-brightened shock opens into
            // a diffuse gas fan as ambient confinement disappears.
            float fan=.067f+spread*(family==VacuumMerlin?.49f:.62f);
            float radius=1.f+fan*x;
            float shear=roll.x+.85f*roll.y;
            float wall=radial/radius-.19f*mixIn*shear;
            float z=(wall-.8f)/(.145f+.26f*t);
            float shock=exp2(-1.6f*z*z)*smoothstep(0.f,.08f,t)*(1.f-smoothstep(.14f,.98f,t));
            shock*=saturate(.73f+.71f*shear)/(radius*(1.f+.032f*x*spread));
            float3 hue=mix(shell,float3(.81f,.73f,.69f),spread*.72f);
            float halo=exp2(-1.55f*wall*wall)*(1.f-smoothstep(.03f,1.f,t))/radius;
            float ash=air*(solid?1.4f:(saturn?.14f:.018f))*mixIn*halo*saturate(.68f+shear);
            float3 scattered=float3(.69f,.66f,.62f)*ash;
            // In free expansion the outer gas is visible as a diffuse
            // fan. There is no confining air to support a bright shock.
            float light=shock*(.52f-.44f*freeJet)+halo*(.128f+.125f*freeJet);
            float fade=1.f-smoothstep(1.13f,1.34f,radial/radius);
            radiance+=(hue*light*intensity+scattered)*ds*fade;
            extinction+=(intensity*light*.78f+ash)*ds*fade;
            continue;
        }
        float3 fineUV=float3(.39f*q.yz+.19f*roll,.143f*x-5.25f*age)+phase;
        float2 grit=noise.sample(cloudSampler,fineUV,level(0.f)).rg-.5f;
        float curl=roll.x+1.12f*roll.y+.51f*grit.x+.39f*grit.y;
        float2 streak=q.yz+(.15f+mixIn*(.30f+.023f*x))*roll;
        float r=length(streak);
        if(turbine){
            // Dry turbines have a faint warm exit and transparent mixing wake.
            float haze=exp2(-1.8f*r*r/(1.f+.19f*x))*(1.f-smoothstep(.02f,1.f,t));
            float gas=haze*ds*saturate(.55f+.67f*curl);
            radiance+=(float3(.88f,.34f,.12f)*exp2(-1.72f*x)*power+float3(.135f,.144f,.158f))*gas;
            extinction+=.23f*gas;
            continue;
        }
        // The expansion fan takes a few exit radii to reach the axis.
        // In thin air density then falls with the growing flow area and
        // the hot gas cools. A vacuum bell starts closer to full expansion.
        float opening=freeJet*(family==VacuumMerlin?.13f:.204f);
        float widening=opening*(x-2.f*(1.f-exp2(-.72f*x)));
        float coreWidth=.92f+x*((merlin?.016f:(saturn?.039f:.027f))+.024f*spread)+widening;
        // Opposing oblique fronts reflect between the axis and shear
        // layer. Spacing contracts as the jet mixes. Disturb the fronts
        // with the same gas field, leaving the nozzle attachment steady.
        float wave=0.f,focus=0.f,amplitude=0.f;
        if(cells>0.f){
            float cycle=x*abs(in.cells.x);
            amplitude=cells*smoothstep(0.f,.18f,cycle)*(1.f-smoothstep(.65f,4.8f,cycle));
            float phaseCell=cycle*(1.f+.035f*cycle)+(in.cells.x>0.f?.12f:.62f);
            float cone=2.f*abs(fract(phaseCell+.5f+.052f*mixIn*curl)-.5f);
            float radialRatio=r/coreWidth;
            float front=abs(radialRatio-.90f*cone);
            wave=1.f-smoothstep(.04f,.32f+.18f*t,front);
            focus=1.f-smoothstep(.28f,.92f,1.32f*cone+1.44f*radialRatio);
            coreWidth*=1.f+amplitude*(.42f*cone-.20f);
        }
        float rho=r/coreWidth;
        float breakup=mixIn*(clean?.36f:.78f)*curl*(1.f-.83f*freeJet);
        float body=1.f-smoothstep(.44f,1.24f,rho+.42f*t-breakup);
        float falloff=(1.f-smoothstep(.2f,1.f,t-.24f*breakup))*(1.f-smoothstep(.8f,1.f,t));
        float core=body*falloff*(.74f+.32f*curl)/coreWidth;
        core/=1.f+widening*(1.f+.047f*x);
        float white=(1.f-smoothstep(.02f,.78f,t+.29f*rho-.41f*breakup));
        float3 flame=mix(fire,hot,white);
        core*=1.f+amplitude*(1.12f*wave+2.1f*focus-.61f);
        flame+=amplitude*(wave*.28f+focus*.65f)*hot;
        // Soot from F-1 turbine exhaust veils the first few radii.
        if(saturn)flame*=.42f+.58f*smoothstep(0.f,3.4f,x);
        radiance+=flame*(intensity*core*ds);
        extinction+=intensity*core*.96f*ds;
    }
    float alpha=1.f-exp2(-extinction*power);
    return float4(1.f-exp2(-radiance*power*1.42f),alpha);
}

fragment float4 effectFragment(EffectRaster in [[stage_in]],texture3d<float> noise [[texture(2)]],
                               texture2d<float> background [[texture(7)]]){
    if(in.shape==BladeSweep){
        float r=length(in.uv);
        float aa=clamp(fwidth(r)*.5f,.001f,.035f);
        if(r<.13f || r>1.f+aa)return float4(0);
        float sweep=in.tint.x,blades=in.tint.y,radius=in.tint.z,view=in.tint.w;
        // Project the Wren airfoil chord into the disk. Match the two
        // different planforms, cylindrical roots, band boundaries and tips.
        float reach=r*radius;
        float chord=mix(.069f,.155f,smoothstep(.18f,.45f,r))
                    -.048f*smoothstep(.48f,.92f,r)-.072f*smoothstep(.94f,1.f,r);
        chord*=cos(.76f-.56f*r)*(blades>2.f?.87f:1.f);
        chord=mix(.087f,chord,smoothstep(.19f,.23f,reach));
        float incidence=min(6.f,sqrt(.91f+.09f/(view*view)));
        float pitch=6.2831853f/blades;
        float fraction=min(1.f,chord*incidence/(pitch*reach));
        float alpha=fraction;
        if(sweep<1.f){
            // Box-shutter integral over a periodic blade pitch. Include
            // the adjacent blade across the angular wrap, with no samples.
            float offset=mix(-.010f,.044f,smoothstep(.48f,1.f,r))*(blades>2.f?2.2f:.65f);
            float angle=atan2(in.uv.y,in.uv.x)+offset/reach;
            float d=abs(fract(angle/pitch+.5f)-.5f);
            float2 overlap=clamp(.5f*(sweep+fraction)-float2(d,1.f-d),0.f,min(sweep,fraction));
            alpha=(overlap.x+overlap.y)/sweep;
        }
        float band=smoothstep(.85f-aa,.85f+aa,r)-smoothstep(.884f-aa,.884f+aa,r);
        float3 paint=mix(float3(.09f,.125f,.17f),float3(1.f,.98f,.92f),band);
        paint=mix(paint,float3(1.f,.64f,.13f),smoothstep(.913f-aa,.913f+aa,r));
        paint=mix(float3(.54f,.59f,.65f),paint,smoothstep(.17f,.21f,reach));
        alpha*=smoothstep(.14f,.155f,reach)*(1.f-smoothstep(1.f-aa,1.f+aa,r));
        return float4(paint*in.variation.x,1.f)*alpha;
    }
    if(in.shape==Refract)return refracted(in,noise,background);
    float2 p=in.uv;
    if(in.shape==Bloom){
        float x=in.variation.x;
        float2 q=float2(max(0.f,abs(p.x)*(x+2.1f)-x),2.5f*p.y);
        float halo=exp2(-1.36f*dot(q,q))*(1.f-smoothstep(.79f,1.f,abs(p.x)));
        return in.tint*(.34f*halo);
    }
    if(in.shape>=Exhaust)return exhaustLight(in,noise);
    if(in.shape==Contrail){
        float age=in.tint.y;
        float cap=max(0.f,abs(p.x)-in.tint.w);
        float life=age+in.eye.x*saturate(.5f-.5f*p.x/max(.01f,in.tint.w));
        float forming=smoothstep(0.f,mix(.14f,.055f,in.tint.z),life);
        float3 uvw=float3(.16f*float2(p.x+in.tint.w,p.y)+in.variation,.048f*age);
        float2 roll=noise.sample(cloudSampler,uvw).rg-.5f;
        float2 eddy=noise.sample(cloudSampler,uvw*2.85f+.13f*roll.x).rg-.5f;
        float fine=noise.sample(cloudSampler,uvw*6.5f).g-.5f;
        float folds=roll.y+.56f*eddy.x+.25f*fine;
        float y=p.y+.42f*roll.x+.21f*eddy.y;
        float r=length(float2(cap,y));
        float body=(1.f-smoothstep(.22f,.98f,r-.36f*folds))*(1.f-smoothstep(.81f,1.f,abs(p.y)));
        float density=saturate(.87f+.66f*folds-.21f*r);
        float alpha=in.tint.x*forming*body*density*(1.f-smoothstep(.77f,1.f,cap));
        float sun=smoothstep(-.12f,.18f,in.cells.y);
        float light=saturate(.68f+.52f*y*in.cells.x+.68f*roll.x+.51f*eddy.y);
        float3 color=mix(float3(.53f,.63f,.76f),float3(1.f,.99f,.97f),light);
        color*=mix(float3(.12f,.16f,.24f),float3(1.f,.98f,.94f),sun);
        color*=mix(float3(1.f),float3(.99f,.961f,.89f),in.tint.z);
        return float4(color*alpha,alpha);
    }
    if(in.shape==WashCloud){
        float t=in.tint.z,age=in.tint.w;
        float2 offset=in.variation;
        float3 uvw=float3(.25f*p+offset,age*.25f);
        float2 roll=noise.sample(cloudSampler,uvw).rg-.5f;
        float2 fine=noise.sample(cloudSampler,uvw*3.f+float3(.13f*roll,.5f*age)).rg-.5f;
        float eddy=.66f*roll.x+1.06f*roll.y+.36f*fine.x+.53f*fine.y;
        float rim=dot(p,p);
        float body=saturate(.9f-rim+.96f*eddy)*(1.f-smoothstep(.65f,1.f,rim));
        float lit=saturate(.62f+.41f*p.y+eddy);
        float3 dust=mix(float3(.26f,.17f,.095f),float3(.75f,.64f,.5f),lit);
        float3 steam=mix(float3(.16f,.16f,.18f),float3(.87f,.83f,.74f),lit);
        float heat=1.f-smoothstep(0.f,.44f,t);
        float3 wash=mix(dust,steam,in.tint.y)+float3(.97f,.32f,.047f)*heat;
        return float4(wash,1.f)*(body*in.tint.x);
    }
    if(in.shape==Incandescent){
        float a=saturate(1.f-dot(p,p));
        float flare=.87f+.13f*sin(in.variation.x*47.f);
        float3 gas=float3(.52f,.79f,1.27f)*in.tint.x;
        float3 molten=float3(1.18f,.52f,.12f)*in.tint.z;
        if(in.tint.y<.5f){
            // A detached, blue-white compression front curves back around
            // the nose. Looking along the flow, it closes into a halo.
            float along=dot(p,in.cells);
            float across=dot(p,float2(-in.cells.y,in.cells.x));
            float oblique=smoothstep(.03f,.58f,in.tint.w);
            float shell=mix(length(p)-.24f,along-.195f+2.08f*across*across,oblique);
            float ridge=.83f*exp2(-470.f*shell*shell)+.27f*exp2(-45.f*shell*shell);
            float3 shock=float3(.45f,.85f,1.4f)*ridge*in.tint.x;
            return float4((shock+.20f*a*a*(gas+molten))*a*a*flare,0.f);
        }
        // Newly shed vapor is dense and amber next to the leading face.
        // Advect its wisps around the shoulders into the longer trail.
        float2 q=p+in.cells*(.24f*in.tint.w);
        float2 flow=q+in.cells*(1.6f*in.variation.x);
        float roll=noise.sample(cloudSampler,float3(1.35f*flow,in.variation.y)).g-.5f;
        float shell=length(q)-.52f+.19f*roll;
        float front=smoothstep(-.36f,.31f,dot(q,in.cells)*in.tint.w+.22f*(1.f-in.tint.w));
        float veil=in.tint.z*front*exp2(-44.f*shell*shell)*a;
        float3 haze=(.20f*gas+.45f*molten)*a*a*flare;
        return float4(haze+float3(.93f,.39f,.065f)*veil,.61f*veil);
    }
    if(in.shape==AblationVapor){
        // Sample a continuous volume across the seams. Dense, hot
        // filaments stream off the shoulders and cool into the wake.
        float x=in.tint.x, age=in.variation.x;
        float3 uvw=float3(p*.48f,x*.16f-age*1.5f)+in.variation.y;
        float2 roll=noise.sample(cloudSampler,uvw).rg-.5f;
        float2 fine=noise.sample(cloudSampler,uvw*float3(3.2f,3.2f,1.8f)+float3(.18f*roll,-.7f*age)).rg-.5f;
        float filament=.72f*roll.x+1.13f*roll.y+.41f*fine.x+.53f*fine.y;
        // Feather the silhouette from either side while retaining the
        // ring seen looking straight along the trail.
        float facing=abs(dot(normalize(p),in.cells))+.68f*(1.f-dot(in.cells,in.cells));
        float fade=smoothstep(-.72f,-.08f,x)*(1.f-smoothstep(.35f,5.5f,x));
        fade*=smoothstep(.16f,.78f,facing);
        float density=in.tint.y*fade*(.055f+.47f*smoothstep(-.19f,.47f,filament));
        float hot=saturate(.69f-.19f*x+filament);
        float3 ember=mix(float3(.87f,.16f,.025f),float3(1.45f,.79f,.23f),hot);
        return float4(ember,.68f)*density;
    }
    if(in.shape==IonTrail){
        float age=in.variation.x;
        float u=p.x, radial=p.y;
        float x=u*in.tint.z/max(in.tint.y,.01f);
        float2 field=noise.sample(cloudSampler,float3(radial*.23f,x*.021f-age*.75f,in.variation.y)).rg;
        float rolling=field.y-.45f;
        float hot=exp(-x*.028f);
        float eddy=noise.sample(cloudSampler,float3(radial*.67f,x*.045f-age,in.variation.y+.27f)).g-.5f;
        float y=radial+.24f*rolling+.12f*eddy+.035f*sin(x*.11f+age*6.283185f);
        float edge=1.f-smoothstep(.42f,1.f,abs(radial));
        float flame=exp(-abs(y)*(3.7f+3.5f*field.x));
        float core=exp(-abs(y)*14.f);
        float vapor=in.tint.w;
        float opacity=edge*(1.f-smoothstep(.54f,1.f,u))*smoothstep(0.f,1.5f,x);
        float3 plume=mix(float3(1.7f,.27f,.041f),float3(2.39f,1.61f,.66f),hot);
        float3 glow=plume*flame*(1.2f+1.5f*rolling)*(.11f+hot)*vapor;
        float3 gas=float3(.69f,1.29f,2.2f)*core*in.tint.x*exp(-.009f*x);
        float ash=vapor*saturate(.43f-y*y+rolling*.93f+field.x*.26f+.41f*eddy);
        float3 color=mix(float3(.52f,.49f,.46f)*ash,glow+.06f*ash,exp(-u*8.f));
        return float4((color+gas)*opacity,saturate((ash*.56f+flame*.25f*vapor)*opacity));
    }
    if(in.shape==Ionized){
        float d=dot(p,p);
        float falloff=saturate(1.f-d);
        float light=(.26f+.16f*in.tint.z)*in.tint.x*falloff*falloff*falloff;
        float hot=exp2(-5.f*d);
        return float4(1.27f,.26f+.74f*hot,.05f+.58f*hot,.43f)*light;
    }
    if(in.shape==PlasmaWake){
        float t=p.x, age=in.tint.y;
        float3 uvw=float3(in.variation*.039f,1.6f*t-1.25f*age);
        float2 flow=noise.sample(cloudSampler,uvw).rg-.5f;
        float2 eddy=noise.sample(cloudSampler,uvw*float3(2.6f,2.6f,.5f)).rg-.5f;
        float drift=p.y+t*(.63f*flow.x+.42f*eddy.y);
        float body=exp2(-6.f*drift*drift)*saturate(1.f-p.y*p.y);
        float fade=smoothstep(0.f,5.f,t*in.tint.z)*(1.f-smoothstep(.14f,.97f,t-.26f*flow.y));
        float hot=exp2(-5.f*t);
        float light=body*fade*in.tint.x*(.27f+.17f*hot)*saturate(.6f+1.62f*flow.y+1.05f*eddy.x);
        return float4(1.f,.1f+.54f*hot,.012f+.17f*hot,.32f)*light;
    }
    if(in.shape==Condensed){
        // Vary density smoothly across the lip and carry it downstream.
        float3 uvw=float3(in.variation*.024f+float2(.047f*p.y,.019f*p.x),.17f*p.x-.57f*in.tint.y);
        float2 field=noise.sample(cloudSampler,uvw).rg-.5f;
        float2 eddy=noise.sample(cloudSampler,uvw*2.6f).rg-.5f;
        float density=saturate(.7f+.81f*field.x+.54f*field.y+.67f*eddy.y);
        float y=p.y+.24f*field.y;
        float body=exp2(-3.f*p.x*p.x-4.3f*y*y)*saturate(1.f-dot(p,p));
        float alpha=in.tint.x*body*density*(.17f-.09f*in.tint.z);
        return float4(.88f,.945f,1.f,1.f)*alpha;
    }
    if(in.shape==Ribbon){
        float inner=1.f-smoothstep(0.f,.4f,abs(p.y));
        float edge=1.f-smoothstep(0.f,1.f,abs(p.y));
        return float4(.68f,.97f,1.f,.8f)*inner+float4(.02f,.31f,.74f,.12f)*edge;
    }
    float d=dot(p,p);
    if(in.shape==DustFront){
        // A broken leading edge and softer inner wake on the ground plane.
        float3 uv=float3(in.variation+.74f*p,in.tint.z+.25f*in.tint.w);
        float2 field=noise.sample(cloudSampler,uv).rg-.5f;
        float grain=noise.sample(cloudSampler,uv*3.1f).g-.5f;
        float swirl=field.x+.65f*field.y+.34f*grain;
        float x=sqrt(d)-.79f+.14f*swirl;
        float wake=smoothstep(-.19f-.32f*in.tint.y,0.f,x);
        float edge=1.f-smoothstep(-.016f,.11f,x);
        float crest=.23f*exp2(-215.f*x*x);
        float alpha=in.tint.x*wake*edge*saturate(.52f+swirl+crest);
        float3 dust=mix(float3(.32f,.22f,.14f),float3(.88f,.74f,.55f),saturate(.63f+2.f*x+swirl));
        return float4(dust,1.f)*alpha;
    }
    if(in.shape==BlastFront){
        // Optical path through a hot sphere and a thin expanding shell.
        // The core fades first, leaving a warm, limb-brightened edge.
        float q=d*1.65f*1.65f;
        float chord=sqrt(saturate(1.f-q));
        float inner=sqrt(saturate(.89f-q));
        float halo=exp2(-2.3f*q)*(1.f-smoothstep(.52f,1.f,d));
        if(in.tint.w>0.f){
            // Clip both paths to the upper hemisphere. A flat billboard
            // depth would leave a straight cut across the near terrain.
            float h=1.65f*dot(p,in.variation)+.07f;
            float plane=h/max(.025f,in.tint.z);
            chord=.5f*(chord+clamp(plane,-chord,chord));
            inner=.5f*(inner+clamp(plane,-inner,inner));
            halo*=smoothstep(-.6f-in.tint.z,.2f,h);
        }
        float shell=chord-inner;
        float3 white=float3(2.9f,2.68f,2.26f);
        float3 amber=float3(1.f,.54f,.19f);
        float3 light=white*(chord+.7f*halo)*in.tint.x;
        light+=amber*(3.4f*shell+.76f*halo)*in.tint.y;
        return float4(light,0.f);
    }
    if(in.shape==Fireball || in.shape==EjectaFan){
        // Advect two scales of the shared cloud volume in different
        // directions to break up the shell and suggest rolling vortices.
        float t=in.tint.w;
        bool grit=in.shape==EjectaFan;
        float2 freq=grit?float2(.87f,.31f):float2(.19f,.19f);
        float3 uv=float3(in.variation+freq*p,in.tint.z+.39f*t);
        float2 coarse=noise.sample(cloudSampler,uv).rg-.5f;
        float2 fine=noise.sample(cloudSampler,uv*2.67f+float3(.11f*coarse,-1.44f*t)).rg-.5f;
        float eddy=.54f*coarse.x+1.02f*coarse.y+.28f*fine.x+.41f*fine.y;
        float edge=1.f-smoothstep(.61f,1.f,d);
        if(grit){
            float w=.69f+.19f*p.x;
            float thickness=.75f-d+1.28f*eddy-abs(p.y+.29f*coarse.x)/w;
            float grains=noise.sample(cloudSampler,uv*float3(11.f,10.f,1.91f)).g;
            float body=smoothstep(-.45f,.73f,thickness);
            float fragments=smoothstep(.28f,.53f,grains+.49f*eddy-.14f*d);
            float fade=(body*.54f+fragments*.39f)*edge*in.tint.x;
            float3 gravel=mix(float3(.15f,.091f,.065f),float3(.75f,.6f,.42f),
                              saturate(.56f+eddy+.25f*p.y));
            float hot=saturate(in.tint.y*(.92f-.72f*p.x+eddy));
            return float4(gravel+hot*float3(1.8f,.52f,.024f),1.f)*fade;
        }
        float depth=.76f-d+eddy;
        float body=smoothstep(-.24f,.47f,depth)*edge;
        float heat=in.tint.x;
        float smoke=in.tint.y;
        float burn=heat*saturate(.84f+.61f*eddy-.43f*d+.3f*depth);
        float3 ash=mix(float3(.054f,.036f,.032f),float3(.47f,.43f,.4f),
                       saturate(.5f+.37f*p.y+1.25f*eddy+.18f*fine.x));
        float3 flame=mix(float3(.49f,.039f,.006f),float3(1.53f,.33f,.019f),
                         smoothstep(.13f,.64f,burn));
        flame=mix(flame,float3(2.16f,1.77f,.91f),smoothstep(.55f,1.f,burn));
        float alpha=body*saturate(.96f*smoke+.62f*burn);
        float3 color=ash*alpha*(1.f-.87f*heat)+flame*body*burn;
        return float4(color,alpha);
    }
    if(in.shape==Puff || in.shape==Mist || in.shape==Powder){
        // Reuse the cloud volume for rolling, scalloped edges. One filtered
        // read per covered fragment, no ray march or full-screen filter.
        float3 uv=float3(.29f*p+in.variation,in.tint.z+in.tint.w*.42f);
        float2 field=noise.sample(cloudSampler,uv).rg;
        float billow=.76f*(field.x-.5f)+1.32f*(field.y-.5f);
        float body=saturate(.91f-d+billow)*(1.f-smoothstep(.76f,1.f,d));
        if(in.shape==Powder){
            float3 soil=mix(float3(.56f,.46f,.32f),float3(.51f,.56f,.58f),in.tint.y);
            return float4(soil*(.88f+.26f*billow),1.f)*(body*in.tint.x);
        }
        if(in.shape==Mist)
            return float4(.76f,.91f,1.f,1.f)*(body*in.tint.x);
        float heat=in.tint.x;
        float light=saturate(heat*(.62f+.8f*body));
        float3 flame=mix(float3(1.f,.16f,.015f),float3(1.f,.84f,.29f),light*light);
        float3 ash=float3(.30f,.29f,.30f)+.13f*p.y+.27f*billow;
        float alpha=body*max(in.tint.y,.76f*heat);
        return float4(ash*alpha*(1.f-heat)+flame*body*heat,alpha);
    }
    if(in.shape==Flash)
        return in.tint*max(0.f,1.f-d)/(1.f+22.f*d);
    if(in.shape==Spray)
        return in.tint*saturate(1.f-abs(p.y)/(.6f+.4f*p.x))*(1.f-smoothstep(-.92f,1.f,p.x));
    if(in.shape==Shard)
        return in.tint*(1.f-smoothstep(.74f,1.f,abs(p.x+.31f*p.y)+.57f*abs(p.y)));
    float head=.5f+.5f*p.x;
    float core=saturate(1.f-abs(p.y)*(2.1f-head));
    return in.tint*(core+.2f*(1.f-p.y*p.y))*head*(1.f-smoothstep(.75f,1.f,p.x));
}
