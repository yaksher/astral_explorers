inline float3x3 flightBasis(constant float* s){
    return float3x3(float3(s[43],s[44],s[45]),float3(s[46],s[47],s[48]),float3(s[49],s[50],s[51]));
}
inline float3 flightRay(float2 p,constant float* s){
    float3 forward=float3(s[23],s[24],s[25]);
    float3 right=float3(s[26],s[27],s[28]),up=float3(s[29],s[30],s[31]);
    return normalize(forward+(right*(p.x-s[32])+up*(s[33]-p.y))/s[34]);
}
inline float3x3 chartBasis(constant float* s){
    return float3x3(float3(s[19],s[20],s[21]),float3(s[22],s[23],s[24]),float3(s[25],s[26],s[27]));
}
// TerrainStyle in src/system.rs. Styles are independent of orbital body IDs.
enum World {
    WorldEarth, WorldMoon, WorldSun, WorldMercury, WorldVenus, WorldPhobos,
    WorldEnceladus, WorldMars, WorldDeimos, WorldCeres, WorldJupiter, WorldTitan,
    WorldEuropa, WorldGanymede, WorldCallisto, WorldIo, WorldPluto,
    WorldSaturn, WorldUranus, WorldNeptune
};
inline float3 chartSun(constant float* s){return float3(s[39],s[40],s[41]);}
// Only the map (2) uses chart uniforms. The proving ground (3) uses
// the same lens, atmosphere and rotating frame as a flight (1).
inline bool chartView(constant float* s){return s[2]==2.f;}
inline int airKey(constant float* s){return int(s[chartView(s)?42:11]);}
inline int airStyle(constant float* s){return airKey(s)&127;}
inline float airRadius(constant float* s){
    return !chartView(s)&&airKey(s)==int(s[10])?s[9]:s[38];
}
inline float airDepth(constant float* s){
    return airStyle(s)==WorldEarth?airHeight*1000.f:s[chartView(s)?29:19];
}
inline float3 airCenter(constant float* s){
    return !chartView(s)&&airKey(s)==int(s[10]) ? -float3(s[20],s[21]+s[8]+s[9],s[22])
                                            : float3(s[35],s[36],s[37]);
}
inline float2 cloudSpin(constant float* s){
    return chartView(s)?float2(sin(s[28]),cos(s[28])):float2(s[52],s[53]);
}
inline int cloudQuality(constant float* s){
    return int(s[chartView(s)?30:18]);
}

// Keep the same textures and nominal cone width in orbit. Concentrate
// rays near the visible Earth to break up 2x2 and 3x3 screen blocks.
// Fade in above the atmosphere and out for small, distant map discs.
inline float skyFocus(constant float* s){
    if(airStyle(s)!=WorldEarth || cloudQuality(s)<CloudsBalanced)return 0.f;
    if(!chartView(s) && (s[2]!=1.f || airKey(s)!=int(s[10])))return 0.f;
    float radius=airRadius(s);
    if(radius<=0.f)return 0.f;
    float height=chartView(s)?length(airCenter(s))-radius:s[12];
    return smoothstep(70000.f,150000.f,height)*(1.f-smoothstep(2.f*radius,5.f*radius,height));
}

// In each axis u = q / (1 + sqrt(1 + a*q*q)), q = 2*u / (1 - a*u*u).
// Normalize to the view edges. At zero focus this is the identity.
inline float2 skyLens(float2 q,float a){
    return q/(1.f+sqrt(1.f+a*q*q));
}
inline float2 skyProjection(float2 uv,constant float* s,float a,bool fromField){
    float2 view=float2(s[0],s[1]);
    bool map=chartView(s);
    float2 pivot=map?float2(s[16],s[17]):float2(s[32],s[33]);
    // In flight, local down projected onto the camera's right and up axes.
    if(!map)pivot+=float2(-s[27],s[30])*view*.27f;
    pivot=clamp(pivot,.1f*view,.9f*view);
    float f=max(.28f*max(view.x,view.y),.53f*(map?s[18]:s[34]));
    float2 lo=skyLens(-pivot/f,a);
    float2 span=skyLens((view-pivot)/f,a)-lo;
    if(fromField){
        float2 u=lo+uv*span;
        return (2.f*u*f/(1.f-a*u*u)+pivot)/view;
    }
    return (skyLens((saturate(uv)*view-pivot)/f,a)-lo)/span;
}
inline float2 skyUV(float2 uv,constant float* s,float focus){
    return focus>0.f?skyProjection(uv,s,focus,false):uv;
}

// The receiver is relative to Earth's centre in metres, in camera axes
// on the map and local axes in flight. The map Sun is already inertial.
inline float surfaceCloudShadow(float3 hit,float footprint,constant float* s,
                                texture3d<float> noise,texturecube<float> weather){
    if(cloudQuality(s)<CloudsBalanced)return 1.f;
    bool map=chartView(s);
    float3x3 basis=map?chartBasis(s):flightBasis(s);
    float2 spin=cloudSpin(s);
    float3 sun=float3(s[39],s[40],s[41]);
    float3 fixedSun=bodyAxes(map?sun:basis*sun,spin);
    float3 ground=bodyAxes(basis*hit,spin)*.001f;
    return cloudShadow(ground,fixedSun,footprint*.001f,noise,weather,cloudWind(s[7]));
}

// Fraction of a uniform solar disc left after one spherical blocker.
// The cross product resolves small separations even when the dot of the
// unit directions rounds to one. Only partial overlaps need the lens area.
inline float visibleSun(float3 axis,float sourceRange,float sine,float cosine,float3 delta,float r){
    float along=dot(delta,axis);
    if(along<=0.f||along>=sourceRange)return 1.f;
    float side=length(cross(delta,axis));
    float limb=side*cosine-r;
    if(limb>=along*sine)return 1.f;
    if(limb<=-along*sine)return 0.f;

    // Work in angular radii of the Sun. Handle internal contact before
    // dividing by the separation, including exactly concentric discs.
    float scale=1.f/asin(sine);
    float d=atan2(side,along)*scale;
    float b=asin(saturate(r/length(delta)))*scale;
    if(d>=1.f+b)return 1.f;
    if(d<=abs(1.f-b))return saturate(1.f-b*b);
    float x=clamp((1.f+(d-b)*(d+b))/(2.f*d),-1.f,1.f);
    float h=sqrt(max(0.f,1.f-x*x));
    float lens=atan2(h,x)+b*b*atan2(h,d-x)-d*h;
    return saturate(1.f-lens*.31830988618f);
}
// Inertial coordinates relative to the globe, in units of its radius.
inline float chartDaylight(float3 local,constant float* s){
    float3 source=float3(s[56],s[57],s[58])-local;
    float range=length(source);
    float3 axis=source/range;
    float sine=s[59]/range;
    float cosine=sqrt(max(0.f,1.f-sine*sine));
    float light=visibleSun(axis,range,sine,cosine,float3(s[60],s[61],s[62])-local,s[63]);
    if(s[67]>0.f&&light>0.f)
        light=min(light,visibleSun(axis,range,sine,cosine,float3(s[64],s[65],s[66])-local,s[67]));
    return light;
}
// Approximate each column at its densest point. The ray and impact
// vector are in camera axes on the chart. Extinction is unchanged.
inline float columnDaylight(float3x3 basis,AirPath path,float3 ray,float radius,constant float* s){
    float3 local=basis*path.closest+(basis*ray)*path.groundEnd;
    return chartDaylight(local/radius,s);
}

// Single-scattering approximation for worlds without Earth's calibrated
// Rayleigh and cloud tables. Normalizing density to the shell height
// preserves the optical depth of each palette at its own radius.
inline float4 hazeColumn(AirPath path,float3 ray,float3 sun,int body,float radius,float depth){
    // RGB daylight in display space and vertical optical depth.
    float4 pigment;
    switch(body){
        case WorldSun: pigment=float4(1.f,.84f,.43f,.15f);break;
        case WorldVenus: pigment=float4(1.f,.76f,.42f,1.28f);break;
        case WorldMars: pigment=float4(1.f,.58f,.38f,.09f);break;
        case WorldJupiter: pigment=float4(.98f,.84f,.71f,.34f);break;
        case WorldSaturn: pigment=float4(1.f,.89f,.68f,.28f);break;
        case WorldUranus: pigment=float4(.57f,.92f,.99f,.31f);break;
        case WorldNeptune: pigment=float4(.29f,.53f,1.f,.4f);break;
        case WorldTitan: pigment=float4(.99f,.61f,.27f,.76f);break;
        default: pigment=float4(.38f,.63f,1.f,.26f);break;
    }
    float span=path.end-path.start;
    float bias=clamp((path.start+path.end)/span,-1.f,1.f);
    float t=path.start;
    float transmission=1.f;
    float light=0.f;
    for(int i=1;i<=12;i++){
        float x=float(i)/12.f;
        float next=path.start+span*(x+bias*x*(x-1.f));
        float3 p=path.closest+.5f*(t+next)*ray;
        float h=saturate((length(p)-radius)/depth);
        float column=exp(-10.f*h)*(1.f-h*h)*10.f*(next-t)/depth;
        float after=transmission*exp(-pigment.a*column);
        float daylight=body==WorldSun?1.f:smoothstep(-.14f,.19f,dot(p,sun)/radius);
        light+=(transmission-after)*(.023f+.977f*daylight);
        transmission=after;
        t=next;
    }
    float forward=pow(saturate(dot(ray,sun)),12.f);
    return float4(light*mix(pigment.rgb*pigment.rgb,float3(1.f,.91f,.73f),.51f*forward),transmission);
}

// Paint is authored in display values. Give the foreground a gentler
// aerial perspective than the solar exposure used to light the sky.
inline float surfaceExposure(float mass){
    // Reserve full sky brightness for long tangents through the limb.
    return mix(3.f,14.f,smoothstep(30.f,130.f,mass));
}
inline float3 rollOff(float3 color){
    float3 excess=max(color-.68f,0.f);
    return color-excess*excess/(.32f+excess);
}

// Sample the view at texel centres in the same logical coordinates as
// bgFragment, independent of Retina scale. No history to reset on camera cuts.
kernel void skyView(constant float* s [[buffer(0)]],texture2d<float> table [[texture(0)]],
                    texture2d<float,access::write> sky [[texture(1)]],
                    texture3d<float> noise [[texture(2)]],
                    texture2d<float,access::write> surface [[texture(3)]],
                    texturecube<float> weather [[texture(4)]],
                    texture2d<float,access::write> skyCloud [[texture(5)]],
                    texturecube<float> cirrus [[texture(6)]],
                    uint2 gid [[thread_position_in_grid]]){
#ifdef ASTRAL_IOS_SIMULATOR
    // Simulator dispatches full groups even for odd drawable sizes.
    if(gid.x>=sky.get_width() || gid.y>=sky.get_height())return;
#endif
    float2 size=float2(sky.get_width(),sky.get_height());
    float2 p=(float2(gid)+.5f)*float2(s[0],s[1])/size;
    float focus=skyFocus(s);
    if(focus>0.f)p=skyProjection((float2(gid)+.5f)/size,s,focus,true)*float2(s[0],s[1]);
    float3 eye=-airCenter(s),ray,sun;
    float3x3 basis;
    if(!chartView(s)){
        basis=flightBasis(s);
        ray=flightRay(p,s);
        sun=float3(s[39],s[40],s[41]);
    }else{
        // The map can move inside a planet, where the terrain mesh is hidden.
        if(length(eye)<=airRadius(s)){
            sky.write(float4(0),gid);
            skyCloud.write(float4(1),gid);
            surface.write(float4(0,0,0,1),gid);
            return;
        }
        ray=normalize(float3(p.x-s[16],s[17]-p.y,s[18]));
        basis=chartBasis(s);
        sun=transpose(basis)*chartSun(s);
    }
    float pixel=(s[1]/size.y)/(chartView(s)?s[18]:s[34]);
    eye*=.001f;
    bool primary=!chartView(s)&&airKey(s)==int(s[10]);
    float eyeHeight=primary?s[12]*.001f:0.f;
    float radius=.001f*airRadius(s),depth=.001f*airDepth(s);
    AirPath path=airPath(eye,ray,pixel,eyeHeight,radius,depth);
    // In airless replays the two roots can round apart. Never pass a
    // zero shell depth to the haze integral.
    if(depth<=0.f||path.start>=path.end){
        sky.write(float4(0),gid);
        skyCloud.write(float4(1),gid);
        surface.write(float4(0,0,0,1),gid);
        return;
    }
    bool eclipse=chartView(s)&&s[59]>0.f&&airKey(s)==int(s[46]);
    if(airStyle(s)!=WorldEarth){
        float4 haze=hazeColumn(path,ray,sun,airStyle(s),radius,depth);
        if(path.skyFraction>0.f&&path.skyFraction<1.f&&path.groundEnd>path.start){
            AirPath near=path;
            near.end=near.groundEnd;
            haze=mix(hazeColumn(near,ray,sun,airStyle(s),radius,depth),haze,path.skyFraction);
        }
        if(eclipse)haze.rgb*=columnDaylight(basis,path,ray,radius,s);
        sky.write(float4(haze.rgb,0.f),gid);
        skyCloud.write(float4(haze.a),gid);
        // Neutral extinction and a dimmer column in front of terrain.
        float exposure=mix(.45f,.92f,path.skyFraction);
        surface.write(float4(sqrt(exposure*haze.rgb),haze.a),gid);
        return;
    }
    float4 air=clearAir(path,ray,sun,table);
    // Transform the small impact vector instead of rotating an interplanetary
    // position in single precision. Distances along the ray stay unchanged.
    // Use the same rotating frame as the terrain for climate and shadows.
    float2 spin=cloudSpin(s);
    CloudWind wind=cloudWind(s[7]);
    AirPath fixedPath=path;
    fixedPath.closest=bodyAxes(basis*path.closest,spin);
    float3 fixedRay=bodyAxes(basis*ray,spin);
    float3 fixedSun=bodyAxes(basis*sun,spin);
    float origin=dot(eye,ray);
    int quality=cloudQuality(s);
    CloudLight cloud=marchClouds(fixedPath,fixedRay,fixedSun,pixel,origin,noise,weather,wind,quality);
    float3 terrain=surfaceExposure(air.a)*air.rgb;
    air.rgb*=14.f;
    float3 clearSky=air.rgb;
    if(cloud.transmission<1.f){
        // Integrate the air in front of the opacity-weighted cloud depth
        // once, so a thick cloud hides the far sky but keeps foreground haze.
        float t=cloud.distance/(1.f-cloud.transmission);
        path.end=clamp(t,path.start,path.end);
        float4 front=integrateAir(path,ray,sun,table,10);
        float3 pCloud=path.closest+path.end*ray;
        float h=max(0.f,length(pCloud)-valeRadius);
        float along=dot(pCloud,sun);
        float daylight=smoothstep(-.14f,.18f,along/valeRadius);
        float3 ambient=mix(float3(.013f,.018f,.035f),float3(.64f,.8f,1.f),daylight);
        float phase=.72f+.19f*pow(max(.18f,1.25f-dot(ray,sun)),-1.5f);
        float3 light=ambient*cloud.ambient+phase*sunlight(h,along,table)*cloud.direct;
        // Cloud tops and the air between the eye and a cloud keep the
        // same light on both sides of the terrain silhouette.
        float3 cloudLight=14.f*front.rgb*(1.f-cloud.transmission)+light*exp(-rayleigh*front.a);
        air.rgb=air.rgb*cloud.transmission+cloudLight;
        // Reuse the opacity-weighted lighting, keeping only the share
        // from the near interval for terrain. No second cloud march.
        float share=(1.f-cloud.foreground)/(1.f-cloud.transmission);
        terrain=terrain*cloud.foreground+cloudLight*share;
    }
    if(quality!=CloudsOff){
        float side2=dot(path.closest,path.closest);
        float outer=sqrt(max(0.f,cirrusTop*cirrusTop-side2));
        float inner=sqrt(max(0.f,cirrusBase*cirrusBase-side2));
        // Only unobscured sky can show the far ice behind the low deck.
        // Remove the fraction of this horizon texel that ended on Earth.
        float visible=cloud.transmission-(1.f-path.skyFraction)*cloud.foreground;
        if(visible>.001f){
            float4 far=cirrusLight(fixedPath,float2(inner,outer),fixedRay,fixedSun,pixel,origin,
                                    wind.cirrus,table,noise,cirrus,quality);
            air.rgb+=visible*far.a*(far.rgb-clearSky);
            cloud.transmission-=visible*far.a;
        }
        // The near ice lies in front of both low clouds and terrain.
        float4 near=cirrusLight(fixedPath,float2(-outer,-inner),fixedRay,fixedSun,pixel,origin,
                                 wind.cirrus,table,noise,cirrus,quality);
        air.rgb=mix(air.rgb,near.rgb,near.a);
        terrain=mix(terrain,near.rgb,near.a);
        cloud.transmission*=1.f-near.a;
        cloud.foreground*=1.f-near.a;
    }
    if(eclipse){
        float visible=columnDaylight(basis,path,ray,radius,s);
        air.rgb*=visible;
        terrain*=visible;
    }
    sky.write(float4(rollOff(air.rgb),air.a),gid);
    skyCloud.write(float4(cloud.transmission),gid);
    // Store radiance in display space to retain dark tones in RGBA8.
    surface.write(float4(sqrt(rollOff(terrain)),cloud.foreground),gid);
}

struct SkyLight {
    float3 radiance, transmission;
};
// Surface paint and stars use display values. Composite in linear light
// with fixed exposure, then return to the existing unorm display convention.
inline float3 throughAir(float3 paint,SkyLight air,float fade=1.f){
    float3 base=paint*paint;
    return sqrt(mix(base,base*air.transmission+air.radiance,fade));
}
