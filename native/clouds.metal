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
    float3 p=n*valeRadius;
    float local=climateNoise(p/24.f,87);
    float dry=1.f-smoothstep(0.f,.37f,abs(abs(n.z)-.39f));
    float rain=climateNoise(p/74.f,59)+.34f*local+.14f-.26f*dry;
    float warm=.6f*smoothstep(-.68f,.68f,rain);
    float cold=abs(n.z)+.07f*local;
    return mix(warm,.8f,smoothstep(.66f,.83f,cold))+.2f*smoothstep(.89f,.98f,cold);
}
inline float climateMoisture(float3 n){
    // Use Earth's broad coastline, smoothing over islands and small inlets.
    float3 p=n*valeRadius;
    float coast=climateNoise(p/215.f,42)+.48f*climateNoise(p/87.f,38)+.24f*climateNoise(p/35.f,91)-.14f;
    coast=max(coast,.42f-length(p-float3(0,valeRadius,0))/68.f);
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
// The two bakes share the large-scale pressure pattern. Curl the broad
// fronts, leaving individual cells and their displacement in local air.
inline float3 weatherBend(float3 n){
    return float3(weatherNoise(n*5.f+4.f),weatherNoise(n*5.f+17.f),weatherNoise(n*5.f-10.f));
}
// The zero contour of the signed pressure field marks a front.
struct WeatherSystem { float3 circulation, frontPosition; float pressure; };
inline WeatherSystem weatherSystem(float3 n){
    // A tropical disturbance, a mature low and two weaker waves.
    // Earth's north is -Z. These angles rotate lookup coordinates.
    float3 q=cyclone(n,normalize(float3(.45f,1.f,.23f)),2.8f,16.f);
    q=cyclone(q,normalize(float3(-.71f,.67f,-.39f)),-4.8f,18.f);
    q=cyclone(q,normalize(float3(-.48f,-.52f,.68f)),3.2f,12.f);
    q=cyclone(q,normalize(float3(.92f,-.19f,-.32f)),-1.55f,21.f);
    float3 field=q+.23f*(weatherBend(q)-.5f);
    return {q,field,weatherNoise(field*4.4f+7.f)-.5f};
}
kernel void bakeWeather(texturecube<float,access::write> globe [[texture(0)]],
                        uint3 gid [[thread_position_in_grid]]){
    float2 uv=(float2(gid.xy)+.5f)*(2.f/float(globe.get_width()))-1.f;
    float3 n=normalize(weatherDirection(uv,gid.z));
    WeatherSystem system=weatherSystem(n);
    float3 bend=weatherBend(n);
    float3 local=n+.23f*(bend-.5f);
    float fine=weatherNoise(local*17.1f-5.f);
    float front=1.f-smoothstep(.025f,.15f,abs(system.pressure+.13f*(fine-.5f)));
    float moisture=.27f*(weatherNoise(system.frontPosition*3.1f-3.f)-.5f)
                  +.19f*(weatherNoise(system.circulation*2.8f-18.f)-.5f);
    float broken=weatherNoise(system.frontPosition*9.2f+11.f);
    float humidity=.475f+moisture+.37f*(broken-.5f)+.24f*(fine-.5f)+.185f*(front-.38f);
    // Keep the climate stationary. Smooth local variation breaks up even
    // large areas of one biome, independently of the curled pressure fronts.
    humidity+=climateMoisture(n)+.12f*(weatherNoise(n*24.f+31.f)-.5f);
    float towers=saturate(.62f+1.7f*(bend.z-.5f)+.4f*(fine-.5f)-.19f*front);
    float2 flow=float2(weatherNoise(local*13.1f+23.f),weatherNoise(local*15.4f-25.f));
    globe.write(float4(humidity,towers,flow),gid.xy,gid.z);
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

constant float cloudBase=valeRadius+3.1f;
constant float cloudTop=valeRadius+5.8f;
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
// Both views supply sin and cos of Earth's rotation in mission time.
// Billows advect within the surface climate. High ice follows a separate,
// faster zonal wind. Both displacements join smoothly at the day boundary.
struct CloudWind { float2 shear, cirrus; };
inline CloudWind cloudWind(float2 spin){
    return {.84f*float2(spin.x,1.f-spin.y),normalize(float2(-.22f*spin.x,1.f))};
}
inline float4 cloudWeather(float3 p,float lod,texturecube<float> weather,float2 shear){
    // A weather texel spans roughly eight 96³ formation texels.
    float4 field=weather.sample(weatherSampler,p,level(max(0.f,lod-3.f)));
    field.ba+=shear*(.5f+field.g);
    return field;
}
inline float cloudDensity(float3 p,float h,float lod,texture3d<float> noise,float4 weather,bool detail){
    // The envelope vanishes outside the local layer. Skip both volume reads.
    float top=.6f+.4f*weather.g;
    if(h<=.01f||h>=top)return 0.f;
    // Rotate the shape lattice away from the erosion axes. The two local
    // wind components bend it differently on opposite sides of a front.
    float2 d=(weather.ba-.5f)*30.f;
    float3 shapePos=(2.f*(p+p.yzx)-p.zxy)/3.f+float3(d,.64f*d.x-.76f*d.y);
    float2 shape=noise.sample(cloudSampler,shapePos/37.f,level(lod)).rg;
    float envelope=smoothstep(.01f,.16f,h)*(1.f-smoothstep(.36f*top,top,h));
    float density=1.34f*(weather.r-.5f)+.92f*(shape.r-.5f)+.54f*(shape.g-.5f)+.32f*envelope-.31f;
    if(density<=0.f)return 0.f;
    if(detail){
        float2 erosion=noise.sample(cloudSampler,p/4.7f,level(lod+3.f)).rg;
        density-=max(0.f,.31f-.27f*erosion.g-.18f*erosion.r);
    }else{
        density-=.08f;
    }
    return saturate(4.3f*density)*envelope;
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
                              float2 shear,int quality){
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
    // The longest chord in the layer is 114.27 km. At 125 m minimum
    // spacing even the two clipped end steps fit within this bound.
    for(int i=0;i<920;++i){
        if(t>=-inner&&t<inner)t=inner;
        if(t>=end)break;
        // Grow with the projected width of one sky texel, not the length
        // already marched. Resolve thin edges even on long grazing rays.
        float radius=max(0.f,pixel*(t-origin));
        float step=min(limit,spacing+.65f*radius);
        float ds=min(step,(t<-inner?-inner:end)-t);
        float mid=t+.5f*ds;
        t+=ds;
        // Filter from the ray cone. A short final step must not switch
        // back to a sharper mip as the shell moves past a sample.
        float lod=log2(max(filterWidth,radius*.6f)*float(noise.get_width())/37.f);
        float3 p=path.closest+mid*ray;
        float h=cloudHeight(p);
        float4 coverage=cloudWeather(p,lod,weather,shear);
        float density=cloudDensity(p,h,lod,noise,coverage,!fast);
        if(density<=0.f)continue;
        // Reuse broad weather coverage across the sun probes. Fast
        // estimates overlying mass locally. Balanced samples the core.
        float shadow=density*(1.f-h);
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
        // Earth's highest summit is below cloud base. Only the first
        // interval can occlude terrain, even if this ray misses sea level.
        if(mid>=inner)weight*=path.skyFraction;
        else cloud.foreground=through;
        cloud.direct+=weight*exp(-2.7f*shadow);
        cloud.ambient+=weight*(.15f+.25f*h);
        cloud.distance+=weight*mid;
        cloud.transmission-=weight;
        if(through<.01f)break;
    }
    return cloud;
}

// Project a soft shadow onto the reference surface. The same coverage and
// height profile determine the shadow and visible cloud, including at dusk.
inline float cloudShadow(float3 ground,float3 sun,float footprint,
                          texture3d<float> noise,texturecube<float> weather,float2 shear){
    float b=dot(ground,sun);
    if(b<=0.f)return 1.f;
    float lod=max(0.f,log2(max(.01f,footprint)*float(noise.get_width())/37.f));
    float depth=0.f;
    for(int j=0;j<3;++j){
        float h=(float(j)+.5f)/3.f;
        float r=mix(cloudBase,cloudTop,h);
        float t=sqrt(b*b+(r-valeRadius)*(r+valeRadius))-b;
        float3 q=ground+t*sun;
        float4 coverage=cloudWeather(q,lod,weather,shear);
        depth+=cloudDensity(q,h,lod,noise,coverage,false);
    }
    return 1.f-.53f*smoothstep(0.f,.3f*valeRadius,b)*(1.f-exp(-2.f*depth));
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
