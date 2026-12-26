// A small, periodic 3D field reused at formation and erosion scales.
// These lattice searches run only at initialization. The march uses filtered
// texture reads, including across the poles and the texture's repeat edges.
inline float3 cellRandom(int3 cell,int period){
    uint3 c=uint3((cell+period)%period);
    uint n=c.x*1597334677u^c.y*3812015801u^c.z*2798796415u;
    n=(n^(n>>16))*2246822519u;
    n=(n^(n>>13))*3266489917u;
    n^=n>>16;
    return float3(uint3(n,n>>10,n>>20)&1023u)/1023.f;
}
inline float cloudNoise(float3 uv,int period){
    float3 p=uv*float(period),f=fract(p);
    int3 base=int3(floor(p));
    f=f*f*(3.f-2.f*f);
    float value=0.f;
    for(int i=0;i<8;++i){
        int3 offset=int3(i&1,(i>>1)&1,i>>2);
        float3 w=mix(1.f-f,f,float3(offset));
        value+=w.x*w.y*w.z*cellRandom(base+offset,period).x;
    }
    return value;
}
inline float billows(float3 uv,int period){
    float3 p=uv*float(period),f=fract(p);
    int3 base=int3(floor(p));
    float nearest=1.f;
    for(int z=-1;z<=1;++z)
        for(int y=-1;y<=1;++y)
            for(int x=-1;x<=1;++x){
                int3 offset=int3(x,y,z);
                float3 d=float3(offset)+cellRandom(base+offset,period)-f;
                nearest=min(nearest,dot(d,d));
            }
    return 1.f-sqrt(nearest);
}
kernel void bakeClouds(texture3d<float,access::write> volume [[texture(0)]],
                       uint3 gid [[thread_position_in_grid]]){
    float3 uv=(float3(gid)+.5f)/float(volume.get_width());
    float base=.55f*cloudNoise(uv,4)+.26f*cloudNoise(uv,8)+.13f*cloudNoise(uv,16)+.06f*cloudNoise(uv,32);
    float detail=.62f*billows(uv,7)+.27f*billows(uv,14)+.11f*billows(uv,28);
    volume.write(float4(base,detail,0,1),gid);
}

// Work in body directions, including at the poles and across cube edges.
// The signs invert Metal's cube lookup for the +X,-X,+Y,-Y,+Z,-Z faces.
inline float3 weatherDirection(float2 uv,uint face){
    float u=uv.x,v=uv.y;
    switch(face){
        case 0:return float3(1,-v,-u);
        case 1:return float3(-1,-v,u);
        case 2:return float3(u,1,v);
        case 3:return float3(u,-1,-v);
        case 4:return float3(u,-v,1);
        default:return float3(-u,-v,-1);
    }
}

// Turn a broad front around a pressure centre. Vary the turn with
// distance so a band passing the centre curls into a trailing arm.
inline float3 cyclone(float3 n,float3 pole,float strength,float falloff){
    float c=dot(n,pole);
    float angle=strength*exp(-falloff*(1.f-c));
    return pole*c+(n-pole*c)*cos(angle)+cross(pole,n)*sin(angle);
}
inline float weatherNoise(float3 p){
    return cloudNoise(fract(p/64.f),64);
}
// Match terrain::noise and terrain::climate at the weather texel centres.
// Only the startup bake evaluates the seeded terrain lattice.
inline float climateNoise(float3 p,uint seed){
    int3 base=int3(floor(p));
    float3 f=smoothstep(0.f,1.f,fract(p));
    float value=0.f;
    for(int i=0;i<8;++i){
        int3 offset=int3(i&1,(i>>1)&1,i>>2);
        uint3 c=uint3(base+offset);
        uint n=c.x*0x8da6b343u^c.y*0xd8163841u^c.z*0xcb1ab31fu^seed;
        n=(n^(n>>16))*0x7feb352du;
        n=(n^(n>>15))*0x846ca68bu;
        float3 w=mix(1.f-f,f,float3(offset));
        value+=w.x*w.y*w.z*float(n^(n>>16));
    }
    return value*(2.f/4294967295.f)-1.f;
}
inline float valeBiome(float3 n){
    // The wavelengths in terrain::climate are fractions of Earth's radius.
    float local=climateNoise(n*(600.f/24.f),87);
    float dry=1.f-smoothstep(0.f,.37f,abs(abs(n.z)-.39f));
    float rain=climateNoise(n*(600.f/74.f),59)+.34f*local+.14f-.26f*dry;
    float warm=.6f*smoothstep(-.68f,.68f,rain);
    float cold=abs(n.z)+.07f*local;
    return mix(warm,.8f,smoothstep(.66f,.83f,cold))+.2f*smoothstep(.89f,.98f,cold);
}
inline float earthCoast(float3 n){
    // The terrain's broad coastline scales with the globe. The launch
    // site and the small hills above this field retain physical sizes.
    float coast=climateNoise(n*(600.f/215.f),42)+.48f*climateNoise(n*(600.f/87.f),38)
               +.24f*climateNoise(n*(600.f/35.f),91)-.14f;
    return max(coast,.42f-length(n-float3(0,1,0))*(valeRadius/68.f));
}
inline float climateMoisture(float3 n,float coast){
    float biome=valeBiome(n);
    // Desert through savanna, plains, forest, tundra and ice.
    float land=mix(-.124f,.046f,smoothstep(0.f,.6f,biome));
    float moisture=mix(.005f,land,smoothstep(-.12f,.12f,coast));
    return moisture-.12f*smoothstep(.6f,1.f,biome);
}
#ifdef ASTRAL_IOS_SIMULATOR
// Only the two bake destinations use six writable array slices. The
// sampling functions below still read the same storage as cube maps.
#define texturecube texture2d_array
#endif
// At planetary scale the front is a boundary between air masses. Curl
// a meandering latitude band into comma heads, with the opposite sense
// of rotation in the two hemispheres. Only the startup bakes do this.
struct WeatherSystem { float3 circulation; float pressure; };
inline WeatherSystem weatherSystem(float3 n){
    float3 q=cyclone(n,normalize(float3(.55f,.54f,-.66f)),-4.15f,44.f);
    q=cyclone(q,normalize(float3(-.61f,.46f,-.74f)),-4.4f,69.f);
    q=cyclone(q,normalize(float3(-.25f,-.66f,-.71f)),-2.9f,55.f);
    q=cyclone(q,normalize(float3(-.68f,-.23f,.69f)),4.3f,38.f);
    q=cyclone(q,normalize(float3(.63f,-.41f,.65f)),3.4f,56.f);
    q=cyclone(q,normalize(float3(-.08f,.75f,.71f)),3.9f,43.f);
    float wave=weatherNoise(q*3.8f+4.f)-.5f;
    float pressure=abs(q.z)-.702f+.29f*wave+.087f*(weatherNoise(q*9.f-8.f)-.5f)
                  +.043f*(weatherNoise(n*20.f+3.f)-.5f);
    return {q,pressure};
}
// Tile length and lateral displacement in km. Scale the low cloud
// coordinates only. The same volume supplies cirrus, water and exhaust.
constant float cloudPeriod=124.f;
constant float cloudWarp=82.f;
// Earth altitudes in km. The shell bounds every local cumulus column.
constant float cloudFloor=.95f;
constant float cloudLift=1.75f;
constant float cloudBase=valeRadius+cloudFloor;
constant float cloudTop=valeRadius+4.5f;

kernel void bakeWeather(texturecube<float,access::write> globe [[texture(0)]],
                        uint3 gid [[thread_position_in_grid]]){
    float2 uv=(float2(gid.xy)+.5f)*(2.f/float(globe.get_width()))-1.f;
    float3 n=normalize(weatherDirection(uv,gid.z));
    WeatherSystem system=weatherSystem(n);
    float3 q=system.circulation;
    float band=system.pressure;
    float3 strip=float3(q.xy,band);
    // A dense leading edge and a wider, broken sheet behind it. Vary
    // both width and moisture along the front, not just across it.
    float feed=weatherNoise(q*5.8f-4.f);
    float front=1.f-smoothstep(.012f,.072f+.105f*feed,abs(band));
    float shield=1.f-smoothstep(.036f,.19f,abs(band-.064f));
    float ribs=weatherNoise(strip*float3(10.f,10.f,49.f)+2.f);
    float marine=weatherNoise(q*7.2f+9.f);
    float bank=weatherNoise(q*float3(9.f,9.f,20.f)+7.f);
    float showers=weatherNoise(q*float3(21.f,21.f,53.f)+6.f);
    float comb=weatherNoise(strip*float3(29.f,29.f,98.f)-16.f);
    float cells=weatherNoise(n*21.f-11.f);
    // Broken convection follows a narrow convergence zone. The subtropics
    // stay clearer between it and the storm tracks.
    float latitude=abs(n.z);
    float belt=n.z+.078f+.16f*(weatherNoise(n*4.3f+17.f)-.5f)
              +.054f*(weatherNoise(n*11.f+6.f)-.5f);
    float equator=1.f-smoothstep(.026f,.142f,abs(belt));
    float convection=smoothstep(.27f,.73f,bank+.65f*(cells-.5f));
    float tropics=equator*(.012f+.276f*convection);
    float storm=front*(.128f+.185f*feed+.28f*(ribs-.5f))
               +shield*(.121f+.34f*(marine-.5f))+.18f*(comb-.5f);
    float deck=smoothstep(.40f,.79f,latitude)*(1.f-smoothstep(.88f,1.f,latitude));
    float humidity=.409f+.057f*deck+.17f*(marine-.5f)+.15f*(bank-.5f)
                  +.145f*(cells-.5f)+.162f*(showers-.5f)+storm+tropics;
    // Red travels with the air. Green is the minimum local cloud base,
    // blue carries surface moisture, alpha supplies local displacement.
    float3 p=n*valeRadius;
    float coast=earthCoast(n);
    float base=2.62f*smoothstep(0.f,.68f,coast+.23f);
    float moisture=climateMoisture(n,coast)+.078f*climateNoise(p/174.f,131);
    float flow=.76f*climateNoise(p/51.f,331)+.24f*climateNoise(p/312.f,73);
    humidity+=.084f*climateNoise(p/105.f,189);
    globe.write(saturate(float4(humidity,(base-cloudFloor)/cloudLift,.5f+2.f*moisture,.5f+.5f*flow)),gid.xy,gid.z);
}

// The upper air has its own wind. Bend lines of constant latitude into
// meandering jets, then stretch several octaves of noise along the flow.
// Store the bend too so the close-up fibres follow the same curves.
inline float jetLatitude(float3 n,float bend){
    // Evaluate the broad curves analytically. Quantizing the full bend
    // into eight bits made close-up fibres follow visible stair steps.
    float3 phase=float3(dot(n,float3(7.f,3.f,-4.f)),
                        dot(n,float3(11.f,-8.f,9.f)),
                        dot(n,float3(16.f,14.f,-13.f)));
    return dot(n,float3(.38f,-.12f,.917f))+dot(sin(phase),float3(.052f,.021f,.009f))+.037f*(bend-.5f);
}
kernel void bakeCirrus(texturecube<float,access::write> globe [[texture(0)]],
                       uint3 gid [[thread_position_in_grid]]){
    float2 uv=(float2(gid.xy)+.5f)*(2.f/float(globe.get_width()))-1.f;
    float3 n=normalize(weatherDirection(uv,gid.z));
    float bend=.72f*weatherNoise(n*14.4f-8.f)+.28f*weatherNoise(n*33.5f+2.f);
    float3 jet=float3(n.xy,jetLatitude(n,bend));
    float humidity=weatherNoise(jet*float3(3.6f,3.6f,8.f)-12.f);
    float broken=weatherNoise(n*17.f+10.f);
    // A broad ice veil can spread beyond a narrower low front. Upper
    // humidity, streaks and subsequent drift still follow the jet.
    float lift=1.f-smoothstep(.04f,.23f,abs(weatherSystem(n).pressure));
    float mask=smoothstep(.33f,.7f,humidity+.48f*(broken-.5f)+.27f*(lift-.5f));
    float streaks=.55f*weatherNoise(jet*float3(11.f,11.f,48.f)+19.f)
                 +.29f*weatherNoise(jet*float3(24.f,24.f,95.f)-17.f)
                 +.16f*weatherNoise(jet*float3(48.f,48.f,176.f)+8.f);
    float ice=mask*smoothstep(.39f,.76f,streaks);
    globe.write(float4(ice,bend,0,1),gid.xy,gid.z);
}

constexpr sampler weatherSampler(coord::normalized,filter::linear,mip_filter::linear);
constexpr sampler cloudSampler(coord::normalized,filter::linear,mip_filter::linear,address::repeat);

#ifdef ASTRAL_IOS_SIMULATOR
#undef texturecube
#endif
inline float cloudHeight(float3 p){
    return (length(p)-cloudBase)/(cloudTop-cloudBase);
}
inline float3 bodyAxes(float3 n,float2 spin){
    return float3(n.x*spin.y-n.y*spin.x,n.y*spin.y+n.x*spin.x,n.z);
}
// The clock runs once around the circle in 48 simulation days. Integer
// harmonics keep the weather continuous through the wrap, even at warp.
struct CloudWind { float2 trades, westerlies, wave, shear, cirrus; };
inline float2 windPhase(float turns){
    float angle=2.f*M_PI_F*(turns-round(turns));
    return float2(sin(angle),cos(angle));
}
inline CloudWind cloudWind(float phase){
    // Earth rotates about -Z. Sample backwards along each wind so the
    // tropical belt travels west and the storm tracks travel east.
    float2 drift=windPhase(phase*47.f);
    return {windPhase(-phase),windPhase(2.f*phase),windPhase(9.f*phase),
            (92.4f/cloudWarp)*float2(drift.x,1.f-drift.y),windPhase(7.f*phase)};
}
inline float4 cloudWeather(float3 p,float lod,texturecube<float> weather,CloudWind wind){
    float3 n=normalize(p);
    float mip=max(0.f,lod-4.f);
    float4 ground=weather.sample(weatherSampler,n,level(mip));
    // Sample the dominant wind first. Only the transition zone needs
    // both fields. Mixing coverage avoids stretching across longitudes.
    float blend=smoothstep(.34f,.52f,abs(n.z));
    float3 q=n;
    q.z+=.027f*dot(n.xy,wind.wave)+.041f*n.x*n.y*wind.wave.x;
    float2 mainWind=blend<.5f?wind.trades:wind.westerlies;
    float4 air=weather.sample(weatherSampler,bodyAxes(q,mainWind),level(mip));
    if(blend>0.f&&blend<1.f){
        float2 crossWind=blend<.5f?wind.westerlies:wind.trades;
        float4 other=weather.sample(weatherSampler,bodyAxes(q,crossWind),level(mip));
        air=mix(air,other,min(blend,1.f-blend));
    }
    // Let neighbouring banks thicken and decay at different times.
    // The two moisture anomalies travel with the weather field.
    float growth=dot(air.ba-.5f,wind.wave);
    float humidity=saturate(air.r+.5f*(ground.b-.5f)+.22f*growth);
    float base=max(ground.g,(1.32f-cloudFloor-.68f*(humidity-.45f))/cloudLift);
    float2 flow=float2(ground.a,air.a)+wind.shear*(.84f+.32f*humidity);
    return float4(humidity,base,flow);
}
// Return base and depth as fractions of the shell. Moist banks grow
// taller, up to the top of the shell over high ground.
inline float2 cloudColumn(float4 weather){
    float base=weather.g*(cloudLift/(cloudTop-cloudBase));
    return float2(base,min(1.f-base,.31f+.49f*smoothstep(.3f,.78f,weather.r)));
}
inline float cloudLayer(float h,float4 weather){
    float2 column=cloudColumn(weather);
    return (h-column.x)/column.y;
}
inline float cloudDensity(float3 p,float h,float lod,texture3d<float> noise,float4 weather,bool detail){
    float layer=cloudLayer(h,weather);
    if(layer<=0.f||layer>=1.f)return 0.f;
    float envelope=smoothstep(0.f,.12f,layer)*(1.f-smoothstep(.52f,1.f,layer));
    // Once a sky texel spans a bank of billows, use fractional coverage
    // from humidity. Thresholding the last few mip texels aliases the tile
    // into a very visible grid on a distant globe.
    float distant=smoothstep(1.97f,4.5f,lod);
    float cover=smoothstep(.29f,.96f,weather.r);
    float average=.74f*cover*cover*envelope;
    if(distant>=1.f)return average;
    float2 d=(weather.ba-.5f)*cloudWarp;
    float3 shapePos=(2.f*(p+p.yzx)-p.zxy)/3.f+float3(d,.64f*d.x-.76f*d.y);
    float2 shape=noise.sample(cloudSampler,shapePos/cloudPeriod,level(lod)).rg;
    // Individual billows gather within broad banks. A low, level base
    // gives way to rounded crowns as the column narrows with height.
    float crown=max(0.f,layer-.18f);
    float taper=mix(1.12f,.54f,smoothstep(.28f,.72f,shape.r));
    float density=1.2f*(weather.r-.5f)+.84f*(shape.r-.5f)+.94f*(shape.g-.5f)
                 +.048f-taper*crown*crown;
    if(density<=0.f)return distant*average;
    if(detail){
        // Eight times the frequency requires three coarser mip levels.
        float2 erosion=noise.sample(cloudSampler,p*(8.f/cloudPeriod),level(lod+3.f)).rg;
        density-=max(0.f,.42f-.36f*erosion.g-.25f*erosion.r);
    }else{
        density-=.098f;
    }
    return mix(saturate(6.2f*density)*envelope,average,distant);
}

// A ray may encounter both sides of the shell, start inside the layer,
// or stop at the ground. March only the occupied intervals, skipping the
// central gap entirely. Positions here follow the cloud layer.
struct CloudLight {
    float direct, ambient, distance, transmission, foreground;
};
// Keep these values aligned with CloudQuality in src/clouds.rs.
enum CloudQuality { CloudsOff, CloudsFast, CloudsBalanced, CloudsHigh };
inline CloudLight marchClouds(AirPath path,float3 ray,float3 sun,float pixel,
                              float origin,texture3d<float> noise,texturecube<float> weather,
                              CloudWind wind,int quality){
    CloudLight cloud={0.f,0.f,0.f,1.f,1.f};
    if(quality==CloudsOff)return cloud;
    float side2=dot(path.closest,path.closest);
    float outer=sqrt(max(0.f,cloudTop*cloudTop-side2));
    float inner=sqrt(max(0.f,cloudBase*cloudBase-side2));
    float start=max(path.start,-outer),end=min(path.end,outer);
    // Stop at the inner sphere and resume on the far side. A step across
    // the gap would change which side is sampled as the camera climbs.
    float through=1.f;
    float t=start;
    bool high=quality==CloudsHigh, fast=quality==CloudsFast;
    float spacing=high?.125f:(fast?.48f:.19f);
    float limit=high?.35f:(fast?.85f:.44f);
    float filterWidth=high?.035f:(fast?.72f:.105f);
    // The tangent chord is over 420 km on Earth. Advance to the
    // clipped endpoint explicitly, including the final fractional step.
    while(t<end){
        if(t>=-inner&&t<inner)t=inner;
        if(t>=end)break;
        // Grow with the projected width of one sky texel, not the length
        // already marched. Resolve thin edges even on long grazing rays.
        float radius=max(0.f,pixel*(t-origin));
        // Bound vertical spacing on steep rays. Grazing rays can take
        // longer steps through the same height band at low screen resolution.
        float step=min(limit/max(.25f,abs(t)/cloudTop),spacing+.65f*radius);
        float next=min(t+step,t<-inner?-inner:end);
        float ds=next-t;
        float mid=t+.5f*ds;
        t=next;
        // Filter by the ray cone, independent of the final step length.
        // Preserve close detail and approach the full pixel footprint
        // used by ground shadows as individual billows disappear.
        float cone=max(.6f*radius,radius-cloudPeriod/float(noise.get_width()));
        float lod=log2(max(filterWidth,cone)*float(noise.get_width())/cloudPeriod);
        float3 p=path.closest+mid*ray;
        float h=cloudHeight(p);
        float4 coverage=cloudWeather(p,lod,weather,wind);
        float density=cloudDensity(p,h,lod,noise,coverage,!fast);
        if(density<=0.f)continue;
        // Reuse broad weather coverage across the sun probes. Fast
        // estimates overlying mass locally. Balanced samples the core.
        float layer=cloudLayer(h,coverage);
        float shadow=density*(1.f-layer);
        if(high){
            shadow=0.f;
            for(int j=0;j<3;++j){
                float width=.36f*float(1<<j);
                float3 q=p+sun*(1.5f*width-.36f);
                shadow+=width*cloudDensity(q,cloudHeight(q),max(lod,float(j)),noise,coverage,false);
            }
        }else if(!fast){
            float3 q=p+.72f*sun;
            shadow=.3f*shadow+1.55f*cloudDensity(q,cloudHeight(q),max(lod,1.f),noise,coverage,false);
        }
        float weight=through*(1.f-exp(-3.4f*density*ds));
        through-=weight;
        // Ground hides the far interval over part of a horizon texel.
        // Apply that coverage to the result, keeping extinction along
        // the unobstructed ray independent of the covered area.
        // The low deck rises over high terrain. Only the near crossing
        // contributes to the surface pass, including on rays above sea level.
        if(mid>=inner)weight*=path.skyFraction;
        else cloud.foreground=through;
        // Give the thicker undersides less direct light than the crowns.
        float sunlit=.44f+.56f*smoothstep(.1f,.69f,layer);
        cloud.direct+=weight*sunlit*exp(-2.7f*shadow);
        cloud.ambient+=weight*(.11f+.24f*layer);
        cloud.distance+=weight*mid;
        cloud.transmission-=weight;
        if(through<.01f)break;
    }
    return cloud;
}

// Positive exit distance from a receiver inside a shell. Rationalize
// the difference of nearly equal roots for short paths near noon.
inline float cloudSunDistance(float b,float radius,float shell){
    float delta=max(0.f,shell-radius)*(shell+radius);
    return delta/(sqrt(b*b+delta)+b);
}

// Trace from the actual body-fixed receiver towards the Sun, in km.
inline float cloudShadow(float3 ground,float3 sun,float footprint,
                          texture3d<float> noise,texturecube<float> weather,CloudWind wind){
    float b=dot(ground,sun);
    float radius=length(ground);
    if(b<=0.f||radius>=cloudTop)return 1.f;
    float lod=max(0.f,log2(max(.01f,footprint)*float(noise.get_width())/cloudPeriod));
    // Locate the bank once near mid-shell. Space the three probes
    // through its local profile so a thin or raised bank still casts shade.
    float mid=max(radius,.5f*(cloudBase+cloudTop));
    float along=cloudSunDistance(b,radius,mid);
    float4 coverage=cloudWeather(ground+along*sun,lod,weather,wind);
    float2 column=cloudColumn(coverage);
    // A high ridge may enter the bank. Only the part above it blocks light.
    float base=max(column.x,(radius-cloudBase)/(cloudTop-cloudBase));
    float span=column.x+column.y-base;
    if(span<=0.f)return 1.f;
    float depth=0.f;
    for(int j=0;j<3;++j){
        float h=base+span*((float(j)+.5f)/3.f);
        float r=mix(cloudBase,cloudTop,h);
        float t=cloudSunDistance(b,radius,r);
        float3 q=ground+t*sun;
        depth+=cloudDensity(q,h,lod,noise,coverage,false);
    }
    depth*=span/column.y;
    return 1.f-.53f*smoothstep(0.f,.3f*radius,b)*(1.f-exp(-2.f*depth));
}

// The Sun's angular radius at Earth (system.rs), projected onto the solar
// axis at the local horizon. All distances, including 'along', are in km.
constant float solarHalfWidth=valeRadius*(695700.f/149597870.7f);
inline float3 iceSun(float h,float along,float spread,texture2d<float> table){
    float horizon=-sqrt(h*(2.f*valeRadius+h));
    float width=sqrt(solarHalfWidth*solarHalfWidth+spread*spread);
    float visible=smoothstep(-width,width,along-horizon);
    if(visible<=0.f)return float3(0);
    // Approximate the centroid of the visible part of the disc. Even
    // after its centre sets, the upper limb shines through a slant column.
    return visible*solarTransmission(h,along+width*(1.f-visible),horizon,table);
}

// A thin, finite shell keeps the transition continuous as the eye passes
// through the ice. Clip each half-chord separately, as for the low deck.
constant float cirrusBase=valeRadius+15.6f;
constant float cirrusTop=valeRadius+16.4f;
inline float4 cirrusLight(AirPath path,float2 interval,float3 ray,float3 sun,float pixel,
                          float origin,float2 wind,texture2d<float> table,texture3d<float> noise,
                          texturecube<float> cirrus,int quality){
    float start=max(path.start,interval.x),end=min(path.end,interval.y);
    if(start>=end)return float4(0);
    // Midpoint in squared radius avoids a rapid texture slide as the ray
    // goes tangent to the inner sphere.
    float t=copysign(sqrt(.5f*(start*start+end*end)),start+end);
    float ds=end-start;
    float3 p=path.closest+t*ray;
    float3 n=normalize(bodyAxes(p,wind));
    // The long axis of a projected sky texel grows as 1/cos(incidence).
    // At the inner tangent the midpoint of a full crossing is this far
    // from closest approach. Bound the stretch there for partial chords.
    float tangent=sqrt(.5f*(cirrusTop-cirrusBase)*(cirrusTop+cirrusBase));
    float footprint=pixel*(t-origin)*cirrusTop/max(abs(t),tangent);
    float chord=.10f*ds;
    float lod=log2(max(footprint,chord)*float(cirrus.get_width())/cirrusTop);
    float2 field=cirrus.sample(weatherSampler,n,level(lod)).rg;
    if(field.r<=0.f)return float4(0);
    float density=field.r;
    if(quality!=CloudsFast){
        // Filter across the narrow axis of the fibres, allowing for the
        // oblique jet. Keep the original chord filter for close-up views.
        constexpr float across=143.f;
        float cycles=max(footprint*(.67f*across/cirrusTop),chord/11.f);
        float detailLod=log2(cycles*float(noise.get_width()));
        if(detailLod<6.5f){
            float3 uv=float3(n.xy*22.f,jetLatitude(n,field.g)*across);
            uv=(2.f*(uv+uv.yzx)-uv.zxy)/3.f;
            float2 fibre=noise.sample(cloudSampler,uv,level(detailLod)).rg;
            // A broader band stays visible when the fine strands merge.
            // Both scales follow the same wind with fixed texture coordinates.
            float2 band=noise.sample(cloudSampler,uv.yzx*.26f+14.f*n,level(detailLod-1.65f)).rg;
            float detail=dot(fibre,float2(2.5f,.9f))+dot(band,float2(1.4f,.92f))-2.32f;
            // The nonlinear contrast curve biases the coarsest mips toward
            // white. Fade back to the baked ice coverage as detail vanishes.
            density*=mix(1.86f*saturate(detail),1.f,smoothstep(4.7f,6.5f,detailLod));
        }
    }
    // Limit optical depth on long slants where the single sample cannot
    // resolve gaps in the ice. Soften the outer silhouette over one pixel.
    float alpha=1.f-exp(-.21f*density*ds*rsqrt(1.f+.105f*ds*ds));
    float edge=max(.45f,pixel*max(0.f,-origin));
    alpha*=smoothstep(0.f,edge,cirrusTop-length(path.closest));
    if(alpha<=0.f)return float4(0);
    path.end=t;
    float4 front=integrateAir(path,ray,sun,table,6);
    float along=dot(p,sun);
    float r=length(p),h=r-valeRadius;
    // Change in clearance above the local horizon across half the chord.
    float spread=.5f*ds*(dot(ray,sun)+t*rsqrt(h*(2.f*valeRadius+h)));
    float3 direct=iceSun(h,along,spread,table);
    // Approximate diffuse skylight with the density-weighted mean height
    // of the overhead air. Its shadow spans roughly one scale height.
    float skyH=h+airScaleHeight;
    float skyAlong=along*(1.f+airScaleHeight/r);
    float skySpread=airScaleHeight*(along/r+(valeRadius+skyH)*rsqrt(skyH*(2.f*valeRadius+skyH)));
    float3 sky=iceSun(skyH,skyAlong,skySpread,table);
    float3 light=.86f*direct+mix(float3(.006f,.008f,.012f),float3(.16f,.21f,.28f),sky);
    return float4(14.f*front.rgb+light*exp(-rayleigh*front.a),alpha);
}
