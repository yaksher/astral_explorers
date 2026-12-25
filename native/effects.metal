// A frame contains compact, already advected bursts. Generate their particles
// analytically from simulation age, so pausing, skipping frames and replaying
// a draw never require a particle buffer or a second clock.
struct Effect {
    packed_float3 center; float age;
    packed_float3 normal; float scale;
    packed_float3 direction; float air;
    uint kind, seed;
};
enum Burst { Explosion, Fragments, Sparks, Fire, Leak, HeatBeam, PlasmaSample, VaporBand, DustKick, HullStrike, Meteor, SurfaceBlast, RocketJet, GroundWash, HotPart };
enum Particle { Puff, Flash, Shard, Streak, Mist, Spray, Ribbon, Ionized, Condensed, PlasmaWake, Powder, Incandescent, IonTrail, Fireball, EjectaFan, JetCore, JetCell, WashCloud, BlastFront, Bloom };
constant float2 burstCorners[6]={float2(-1,-1),float2(1,-1),float2(1,1),
                                 float2(-1,-1),float2(1,1),float2(-1,1)};
struct EffectRaster {
    float4 clip [[position]];
    float2 uv;
    float4 tint;
    float2 variation [[flat]];
    uint shape [[flat]];
};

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

vertex EffectRaster effectVertex(uint vid [[vertex_id]],uint id [[instance_id]],
                                  device const Effect *bursts [[buffer(0)]],
                                  constant float *s [[buffer(2)]]){
    Effect e=bursts[id];
    uint i=vid/6;
    // Several consecutive packets form a continuous leak or flame. Cull
    // the unused quads before doing any particle or projection math.
    if((e.kind==Fire && i>=5) || (e.kind==Leak && i>=8) || (e.kind==DustKick && i>=13))
        return {float4(0,0,-1,1),float2(0),float4(0),float2(0),Puff};
    if(e.kind==HotPart){
        if(i>0u)return {float4(0,0,-1,1),float2(0),float4(0),float2(0),Puff};
        float3 right=readAxis(s,26),up=readAxis(s,29),forward=readAxis(s,23);
        float3 p=e.center;
        float depth=dot(p,forward);
        if(depth<.1f)return {float4(0,0,-1,1),float2(0),float4(0),float2(0),Puff};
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
        return {clip,corner,float4(light,0),float2(aspect,0),Bloom};
    }
    if(e.kind==RocketJet || e.kind==GroundWash){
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
        if(e.kind==GroundWash){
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
            return {clip,corner,float4(alpha,air,t,e.age),a.xy,WashCloud};
        }
        // A strip through the bell centres keeps each end at its true
        // depth. Subdivision gives a continuous expanding jet at grazing
        // views. The other quads restore volume along the line of sight.
        uint family=e.seed&3u;
        bool clean=family==1u, solid=family==2u;
        float3 delta=e.direction;
        float power=length(float3(e.normal));
        float span=length(delta);
        float expansion=.13f+.26f*(1.f-air);
        float3 axis=delta/max(.0001f,span);
        if(i<12u){
            float t=(float(i)+.5f+.5f*corner.x)/12.f;
            float z=dot(start,forward), dz=dot(delta,forward);
            float2 xy=float2(dot(start,right),dot(start,up));
            float2 projection=float2(dot(delta,right),dot(delta,up));
            float2 path=projection*z-xy*dz;
            float len=length(path);
            float2 side=len>1.e-7f?float2(-path.y,path.x)/len:float2(1,0);
            float depth=z+t*dz;
            float width=max(r*2.2f+t*span*expansion,1.5f*depth/max(1.f,focal));
            xy+=projection*t+side*width*corner.y;
            float4 clip=float4(pivot*depth+xy*(2.f*focal)/screen,.1f,depth);
            return {clip,float2(t,corner.y),float4(power,air,float(family),span/r),
                float2(e.age,particleRandom(e.seed,0u).x),JetCore};
        }
        float t=fract(a.x+e.age*(1.f+.25f*floor(b.x*3.f)));
        float3 tangent=normalize(cross(axis,abs(axis.y)<.75f?float3(0,1,0):float3(1,0,0)));
        float3 across=tangent*cos(6.283185f*a.y)+cross(axis,tangent)*sin(6.283185f*a.y);
        float spread=r+t*span*expansion;
        float3 p=start+delta*t+across*spread*(.12f+.33f*a.z);
        float rad=spread*(.46f+.57f*b.z);
        bool glow=i==31u;
        if(glow){
            rad=r*4.8f;
            p=start+axis*(1.25f*r);
        }
        float z=dot(p,forward);
        float2 xy=float2(dot(p,right),dot(p,up))+rad*corner;
        float4 clip=float4(pivot*z+xy*(2.f*focal)/screen,.1f,z);
        if(z<.1f || z<.45f*rad)clip=float4(0,0,-1,1);
        if(glow){
            float4 tint=clean?float4(.11f,.17f,.45f,.015f):float4(.83f,.32f,.085f,.055f);
            return {clip,corner,tint*power,float2(0),Flash};
        }
        float smoke=air*(solid?.7f:(clean?.04f:.23f));
        float alpha=power*smoothstep(.01f,.14f,t)*(1.f-smoothstep(.35f,.97f,t));
        return {clip,corner,float4(t,alpha,smoke,float(family)),float2(e.age,a.z),JetCell};
    }
    if(e.kind==Meteor){
        // The main ribbon uses endpoint depths. Sparks detach from its
        // axis and brighten in proportion to the air-relative heat flux.
        float3 right=readAxis(s,26), up=readAxis(s,29), forward=readAxis(s,23);
        float2 corner=burstCorners[vid%6], size=float2(s[0],s[1]);
        float2 pivot=float2(s[32],s[33])/size*float2(2,-2)+float2(-1,1);
        float3 start=e.center, delta=e.direction;
        float3 travel=e.normal;
        float3 a=particleRandom(e.seed,i);
        float height=e.scale;
        float focal=max(1.f,s[34]);
        if(i<2u){
            float z=dot(start,forward)-height*(i==1u?1.06f:0.f);
            float radius=max(height,1.9f*z/focal)*(i==0u?7.f:1.9f);
            start+=travel*height*.47f;
            float2 xy=float2(dot(start,right),dot(start,up))+radius*corner;
            float4 clip=float4(pivot*z+xy*(2.f*s[34])/size,.1f,z);
            if(z<=.1f)clip=float4(0,0,-1,1);
            return {clip,corner,float4(e.air,float(i),0,0),float2(e.age,a.y),Incandescent};
        }
        bool plume=i==2u;
        float phase=fract(a.x+e.age*(1.25f+floor(a.z*6.f)*.25f));
        float3 tangent=normalize(cross(travel,abs(travel.y)<.8f?float3(0,1,0):float3(1,0,0)));
        float3 across=tangent*cos(6.283185f*a.z)+cross(travel,tangent)*sin(6.283185f*a.z);
        if(!plume){
            float drift=height*(.37f+phase*(1.9f+5.f*a.y));
            float lag=height*phase*(6.f+49.f*a.z);
            start+=across*drift-travel*lag;
            delta=(across*.13f-travel)*height*(1.2f+7.f*a.y);
        }
        float z=dot(start,forward), dz=dot(delta,forward);
        float2 xy=float2(dot(start,right),dot(start,up));
        float2 span=float2(dot(delta,right),dot(delta,up));
        float2 projected=span*z-xy*dz;
        float len=length(projected);
        float2 side=len>1e-7f?float2(-projected.y,projected.x)/len:float2(1,0);
        float u=corner.x*.5f+.5f;
        float depth=z+dz*u;
        float width=plume?max(height*(4.2f+u*28.f),3.6f*depth/focal):max(height*.096f,1.32f*depth/focal);
        xy+=span*u+side*(corner.y*width);
        float4 clip=float4(pivot*depth+xy*(2.f*s[34])/size,.1f,depth);
        if(!plume){
            float fade=e.air*(1.f-smoothstep(.02f,.97f,phase))*(.33f+.81f*a.x);
            return {clip,float2(-corner.x,corner.y),float4(2.f,1.25f-.9f*phase,.24f,0.f)*fade,
                    float2(0),Streak};
        }
        return {clip,float2(u,corner.y),float4(e.air,height,length(delta),0),
                float2(e.age,a.y),IonTrail};
    }
    if(e.kind==HeatBeam){
        if(i>0)return {float4(0,0,-1,1),float2(0),float4(0),float2(0),Puff};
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
                corner,float4(0),float2(0),Ribbon};
    }
    if(e.kind==PlasmaSample){
        // Every occupied wind ray contributes a soft spot at its own
        // depth. Only the edges of exposed surfaces shed a trailing strip.
        float3 center=e.center, path=e.direction;
        float3 right=readAxis(s,26), up=readAxis(s,29), forward=readAxis(s,23);
        float2 corner=burstCorners[vid%6], screen=float2(s[0],s[1]);
        float2 pivot=float2(s[32],s[33])/screen*float2(2,-2)+float2(-1,1);
        float2 grid=float2(e.seed&65535u,e.seed>>16);
        float facing=abs(dot(float3(e.normal),center))*rsqrt(max(1.e-6f,dot(center,center)));
        float depth=dot(center,forward);
        float2 xy=float2(dot(center,right),dot(center,up));
        if(i==0u){
            if(dot(path,path)==0.f)return {float4(0,0,-1,1),float2(0),float4(0),float2(0),Puff};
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
            xy+=side*corner.y*(2.45f*e.scale+t*.038f*length(path));
            float z=.1f*depth/max(.05f,depth-.8f*e.scale);
            return {float4(pivot*depth+xy*(2.f*s[34])/screen,z,depth),
                    float2(t,corner.y),float4(e.air,e.age,length(path)/e.scale,0),grid,PlasmaWake};
        }
        xy+=corner*(2.65f*e.scale);
        // Test the near part of the luminous volume against the skin.
        float z=.1f*depth/max(.05f,depth-1.1f*e.scale);
        return {float4(pivot*depth+xy*(2.f*s[34])/screen,z,depth),
                corner,float4(e.air,e.age,facing,0),grid,Ionized};
    }
    if(e.kind==VaporBand){
        float2 q=burstCorners[vid%6]*.5f+.5f;
        uint k=min(12u,2u*e.seed+i/16u+uint(q.y));
        float t=float(k)/12.f;
        float theta=(float(i%16u)+q.x)*(M_PI_F/8.f);
        float3 axis=e.normal, major=e.direction;
        float rx=max(length(major),.001f);
        float3 minor=cross(axis,major)/rx;
        float ry=e.scale, size=sqrt(rx*ry);
        float3 rim=major*cos(theta)+minor*(ry*sin(theta));
        float2 ring=float2(.32f+t*2.1f,3.6f*t);
        float3 center=float3(e.center)+rim*ring.x-axis*(size*ring.y);
        float3 side=major*(cos(theta)/rx)+minor*sin(theta);
        float3 n=normalize(mix(axis,side,.66f));
        float facing=abs(dot(n,center))*rsqrt(max(1e-6f,dot(center,center)));
        float3 right=readAxis(s,26), up=readAxis(s,29), forward=readAxis(s,23);
        float depth=dot(center,forward);
        float2 xy=float2(dot(center,right),dot(center,up));
        float2 screen=float2(s[0],s[1]);
        float2 pivot=float2(s[32],s[33])/screen*float2(2,-2)+float2(-1,1);
        return {float4(pivot*depth+xy*(2.f*s[34])/screen,.1f,depth),
                float2(theta,t),float4(e.air,1.f-facing,0.f,0.f),
                float2(e.age,0.f),Condensed};
    }
    bool ground=e.kind==SurfaceBlast, scrape=e.kind==Sparks || e.kind==HullStrike;
    bool fire=e.kind==Explosion || ground;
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
    if(fire && dot(float3(e.direction),float3(e.direction))>.5f){
        // Test-cannon discharge. The encoded direction is the mounted
        // barrel axis at the shot, independent of subsequent ship motion.
        float3 bore=e.direction;
        float u=t/.22f;
        float3 plume=bore*(.4f+4.f*u)+ray*(.12f+.8f*u);
        center+=r*plume*(1.f+b.z);
        if(i<4){
            shape=Flash;
            width=radius=r*(1.1f+2.f*u);
            tint=float4(1.f,.81f,.41f,1.f)*(1.f-smoothstep(.01f,.095f,t))*.58f;
        }else{
            shape=Puff;
            width=radius=r*(.36f+1.37f*u)*(.6f+b.z);
            float heat=1.f-smoothstep(.015f,.12f,t);
            tint=float4(heat,.32f*sqrt(e.air)*(1.f-u),b.z,t);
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
        float rise=age*smoothstep(0.f,.34f,age);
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
        float front=r*(.38f+(ground?5.8f:3.65f)*(1.f-exp2(-23.f*t)));
        radius=width=front*1.65f;
        tint=float4(1.f-smoothstep(.022f,.125f,t),1.f-smoothstep(.052f,.19f,t),t,0.f);
    }else if(ground && i<21u){
        // A radial fan lifts dense streaks of substrate. Align the long
        // axis of each plume to its projected path from the impact point.
        shape=EjectaFan;
        float theta=(float(i-13u)+.6f*a.z)*.78539816f;
        float3 side=float3(cos(theta),0.f,sin(theta));
        side-=n*dot(n,side);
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
        float3 color=mix(float3(.09f,.11f,.14f),float3(.74f,.79f,.86f),smoothstep(.1f,1.f,sin(spin*1.7f)));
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
    if(ground && (shape==Fireball || shape==EjectaFan)){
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
    if(shape==BlastFront)clip.z*=depth/max(.1f,max(.35f*depth,depth-radius*.55f));
    if(depth<.1f || !any(tint.xy>0.f))clip=float4(0,0,-1,1);
    return {clip,corner,tint,variation,shape};
}

fragment float4 effectFragment(EffectRaster in [[stage_in]],texture3d<float> noise [[texture(2)]]){
    float2 p=in.uv;
    if(in.shape==Bloom){
        float x=in.variation.x;
        float2 q=float2(max(0.f,abs(p.x)*(x+2.1f)-x),2.5f*p.y);
        float halo=exp2(-1.36f*dot(q,q))*(1.f-smoothstep(.79f,1.f,abs(p.x)));
        return in.tint*(.34f*halo);
    }
    if(in.shape==JetCore){
        float t=p.x, power=in.tint.x, air=in.tint.y;
        uint family=uint(in.tint.z+.5f);
        bool clean=family==1u;
        float age=in.variation.x;
        float phase=in.variation.y;
        float3 uv=float3(phase+p.y*(.21f+.26f*t),2.5f*t-3.75f*age,.25f*age);
        float2 curl=noise.sample(cloudSampler,uv).rg-.5f;
        float2 fine=noise.sample(cloudSampler,uv*float3(2.8f,1.5f,1.f)+float3(.16f*curl,-.5f*age)).rg-.5f;
        float eddy=.62f*curl.x+1.2f*curl.y+.42f*fine.x+.61f*fine.y;
        float w=abs(p.y+.12f*curl.x+.24f*t*curl.y);
        float diamonds=.5f+.5f*cos((t*in.tint.w*1.94f-.125f*age+phase)*3.14159f);
        float throat=exp2(-11.f*t);
        float column=exp2(-w*w*(14.f-7.f*t));
        float filament=exp2(-41.f*w*w);
        float edge=1.f-smoothstep(.58f,1.f,abs(p.y));
        float fade=(1.f-smoothstep(.24f,1.f,t-.23f*eddy))*power*edge;
        float light=column*saturate(.64f+.82f*eddy-.57f*t);
        float line=filament*(.65f+.86f*diamonds)*(.49f+.51f*air);
        float3 core=float3(1.96f,1.69f,1.05f);
        float3 flame=float3(1.85f,.38f,.035f);
        if(clean){
            core=float3(.57f,.88f,1.74f);
            flame=float3(.17f,.36f,1.26f);
            fade*=.59f;
        }else if(family==2u){
            core=float3(1.95f,1.75f,1.38f);
            flame=float3(1.56f,.62f,.1f);
        }else if(family==3u){
            fade*=.6f;
        }
        float3 glow=core*(line+throat*column*.55f)+flame*(light+column*.2f);
        float3 bloom=flame*exp2(-4.f*w*w)*(.072f+.044f*eddy);
        float fog=(light+.24f*line)*fade;
        return float4((glow+bloom)*fade,saturate(fog*.72f));
    }
    if(in.shape==JetCell || in.shape==WashCloud){
        bool ground=in.shape==WashCloud;
        float t=ground?in.tint.z:in.tint.x;
        float age=ground?in.tint.w:in.variation.x;
        float2 offset=ground?in.variation:float2(t,in.variation.y);
        float3 uvw=float3(.25f*p+offset,age*.25f);
        float2 roll=noise.sample(cloudSampler,uvw).rg-.5f;
        float2 fine=noise.sample(cloudSampler,uvw*3.f+float3(.13f*roll,.5f*age)).rg-.5f;
        float eddy=.66f*roll.x+1.06f*roll.y+.36f*fine.x+.53f*fine.y;
        float rim=dot(p,p);
        float body=saturate(.9f-rim+.96f*eddy)*(1.f-smoothstep(.65f,1.f,rim));
        if(ground){
            float lit=saturate(.62f+.41f*p.y+eddy);
            float3 dust=mix(float3(.26f,.17f,.095f),float3(.75f,.64f,.5f),lit);
            float3 steam=mix(float3(.16f,.16f,.18f),float3(.87f,.83f,.74f),lit);
            float heat=1.f-smoothstep(0.f,.44f,t);
            float3 wash=mix(dust,steam,in.tint.y)+float3(.97f,.32f,.047f)*heat;
            return float4(wash,1.f)*(body*in.tint.x);
        }
        float hot=1.f-smoothstep(.05f,.66f,t-.13f*eddy);
        float3 glow=in.tint.w==1.f?float3(.07f,.16f,.53f):float3(.82f,.23f,.02f);
        float3 ash=mix(float3(.17f,.15f,.14f),float3(.82f,.79f,.76f),saturate(.58f+eddy+.23f*p.y));
        float smoke=in.tint.z*(1.f-hot);
        float fade=body*in.tint.y;
        return float4(ash*smoke+glow*hot,smoke+.26f*hot)*fade;
    }
    if(in.shape==Incandescent){
        float a=saturate(1.f-dot(p,p));
        float flare=.87f+.13f*sin(in.variation.x*47.f);
        float3 col=in.tint.y<.5f?float3(.29f,.14f,.084f)*a*a:float3(1.46f,.89f,.57f);
        return float4(col,.15f*in.tint.y)*a*a*flare*in.tint.x;
    }
    if(in.shape==IonTrail){
        float age=in.variation.x;
        float u=p.x, radial=p.y;
        float x=u*in.tint.z/max(in.tint.y,.01f);
        float2 field=noise.sample(cloudSampler,float3(radial*.23f,x*.021f-age*.75f,in.variation.y)).rg;
        float rolling=field.y-.45f;
        float hot=exp(-x*.028f);
        float y=radial+.25f*rolling+.035f*sin(x*.11f+age*6.283185f);
        float edge=1.f-smoothstep(.42f,1.f,abs(radial));
        float flame=exp(-abs(y)*(4.2f+3.8f*field.x));
        float core=exp(-abs(y)*14.f);
        float opacity=in.tint.x*edge*(1.f-smoothstep(.54f,1.f,u));
        float3 plume=mix(float3(1.7f,.27f,.041f),float3(2.39f,1.61f,.66f),hot);
        float3 glow=plume*flame*(1.2f+1.5f*rolling)*(.11f+hot)+float3(.69f,1.29f,2.2f)*core;
        float ash=saturate(.43f-y*y+rolling*.93f+field.x*.26f);
        float3 color=mix(float3(.52f,.49f,.46f)*ash,glow+.06f*ash,exp(-u*8.f));
        return float4(color*opacity,saturate((ash*.56f+flame*.25f)*opacity));
    }
    if(in.shape==Ionized){
        float d=dot(p,p);
        float falloff=saturate(1.f-d);
        float light=(.21f+.15f*in.tint.z)*in.tint.x*falloff*falloff*falloff;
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
        float theta=p.x, t=p.y;
        float2 radial=float2(cos(theta),sin(theta));
        float intensity=in.tint.x;
        float grazing=in.tint.y*in.tint.y;
        float age=in.variation.x;
        // Cylindrical texture coordinates keep the streamlines continuous
        // at the wrap and keep the flow attached through camera rotations.
        float3 uvw=float3(radial*.47f,1.6f*t-1.25f*age);
        float2 flow=noise.sample(cloudSampler,uvw).rg-.5f;
        float2 eddy=noise.sample(cloudSampler,uvw*float3(2.6f,2.6f,.5f)).rg-.5f;
        float billow=.62f*flow.x+1.1f*flow.y+.32f*eddy.x;
        float body=smoothstep(.03f,.44f,t)*(1.f-smoothstep(.45f,.98f,t-.16f*billow));
        float alpha=intensity*body*saturate(.25f+billow+.64f*grazing);
        return float4(.85f,.94f,1.f,1.f)*alpha;
    }
    if(in.shape==Ribbon){
        float inner=1.f-smoothstep(0.f,.4f,abs(p.y));
        float edge=1.f-smoothstep(0.f,1.f,abs(p.y));
        return float4(.68f,.97f,1.f,.8f)*inner+float4(.02f,.31f,.74f,.12f)*edge;
    }
    float d=dot(p,p);
    if(in.shape==BlastFront){
        // Optical path through a hot sphere and a thin expanding shell.
        // The core fades first, leaving a warm, limb-brightened edge.
        float q=d*1.65f*1.65f;
        float chord=sqrt(saturate(1.f-q));
        float shell=chord-sqrt(saturate(.89f-q));
        float halo=exp2(-2.3f*q)*(1.f-smoothstep(.52f,1.f,d));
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
