// Sparse convolution noise. Buckets locate the nearby points during
// baking only. Every point contributes a smooth, radially symmetric
// kernel with independent signed weights for color and distortion.
inline float2 soilNoise(float3 uv,int period){
    float3 p=uv*float(period);
    int3 cell=int3(floor(p));
    float2 sum=0.f;
    for(int z=-1;z<=1;z++)
        for(int y=-1;y<=1;y++)
            for(int x=-1;x<=1;x++){
                int3 offset=int3(x,y,z);
                uint3 c=uint3((cell+offset+period)%period);
                uint seed=c.x*1597334677u^c.y*3812015801u^c.z*2798796415u;
                for(uint i=0;i<3;i++){
                    uint h=seed+i*0x9e3779b9u;
                    h=(h^(h>>16))*2246822519u;
                    h=(h^(h>>13))*3266489917u;
                    h^=h>>16;
                    float3 r=fract(p)-float3(offset)-float3(uint3(h,h>>10,h>>20)&1023u)/1024.f;
                    float w=max(0.f,1.f-dot(r,r));
                    h=(h^(h>>15))*0x846ca68bu;
                    float2 weight=float2(uint2(h,h>>16)&65535u)/65535.f-.5f;
                    sum+=weight*(w*w*w);
                }
            }
    return sum;
}
kernel void bakeGround(texture3d<float,access::write> volume [[texture(0)]],
                       uint3 id [[thread_position_in_grid]]){
    float3 uv=(float3(id)+.5f)/float(volume.get_width());
    float2 noise=.5f+.36f*soilNoise(uv,7)+.28f*soilNoise(uv,23);
    // Quantize both renderers identically before filtering and domain warping.
    noise=round(saturate(noise)*255.f)/255.f;
    volume.write(float4(noise,0,1),id);
}

// Integer rotation scaled by three. Shifting p by a whole texture period
// still shifts every rotated coordinate by a whole number of periods.
inline float3 turnGrain(float3 p){
    return float3(2.f*p.x-2.f*p.y+p.z,p.x+2.f*p.y+2.f*p.z,-2.f*p.x-p.y+2.f*p.z);
}
// Fade out before only a handful of texels fill a whole repeat. At
// that scale a trilinear sample starts to reveal the mip's voxel grid.
inline float2 grainLayer(texture3d<float> ground,float3 uv,float lod){
    constexpr sampler ss(coord::normalized,filter::linear,mip_filter::linear,address::repeat);
    if(lod>=3.4f)return 0.f;
    return (ground.sample(ss,uv,level(lod)).rg-.5f)*(1.f-smoothstep(1.6f,3.4f,lod));
}
// Cycles per metre in rotating coordinates. Every component has an
// integral cycle count across both a 32 m fold and a 512 m eye block.
constant float3 marsWind=float3(.75f,-.5f,2.25f);

struct MarsSoil {
    float coverage, slope;
    float3 tangentSun;
};

// Two intersecting fracture sets. Retain broad faces between the cuts.
inline float marsRock(float2 face,float aa){
    float joint=min(abs(face.x),abs(face.y)+.014f);
    return .67f*smoothstep(0.f,.068f+.4f*aa,joint)+.33f*smoothstep(-.1f,.1f,face.y);
}

inline float3 detail(float3 soil,float3 p,float3 block,float aa,bool rocky,float scar,MarsSoil mars,
                     float3 normal,float3 ray,float3 sun,texture3d<float> noise){
    float lod=log2(max(.0001f,aa)*float(noise.get_width()));
    // Vary the color and shape of fields across blocks. These two scales
    // span 32 and 9 blocks, so their phases meet again only after 147 km.
    float3 region=fract(turnGrain(block.yzx)/32.f)+turnGrain(p.yzx)/16384.f;
    float2 wide=grainLayer(noise,region+.41f,lod-12.4f);
    float3 phase=float3(int3(turnGrain(block.zxy))%9);
    float3 belt=(phase+turnGrain(p.zxy)/512.f)/9.f;
    belt+=wide.yxx*float3(.31f,-.23f,.27f);
    float2 meadow=grainLayer(noise,belt,lod-10.5f);
    float3 warped=p+wide.xyx*float3(146,-181,113)+meadow.yxy*float3(56,69,-64);
    float2 field=grainLayer(noise,turnGrain(warped)/512.f+.32f,lod-7.4f);
    // Start each octave from the original position. Reusing the warped
    // coordinates magnifies tiny interpolation steps in the coarse samples.
    float3 q=turnGrain(p.zxy)+field.xyx*float3(12,-14,11)+meadow.xyy*float3(-39,45,37);
    float2 patch=grainLayer(noise,q/128.f,lod-5.4f);
    // Fold the 32 m and 16 m coordinates before the fine rotations to
    // retain sub-texel precision. Integer rotations preserve both periods.
    // Patch and scrub can run together, then clump and grit can too.
    float3 shortP=p-round(p/32.f)*32.f;
    float3 brush=turnGrain(shortP.yxz)+meadow.xyy*float3(-2.5f,1.5f,2.f)+field.yxx*float3(4.f,-3.5f,3.f);
    float2 scrub=grainLayer(noise,brush/32.f+.67f,lod-3.4f);
    float3 rotated=turnGrain(turnGrain(shortP).zxy);
    float3 r=rotated+field.xyx*float3(2.5f,-3.f,2.f)+patch.yxx*float3(5.5f,4.5f,-6.f);
    float2 clump=grainLayer(noise,r/32.f,lod-1.7f);
    float3 grit=turnGrain(rotated.yxz)+scrub.xyy*float3(2.5f,-3.f,2.f);
    float grain=dot(grainLayer(noise,grit/16.f,lod+1.f),float2(.15f,.21f));
    float mottle=dot(wide,float2(.24f,.21f))+dot(meadow,float2(.41f,.29f))
                +dot(field,float2(.36f,.28f))+dot(patch,float2(.35f,.31f))
                +dot(scrub,float2(.17f,.21f));
    float speck=dot(clump,float2(.115f,.15f))+grain;
    float3 color;
    if(rocky){
        // Dark basaltic patches with a dusting of pale crushed rock.
        color=soil+float3(.37f,.37f,.39f)*mottle+speck;
    }else{
        // Drier clearings interrupt the grass at several scales.
        float dry=smoothstep(.014f,.29f,mottle+.26f*clump.r+grain);
        color=soil+float3(.16f,.29f,.12f)*mottle+float3(.21f,.09f,.026f)*dry;
        color+=float3(.92f,1.f,.67f)*speck;
    }
    if(mars.coverage>0.f){
        // Broad bends in the wind field, with short breaks where the
        // coarser grains meet. The lee side darkens away from the sun.
        float cycles=dot(shortP,marsWind)+3.1f*field.x+1.8f*patch.y+.5f*scrub.x;
        float angle=2.f*fract(cycles);
        float ridge=cospi(angle);
        float flank=sinpi(angle)*dot(mars.tangentSun,normalize(marsWind));
        float ripple=(.075f*ridge+.18f*flank)*(1.f+.53f*ridge)-.02f;
        float sand=smoothstep(-.24f,.12f,patch.x+.64f*scrub.y+.12f);
        ripple*=sand*(1.f-smoothstep(.038f,.11f,aa));
        float3 dust=soil*(.96f+.51f*mottle+ripple)+float3(1.f,.72f,.48f)*speck;

        float exposed=smoothstep(.06f,.17f,mars.slope+.13f*patch.x+.07f*scrub.y);
        float rock=0.f;
        if(exposed>0.f && aa<.14f){
            // A second clump sample up to 5 cm sunward shades the faces.
            // Offset the original UV so the first lookup stays unchanged.
            float3 stepSun=.05f*turnGrain(turnGrain(mars.tangentSun).zxy);
            float2 ahead=grainLayer(noise,r/32.f+stepSun/32.f,lod-1.7f);
            float height=marsRock(clump+.38f*scrub,aa);
            float rise=marsRock(ahead+.38f*scrub,aa)-height;
            rock=(.20f*(height-.65f)-.52f*rise)*(1.f-smoothstep(.035f,.14f,aa));
        }
        float3 stone=soil*float3(.77f,.82f,.90f)*(1.f+.64f*mottle+rock)+speck;
        color=mix(color,mix(dust,stone,exposed),mars.coverage);
    }
    if(scar>0.f){
        // Scar is 1 at the origin, 1/3 on the crest and 0 at 1.5 radii.
        // Break up the fine deposits beyond the lip in body-fixed space.
        float scatter=dot(patch,float2(.19f,.23f))+.12f*scrub.x+.08f*clump.y;
        float band=scar+scatter*(1.f-.68f*smoothstep(.11f,.34f,scar));
        float lip=1.f-smoothstep(.012f,.12f,abs(band-1.f/3.f));
        float wall=smoothstep(.38f,.69f,band);
        float3 rock=rocky?soil:float3(.445f,.335f,.24f);
        float3 dust=rocky?.70f*rock:float3(.33f,.24f,.16f);
        float3 debris=mix(dust,rock,smoothstep(.14f,.31f,band))*(1.f-.68f*wall);
        debris+=lip*(.38f*rock+.11f)+(.48f*patch.y+.29f*scrub.x+1.48f*speck)*float3(1.f,.94f,.85f);
        float blanket=smoothstep(0.f,.09f,scar)*smoothstep(-.04f,.17f,band);
        color=mix(color,max(debris,.025f),blanket);
        // Fused material pools in the bowl. Chilled creases interrupt a
        // dark smooth surface with view-dependent sky sheen and sun glints.
        float glass=smoothstep(.575f,.76f,band+.075f*scrub.y);
        float3 facet=normalize(normal+.28f*float3(scrub.x,clump.x,scrub.y)+.22f*clump.yxx);
        float grazing=pow(1.f-saturate(-dot(ray,facet)),4.f);
        float shine=pow(saturate(dot(reflect(ray,facet),sun)),164.f);
        float vein=abs(clump.x+.34f*scrub.y+.21f*speck);
        float cracks=(1.f-smoothstep(.002f,.017f,vein))*(1.f-smoothstep(.15f,1.5f,aa));
        float3 fused=float3(.042f,.053f,.068f)+float3(.41f,.57f,.68f)*grazing;
        fused+=float3(.94f,.84f,.68f)*shine+.14f*scrub.y;
        color=mix(color,mix(fused,.43f*rock,.72f*cracks),glass);
    }
    return mix(soil,max(color,0.f),1.f-smoothstep(21.f,86.f,aa));
}

// Coverage of a stripe no wider than a pixel is at most its width
// divided by the projected footprint, even on the exact centre line.
inline float stripe(float x,float radius,float width){
    return saturate(min(.5f+(radius-abs(x))/width,2.f*radius/width));
}
// A projected building sweeps its footprint to the shadow of its roof.
// Its edge normals are the two axes and the perpendicular to that sweep.
inline float2 buildingShade(float2 p,float2 extent,float height,float2 slope,float aa){
    float2 gap=max(abs(p)-extent,0.f);
    float ambient=1.f/(1.f+.24f*dot(gap,gap));
    float2 reach=-height*slope;
    float2 q=p-.5f*reach;
    float2 edges=abs(q)-extent-.5f*abs(reach);
    float2 n=float2(-reach.y,reach.x)*rsqrt(max(.0001f,dot(reach,reach)));
    float border=max(max(edges.x,edges.y),abs(dot(q,n))-dot(extent,abs(n)));
    float pen=.13f+.55f*aa+.024f*length(gap);
    return float2(ambient,1.f-smoothstep(-pen,pen,border));
}

inline float3 centerShade(float2 p,float3 sun,float aa){
    float2 slope=sun.xz/max(.1f,sun.y);
    float2 bay=p-float2(-85,-56),station=p-float2(85,-56);
    float2 shade=buildingShade(bay,float2(22,17.5),45.f,slope,aa);
    shade=max(shade,buildingShade(bay-float2(-27,1),float2(6,12.5),12.f,slope,aa));
    shade=max(shade,buildingShade(bay-float2(27,1),float2(6,12.5),12.f,slope,aa));
    shade=max(shade,buildingShade(station,float2(19.5,13),9.5f,slope,aa));
    shade=max(shade,buildingShade(p-float2(-11,-9),float2(2),28.f,slope,aa)*float2(.85f,.57f));
    shade=max(shade,buildingShade(p-float2(22,-9),float2(7,2),8.8f,slope,aa)*.86f);
    // Approximate the tilted reflector by an oblate ellipsoid. Stretch
    // along its axis, then test the ray to the sun against a sphere.
    float3 axis=normalize(float3(-.65f,.69f,.49f));
    float3 q=float3(station.x,-19.f,station.y)-2.f*axis;
    q+=axis*(5.f*dot(q,axis));
    float3 light=normalize(sun+axis*(5.f*dot(sun,axis)));
    float rim=length(q-light*dot(light,q));
    shade.y=max(shade.y,1.f-smoothstep(13.1f-aa,14.9f+aa,rim));
    float direct=shade.y*smoothstep(.01f,.22f,sun.y);
    return 1.f-(1.f-.35f*shade.x)*(1.f-float3(.53f,.49f,.42f)*direct);
}

inline float3 launchSite(float3 soil,float2 p,float2 width,float aa,float3 sun,bool buildings){
    float d=length(p);
    if(d>295.f||aa>=24.f)return soil;
    float fade=(1.f-smoothstep(253.f,295.f,d))*(1.f-smoothstep(3.f,12.f,aa));
    float3 shade=buildings ? centerShade(p,sun,aa)*fade : float3(0);
    // Additional launch clamps lie 80 m apart on the same flat apron.
    float site=clamp(round(p.x/80.f),-3.f,3.f);
    float2 q=p-float2(80.f*site,0);
    float r=length(q);
    // Access road south of the doors, with a wider approach for the
    // assembly bay and concrete around the fuel farm and tower.
    float road=stripe(p.x,3.88f,width.x)*span1(p.y,-25.f,260.f,width.y);
    road=max(road,stripe(q.x,3.88f,width.x)*span1(p.y,-25.f,0.f,width.y));
    float crossway=stripe(p.y+25.f,3.88f,width.y);
    float cover=max(max(band(r,13.7f,aa),road),crossway);
    float bay=stripe(p.x+85.f,36.f,width.x)*stripe(p.y+56.f,22.f,width.y);
    float station=stripe(p.x-85.f,23.f,width.x)*stripe(p.y+56.f,17.f,width.y);
    float tank=stripe(p.x-21.f,11.f,width.x)*stripe(p.y+9.f,5.f,width.y);
    float tower=stripe(p.x+11.f,4.f,width.x)*stripe(p.y+9.f,4.f,width.y);
    float entrances=max(stripe(p.x+85.f,11.f,width.x),stripe(p.x-85.f,4.f,width.x));
    cover=max(cover,max(max(bay,station),max(tank,tower)));
    cover=max(cover,entrances*span1(p.y,-45.f,-25.f,width.y));
    if(cover<=0.f)return soil*(1.f-shade);
    float2 joints=abs(fract(p/5.1f+.5f)-.5f)*5.1f;
    float cracks=max(stripe(joints.x,.036f,width.x),stripe(joints.y,.036f,width.y));
    float3 apron=float3(.277f,.309f,.32f)+.052f*(noise2(p*1.07f)-.5f)*(1.f-smoothstep(.24f,.92f,aa));
    apron*=1.f-.25f*cracks*(1.f-smoothstep(.39f,2.f,aa));
    float circle=stripe(r-10.67f,.19f,aa);
    if(site!=0.f){
        apron*=1.f-.46f*band(r,5.63f,aa);
        circle+=stripe(r-5.5f,.34f,aa);
    }
    apron=mix(apron,float3(.96f,.663f,.151f),.88f*circle);
    float lines=stripe(abs(p.y+25.f)-3.28f,.099f,width.y);
    lines*=1.f-(p.y< -25.f ? entrances : road);
    lines=max(lines,stripe(p.y+25.f,.094f,width.y)*stripe(repeat1(p.x,5.4f),1.44f,width.x));
    apron=mix(apron,float3(.8f,.798f,.747f),.71f*lines*(1.f-smoothstep(.7f,2.7f,aa)));
    return mix(soil,apron,cover*fade)*(1.f-shade);
}

// A calm water plane with subpixel-filtered normal detail. The noise
// volume is already resident for clouds. All scales divide 64 m, all
// drifts repeat in 256 seconds, including across CPU origin wraps.
inline float3 waterLight(float3 pigment,float3 q,float3 p,float3 view,float3 normal,
                         float aa,float3 sun,float3x3 camera,constant float *s,
                         texture3d<float> noise,texture2d<float> sky){
    constexpr sampler waves(coord::normalized,filter::linear,mip_filter::linear,address::repeat);
    constexpr sampler mirror(coord::normalized,filter::linear,address::clamp_to_edge);
    float t=s[87];
    float lod=log2(max(aa,.0005f)*float(noise.get_width()));
    float2 drift=noise.sample(waves,q/64.f,level(lod-6.f)).rg;
    q+=drift.xyx*float3(3.f,2.f,1.f);
    float2 wide=noise.sample(waves,(q+float3(.25f,.125f,0)*t)/8.f,level(lod-3.f)).rg;
    float2 fine=noise.sample(waves,(q+float3(-.046875f,0,.078125f)*t)/2.f,level(lod-1.f)).rg;
    float2 ripples=(wide-float2(.5f,.49f))*.28f+(fine.yx-float2(.49f,.5f))*.21f;
    ripples*=1.f-smoothstep(.03f,.6f,aa);
    float foam=0.f;
    float2 nearHull=p.xz-float2(s[88],s[89]);
    if(s[90]>0.f){
        float radius=length(nearHull);
        float gap=radius-s[90];
        float fade=1.f-smoothstep(.05f,1.9f+2.f*s[91],gap);
        float distortion=.12f*(wide.x+fine.y-1.f);
        float crest=sin(13.f*(gap+distortion)-6.2831853f*t);
        ripples+=nearHull/max(radius,.01f)*fade*crest*(.045f+.18f*s[91]);
        float seam=band(gap+distortion-.045f,.052f+.07f*s[91],.07f+aa);
        foam=seam*(.31f+.55f*fine.x)+fade*s[91]*smoothstep(.78f,1.1f,crest+distortion);
    }
    float3 n=normalize(normal+float3(ripples.x,0,ripples.y));
    float3 bounce=reflect(view,n);
    bounce.y=max(.016f,bounce.y);
    float incidence=saturate(-dot(n,view));
    float fresnel=.025f+.82f*pow(1.f-incidence,5.f);
    // Project the reflected ray into the existing sky pass. Smoothly
    // switch to horizon and zenith colors outside that camera frustum.
    float3 b=transpose(camera)*bounce;
    float2 uv=(float2(s[32],s[33])+float2(b.x,-b.y)*s[34]/max(.01f,b.z))/float2(s[0],s[1]);
    float2 edge=min(uv,1.f-uv);
    float inside=smoothstep(0.f,.12f,min(edge.x,edge.y))*(1.f-smoothstep(.12f,1.8f,aa));
    float3 skylight=mix(float3(.61f,.79f,.92f),float3(.135f,.34f,.53f),sqrt(saturate(bounce.y)));
    float3 reflected=mix(skylight*skylight,sky.sample(mirror,skyUV(uv,s,skyFocus(s)),level(0.f)).rgb,inside);
    if(s[90]>0.f && dot(nearHull,nearHull)<1600.f){
        // The nearby stack occludes part of the reflected sky. Use a
        // tapered shadow in the water instead of another geometry pass.
        float along=-dot(nearHull,bounce.xz)/max(.01f,dot(bounce.xz,bounce.xz));
        float h=max(.05f,s[8]+s[21]+s[57]);
        float before=length(nearHull+along*bounce.xz);
        float width=s[90]*(1.f-.6f*saturate(along*bounce.y/max(.01f,h)));
        float softness=.15f+.19f*abs(along);
        float shade=band(before,width,softness)*smoothstep(0.f,.15f,along)
                    *(1.f-smoothstep(.65f*h,h+.1f,along*bounce.y));
        reflected*=1.f-.91f*shade;
    }
    float glint=pow(saturate(dot(bounce,sun)),512.f);
    float3 base=pigment*float3(1.4f,1.56f,1.35f)+float3(0,.035f,.035f);
    float3 sea=sqrt(mix(base*base,reflected,fresnel)+float3(.91f,.78f,.62f)*glint);
    return mix(sea,float3(.79f,.92f,.97f),saturate(foam));
}

// Each world has two palette coordinates. Ocean worlds use the first for depth.
inline float3 minerals(int body,float pigment,float accent){
    float3 low,high,vein;
    switch(body){
        case WorldMercury:
            low=float3(.21,.18,.16); high=float3(.80,.76,.70); vein=float3(.33,.30,.28); break;
        case WorldVenus:
            low=float3(.44,.23,.095); high=float3(1.,.78,.4); vein=float3(.86,.56,.23); break;
        case WorldPhobos:
            low=float3(.26,.18,.14); high=float3(.74,.61,.49); vein=float3(.29,.22,.18); break;
        case WorldEnceladus:
            low=float3(.15,.42,.38); high=float3(.74,.98,.87); vein=float3(.42,.73,.64); break;
        case WorldMars:
            low=float3(.54,.12,.055); high=float3(.99,.53,.24); vein=float3(.98,.94,.86); break;
        case WorldDeimos:
            low=float3(.09,.085,.10); high=float3(.38,.36,.37); vein=float3(.54,.49,.46); break;
        case WorldCeres:
            low=float3(.29,.28,.27); high=float3(.74,.71,.68); vein=float3(.19,.17,.17); break;
        case WorldJupiter:
            low=float3(.52,.27,.16); high=float3(.99,.92,.81); vein=float3(.82,.29,.13); break;
        case WorldSaturn:
            low=float3(.61,.45,.27); high=float3(1.,.91,.72); vein=float3(.55,.60,.55); break;
        case WorldUranus:
            low=float3(.20,.51,.62); high=float3(.72,.97,.94); vein=float3(.80,.97,.94); break;
        case WorldNeptune:
            low=float3(.05,.15,.44); high=float3(.43,.68,1.); vein=float3(.27,.47,.81); break;
        case WorldEuropa:
            low=float3(.27,.49,.70); high=float3(.86,.96,1.); vein=float3(.07,.31,.52); break;
        case WorldGanymede:
            low=float3(.31,.255,.20); high=float3(.85,.78,.63); vein=float3(.39,.33,.30); break;
        case WorldCallisto:
            low=float3(.17,.085,.044); high=float3(.57,.35,.18); vein=float3(.84,.65,.45); break;
        case WorldIo:
            low=float3(.42,.46,.10); high=float3(.99,.87,.30); vein=float3(.88,.46,.10); break;
        default: // Pluto
            low=float3(.69,.67,.62); high=float3(.99,.98,.94); vein=float3(.47,.30,.20); break;
    }
    return mix(mix(low,high,pigment),vein,accent);
}

// Mineral streaks and atmospheric filaments below the angular mesh
// spacing. Sample the resident volume in rotating, seamless coordinates.
inline bool giantWorld(int body){
    return body==WorldJupiter||body==WorldSaturn||body==WorldUranus||body==WorldNeptune;
}
inline float3 orbitalDetail(float3 soil,float3 up,float footprint,int body,
                            float elevation,texture3d<float> noise){
    float3 p=up+float(body)*float3(.63f,.91f,.42f);
    float lod=log2(max(.000001f,footprint)*float(noise.get_width()));
    float2 base=grainLayer(noise,p*1.37f,lod+.45f);
    float2 fine=grainLayer(noise,p.yzx*4.83f+.23f*base.xyx,lod+2.3f);
    float2 speck=grainLayer(noise,p.zxy*13.7f,lod+3.8f);
    float field=dot(base,float2(.56f,.36f))+dot(fine,float2(.41f,.35f))+.5f*speck.r;
    if(giantWorld(body)){
        float latitude=up.z+.012f*base.x+.006f*fine.y;
        float jet=sin(234.f*latitude+elevation*4.f)*(1.f-smoothstep(.004f,.016f,footprint));
        return soil*(1.f+.44f*field+.047f*jet);
    }
    if(body==WorldSun)return soil*(1.f+dot(fine,float2(.35f,.54f))+.56f*speck.y);
    if(body==WorldTitan&&elevation<0.f){
        return soil+float3(.009f,.06f,.05f)*field;
    }
    return max(0.f,soil*(1.f+.72f*field)+.052f*speck.y);
}

// The spherical mip chain has already averaged longitudes near each
// pole. Use the physical pixel footprint, before the longitude wraps.
inline float2 terrainUV(float3 up){
    float east=dot(up.xy,up.xy)>1.e-14f?atan2(up.x,up.y):0.f;
    return .5f+float2(.5f*east,asin(clamp(up.z,-1.f,1.f)))/M_PI_F;
}

// Settlements prefer a few broad basins in addition to the coastal plains.
// East longitude and north latitude in degrees, from the material survey.
inline float lowland(float2 place,float2 center,float2 extent){
    float2 d=(place-center)/extent;
    float w=saturate(1.f-dot(d,d));
    return w*w;
}

// Use the radial solar elevation, independent of local slopes and eclipses.
// Check both the mesh bed and the finer survey, even at a mixed shoreline.
inline float settlementMask(float altitude,float sunHeight,float material,float land,
                            float latitudeZ,float ice,float scar,float aa){
    float night=smoothstep(.035f,.21f,-sunHeight);
    float dry=smoothstep(.55f,.94f,land)*smoothstep(0.f,41.f,material);
    float low=(1.f-smoothstep(280.f,1650.f,material))*(1.f-smoothstep(.81f,.94f,abs(latitudeZ)));
    float view=smoothstep(40000.f,112000.f,altitude)*smoothstep(28.f,70.f,aa)
              *(1.f-smoothstep(28000.f,68000.f,aa));
    return night*dry*low*view*(1.f-ice)*(1.f-smoothstep(0.f,.08f,scar));
}

// Centres stay inside the middle 62% of each cell. Both the hash and the
// spacing repeat only after a full turn. The polar mask fades out before
// meridian convergence becomes extreme.
constant uint cityCount=328u;
inline float3 townSeed(int2 cell,uint count){
    uint x=uint(cell.x+int(count))%count;
    uint h=(x*1597334677u)^(uint(cell.y)*3812015801u);
    h=(h^(h>>16))*2246822519u;
    h=(h^(h>>13))*3266489917u;
    h^=h>>16;
    float3 seed=float3(uint3(h,h>>10,h>>20)&1023u)/1023.f;
    return float3(.19f+.62f*seed.xy,seed.z);
}

// Connect selected neighbours. Both sides of the boundary use the same
// pair of centres, so a lit route crosses the edge at the same position.
inline float linkLight(int2 cell,int2 side,float3 town,float2 d,float width){
    float3 other=townSeed(cell+side,cityCount);
    float2 span=float2(side)+other.xy-town.xy;
    float t=saturate(dot(d,span)/dot(span,span));
    float2 offset=d-span*t;
    float r2=dot(offset,offset);
    float line=exp2(-r2/(width*width))*(1.f-smoothstep(.018f,.036f,r2));
    return line*smoothstep(.43f,.75f,.5f*(town.z+other.z))*(1.f-smoothstep(.62f,1.40f,dot(span,span)));
}

// Broaden each core as its footprint grows, scaling down its peak by
// the ratio of areas. Taper tails before the nearest possible cell edge
// (0.19 squared) so an adjacent cell only needs the shared link.
inline float2 townLights(float2 uv,float aa,uint count){
    float width=aa*float(count)/(2000.f*M_PI_F*valeRadius);
    if(width>=.275f)return float2(0.f);
    float2 p=uv*float2(float(count),float(count)*.5f);
    p.x+=.32f*p.y;
    int2 cell=int2(floor(p));
    float3 town=townSeed(cell,count);
    float2 d=fract(p)-town.xy;
    float r2=dot(d,d);
    float fade=1.f-smoothstep(.10f,.275f,width);
    float r=.012f+.043f*town.z*town.z;
    float variance=r*r+.61f*width*width;
    float shape=exp2(-r2/variance)+.084f*exp2(-r2/(6.f*variance));
    shape*=r*r/variance*smoothstep(.19f,.87f,town.z)*(1.f-smoothstep(.018f,.036f,r2));
    float lines=0.f;
    if(count==cityCount){
        float w=sqrt(.000068f+.46f*width*width);
        lines=max(max(linkLight(cell,int2(1,0),town,d,w),linkLight(cell,int2(-1,0),town,d,w)),
                  max(linkLight(cell,int2(0,1),town,d,w),linkLight(cell,int2(0,-1),town,d,w)));
        lines*=.008f/w;
    }
    return float2(shape,lines)*fade;
}

// Two independent winding routes meet at city centres. Keep the network
// in body space and widen its lines with the physical pixel footprint.
inline float3 settlements(texture3d<float> ground,float3 up,float2 uv,float aa,float red,float coast){
    float2 place=(uv-.5f)*float2(360,-180);
    float region=lowland(place,float2(117,33),float2(16,19))
               +lowland(place,float2(82,25),float2(23,15))
               +lowland(place,float2(9,50),float2(30,14))
               +lowland(place,float2(-80,39),float2(25,16))
               +lowland(place,float2(-47,-23),float2(17,14))
               +lowland(place,float2(136,36),float2(13,9));
    float2 belt=grainLayer(ground,up*1.19f,1.f);
    float2 route=grainLayer(ground,up*3.04f+.19f*belt.xyx,1.f);
    float2 district=grainLayer(ground,turnGrain(up.zxy)*3.87f,log2(aa/5100.f));
    float2 block=grainLayer(ground,turnGrain(up.yzx)*26.43f,log2(aa/810.f));
    float oasis=1.f-smoothstep(.37f,.61f,red);
    float population=smoothstep(.04f,.38f,.105f+.24f*region+1.02f*belt.x+.71f*belt.y+.18f*coast);
    float busy=smoothstep(-.065f,.21f,.23f*region+.17f*coast+.89f*route.y+.65f*district.x);
    float radius=.003f+.008f*population;
    float spread=aa*.0000013f;
    float2 q=route/(radius+spread);
    float weight=radius/(radius+spread);
    float power=weight*weight*exp2(-dot(q,q));
    float outskirts=.017f*exp2(-dot(route,route)/.0014f);
    float roads=.016f*weight*exp2(-3.f*q.x*q.x)*smoothstep(-.04f,.14f,district.y+.045f);
    float grain=max(.012f,1.f+4.5f*district.x+6.8f*block.x+5.2f*block.y);
    // Only the body-fixed bands place the towns. The filtered bands
    // modulate their intensity without moving them during a zoom.
    float2 warped=uv+.0055f*belt+.0011f*route;
    float footprint=aa*rsqrt(max(.28f,1.f-.66f*up.z*up.z));
    float2 city=townLights(warped,footprint,cityCount);
    float towns=townLights(warped,footprint,653u).x;
    float network=.14f*power+1.4f*outskirts+1.65f*roads;
    float major=city.x*(.20f+3.9f*busy)+city.y*.53f*smoothstep(-.21f,.22f,district.y+.058f);
    float ports=coast*coast*busy*(.006f+.105f*smoothstep(-.05f,.16f,route.x+district.y));
    float suburbs=towns*(.6f+2.9f*busy+15.f*city.y+5.f*city.x+2.9f*coast);
    float distant=smoothstep(7000.f,25500.f,aa);
    float energy=(network*(1.f+3.f*distant)+major*(1.f+1.7f*distant)+suburbs+ports)*grain*population*population*oasis;
    if(aa<1650.f){
        float2 streets=grainLayer(ground,turnGrain(up)*168.3f,log2(aa/128.f));
        float lamps=townLights(warped,footprint,4213u).x;
        float detail=1.f-smoothstep(280.f,1650.f,aa);
        energy*=mix(1.f,max(.012f,.31f+9.7f*streets.x+7.4f*streets.y+23.f*lamps),detail);
    }
    return mix(float3(1.f,.46f,.14f),float3(1.f,.83f,.58f),smoothstep(.09f,1.55f,energy))*energy/(1.f+energy);
}

// Keep the field fixed to the rotating globe. Stretch the largest
// patches along the equator without a longitude seam. Each band
// retires independently as the pixel footprint grows.
inline float4 earthPattern(texture3d<float> ground,float3 up,float aa){
    if(aa<2.f || aa>28000.f)return float4(0.f);
    float3 p=up*float3(9.1f,9.1f,16.2f);
    float lod=log2(aa*float(ground.get_width())/510000.f);
    float2 a=grainLayer(ground,p,lod);
    float3 q=turnGrain(p.zxy)+a.xyy*float3(.54f,-.41f,.37f);
    float2 b=grainLayer(ground,q+.43f,lod+1.75f);
    float3 r=turnGrain(turnGrain(p.yzx))+a.yxy*float3(-.64f,.65f,.47f);
    float2 c=grainLayer(ground,r,lod+3.4f);
    float2 d=grainLayer(ground,turnGrain(turnGrain(turnGrain(p)))+.22f+.24f*a.xxy,lod+5.f);
    float base=dot(a,float2(.93f,.63f))+dot(b,float2(.72f,.52f));
    float fine=dot(c,float2(.75f,.52f))+dot(d,float2(.52f,.35f));
    float vein=abs(.47f*a.y+b.x+.38f*c.y+.18f*d.y);
    float rough=dot(b,float2(-.32f,.48f))+.76f*c.x+d.y;
    float fade=smoothstep(2.f,18.f,aa)*(1.f-smoothstep(12000.f,28000.f,aa));
    // Large wind streaks break into finer threads nearer the sea.
    if(aa<1280.f){
        float3 flow=p.zxy*float3(77.f,43.f,35.f)+.32f*a.yxx;
        float2 e=grainLayer(ground,flow,lod+5.9f);
        float wave=e.x+.52f*e.y;
        fine+=.69f*wave;
        rough+=.88f*wave;
    }
    return float4(base,fine,vein,rough)*fade*(1.f-.42f*smoothstep(2700.f,12400.f,aa));
}

// Calmer patches carry a narrower solar reflection. Rough patches
// spread it out over a wider area.
inline float3 earthWater(float3 ray,float3 normal,float3 sun,float lit,float4 pattern){
    float reflection=saturate(dot(reflect(ray,normal),sun));
    float grazing=1.f-saturate(-dot(ray,normal));
    float rough=saturate(.48f+1.8f*pattern.w+.65f*pattern.x);
    float glint=mix(.67f*pow(reflection,360.f),.24f*pow(reflection,78.f),rough)
               +.063f*pow(reflection,22.f);
    glint*=(1.f+1.8f*grazing*grazing)*smoothstep(0.f,.35f,lit);
    float3 shine=float3(1.f,.96f,.86f)*glint;
    float current=.71f*pattern.x+.52f*pattern.y;
    float ripple=.57f*pattern.w-.73f*pattern.z;
    float3 dye=float3(.049f,.137f,.13f)*current+float3(.024f,.043f,.059f)*ripple;
    return shine+dye;
}

// Reconstruct the two central taps of a cubic in hardware. The four
// corner products are small, so renormalize the remaining five
// bilinear samples. Coordinates wrap in longitude and clamp at the poles.
inline float terrainCubic(texture2d<float> albedo,float2 uv){
    constexpr sampler globe(s_address::repeat,t_address::clamp_to_edge,
                            filter::linear,mip_filter::linear);
    float2 size=float2(float(albedo.get_width()),float(albedo.get_height()));
    float2 p=uv*size-.5f,f=fract(p),c=floor(p)+.5f;
    float2 a=-.5f*f*(1.f-f)*(1.f-f),b=-.5f*f*f*(1.f-f);
    float2 w=1.f-a-b;
    float2 m=(c+(f+a-2.f*b)/w)/size;
    float2 lo=(c-1.f)/size,hi=(c+2.f)/size;
    float body=albedo.sample(globe,m,level(0.f)).r*w.x*w.y;
    float x=albedo.sample(globe,float2(lo.x,m.y),level(0.f)).r*a.x
           +albedo.sample(globe,float2(hi.x,m.y),level(0.f)).r*b.x;
    float y=albedo.sample(globe,float2(m.x,lo.y),level(0.f)).r*a.y
           +albedo.sample(globe,float2(m.x,hi.y),level(0.f)).r*b.y;
    return saturate((body+x*w.y+y*w.x)/(w.x+w.y-w.x*w.y));
}

// Boost a narrow band around the pixel footprint. Larger jumps often
// represent albedo boundaries. Limit the adjustment there to avoid rings.
inline float sharperTone(float fine,float coarse){
    float d=fine-coarse;
    return saturate(fine+.78f*d/(1.f+10.f*abs(d)));
}

// One impact per three-dimensional cell. A finite slab around the local
// tangent plane picks the visible centres. The complete bowl and rim fit
// inside the cell so neighbouring cells need no lookups. The same site
// stays on the surface as the camera moves, including at poles and seams.
inline float lunarPit(float3 p,float3 up,float3 sun,float pixel,float weathering){
    if(pixel>=.18f)return 0.f;
    uint3 cell=uint3(int3(floor(p)));
    uint seed=cell.x*1597334677u^cell.y*3812015801u^cell.z*2798796415u;
    seed=(seed^(seed>>16))*2246822519u;
    seed=(seed^(seed>>13))*3266489917u;
    seed^=seed>>16;
    float3 rnd=float3(uint3(seed,seed>>8,seed>>16)&255u)/255.f-.5f;
    float r=.11f+.18f*float(seed>>24)/255.f;
    float3 d=(fract(p)-.5f-rnd*(1.f-3.22f*r))/r;
    float depth=dot(d,up);
    float3 tangent=d-depth*up;
    float t=length(tangent)*(1.f+.06f*clamp(4.f*weathering,-1.f,1.f));
    float strength=(1.f-smoothstep(.16f,.72f,abs(depth)))*(1.f-smoothstep(.22f,.62f,pixel/r));
    float bowl=1.f-smoothstep(.36f,1.f,t);
    float lip=1.f-smoothstep(0.f,.38f,abs(t-.96f));
    float wall=dot(tangent,sun)*(1.f-smoothstep(0.f,.41f,abs(t-.73f)));
    float fresh=.69f+.31f*clamp(rnd.z+3.f*weathering,-1.f,1.f);
    return strength*fresh*(.14f*lip-.16f*bowl-.54f*wall);
}

// Bridge the scale between the global camera mosaic and the close-up
// regolith. Each octave retires according to its own physical footprint.
inline float lunarRubble(texture3d<float> ground,float3 up,float3 sun,float radius,float aa){
    float3 p=up*(radius/128000.f);
    float lod=log2(aa*float(ground.get_width())/128000.f);
    float2 a=grainLayer(ground,p,lod);
    p=turnGrain(p.yzx);
    float2 b=grainLayer(ground,p+.21f,lod+1.585f);
    p=turnGrain(p.zxy);
    float2 c=grainLayer(ground,p+.78f,lod+3.17f);
    p=turnGrain(p);
    float2 d=grainLayer(ground,p-.12f,lod+4.755f);
    p=turnGrain(p.yzx);
    float2 e=grainLayer(ground,p+.39f,lod+6.34f);
    float field=dot(a,float2(.24f,.18f))+dot(b,float2(.25f,.22f))
               +dot(c,float2(.22f,.25f))+dot(d,float2(.24f,.21f))+dot(e,float2(.20f,.19f));
    float grain=abs(c.x+.57f*d.y)-.72f*abs(b.y+.65f*c.y);
    float3 axis=turnGrain(up)/3.f;
    float3 light=turnGrain(sun)/3.f;
    float pits=lunarPit(up*(radius/8500.f)+.33f,up,sun,aa/8500.f,c.x)
              +lunarPit(axis*(radius/2500.f)-.23f,axis,light,aa/2500.f,d.x)
              +lunarPit(up*(radius/690.f)-.41f,up,sun,aa/690.f,e.x);
    return (.83f*field+.15f*grain+pits)*smoothstep(3.f,50.f,aa);
}

inline float2 decodeSlope(float2 pair){
    float2 code=pair*255.f-128.f;
    return .25f*code/max(1.f,127.f-abs(code));
}

inline float2 terrainSlope(texture2d<float> slopes,float2 uv,float cells){
    constexpr sampler globe(s_address::repeat,t_address::clamp_to_edge,
                            filter::linear,mip_filter::linear);
    return decodeSlope(slopes.sample(globe,uv,level(log2(max(1.f,cells)))).rg);
}

// The BA channels on Titan store two independent polar stereographic
// windows. Keep local cuts and close approaches on the actual mesh bed.
constant float3 titanNorth=float3(256000.f,-176000.f,5250.f);
constant float3 titanSouth=float3(-456000.f,-408000.f,3000.f);

inline float2 titanWater(texture2d<float> slopes,float3 up,float aa,float mesh,float2 base){
    if(abs(up.z)<.6f || mesh<500.f || slopes.get_width()!=1024)return base;
    bool south=up.z>0.f;
    float3 cap=south?titanSouth:titanNorth;
    float scale=2.f/(1.f+abs(up.z));
    float blend=smoothstep(.2f,1.2f,mesh*scale/cap.z);
    float2 projected=2575000.f*scale*float2(up.x,south?up.y:-up.y);
    float2 p=(projected-cap.xy)/(512.f*cap.z);
    float edge=max(abs(p.x),abs(p.y));
    if(edge>=.48f || blend<=0.f)return base;
    // At most five reductions keep the footprint inside the window.
    float2 uv=float2((south?.75f:.25f)+.5f*clamp(p.x,-.46875f,.46875f),.5f+p.y);
    float cells=aa*scale/cap.z;
    constexpr sampler globe(s_address::repeat,t_address::clamp_to_edge,
                            filter::linear,mip_filter::linear);
    float2 pair=slopes.sample(globe,uv,level(log2(clamp(cells,1.f,32.f)))).ba;
    // At a close shoreline a single hardware filter-weight increment can
    // shift the crossing by tens of metres. Interpolate at full precision
    // only within the bank. The four taps land exactly on texel centres.
    if(cells<1.3f && abs(pair.x-.5f)<.1f){
        float2 size=float2(1024.f,512.f);
        float2 xy=uv*size-.5f;
        float2 f=fract(xy);
        float2 corner=(floor(xy)+.5f)/size;
        float2 a=slopes.sample(globe,corner,level(0.f)).ba;
        float2 b=slopes.sample(globe,corner+float2(1.f,0.f)/size,level(0.f)).ba;
        float2 c=slopes.sample(globe,corner+float2(0.f,1.f)/size,level(0.f)).ba;
        float2 d=slopes.sample(globe,corner+1.f/size,level(0.f)).ba;
        float2 fine=mix(mix(a,b,f.x),mix(c,d,f.x),f.y);
        pair=mix(fine,pair,smoothstep(1.f,1.3f,cells));
    }
    float d=(pair.x*255.f-127.5f)*256.f;
    float wet=saturate(.5f-d/max(128.f,aa*scale));
    wet=mix(wet,pair.y,smoothstep(.55f,1.3f,cells));
    float t=saturate(-d/24000.f);
    float depth=(south?50.f:160.f)*t*(2.f-t);
    float2 survey=float2(wet,smoothstep(-210.f,0.f,-depth));
    return mix(base,survey,blend*(1.f-smoothstep(.44f,.48f,edge)));
}

// The left and right halves of the Moon's BA pair hold the two square
// surveys. Match the position and scale tapers in terrain/atlas/landing.rs.
inline float2 surveyBand(texture2d<float> slopes,float2 p,float side,float2 cells,float2 base){
    if(cells.y<=max(1.f,cells.x) || cells.x>=64.f || max(abs(p.x),abs(p.y))>=.4f)return base;
    constexpr sampler globe(s_address::repeat,t_address::clamp_to_edge,
                            filter::linear,mip_filter::linear);
    float2 uv=float2(.25f+.5f*(side+p.x),.5f+p.y);
    float2 blend=1.f-smoothstep(.3f,.4f,abs(p));
    float2 weight=1.f-smoothstep(16.f,64.f,cells);
    float2 lod=log2(max(1.f,cells));
    float2 band=decodeSlope(slopes.sample(globe,uv,level(lod.x)).ba)*weight.x;
    if(cells.y<64.f)band-=decodeSlope(slopes.sample(globe,uv,level(lod.y)).ba)*weight.y;
    return base+blend.x*blend.y*(band-base*weight.x);
}

// Projection constants from the two tile headers, verified in slopes.rs.
// XY is the regional east basis, then the descent offset in radians
// east and south. Z gives each survey's native step in metres.
constant float3 lunarRegion=float3(-0.1434926220f,0.9896513868f,59.2252937972f);
constant float3 lunarDescent=float3(0.0007156897f,0.0000633309f,18.9938324288f);

inline float2 lunarBand(texture2d<float> slopes,float2 d,float radius,float2 metres,float2 base){
    // Angular offsets about the outer window's centre, in radians east
    // and south. The tangent projection avoids subtracting two large
    // longitudes. The cubic correction is sufficient over +/- 0.8 degrees.
    d+=d*(d*d/6.f+float2(.5f*d.y*d.y,0.f));
    float2 fine=(d-lunarDescent.xy)*(radius/(1024.f*lunarDescent.z));
    float2 cells=metres/lunarDescent.z;
    // In the fully supported core only the descent grid contributes.
    if(cells.x<=16.f && max(abs(fine.x),abs(fine.y))<=.3f)
        return surveyBand(slopes,fine,1.f,cells,float2(0.f));
    float2 wide=d*(radius/(1024.f*lunarRegion.z));
    float2 regional=surveyBand(slopes,wide,0.f,metres/lunarRegion.z,base);
    return surveyBand(slopes,fine,1.f,cells,regional);
}

// Positions and normals arrive in camera space, +Z forward.
struct GroundVertex {
    packed_float3 view, normal;
    float material;
    short biome;
    ushort cover;
};
struct GroundRaster {
    float4 position [[position]];
    float3 view, normal;
    float4 land;
    float2 uv;
    float daylight;
    int key [[flat]];
};

vertex GroundRaster terrainVertex(uint vid [[vertex_id]],uint tile [[instance_id]],
                                   device const GroundVertex *vertices [[buffer(0)]],
                                   constant float *s [[buffer(2)]]) {
    GroundVertex src=vertices[81*tile+vid];
    float3 v=src.view;
    // Coefficients shared by both hosts in terrain_vertex_scene.
    float2 projected=float2(s[88],s[89])*v.z+v.xy*float2(s[90],s[91]);
    float4 clip=float4(projected,.1f,v.z);
    // Earth uses nonnegative biome values and has terrain key zero.
    int key=max(0,-int(src.biome));
    float4 land=float4(src.material,float(src.biome)/32767.f,float(src.cover>>8)/255.f,float(src.cover&255)/255.f);
    float daylight=1.f;
    if(chartView(s)&&s[59]>0.f&&key==int(s[46])){
        // Interpolate a broad penumbra on a resolved globe. Small,
        // distant and double shadows still need individual pixel rays.
        float3 center=readAxis(s,43);
        float span=(length(readAxis(s,60))-1.f)*s[59]/length(readAxis(s,56));
        daylight=-1.f;
        if(s[67]==0.f&&min(span,s[63])>.06f*length(center)/s[49]){
            float3 pos=v.x*readAxis(s,19)+v.y*readAxis(s,22)+v.z*readAxis(s,25);
            daylight=chartDaylight((pos-center)/s[49],s);
        }
    }
    return {clip,v,src.normal,land,clip.xy*float2(.5f,-.5f)+.5f*v.z,daylight,key};
}

// Specialize the common single-world draws without splitting a mixed
// chart into more draws. Vulkan supplies the same constant at build time.
#ifdef __METAL_VERSION__
constant int terrainFamily [[function_constant(0)]];
#endif
fragment float4 terrainFragment(GroundRaster in [[stage_in]],constant float *s [[buffer(0)]],
                                 constant float4 *lights [[buffer(1)]],
                                 texture2d<float> sky [[texture(0)]],texture2d<float> surface [[texture(1)]],
                                 texture3d<float> noise [[texture(2)]],texture3d<float> ground [[texture(3)]],
                                 texture2d<float> skyCloud [[texture(4)]],
                                 texture2d<float> casters [[texture(6)]],
                                 texture2d<float> albedo [[texture(5)]],
                                 texturecube<float> weather [[texture(7)]],
                                 texture2d<float> slopes [[texture(8)]]){
    int body=in.key&127;
    if(terrainFamily==1)body=WorldEarth;
    if(terrainFamily==2)body=WorldMoon;
    if(terrainFamily==3)body=max(int(WorldSun),body);
    bool home=body==WorldEarth;
    bool ocean=home||body==WorldTitan;
    bool airless=!ocean && body!=WorldMars && body!=WorldVenus && !giantWorld(body);
    bool map=chartView(s);
    bool primary=!map && in.key==int(s[10]);
    float3x3 basis=map?chartBasis(s):float3x3(readAxis(s,26),readAxis(s,29),readAxis(s,23));
    float3 delta=basis*in.view;
    float distance=length(delta);
    float3 ray=delta/distance;
    float3 sun=map?chartSun(s):readAxis(s,39);
    float3 normal=normalize(basis*in.normal);
    float lit=dot(normal,sun);
    float value=in.land.x;
    float biome=in.land.y;
    float scar=in.land.w;
    float ice=home?smoothstep(.865f,.957f,biome):0.f;
    float2 spin=home?float2(s[52],s[53]):float2(s[54],s[55]);
    float3 offset=bodyAxes(flightBasis(s)*delta,spin);
    float3 fixed=readAxis(s,84)+offset;
    float3 dx=dfdx(delta),dy=dfdy(delta);
    float aa=max(.0001f,max(length(dx),length(dy)));
    // At grazing angles the larger derivative alone washes out
    // detail across the view. Limit the bias to one finer level.
    float areaStep=clamp(sqrt(length(cross(dx,dy))),.5f*aa,aa);
    float2 width=max(.0001f,fwidth(offset.xz));
    // The host binds the material of the chart's selected surface or
    // the local flight world. Other bodies keep their vertex palettes.
    bool resolved=primary || (map && int(s[46])==in.key);
    bool mapped=resolved && albedo.get_width()>1 && (!home || aa>28.f);
    // Body slots from src/platform/terrain_maps.rs distinguish worlds
    // with shared palettes but different surface data.
    constexpr int europaSlot=12,ganymedeSlot=13,callistoSlot=14,ioSlot=15;
    constexpr int mirandaSlot=22,titaniaSlot=23,tritonSlot=24,charonSlot=25;
    int slot=terrainFamily==1?0:terrainFamily==2?1:in.key>>7;
    float3 up=float3(0,1,0);
    float2 uv=float2(0.f);
    float settlement=0.f;
    float radius=max(1.f,map?s[49]:s[9]);
    float footprint=aa/radius;
    float texels=float(slopes.get_width())/(2.f*M_PI_F);
    float pixel=footprint*texels;
    // Use the chart's lens-adjusted split angle and a half-degree
    // estimate in flight. Keep the footprint continuous across patch
    // boundaries. The mesh already carries the figure and local edits.
    float angle=map && s[50]>0.f?s[50]:.00872687f;
    float grid=angle*distance/radius*texels;
    bool relief=resolved && slopes.get_width()>1 && grid>max(1.f,pixel)
                && (!ocean || value>0.f) && scar<.05f;
    bool survey=resolved && body==WorldMoon && slopes.get_width()==2048
                && scar<.05f && aa<64.f*lunarRegion.z && 2.5f*angle*distance>lunarDescent.z;
    float2 rotation=map?float2(s[47],s[48]):spin;
    if(resolved && (body!=WorldMoon || mapped || relief || survey)){
        float3 local=map ? delta-readAxis(s,43)
                         : flightBasis(s)*(delta+readAxis(s,20)+float3(0,s[8]+s[9],0));
        if(s[87]<0.f&&body==int(-s[87])){
            float3 pole=ringPole(s);
            local=float3(local.x,local.y*pole.z-local.z*pole.y,dot(local,pole));
        }
        up=bodyAxes(normalize(local),rotation);
    }
    float4 paint=float4(0.f),nearby=float4(0.f);
    bool voyagerGray=slot==mirandaSlot || slot==titaniaSlot;
    bool partialGray=voyagerGray || body==WorldDeimos;
    bool outerColor=body==WorldPluto || slot==charonSlot;
    constexpr sampler globe(s_address::repeat,t_address::clamp_to_edge,
                            filter::linear,mip_filter::linear);
    if(mapped || relief || survey){
        uv=terrainUV(up);
        if(mapped){
            float lod=log2(max(.000001f,footprint)*float(albedo.get_width())/(2.f*M_PI_F));
            if(body==WorldMoon || home){
                float level0=max(0.f,lod-.32f);
                float2 base=albedo.sample(globe,uv,level(level0)).rg;
                float fine=base.r;
                if(lod<0.f)fine=mix(fine,terrainCubic(albedo,uv),smoothstep(0.f,1.f,-lod));
                float2 coarse=albedo.sample(globe,uv,level(level0+1.2f)).rg;
                float y=sharperTone(fine,coarse.r);
                if(home){
                    // Restore the high-resolution shore before adding
                    // the two chroma residuals. Ease contrast at the coast.
                    float a=base.g;
                    y=mix(y,base.r,smoothstep(.04f,.43f,abs(a-coarse.g)));
                    float2 pair=slopes.sample(globe,uv,level(max(0.f,lod-1.32f))).ba;
                    float2 cc=(pair-128.f/255.f)/1.5f+float2(.18f*a-.125f,.04f*a-.014f);
                    paint=float4(saturate(float3(y+cc.x-cc.y,y+cc.y,y-cc.x-cc.y)),a);
                }else paint.r=y;
            }else{
                paint=albedo.sample(globe,uv,level(lod));
            }
            // Carry the nearby hue a little beyond a camera footprint.
            // Normalize the 32-wide global level by its valid area. Below
            // a tenth coverage, taper out rather than magnify byte error.
            if((outerColor && paint.a<1.f) || (partialGray && paint.g<1.f)){
                float coarse=log2(float(albedo.get_width())/32.f);
                float4 field=albedo.sample(globe,uv,level(max(lod,coarse)));
                float area=partialGray?field.g:field.a;
                nearby=float4(field.rgb/max(.1f,area),smoothstep(.02f,.48f,area));
            }
        }
        float2 localAngle=float2(0.f);
        if(survey){
            localAngle=float2(dot(up.xy,lunarRegion.xy),up.z);
            survey=up.x<-.98f && max(abs(localAngle.x),abs(localAngle.y))<.015f;
        }
        if(relief || survey){
            float2 gradient=float2(0.f);
            if(relief)gradient=terrainSlope(slopes,uv,pixel)-terrainSlope(slopes,uv,grid);
            if(survey){
                // Approximate the extra coarsening of cells at grazing
                // angles in landscape::radial_lod. The mesh carries the rest.
                float grazing=map?1.f:sqrt(clamp(distance/max(1.f,s[13]),1.f,6.25f));
                gradient=lunarBand(slopes,localAngle,radius,float2(aa,angle*distance*grazing),gradient);
            }
            float3 east=float3(up.y,-up.x,0.f)/max(.000001f,length(up.xy));
            float3 tilt=east*gradient.x+cross(east,up)*gradient.y;
            tilt=bodyAxes(tilt,float2(-rotation.x,rotation.y));
            if(!map)tilt=float3(dot(tilt,readAxis(s,43)),dot(tilt,readAxis(s,46)),dot(tilt,readAxis(s,49)));
            float weight=1.f-smoothstep(0.f,.05f,scar);
            if(home)weight*=3.2f*smoothstep(.0055f,.0126f,length(up-float3(0,1,0)));
            normal=normalize(normal-tilt*weight);
            lit=dot(normal,sun);
        }
    }
    float support=mapped?1.f:0.f;
    float3 soil;
    if(body==WorldMoon){
        float tone=mapped?.20f+1.48f*paint.r+.20f*(value-.45f):.45f+value;
        soil=float3(.464f,.472f,.498f)*tone;
        if(mapped && aa<6000.f && aa>3.f){
            float3 localSun=bodyAxes(map?sun:flightBasis(s)*sun,rotation);
            float grain=lunarRubble(ground,up,localSun,radius,aa);
            soil*=1.f+grain*(1.f-smoothstep(.01f,.18f,scar))*(1.f-smoothstep(3000.f,6000.f,aa));
        }
    }else if(body==WorldSun){
        // Emissive granules, cooler sunspots and a darkened orange limb.
        float center=sqrt(saturate(-dot(ray,normal)));
        soil=mix(float3(1,.38,.045),float3(1,.99,.77),center*(.43f+.57f*value));
        soil*=1.f-.49f*in.land.z;
    }else if(!ocean){
        soil=minerals(body,value,in.land.z);
        if(mapped){
            float tone=paint.r;
            if(slot==ioSlot || slot==ganymedeSlot){
                // The merged color is premultiplied by coverage. Apply
                // the same coverage to the black point in the stretch.
                float3 rock=max(1.28f*paint.rgb-.08f*paint.a,0.f);
                soil=soil*(1.f-.91f*paint.a)+.91f*rock;
                support=paint.a;
            }else if(outerColor){
                // Pluto, Triton and Charon carry color, grayscale where
                // available, then a taper to the unsurveyed hemisphere.
                support=paint.a;
                float3 base=slot==tritonSlot?float3(.44f,.46f,.35f):
                            slot==charonSlot?float3(.55f,.55f,.56f):float3(.53f,.48f,.44f);
                float3 fill=mix(base*(.89f+.26f*value-.045f*in.land.z),nearby.rgb,.9f*nearby.a);
                soil=fill*(1.f-support)+.93f*paint.rgb+.07f*soil*support;
            }else if(voyagerGray){
                // Voyager saw mostly the southern hemispheres. G is
                // coverage. R is brightness multiplied by that coverage.
                support=paint.g;
                float3 tint=slot==mirandaSlot?float3(.99f,.96f,.94f):float3(.91f,.95f,1.f);
                float gain=slot==mirandaSlot?1.27f:1.08f;
                float mean=slot==mirandaSlot?.41f:.56f;
                float fill=mix(mean+.13f*(value-.5f)-.04f*in.land.z,nearby.r,.9f*nearby.a);
                soil=tint*saturate(gain*fill)*(1.f-support)+.86f*tint*min(support,gain*tone)+.14f*soil*support;
            }else if(body==WorldPhobos){
                soil=mix(soil,float3(.94f,.81f,.70f)*(.07f+.9f*tone),.84f);
            }else if(body==WorldDeimos){
                support=paint.g;
                // Dark facets and missing facets have different masks.
                // Extend only the broad tone through gaps in the SPC fit.
                float fill=mix(.49f+.16f*(value-.5f),nearby.r,.9f*nearby.a);
                float albedoTone=tone+(1.f-support)*fill;
                soil=mix(soil,float3(.95f,.88f,.82f)*(.06f+.62f*albedoTone),.82f);
            }else if(body==WorldVenus){
                // Use radar power only to modulate the mineral palette.
                support=paint.g;
                soil*=1.f+.44f*(tone-.48f*support);
            }else if(slot==europaSlot){
                // The normalized monochrome mosaic locates dark lineae.
                float3 iceColor=mix(float3(.79f,.51f,.33f),float3(.94f,.97f,1.f),
                                    smoothstep(.32f,.61f,tone));
                soil=mix(soil,iceColor*saturate(1.32f*tone-.04f),.89f);
            }else if(slot==callistoSlot){
                soil=mix(soil,float3(.94f,.90f,.85f)*saturate(.03f+1.5f*tone),.88f);
            }else if(body==WorldMars){
                // Let TES brightness pick out irregular ice within the
                // polar belts. Bright equatorial dust stays ochre.
                ice=smoothstep(.90f,.98f,abs(up.z))*smoothstep(.62f,.95f,tone);
                soil=minerals(body,mix(value,tone,.85f),ice);
            }else if(body==WorldMercury){
                soil=minerals(body,mix(value,tone,.74f),.18f*in.land.z);
            }else if(body==WorldEnceladus){
                soil=mix(soil,float3(.80f,.91f,.98f)*(.34f+.93f*tone),.82f);
            }else if(body==WorldCeres){
                soil=mix(soil,float3(.93f,.90f,.87f)*saturate(1.55f*tone-.09f),.82f);
            }else if(body==WorldCallisto){ // Vesta uses this palette
                soil=mix(soil,float3(.94f,.87f,.80f)*(.12f+.75f*tone),.82f);
            }else if(body==WorldGanymede){ // Iapetus
                soil=mix(soil,float3(.92f,.88f,.83f)*smoothstep(.16f,.78f,tone),.86f);
            }
        }
    }else if(!home){
        float3 deep=float3(.08,.062,.04);
        float3 shallow=float3(.22,.19,.14);
        float2 water=float2(saturate(.5f-value/max(1.f,fwidth(value))),smoothstep(-210.f,0.f,value));
        if(mapped && scar<.05f)water=titanWater(slopes,up,aa,angle*distance,water);
        float3 sea=mix(deep,shallow,water.y);
        sea+=float3(.64,.64,.55)*pow(saturate(dot(reflect(ray,normal),sun)),96.f)*saturate(3.f*lit);
        float3 land=mix(float3(.91,.79,.54),float3(.39,.37,.33),smoothstep(0.f,510.f,value));
        if(mapped){
            // Cassini ISS near-infrared contrast on dry terrain only.
            land=mix(land,float3(1.f,.83f,.59f)*(.20f+.79f*paint.r),.78f);
            support=1.f-water.x;
        }
        soil=mix(land,sea,water.x);
    }else{
        // Nonnegative terrestrial floors carry a 32 m material offset
        // so flat ground at the spaceport stays dry.
        float height=max(value-32.f,0.f);
        float coast=max(1.f,fwidth(value));
        float dry=saturate(.5f+value/coast);
        float site=resolved?smoothstep(.0055f,.0126f,length(up-float3(0,1,0))):0.f;
        float match=1.f-smoothstep(.04f,.43f,abs(dry-paint.a));
        float blend=smoothstep(28.f,790.f,aa);
        float weight=mapped?site*max(blend,.67f*match*smoothstep(28.f,165.f,aa)):0.f;
        float water=1.f-mix(dry,paint.a,weight);
        float4 pattern=resolved?earthPattern(ground,up,areaStep):float4(0.f);
        float depth=max(-value,0.f);
        float3 sea=float3(.022f,.082f,.177f)+float3(.043f,.104f,.144f)*exp(-depth/3100.f)
                  +float3(0.f,.052f,.054f)*exp(-depth/530.f)+float3(0.f,.087f,.073f)*exp(-depth/43.f);
        // Regional rainfall divides the dry belt from grass and forest.
        float3 land=mix(float3(.765f,.581f,.371f),float3(.552f,.511f,.284f),smoothstep(.05f,.16f,biome));
        land=mix(land,float3(.279f,.389f,.211f),smoothstep(.215f,.38f,biome));
        land=mix(land,float3(.118f,.245f,.16f),smoothstep(.42f,.56f,biome));
        land=mix(land,float3(.461f,.432f,.337f),smoothstep(.665f,.778f,biome));
        // Filtered crown cover stays in the terrain as the last sprites fade.
        float3 leaves=mix(float3(.333f,.348f,.165f),float3(.063f,.176f,.105f),smoothstep(.2f,.53f,biome));
        land=mix(land,leaves,in.land.z*.91f);
        float3 radial=map?normalize(delta-readAxis(s,43)):
                      normalize(delta+readAxis(s,20)+float3(0,s[8]+s[9],0));
        if(mapped && value>0.f && paint.a>.55f){
            float altitude=map?length(readAxis(s,43))-radius:s[12];
            settlement=settlementMask(altitude,dot(radial,sun),value,paint.a,up.z,ice,scar,aa);
        }
        float slope=resolved?length(normal-radial):0.f;
        float cold=smoothstep(.14f,.95f,abs(up.z));
        float frost=mix(4650.f,390.f,cold)+550.f*pattern.x;
        float exposure=height+460.f*pattern.y+1230.f*(slope-.15f);
        float bare=smoothstep(.18f,.46f,slope);
        float rock=max(bare,smoothstep(790.f,2160.f,exposure+cold*680.f));
        land=mix(land,float3(.391f,.355f,.305f),rock);
        float beach=1.f-smoothstep(0.f,31.f,value);
        land=mix(land,float3(.73f,.66f,.47f),beach*saturate(34.f/coast));
        soil=mix(sea,land,dry);
        float snow=smoothstep(frost-280.f,frost+320.f,height)*(1.f-.78f*bare);
        soil=mix(soil,float3(.82f,.905f,.97f),max(ice,snow));
        soil=mix(soil,paint.rgb,weight);
        // Apply land and water variation once even at mixed shore texels.
        float detailFade=1.f-smoothstep(1300.f,7400.f,aa);
        float reliefMask=detailFade*(1.f-water)*(1.f-ice);
        soil*=1.f+reliefMask*(.28f*pattern.x+.41f*pattern.y-.21f*pattern.z);
        if(water>0.f)soil=max(0.f,soil+earthWater(ray,normal,sun,lit,pattern)*water*(1.f-ice*(1.f-weight)));
    }
    // The chart and distant patches use the same bare substrate even
    // where the high-frequency rock texture is no longer resolved.
    if(scar>0.f && (!ocean || value>0.f)){
        float3 subsoil=home?float3(.415f,.317f,.227f):soil;
        float3 bed=mix(subsoil*(1.12f-.65f*scar),float3(.06f,.08f,.10f),smoothstep(.55f,.76f,scar));
        soil=mix(soil,bed,smoothstep(.01f,.16f,scar));
    }
    if(body>WorldMoon && resolved){
        // Fade procedural grain only where an image replaces it.
        float cells=footprint*float(albedo.get_width())/(2.f*M_PI_F);
        if(support<1.f || cells<1.f){
            float3 grain=orbitalDetail(soil,up,footprint,body,value,ground);
            float strength=.32f*(1.f-smoothstep(.25f,1.f,cells));
            // Avoid a sudden jump to full grain at an image boundary.
            // The same low-frequency estimate also controls this fade.
            float missing=mapped && (outerColor || partialGray)?mix(.46f,.23f,nearby.a):1.f;
            soil=mix(soil,grain,mix(missing,strength,support));
        }
    }
    // Only the shared flight world has a launch site. On the test track
    // slots 71..73 locate the course mesh and its own shadow receivers.
    bool flight=s[2]==1.f;
    bool site=flight && home;
    bool deck=site && length(readAxis(s,71))<12000.f;
    if(primary && !giantWorld(body) && body!=WorldSun && distance<250000.f && aa<86.f && (!ocean||value>0.f)){
        // Recover just the integer block of the camera from the full
        // position. Fine grain still uses the precise CPU-reduced origin.
        float3 eye=readAxis(s,20)+float3(0,s[8]+s[9],0);
        float3 block=round((bodyAxes(flightBasis(s)*eye,spin)-readAxis(s,84))/512.f);
        MarsSoil mars={0.f,0.f,float3(0.f)};
        // The explicit family check lets glslang drop both Mars branches
        // from the specialized Earth and Moon shaders.
        if((terrainFamily==0 || terrainFamily==3) && body==WorldMars && distance<360.f && aa<.24f){
            // Measure slope in the local camera frame. Rotate only the
            // tangent component of sunlight into the grain's body axes.
            float frost=mapped?ice:in.land.z;
            mars.coverage=(1.f-frost)*(1.f-smoothstep(0.f,.035f,scar))*smoothstep(0.f,.14f,lit)
                         *(1.f-smoothstep(120.f,360.f,distance))*(1.f-smoothstep(.09f,.24f,aa));
            mars.slope=length(cross(normal,normalize(eye+delta)));
            float3 tangent=sun-normal*lit;
            mars.tangentSun=bodyAxes(readAxis(s,43)*tangent.x+readAxis(s,46)*tangent.y
                                    +readAxis(s,49)*tangent.z,spin);
        }
        soil=detail(soil,fixed,block,aa,!home,scar,mars,normal,ray,sun,ground);
        if(site){
            // A missing launch deck leaves the other facilities in place.
            float3 siteEye=readAxis(s,84)+block*512.f-float3(0,s[9],0);
            float3 pad=siteEye+offset;
            if(abs(pad.y)<100.f){
                float3 fixedSun=bodyAxes(flightBasis(s)*sun,spin);
                soil=mix(launchSite(soil,pad.xz,width,aa,fixedSun,length(siteEye)<12000.f),soil,smoothstep(0.f,.18f,scar));
            }
        }
    }
    if(primary){
        float3 eye=readAxis(s,20);
        float height=max(s[8],s[12]);
        if(ocean && value<0.f && height<2500.f){
            float3 horizon=mix(soil,float3(.55f,.72f,.84f),1.f-smoothstep(.01f,.28f,-dot(ray,normal)));
            float3 sea=aa<2.f?waterLight(soil,fixed,eye+delta,ray,normal,aa,sun,basis,s,noise,sky):
                               horizon;
            sea=mix(sea,horizon,smoothstep(.56f,2.f,aa));
            float fade=1.f-smoothstep(1200.f,2500.f,height);
            soil=mix(soil,sea,fade*(1.f-ice)*smoothstep(0.f,1.f,-value));
        }
        // Leave the deck and its recessed exhaust trench to the vehicle mesh.
        if(deck && length(delta-readAxis(s,71))<4.99f)discard_fragment();
        if(flight)soil*=1.f-hullShadow(delta,aa,s,casters)*(ocean&&value<0.f?.55f:1.f);
    }
    float3 reflectance=soil;
    float3 center=airCenter(s);
    bool localAir=in.key==airKey(s);
    float3 hit=(map?in.view:delta)-center;
    if(body!=WorldSun){
        // Soft fill keeps relief legible on the dark side during approach.
        float ambient=.22f;
        float light;
        if(airless){
            float fill=(1.f-smoothstep(1000.f,45000.f,distance))*(1.f-smoothstep(0.f,.6f,lit));
            float slope=dot(normal,normalize(float3(-.7f,.54f,.45f)));
            float bounce=fill*(.27f+.27f*slope);
            ambient=.32f+bounce;
            light=.32f+.93f*saturate(lit)+bounce;
        }else{
            float daylight=sqrt(saturate(lit));
            // The square root has an infinite slope at sunset. On the gas
            // giants blend across twilight, matching value and slope at
            // both night fill and the sunlit cloud tops.
            if(giantWorld(body)&&lit<.04f){
                float t=saturate(.5f+.5f*lit/.04f);
                daylight=sqrt(.04f)*t*t*(2.f-t);
            }
            light=ambient+.95f*daylight;
        }
        if(light>ambient){
            float visible=1.f;
            if(map&&s[59]>0.f&&in.key==int(s[46])){
                visible=in.daylight;
                if(visible<0.f)visible=chartDaylight((delta-readAxis(s,43))/s[49],s);
            }
            if(home&&localAir)visible*=surfaceCloudShadow(hit,aa,s,noise,weather);
            // The rings occlude sunlight, leaving the night-side fill intact.
            if(s[87]<0.f&&body==int(-s[87]))visible*=ringShadow(ray,distance,aa,s);
            // Surface paint is display-valued. Scale only the direct
            // contribution in linear light, keeping the existing fill.
            if(visible<1.f)light=sqrt(mix(ambient*ambient,light*light,visible));
        }
        soil*=light;
        if(mapped && (home || body==WorldMoon || slot==ioSlot || slot==europaSlot || outerColor || voyagerGray)){
            // Preserve the color ratios and fine detail of sunlit frost
            // and sulfur deposits as the brightest channel approaches 1.
            float peak=max(soil.r,max(soil.g,soil.b));
            if(peak>.8f){
                float excess=peak-.8f;
                soil*=mix(1.f,(.8f+excess/(1.f+5.f*excess))/peak,support);
            }
        }
    }
    if(primary && flight && distance>=lights[0].z && distance<=lights[0].w)
        soil=lightSurface(soil,reflectance,localIrradiance(delta,normal,lights));
    // Add the emission in linear light, before the ordinary foreground
    // cloud and air transmission. The broad land fraction locates ports.
    if(home && settlement>0.f){
        float adjacent=albedo.sample(globe,uv,level(4.2f)).g;
        float coast=1.f-smoothstep(.45f,.97f,adjacent);
        soil=sqrt(soil*soil+settlement*settlements(ground,up,uv,areaStep,paint.r,coast));
    }
    if(localAir||length(center)<distance){
        float2 uv=in.uv/in.view.z;
        float focus=skyFocus(s);
        float eyeHeight=primary?s[12]*.001f:max(0.f,length(center)-airRadius(s))*.001f;
        float hitHeight=max(0.f,length(hit)-airRadius(s))*.001f;
        SkyLight air=!localAir ? sampleBackdrop(uv,sky,skyCloud,s)
                    : home ? sampleSurface(skyUV(uv,s,focus),sky,surface,distance,eyeHeight,hitHeight,focus)
                    : sampleHaze(uv,surface,distance,eyeHeight,airDepth(s));
        soil=throughAir(soil,air);
    }
    return float4(rings(soil,ray,distance,s),1);
}
