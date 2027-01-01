// Independent fixed-exposure reference rays for Earth. Run from the project root.
#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
#import <simd/simd.h>
#include <assert.h>

typedef struct { simd_float3 eye, ray, sun; float pixel, height; } Ray;
static const double R=6371.0084;
static const simd_double3 beta={.010,.022,.049};

static double density(simd_double3 p){
    double h=simd_length(p)-R, taper=1.-h*h/4900.;
    return exp(-h/5.5)*taper*taper;
}

// Uniform midpoint quadrature in camera coordinates. Integrate the path
// to the Sun independently at each point, without the shader's table.
static simd_double4 reference(Ray sample,int n){
    simd_double3 o=__builtin_convertvector(sample.eye,simd_double3);
    o.y=R+sample.height;
    simd_double3 d=simd_normalize(__builtin_convertvector(sample.ray,simd_double3));
    simd_double3 s=simd_normalize(__builtin_convertvector(sample.sun,simd_double3));
    double b=simd_dot(o,d),delta=b*b-simd_dot(o,o);
    if(delta+(R+70.)*(R+70.)<=0.)return (simd_double4){0};
    double a=sqrt(delta+(R+70.)*(R+70.)), first=fmax(0.,-b-a), last=-b+a;
    if(b<0.&&delta+R*R>0.)last=-b-sqrt(delta+R*R);
    if(first>=last)return (simd_double4){0};
    double ds=(last-first)/n, mass=0., cosTheta=simd_dot(d,s);
    simd_double3 rgb={0};
    for(int i=0;i<n;i++){
        simd_double3 p=o+d*(first+(i+.5)*ds);
        double dm=ds*density(p);
        double c=simd_dot(p,s),r2=simd_dot(p,p);
        if(c>=0.||r2-c*c>=R*R){
            double step=(-c+sqrt(c*c+(R+70.)*(R+70.)-r2))/n, sunMass=0.;
            for(int j=0;j<n;j++)sunMass+=density(p+s*((j+.5)*step))*step;
            for(int k=0;k<3;k++)rgb[k]+=dm*beta[k]*exp(-beta[k]*(mass+.5*dm+sunMass));
        }
        mass+=dm;
    }
    return simd_make_double4(rgb*(3./(16.*M_PI)*(1.+cosTheta*cosTheta)),mass);
}

static double luminance(simd_double4 rgba){
    return fmax(1e-4,simd_dot(rgba.xyz,(simd_double3){.2126,.7152,.0722}));
}
static int compare(const void *a,const void *b){
    double x=*(const double*)a,y=*(const double*)b;
    return (x>y)-(x<y);
}

int main(void){ @autoreleasepool {
    const double heights[]={.01,1.,5.,10.,50.,100.,300.};
    const double elevations[]={-90.,-5.,-.2,.2,2.,15.,70.};
    const double suns[]={-45.,-6.,0.,45.};
    enum { H=sizeof(heights)/sizeof(double), E=sizeof(elevations)/sizeof(double),
           S=sizeof(suns)/sizeof(double), count=H*E*S, low=96, total=count+3+low };
    enum { frames=8, tracks=24*12, ascent=frames*tracks };
    enum { azimuths=1024, axes=6, weatherCount=axes*azimuths };
    Ray rays[total+ascent];
    int used=0;
    for(int i=0;i<H;i++){
        double radius=R+heights[i];
        for(int j=0;j<E;j++){
            double a=fmax(-M_PI_2,elevations[j]*M_PI/180.-acos(R/radius));
            for(int k=0;k<S;k++){
                double b=suns[k]*M_PI/180.;
                rays[used++]=(Ray){{0,radius,0},{cos(a),sin(a),0},{cos(b),sin(b),0},0,heights[i]};
            }
        }
    }
    // At 1 km the ground can hide the far layer without a near cloud in front.
    for(int j=-1;j<=1;j++){
        double a=-acos(R/(R+1.))+.002*j;
        rays[used++]=(Ray){{0,R+1.,0},{cos(a),sin(a),0},{0,1,0},.001f,1};
    }
    // Rotate the eye at the flight camera's minimum clearance. The short
    // air column above level ground should be independent of azimuth.
    const double dips[]={.5,1.,3.};
    for(int j=0;j<low;j++){
        double az=2.*M_PI*j/low, a=-dips[j%3]*M_PI/180.;
        rays[used++]=(Ray){{0,R+.00055,0},{cos(az)*cos(a),sin(a),sin(az)*cos(a)},{0,1,0},.001f,.00055f};
    }
    // Fixed grazing directions every 10 m of ascent. Impact radii stay
    // clear of the ground and both shell tangencies throughout each track.
    for(int i=0;i<tracks;i++){
        double az=2.*M_PI*(i/12)/24., x=(R+.35+.32*(i%12))/(R+12.6);
        for(int j=0;j<frames;j++)
            rays[used++]=(Ray){{0,R+12.6+.01*j,0},{x*cos(az),-sqrt(1.-x*x),x*sin(az)},{0,1,0},.001f,12.6+.01*j};
    }
    id<MTLDevice> gpu=MTLCreateSystemDefaultDevice();
    assert(gpu);
    NSError *err=nil;
    NSString *source=@"";
    for(NSString *part in @[@"atmosphere",@"clouds",@"sky",@"scenery",@"navball",@"pipeline",@"terrain"]){
        NSString *path=[NSString stringWithFormat:@"native/%@.metal",part];
        NSString *code=[NSString stringWithContentsOfFile:path encoding:NSUTF8StringEncoding error:&err];
        assert(code);
        source=[source stringByAppendingFormat:@"%@\n",code];
    }
    source=[source stringByAppendingString:
        @"kernel void probeHaze(texture2d<float> sky [[texture(0)]],texture2d<float> surface [[texture(1)]],"
         "    texture2d<float> skyCloud [[texture(2)]],"
         "    device float4* out [[buffer(0)]],constant uint &index [[buffer(1)]]){"
         "    float2 uv=.5f;"
         "    if(index>=5){"
         "        out[2*index]=float4(sky.read(uint2(0)).rgb,skyCloud.read(uint2(0)).r);"
         "        out[2*index+1]=surface.read(uint2(0));return;"
         "    }"
         "    float3 chord=index==0?float3(90000,90,0):"
         "        index<3?float3(20000,1,.733f):float3(250000,6.5f,1.8516f);"
         "    SkyLight fog=sampleSurface(uv,sky,surface,chord.x,chord.y,chord.z);"
         "    out[2*index]=float4(throughAir(float3(.15f,.42f,.12f),fog),sampleSky(uv,sky,skyCloud).transmission.r);"
         "    out[2*index+1]=float4(fog.transmission,sky.read(uint2(0)).a);"
         "}"
         // Measure the undisturbed grain with fixed light and view directions.
         "inline float3 grain(float3 soil,float3 p,float3 block,float aa,bool lunar,texture3d<float> noise){"
         "    float3 up=float3(0,1,0);"
         "    MarsSoil mars={0.f,0.f,float3(0.f)};"
         "    return detail(soil,p,block,aa,lunar,0.f,mars,up,-up,up,noise);"
         "}"
         "inline float3 martian(float3 p,float3 block,float slope,texture3d<float> noise){"
         "    float3 up=float3(0,1,0);"
         "    MarsSoil mars={1.f,slope,float3(.22f,0.f,.68f)};"
         "    return detail(float3(.8f,.38f,.18f),p,block,.012f,true,0.f,mars,up,-up,up,noise);"
         "}"
         "kernel void probeGround(texture3d<float> noise [[texture(0)]],device float4* out [[buffer(0)]],"
         "                        uint2 id [[thread_position_in_grid]],uint2 size [[threads_per_grid]]){"
         "    float3 axis=0.f; axis[id.y%3]=1.f;"
         "    bool moon=id.y>=3;"
         "    float3 block=moon?float3(211,-322,54):float3(-720,824,-419);"
         "    float3 p=float3((id.x*257)%503,(id.x*47)%509,(id.x*13)%491)-247.f;"
         "    float3 soil=float3(.32f,.41f,.28f);"
         "    float3 base=grain(soil,p,block,2.f,moon,noise);"
         "    float4 error;"
         "    for(int j=0;j<3;++j){"
         "        float3 d=base-grain(soil,p+float(384+128*j)*axis,block,2.f,moon,noise);"
         "        error[j]=dot(d,d);"
         "    }"
         "    float3 near=grain(soil,p,block,.03f,moon,noise);"
         "    float3 same=grain(soil,p-512.f*axis,block+axis,.03f,moon,noise);"
         "    error.w=dot(near-same,near-same);"
         "    out[id.y*size.x+id.x]=error;"
         "    uint i=id.y*size.x+id.x;"
         // Probe both plains and slopes at fractional positions. A short
         // step in the wind direction should cross more ridges on sand.
         "    float3 site=p+float3(.155f,.233f,.747f);"
         "    float slope=id.y<3?0.f:.25f;"
         "    float3 start=martian(site,block,slope,noise);"
         "    float3 wrap=martian(site-512.f*axis,block+axis,slope,noise)-start;"
         "    float3 wind=.15f*normalize(float3(marsWind.x,0,marsWind.z));"
         "    float3 along=martian(site+wind,block,slope,noise)-start;"
         "    float3 crosswind=martian(site+float3(wind.z,0,-wind.x),block,slope,noise)-start;"
         "    out[9*size.x*size.y+i]=float4(dot(wrap,wrap),dot(along,along),dot(crosswind,crosswind),start.r);"
         "    float2 uv=fract(float2(i)*float2(.75487767f,.56984029f))-.5f;"
         "    float4 footprint=float4(.008f,.055f,.38f,2.65f);"
         "    for(uint j=0;j<8;++j){"
         "        float angle=float(j)*M_PI_F/8.f;"
         "        float3 dir=float3(cos(angle),0,sin(angle));"
         "        float4 delta;"
         "        for(int k=0;k<4;++k){"
         "            float3 site=float3(54,-64,137)+float3(uv.x,0,uv.y)*(512.f*footprint[k]);"
         "            float3 d=dir*footprint[k];"
         "            float3 a=grain(soil,site-d,float3(0,1172,0),footprint[k],false,noise);"
         "            float3 b=grain(soil,site+d,float3(0,1172,0),footprint[k],false,noise);"
         "            delta[k]=dot(b-a,b-a);"
         "        }"
         "        out[((1+j)*size.y+id.y)*size.x+id.x]=delta;"
         "    }"
         "}"
         // A synthetic lowland spans all longitudes. Keep terrain coverage
         // constant to measure the lights independently of shore and cloud.
         "float lampSample(texture3d<float> ground,float3 n,float aa){"
         "    return sqrt(settlements(ground,n,terrainUV(n),aa,.32f,.24f).r);"
         "}"
         "kernel void probeLights(texture3d<float> ground [[texture(0)]],device float4* out [[buffer(0)]],"
         "                        uint2 id [[thread_position_in_grid]],uint2 size [[threads_per_grid]]){"
         "    if(id.y==4){"
         "        float f=float(id.x)/float(size.x-1);"
         "        float twilight=settlementMask(180000.f,.1f-.4f*f,150.f,1.f,0.f,0.f,0.f,400.f);"
         "        float climb=settlementMask(150000.f*f,-1.f,150.f,1.f,0.f,0.f,0.f,400.f);"
         // Suppress submerged, alpine, survey-water, polar, ice-covered,
         // excavated, sub-material and unresolved positions in turn.
         "        uint k=id.x%8;"
         "        float excluded=settlementMask(180000.f,-1.f,k==0?-900.f:k==1?2800.f:150.f,"
         "              k==2?0.f:1.f,k==3?1.f:0.f,k==4?1.f:0.f,k==5?.5f:0.f,k==6?25.f:k==7?75000.f:400.f);"
         "        float3 n=normalize(float3(0,-1,1.6f*f-.8f));"
         "        float2 uv=terrainUV(n);"
         "        float seam=settlements(ground,n,float2(0,uv.y),400.f,.32f,.24f).r"
         "                  -settlements(ground,n,float2(1,uv.y),400.f,.32f,.24f).r;"
         "        out[id.y*size.x+id.x]=float4(twilight,climb,excluded,seam);return;"
         "    }"
         "    float aa=id.y==0?200.f:id.y==1?2000.f:id.y==2?9000.f:24000.f;"
         "    float z=1.6f*(float(id.x)+.5f)/float(size.x)-.8f;"
         "    float a=2.39996323f*float(id.x);"
         "    float3 n=float3(sqrt(1.f-z*z)*float2(sin(a),cos(a)),z);"
         "    float3 d=normalize(float3(n.y,-n.x,0))*(.5f*aa/(1000.f*valeRadius));"
         "    float2 spin=float2(sin(.74f),cos(.74f));"
         "    float3 turn=bodyAxes(bodyAxes(n,spin),float2(-spin.x,spin.y));"
         "    out[id.y*size.x+id.x]=float4(lampSample(ground,n,aa),lampSample(ground,normalize(n+d),aa),"
         "         lampSample(ground,normalize(n-d),aa),lampSample(ground,turn,aa));"
         "}"
         // Cirrus alone, at the angular pitch of a 745-row sky at 60 degrees.
         // Pan across the horizon by half a texel. Linear reconstruction
         // should return the same opacity along the original world ray.
         "float cirrusOpacity(float3 eye,float3 ray,float pixel,texture2d<float> table,texture3d<float> noise,texturecube<float> ice,int quality){"
         "    float origin=dot(eye,ray);"
         "    AirPath path=airPath(eye,ray,pixel,length(eye)-valeRadius);"
         "    float side2=dot(path.closest,path.closest);"
         "    float inner=sqrt(max(0.f,cirrusBase*cirrusBase-side2)),outer=sqrt(max(0.f,cirrusTop*cirrusTop-side2));"
         "    float3 sun=normalize(eye);"
         "    float a=cirrusLight(path,float2(-outer,-inner),ray,sun,pixel,origin,float2(0,1),table,noise,ice,quality).a;"
         "    float b=cirrusLight(path,float2(inner,outer),ray,sun,pixel,origin,float2(0,1),table,noise,ice,quality).a;"
         "    return a+(1.f-a)*b*path.skyFraction;"
         "}"
         // Uniform ice isolates the light at sunset. Look up and down through
         // the whole shell, then through each half from the middle.
         "kernel void probeSunset(device float4* out [[buffer(0)]],texture2d<float> table [[texture(0)]],"
         "    texture3d<float> noise [[texture(1)]],texturecube<float> ice [[texture(2)]],"
         "    uint2 id [[thread_position_in_grid]],uint2 size [[threads_per_grid]]){"
         "    float h=id.y==0?10.f:id.y==1?90.f:16.f;"
         "    float3 eye=float3(0,valeRadius+h,0),ray=float3(0,(id.y&1)?-1.f:1.f,0);"
         "    float a=(id.x==0?90.f:-.02f*float(id.x-1))*M_PI_F/180.f;"
         "    float3 sun=float3(cos(a),sin(a),0);"
         "    float2 chord=ray.y>0.f?float2(cirrusBase,cirrusTop):float2(-cirrusTop,-cirrusBase);"
         "    AirPath path=airPath(eye,ray,.001f,h);"
         "    out[id.y*size.x+id.x]=cirrusLight(path,chord,ray,sun,.001f,dot(eye,ray),float2(0,1),table,noise,ice,CloudsFast);"
         "}"
         "kernel void probeIce(device float4* out [[buffer(0)]],texture2d<float> table [[texture(0)]],"
         "                     texture3d<float> noise [[texture(1)]],texturecube<float> ice [[texture(2)]],"
         "                     uint2 id [[thread_position_in_grid]],uint2 size [[threads_per_grid]]){"
         "    float index=float(id.x);"
         "    float z=2.f*(index+.5f)/float(size.x)-1.f;"
         "    float az=2.39996323f*index;"
         "    float3 up=float3(sqrt(1.f-z*z)*float2(cos(az),sin(az)),z);"
         "    float3 tangent=normalize(cross(up,float3(0,0,1)));"
         "    float u=fract(index*.41421356f+.007f);"
         "    float heading=6.2831853f*fract(index*.31415926f);"
         "    float3 side=tangent*cos(heading)+cross(up,tangent)*sin(heading);"
         "    float heights[]={1.f,1.f,10.f,16.f,45.f,300.f,900.f};"
         "    float r=valeRadius+heights[id.y];"
         "    float b=mix(valeRadius+5.f,cirrusTop,u)/r;"
         "    float y=id.y==0?.35f+.65f*u:id.y<3?.02f+.28f*u:id.y==3?.006f+.15f*u:-sqrt(max(0.f,1.f-b*b));"
         "    float3 eye=r*up;"
         "    float3 ray=normalize(y*up+sqrt(1.f-y*y)*side);"
         "    float pixel=1.f/645.f;"
         "    float3 d=normalize(cross(ray,cross(up,ray)));"
         "    int level=id.y==6?CloudsFast:CloudsBalanced;"
         "    float a=cirrusOpacity(eye,ray,pixel,table,noise,ice,level);"
         "    float lo=cirrusOpacity(eye,normalize(ray-.5f*pixel*d),pixel,table,noise,ice,level);"
         "    float hi=cirrusOpacity(eye,normalize(ray+.5f*pixel*d),pixel,table,noise,ice,level);"
         "    float across=cirrusOpacity(eye+.01f*up,ray,pixel,table,noise,ice,level);"
         "    out[id.x+size.x*id.y]=float4(a,lo,hi,across);"
         "}"
         "struct Ray {float3 eye,ray,sun; float pixel,height;};"
         "kernel void probe(device const Ray* rays [[buffer(0)]],device float4* out [[buffer(1)]],"
         "texture2d<float> table [[texture(0)]],texture3d<float> noise [[texture(1)]],"
         "texturecube<float> globe [[texture(2)]],uint i [[thread_position_in_grid]]){"
         "Ray r=rays[i]; AirPath p=airPath(r.eye,r.ray,r.pixel,r.height);"
         "CloudLight c=marchClouds(p,r.ray,r.sun,r.pixel,dot(r.eye,r.ray),noise,globe,cloudWind(0.f),CloudsHigh);"
         "out[2*i+1]=float4(c.direct,c.ambient,c.distance,c.transmission);"
         "if(noise.get_width()==1){out[2*i]=clearAir(p,r.ray,r.sun,table);return;}"
         // Independent 50 m midpoints through both halves of the low shell. Share
         // the filtered density field, but no interval, step or opacity code.
         "float mass=0.f;"
         "for(int j=0;j<15000;++j){"
         "    float d=(float(j)+.5f)*.05f; float3 q=r.eye+d*r.ray; float h=cloudHeight(q);"
         "    if(h>=1.f&&dot(q,r.ray)>0.f)break;"
         "    if(h<=0.f||h>=1.f) continue;"
         "    float lod=log2(max(.035f,.6f*d*r.pixel)*float(noise.get_width())/cloudPeriod);"
         "    mass+=cloudDensity(q,h,lod,noise,cloudWeather(q,lod,globe,cloudWind(0.f)),true);"
         "} float4 modes=float4(exp(-3.4f*.05f*mass));"
         "for(int level=CloudsOff;level<CloudsHigh;level++)"
         "    modes[level]=marchClouds(p,r.ray,r.sun,r.pixel,dot(r.eye,r.ray),noise,globe,cloudWind(0.f),level).transmission;"
         "out[2*i]=modes;}"
         // Both endpoints of each chord have the same height. Rotate each
         // pair about both the planet and the formation axes. This catches a
         // rotated but still regularly repeating lattice.
         "float field(float x,float2 v,uint axis,float lod,texture3d<float> noise,texturecube<float> globe){"
         "    float3 p=float3(x,sqrt((cloudBase+1.f)*(cloudBase+1.f)-x*x)*v);"
         "    p=axis%3==0?p:(axis%3==1?p.zxy:p.yzx);"
         "    if(axis>=3)p=(2.f*(p+p.zxy)-p.yzx)/3.f;"
         "    return cloudDensity(p,cloudHeight(p),lod,noise,cloudWeather(p,lod,globe,cloudWind(0.f)),true);"
         "}"
         "kernel void probeWeather(device float4* out [[buffer(0)]],texture3d<float> noise [[texture(0)]],"
         "    texturecube<float> globe [[texture(1)]],texturecube<float> ice [[texture(2)]],uint2 id [[thread_position_in_grid]],uint2 size [[threads_per_grid]]){"
         "    float a=2.f*M_PI_F*float(id.x)/float(size.x); float2 v=float2(cos(a),sin(a));"
         "    for(int k=0;k<2;k++){"
         "        float lod=k==0?-2.f:3.f; float4 diff;"
         "        for(int j=0;j<3;j++){"
         "            float x=.5f*cloudPeriod*(1.f+.16f*(float(j)-1.f));"
         "            diff[j]=field(x,v,id.y,lod,noise,globe)-field(-x,v,id.y,lod,noise,globe);"
         "        }"
         "        diff.w=field(.5f*cloudPeriod,v,id.y,lod,noise,globe)-field(.5f*cloudPeriod-.5f,v,id.y,lod,noise,globe);"
         "        out[2*(id.y*size.x+id.x)+k]=diff*diff;"
         "    }"
         // Step across each edge in both directions at full and reduced resolution.
         "    float t=2.f*(float(id.x)+.5f)/float(size.x)-1.f; float4 jump=0.f;"
         "    for(int j=0;j<4;++j){"
         "        float side=(j&1)?1.f:-1.f;"
         "        float2 edge=j<2?float2(side,t):float2(t,side);"
         "        float3 u=weatherDirection(edge*.99999f,id.y), v=weatherDirection(edge*1.00001f,id.y);"
         "        for(int lod=0;lod<=5;lod+=5){"
         "            jump.xy=max(jump.xy,abs(ice.sample(weatherSampler,u,level(lod)).rg-ice.sample(weatherSampler,v,level(lod)).rg));"
         "            jump=max(jump,abs(cloudWeather(u,lod,globe,cloudWind(0.f))-cloudWeather(v,lod,globe,cloudWind(0.f))));"
         "        }"
         "    }"
         "    out[(2*size.y+id.y)*size.x+id.x]=jump;"
         // Hold a point fixed to the planet and advance the weather across
         // the phase wrap, one frame forward, and five minutes forward.
         // Equal-area directions, independent of the six grid-check axes.
         "    float index=float(id.x+size.x*id.y);"
         "    float z=2.f*(index+.5f)/float(size.x*size.y)-1.f;"
         "    float angle=2.39996323f*index;"
         "    float3 dir=float3(sqrt(1.f-z*z)*float2(cos(angle),sin(angle)),z);"
         "    float3 p=(cloudBase+1.f)*dir;"
         "    float4 values,drift;"
         "    for(int j=0;j<4;j++){"
         "        float phase=float4(0.f,1.f,1.f/(60.f*48.f*86400.f),300.f/(48.f*86400.f))[j];"
         "        CloudWind w=cloudWind(phase);"
         "        float4 weather=cloudWeather(p,0.f,globe,w);"
         "        values[j]=cloudDensity(p,cloudHeight(p),0.f,noise,weather,true);"
         "        drift[j]=ice.sample(weatherSampler,bodyAxes(p,w.cirrus),level(0.f)).r;"
         "    }"
         "    out[(3*size.y+id.y)*size.x+id.x]=values;"
         // Compare both weather fields at the same locations. Include six
         // terrain::biome fixtures in the first column, one per cube face.
         "    float3 sites[]={float3(-1,-1,-1),float3(-2,1,-2),float3(0,1,0),"
         "                    float3(-1,0,-1),float3(-1,-1,2),float3(0,-1,2)};"
         "    float3 n=normalize(sites[id.y]);"
         "    out[(4*size.y+id.y)*size.x+id.x]=float4(cloudWeather(p,0.f,globe,cloudWind(0.f)).r,"
         "        drift.x,valeBiome(n),climateMoisture(n,earthCoast(n)));"
         "    out[(5*size.y+id.y)*size.x+id.x]=drift;"
         // Compare local billow displacement across 8 km in both tangent
         // directions, inside strongly curved bands and in quieter regions.
         "    WeatherSystem system=weatherSystem(dir);"
         "    float3 east=normalize(cross(dir,float3(0,0,1)));"
         "    float scatter=0.f;"
         "    for(int j=0;j<2;j++){"
         "        float3 step=(j==0?east:cross(dir,east))*(4.f/valeRadius);"
         "        float2 delta=cloudWeather(dir+step,0.f,globe,cloudWind(0.f)).ba"
         "                    -cloudWeather(dir-step,0.f,globe,cloudWind(0.f)).ba;"
         "        scatter+=dot(delta,delta);"
         "    }"
         "    out[(6*size.y+id.y)*size.x+id.x]=float4(abs(system.pressure),distance(dir,system.circulation),scatter,0.f);"
         // Integrate the same vertical column with resolved billows and
         // with the distant weather filter. Sample equal areas of the globe.
         "    float2 depth=0.f;"
         "    for(int k=0;k<2;k++){"
         "        float lod=k==0?0.f:6.f;"
         "        float4 w=cloudWeather(dir,lod,globe,cloudWind(0.f));"
         "        for(int j=0;j<24;j++){"
         "            float h=(float(j)+.5f)/24.f;"
         "            depth[k]+=cloudDensity(dir*mix(cloudBase,cloudTop,h),h,lod,noise,w,true);"
         "        }"
         "    }"
         "    float2 column=cloudColumn(cloudWeather(dir,0.f,globe,cloudWind(0.f)));"
         "    float2 opacity=1.f-exp(-3.4f*(cloudTop-cloudBase)*depth/24.f);"
         "    out[(7*size.y+id.y)*size.x+id.x]=float4(opacity,cloudFloor+column.x*(cloudTop-cloudBase),earthCoast(dir));"
         // Measure contiguous dense spans across the body and crown of
         // each bank. Count both edges so the endpoints have equal weight.
         "    float2 hits=0.f,edges=0.f,previous=0.f;"
         "    for(int j=0;j<=32;j++){"
         "        float3 n=normalize(dir+east*((float(j)-16.f)*(.25f/valeRadius)));"
         "        float4 w=cloudWeather(n,-2.f,globe,cloudWind(0.f));"
         "        float2 band=cloudColumn(w);"
         "        float2 h=band.x+band.y*float2(.3f,.7f);"
         "        float2 dense;"
         "        for(int k=0;k<2;k++){"
         "            float3 q=n*mix(cloudBase,cloudTop,h[k]);"
         "            dense[k]=cloudDensity(q,h[k],-2.f,noise,w,true)>.15f?1.f:0.f;"
         "        }"
         "        if(j){hits+=.5f*(previous+dense);edges+=abs(dense-previous);}"
         "        previous=dense;"
         "    }"
         "    out[(8*size.y+id.y)*size.x+id.x]=float4(hits,edges);"
         // A ridge 750 m high shares a sun ray with a point at sea level.
         // The sea directly beneath the ridge sees a different cloud column.
         "    float3 sun=.5f*dir+sqrt(.75f)*east;"
         "    float3 sea=valeRadius*dir,ridge=sea+1.5f*sun;"
         "    out[(9*size.y+id.y)*size.x+id.x]=float4("
         "        cloudShadow(sea,sun,.01f,noise,globe,cloudWind(0.f)),"
         "        cloudShadow(ridge,sun,.01f,noise,globe,cloudWind(0.f)),"
         "        cloudShadow(valeRadius*normalize(ridge),sun,.01f,noise,globe,cloudWind(0.f)),"
         "        cloudShadow((cloudTop+.5f)*dir,sun,.01f,noise,globe,cloudWind(0.f)));"
         // At globe scale follow a parcel for six hours, then compare
         // with a stationary observer and another moving against the wind.
         "    CloudWind later=cloudWind(.25f/48.f);"
         "    float angle6=(abs(z)<.43f?-1.f:2.f)*(2.f*M_PI_F/(4.f*48.f));"
         "    float2 turn=float2(sin(angle6),cos(angle6));"
         "    float start=cloudWeather(dir,6.f,globe,cloudWind(0.f)).r;"
         "    float still=cloudWeather(dir,6.f,globe,later).r;"
         "    float follow=cloudWeather(bodyAxes(dir,float2(-turn.x,turn.y)),6.f,globe,later).r;"
         "    float reverse=cloudWeather(bodyAxes(dir,turn),6.f,globe,later).r;"
         "    float day=cloudWeather(dir,6.f,globe,cloudWind(1.f/48.f)).r;"
         "    out[(10*size.y+id.y)*size.x+id.x]=float4(still,follow,reverse,day)-start;"
         // Look straight down from low orbit. Flip the Sun between east
         // and west at 30 degrees elevation without moving the weather.
         "    float orbitalRadius=valeRadius+180.f;"
         "    AirPath nadir=airPath(orbitalRadius*dir,-dir,.0025f,180.f);"
         "    CloudLight eastLit=marchClouds(nadir,-dir,sun,.0025f,-orbitalRadius,noise,globe,cloudWind(0.f),CloudsBalanced);"
         "    CloudLight westLit=marchClouds(nadir,-dir,dir-sun,.0025f,-orbitalRadius,noise,globe,cloudWind(0.f),CloudsBalanced);"
         "    out[(11*size.y+id.y)*size.x+id.x]=float4(eastLit.direct,westLit.direct,eastLit.transmission,westLit.transmission);"
         // The target slant at 2 km altitude stretches a texel fivefold.
         // Sweep half a texel across the long axis of the footprint.
         "    float3 eye=orbitalRadius*dir;"
         "    float tangent=(valeRadius+2.f)*sqrt(.96f)/orbitalRadius;"
         "    float3 look=tangent*east-sqrt(1.f-tangent*tangent)*dir;"
         "    float3 up=normalize(cross(look,cross(dir,look)));"
         "    float4 across=0.f;"
         "    for(int j=0;j<3;++j){"
         "        float3 ray=normalize(look+.00125f*(float(j)-1.f)*up);"
         "        AirPath path=airPath(eye,ray,.0025f,180.f);"
         "        across[j]=marchClouds(path,ray,sun,.0025f,dot(eye,ray),noise,globe,cloudWind(0.f),CloudsBalanced).transmission;"
         "    }"
         "    out[(12*size.y+id.y)*size.x+id.x]=across;"
         "}"];
    id<MTLLibrary> lib=[gpu newLibraryWithSource:source options:nil error:&err];
    if(!lib){NSLog(@"%@",err);return 1;}
    id<MTLBuffer> input=[gpu newBufferWithBytes:rays length:sizeof(rays) options:MTLResourceStorageModeShared];
    enum { sunsetAngles=1102, sunsetViews=4 }; // Noon, then 0 to −22° in 0.02° steps.
    id<MTLBuffer> sunset=[gpu newBufferWithLength:sunsetAngles*sunsetViews*sizeof(simd_float4)
                                         options:MTLResourceStorageModeShared];
    enum { directions=4096, iceViews=7 };
    enum { lightCount=32768, lightViews=4 };
    id<MTLBuffer> lamps=[gpu newBufferWithLength:lightCount*(lightViews+1)*sizeof(simd_float4)
                                       options:MTLResourceStorageModeShared];
    id<MTLBuffer> iceSamples=[gpu newBufferWithLength:directions*iceViews*sizeof(simd_float4)
                                             options:MTLResourceStorageModeShared];
    int ground=2*(total+ascent)+13*weatherCount;
    id<MTLBuffer> output=[gpu newBufferWithLength:(ground+10*weatherCount)*sizeof(simd_float4) options:MTLResourceStorageModeShared];
    MTLTextureDescriptor *desc=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatR16Float width:256 height:128 mipmapped:NO];
    desc.usage=MTLTextureUsageShaderRead|MTLTextureUsageShaderWrite;
    id<MTLTexture> table=[gpu newTextureWithDescriptor:desc];
    // Replace procedural noise with white to force a continuous cloud shell.
    MTLTextureDescriptor *volume=[MTLTextureDescriptor new];
    volume.textureType=MTLTextureType3D;
    volume.pixelFormat=MTLPixelFormatRG8Unorm;
    volume.storageMode=MTLStorageModeShared;
    id<MTLTexture> noise=[gpu newTextureWithDescriptor:volume];
    uint16_t white=0xffff;
    [noise replaceRegion:MTLRegionMake3D(0,0,0,1,1,1) mipmapLevel:0 slice:0 withBytes:&white bytesPerRow:2 bytesPerImage:2];
    MTLTextureDescriptor *cube=[MTLTextureDescriptor textureCubeDescriptorWithPixelFormat:MTLPixelFormatRGBA8Unorm size:1 mipmapped:NO];
    cube.storageMode=MTLStorageModeShared;
    id<MTLTexture> globe=[gpu newTextureWithDescriptor:cube];
    // Full humidity and a low cloud base (green channel).
    uint32_t solid=0xffff40ff;
    for(int i=0;i<6;i++)
        [globe replaceRegion:MTLRegionMake2D(0,0,1,1) mipmapLevel:0 slice:i withBytes:&solid bytesPerRow:4 bytesPerImage:4];
    id<MTLTexture> ice=globe;
    // Solve the camera's vertical direction for the same target height
    // on the larger sphere. The second ray just clears sea level.
    double ridge=((R+.733)*(R+.733)-(R+1.)*(R+1.)-20.*20.)/(40.*(R+1.));
    double summit=((R+1.8516)*(R+1.8516)-(R+6.5)*(R+6.5)-250.*250.)/(500.*(R+6.5));
    const struct {float height,vertical,quality;} views[]={
        // Orbit, then ridges from below and above the low deck.
        {90000,-1,0},{1000,ridge,0},{1000,ridge,3},{6500,summit,0},{6500,summit,3},
        // Zenith between, within and above the layers. The grazing ray
        // crosses both sides of the ice and misses the low deck.
        {10000,1,0},{10000,1,2},{16000,1,2},{18000,1,3},{18000,-.045f,1},
        // Looking down below an opaque cloud at noon. The sky pass must
        // leave the shadow to the terrain and report clear foreground.
        {500,-1,2}
    };
    int viewCount=sizeof(views)/sizeof(views[0]);
    id<MTLBuffer> haze=[gpu newBufferWithLength:2*viewCount*sizeof(simd_float4) options:MTLResourceStorageModeShared];
    MTLTextureDescriptor *pixel=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatRGBA16Float width:1 height:1 mipmapped:NO];
    pixel.usage=MTLTextureUsageShaderRead|MTLTextureUsageShaderWrite;
    id<MTLTexture> sky=[gpu newTextureWithDescriptor:pixel];
    pixel.pixelFormat=MTLPixelFormatRGBA8Unorm;
    id<MTLTexture> surface=[gpu newTextureWithDescriptor:pixel];
    pixel.pixelFormat=MTLPixelFormatR8Unorm;
    id<MTLTexture> skyCloud=[gpu newTextureWithDescriptor:pixel];
    id<MTLCommandBuffer> cmd=[[gpu newCommandQueue] commandBuffer];
    uint32_t view=0;
    NSMutableArray *passes=[NSMutableArray arrayWithObjects:@"bakeAir",@"probeSunset",nil];
    for(int i=0;i<viewCount;i++)[passes addObjectsFromArray:@[@"skyView",@"probeHaze"]];
    [passes addObjectsFromArray:@[@"probe",@"bakeClouds",@"bakeWeather",@"bakeCirrus",
                                 @"probe",@"probeWeather",@"probeIce",@"bakeGround",@"probeGround",@"probeLights"]];
    for(NSString *name in passes){
        id<MTLComputePipelineState> pipeline=[gpu newComputePipelineStateWithFunction:[lib newFunctionWithName:name] error:&err];
        if(!pipeline){NSLog(@"%@",err);return 1;}
        id<MTLComputeCommandEncoder> enc=[cmd computeCommandEncoder];
        [enc setComputePipelineState:pipeline];
        [enc setTexture:table atIndex:0];
        if([name isEqual:@"probe"]){
            [enc setTexture:noise atIndex:1];
            [enc setTexture:globe atIndex:2];
            int first=noise.width==1?0:total;
            [enc setBuffer:input offset:first*sizeof(Ray) atIndex:0];
            [enc setBuffer:output offset:2*first*sizeof(simd_float4) atIndex:1];
            [enc dispatchThreads:MTLSizeMake(first?ascent:total,1,1) threadsPerThreadgroup:MTLSizeMake(32,1,1)];
        }else if([name isEqual:@"skyView"]){
            float scene[92]={0};
            scene[0]=scene[1]=scene[2]=scene[40]=scene[43]=scene[47]=scene[51]=scene[53]=1;
            scene[8]=scene[12]=views[view].height;
            scene[9]=R*1000.;
            scene[18]=views[view].quality;
            scene[24]=views[view].vertical;
            scene[23]=sqrtf(1.f-scene[24]*scene[24]);
            scene[32]=scene[33]=.5f;
            scene[34]=10000;
            [enc setBytes:scene length:sizeof(scene) atIndex:0];
            [enc setTexture:sky atIndex:1];
            [enc setTexture:noise atIndex:2];
            [enc setTexture:surface atIndex:3];
            [enc setTexture:globe atIndex:4];
            [enc setTexture:skyCloud atIndex:5];
            [enc setTexture:ice atIndex:6];
            [enc dispatchThreads:MTLSizeMake(1,1,1) threadsPerThreadgroup:MTLSizeMake(1,1,1)];
        }else if([name isEqual:@"probeHaze"]){
            [enc setTexture:sky atIndex:0];
            [enc setTexture:surface atIndex:1];
            [enc setTexture:skyCloud atIndex:2];
            [enc setBuffer:haze offset:0 atIndex:0];
            [enc setBytes:&view length:sizeof(view) atIndex:1];
            [enc dispatchThreads:MTLSizeMake(1,1,1) threadsPerThreadgroup:MTLSizeMake(1,1,1)];
            view++;
        }else if([name isEqual:@"probeSunset"]){
            [enc setTexture:noise atIndex:1];
            [enc setTexture:ice atIndex:2];
            [enc setBuffer:sunset offset:0 atIndex:0];
            [enc dispatchThreads:MTLSizeMake(sunsetAngles,sunsetViews,1) threadsPerThreadgroup:MTLSizeMake(32,1,1)];
        }else if([name isEqual:@"probeIce"]){
            [enc setTexture:noise atIndex:1];
            [enc setTexture:ice atIndex:2];
            [enc setBuffer:iceSamples offset:0 atIndex:0];
            [enc dispatchThreads:MTLSizeMake(directions,iceViews,1) threadsPerThreadgroup:MTLSizeMake(32,1,1)];
        }else if([name isEqual:@"probeLights"]){
            [enc setTexture:noise atIndex:0];
            [enc setBuffer:lamps offset:0 atIndex:0];
            [enc dispatchThreads:MTLSizeMake(lightCount,lightViews+1,1) threadsPerThreadgroup:MTLSizeMake(32,1,1)];
        }else if([name isEqual:@"probeGround"]){
            [enc setTexture:noise atIndex:0];
            [enc setBuffer:output offset:ground*sizeof(simd_float4) atIndex:0];
            [enc dispatchThreads:MTLSizeMake(azimuths,axes,1) threadsPerThreadgroup:MTLSizeMake(32,1,1)];
        }else if([name isEqual:@"probeWeather"]){
            [enc setTexture:noise atIndex:0];
            [enc setTexture:globe atIndex:1];
            [enc setTexture:ice atIndex:2];
            [enc setBuffer:output offset:2*(total+ascent)*sizeof(simd_float4) atIndex:0];
            [enc dispatchThreads:MTLSizeMake(azimuths,axes,1) threadsPerThreadgroup:MTLSizeMake(32,1,1)];
        }else if([name isEqual:@"bakeClouds"]||[name isEqual:@"bakeGround"]){
            volume.width=volume.height=volume.depth=96;
            volume.mipmapLevelCount=7;
            volume.usage=MTLTextureUsageShaderRead|MTLTextureUsageShaderWrite;
            volume.storageMode=MTLStorageModePrivate;
            noise=[gpu newTextureWithDescriptor:volume];
            [enc setTexture:noise atIndex:0];
            [enc dispatchThreads:MTLSizeMake(96,96,96) threadsPerThreadgroup:MTLSizeMake(4,4,4)];
            [enc endEncoding];
            id<MTLBlitCommandEncoder> blit=[cmd blitCommandEncoder];
            [blit generateMipmapsForTexture:noise];
            [blit endEncoding];
            continue;
        }else if([name isEqual:@"bakeWeather"]||[name isEqual:@"bakeCirrus"]){
            BOOL upper=[name isEqual:@"bakeCirrus"];
            MTLPixelFormat format=upper?MTLPixelFormatRG8Unorm:MTLPixelFormatRGBA8Unorm;
            cube=[MTLTextureDescriptor textureCubeDescriptorWithPixelFormat:format size:512 mipmapped:YES];
            cube.storageMode=MTLStorageModePrivate;
            cube.usage=MTLTextureUsageShaderRead|MTLTextureUsageShaderWrite;
            id<MTLTexture> field=[gpu newTextureWithDescriptor:cube];
            if(upper)ice=field;else globe=field;
            [enc setTexture:field atIndex:0];
            [enc dispatchThreads:MTLSizeMake(field.width,field.height,6) threadsPerThreadgroup:MTLSizeMake(8,8,1)];
            [enc endEncoding];
            id<MTLBlitCommandEncoder> blit=[cmd blitCommandEncoder];
            [blit generateMipmapsForTexture:field];
            [blit endEncoding];
            continue;
        }else{
            [enc dispatchThreads:MTLSizeMake(256,128,1) threadsPerThreadgroup:MTLSizeMake(8,8,1)];
        }
        [enc endEncoding];
    }
    [cmd commit];
    [cmd waitUntilCompleted];
    assert(cmd.status==MTLCommandBufferStatusCompleted);
    simd_float4 (*night)[lightCount]=lamps.contents;
    double seam=0.;
    for(int i=0;i<lightCount;i++){
        simd_float4 v=night[lightViews][i];
        assert(v.z==0.f);
        if(i<lightCount/4)assert(v.x==0.f&&v.y==0.f);
        if(i>lightCount*4/5)assert(v.x>.9999f&&v.y>.9999f);
        if(i>0){
            simd_float2 step=v.xy-night[lightViews][i-1].xy;
            assert(simd_all(step>=0.f)&&simd_all(step<.0002f));
        }
        seam+=v.w*v.w;
    }
    printf("Lights sunset/altitude and exclusions passed, RMS longitude seam %.7f\n",sqrt(seam/lightCount));
    assert(sqrt(seam/lightCount)<.001);
    const int metres[lightViews]={200,2000,9000,24000};
    for(int j=0;j<lightViews;j++){
        double sum=0.,pan=0.,spin=0.,peak=0.;
        int bright=0;
        for(int i=0;i<lightCount;i++){
            simd_float4 v=night[j][i];
            assert(simd_all(v>=0.f)&&simd_all(v<=1.f));
            double err=v.x-.5*(v.y+v.z),drift=v.x-v.w;
            sum+=v.x;
            peak=fmax(peak,v.x);
            bright+=v.x>.3f;
            pan+=err*err;
            spin+=drift*drift;
        }
        printf("Lights %d m: mean %.5f, peak %.5f, bright %d, RMS pan %.5f, spin %.7f\n",
               metres[j],sum/lightCount,peak,bright,sqrt(pan/lightCount),sqrt(spin/lightCount));
        assert(sum/lightCount<.07&&bright>100&&bright<lightCount/20);
        assert(sqrt(pan/lightCount)<.02&&sqrt(spin/lightCount)<.001);
    }
    // The Sun sets at about −4.1° for the middle of the ice. The upper
    // half still sees more of the disc than the lower half at that angle.
    enum { threeBelow=151, iceHorizon=206, fiveBelow=251 };
    const char *sunsetLabels[sunsetViews]={"10 km up","90 km down","16 km up","16 km down"};
    simd_float4 (*light)[sunsetAngles]=sunset.contents;
    for(int j=0;j<sunsetViews;j++){
        simd_float4 *row=light[j];
        float jump=0.f;
        for(int i=1;i<sunsetAngles;i++){
            simd_float4 v=row[i];
            assert(simd_all(v.xyz>=0.f)&&v.w>.05f&&fabsf(v.w-row[0].w)<.0001f);
            if(i>1)jump=fmaxf(jump,simd_reduce_max(simd_abs(v.xyz-row[i-1].xyz)));
        }
        printf("Ice sunset %s, red at −3°, −4.1° and −5° %.3f / %.3f / %.3f, max RGB step %.5f\n",
               sunsetLabels[j],row[threeBelow].x,row[iceHorizon].x,row[fiveBelow].x,jump);
        assert(jump<.01f&&row[0].x>.9f&&simd_reduce_max(row[sunsetAngles-1].xyz)<.02f);
        assert(row[threeBelow].x>.30f&&row[threeBelow].x>2.f*row[threeBelow].z);
        assert(row[iceHorizon].x>.025f&&row[fiveBelow].x>.003f&&row[fiveBelow].x<.02f);
    }
    assert(light[2][iceHorizon].x>light[3][iceHorizon].x+.003f);
    // Require contrast as well as stability so an empty or flat sky fails.
    const char *iceLabels[iceViews]={"1 km up","1 km low","10 km","16 km","45 km","300 km","900 km Fast"};
    const double panLimits[iceViews]={.0015,.008,.007,.003,.020,.032,.041};
    const double riseLimits[iceViews]={.0015,.0035,.0045,.008,.0015,.0007,.0005};
    for(int j=0;j<iceViews;j++){
        double mean=0.,squares=0.,pan=0.,rise=0.;
        for(int i=0;i<directions;i++){
            simd_float4 v=((simd_float4 *)iceSamples.contents)[j*directions+i];
            double a=v.x,error=a-.5*(v.y+v.z),delta=a-v.w;
            mean+=a;
            squares+=a*a;
            pan+=error*error;
            rise+=delta*delta;
        }
        mean/=directions;
        double contrast=sqrt(squares/directions-mean*mean);
        pan=sqrt(pan/directions);
        rise=sqrt(rise/directions);
        printf("Cirrus %s: mean %.5f, contrast %.5f, RMS half-texel pan %.5f, 10 m climb %.5f\n",
               iceLabels[j],mean,contrast,pan,rise);
        assert(contrast>(j==0?.04:.075));
        assert(pan<panLimits[j]&&rise<riseLimits[j]);
    }
    simd_float4 *samples=haze.contents;
    simd_float3 paint=samples[0].xyz;
    // Display-space green should remain dominant from 90 km at noon.
    printf("Orbital grass RGB %.3f %.3f %.3f\n",paint.x,paint.y,paint.z);
    assert(paint.y>paint.z+.08f&&paint.y>paint.x+.08f);
    double mass=0.;
    for(int i=0;i<512;i++){
        double t=(i+.5)*20./512., y=ridge;
        mass+=density((simd_double3){t*sqrt(1.-y*y),R+1.+y*t,0})*20./512.;
    }
    printf("Ridge column %.3f km, full column %.3f km, sky transmission %.3f / %.3f\n",
           mass,samples[3].w,samples[2].w,samples[4].w);
    assert(samples[3].w>3.*mass&&samples[2].w>.03f&&samples[4].w<.002f);
    for(int i=0;i<3;i++){
        assert(fabs(samples[3][i]-exp(-beta[i]*mass))<.005);
        assert(fabs(samples[2][i]-samples[4][i])<.001);
    }
    // This ray misses sea level but hits a 1.85 km summit after 250 km.
    // Only the nearer of the two cloud intervals can cover the summit.
    mass=0.;
    for(int i=0;i<512;i++){
        double t=(i+.5)*250./512., y=summit;
        mass+=density((simd_double3){t*sqrt(1.-y*y),R+6.5+y*t,0})*250./512.;
    }
    printf("High view ridge column %.3f km, full %.3f km, red transmission %.3f / %.3f\n",
           mass,samples[7].w,samples[7].x,samples[9].x);
    printf("High view ridge RGB %.3f %.3f %.3f\n",samples[6].x,samples[6].y,samples[6].z);
    assert(samples[6].y>samples[6].x+.04f&&samples[6].z>samples[6].x+.04f);
    assert(samples[7].w>2.*mass&&samples[9].x<.02f);
    for(int i=0;i<3;i++)assert(fabs(samples[7][i]-exp(-beta[i]*mass))<.005);
    printf("Zenith ice transmission off / below / inside / above %.3f / %.3f / %.3f / %.3f\n",
           samples[10].w,samples[12].w,samples[14].w,samples[16].w);
    assert(samples[10].w==1.f&&samples[16].w==1.f);
    assert(samples[12].w>.6f&&samples[12].w<.97f&&samples[14].w>samples[12].w&&samples[14].w<1.f);
    assert(samples[12].x>samples[10].x+.03f);
    assert(samples[19].w<.95f&&samples[18].w<samples[19].w-.05f&&samples[18].w>.05f);
    simd_float4 *result=output.contents;
    // Test the old 512 m period against nearby offsets. Then move the
    // texture origin by a whole block while keeping the sample fixed.
    for(int axis=0;axis<axes;axis++){
        simd_double4 d={0};
        for(int i=0;i<azimuths;i++)
            d+=__builtin_convertvector(result[ground+axis*azimuths+i],simd_double4)/azimuths;
        double ratio=2.*d.y/(d.x+d.z), drift=sqrt(d.w/3.);
        printf("%s %c, 512 m / controls %.3f, wrap RMS %.6f\n",axis<3?"Earth":"Moon",'X'+axis%3,ratio,drift);
        assert(d.y>.001&&ratio>.8&&drift<.001);
    }
    for(int axis=0;axis<axes;axis++){
        simd_double4 d={0};
        for(int i=0;i<azimuths;i++)
            d+=__builtin_convertvector(result[ground+9*weatherCount+axis*azimuths+i],simd_double4)/azimuths;
        double drift=sqrt(d.x/3.), ratio=sqrt(d.y/d.z);
        printf("Mars %s %c, wrap RMS %.6f, along / crosswind RMS %.3f, mean red %.3f\n",
               axis<3?"plain":"slope",'X'+axis%3,drift,ratio,d.w);
        assert(drift<.001 && d.z>.001 && (axis<3 ? ratio>1.4 : ratio<1.35));
    }
    // Measure local alignment on one patch at a time. Averaging over
    // distant sites with different grid orientations hides the artifact.
    simd_double4 mean={0}, x={0}, y={0}, u={0}, v={0};
    for(int j=0;j<8;j++){
        simd_double4 d={0};
        for(int i=0;i<weatherCount;i++)
            d+=__builtin_convertvector(result[ground+(1+j)*weatherCount+i],simd_double4)/weatherCount;
        mean+=d;
        u+=cos(2*j*M_PI/8.)*d;
        v+=sin(2*j*M_PI/8.)*d;
        x+=cos(4*j*M_PI/8.)*d;
        y+=sin(4*j*M_PI/8.)*d;
    }
    for(int k=0;k<4;k++){
        double along=hypot(u[k],v[k])/mean[k], grid=hypot(x[k],y[k])/mean[k];
        double rms=sqrt(mean[k]/24.);
        printf("Ground band %d, RGB RMS %.5f, twofold %.5f, fourfold %.5f\n",k,rms,along,grid);
        assert(rms>.008&&along<.035&&grid<.01);
    }
    // Compare the formation period to neighboring chord lengths. At
    // distance, filtering should remove fine detail but leave broad weather.
    for(int axis=0;axis<axes;axis++){
        simd_double4 d[2]={0};
        for(int i=0;i<azimuths;i++)for(int k=0;k<2;k++){
            int index=2*(total+ascent+axis*azimuths+i)+k;
            d[k]+=__builtin_convertvector(result[index],simd_double4)/azimuths;
        }
        assert(d[0].w>.001&&d[0].y>.01&&d[0].x+d[0].z>.02&&d[1].x+d[1].z>.01);
        double nearRatio=2.*d[0].y/(d[0].x+d[0].z), farRatio=2.*d[1].y/(d[1].x+d[1].z);
        double fine=d[1].w/d[0].w, broad=d[1].y/d[0].y;
        printf("%s %c, period / controls near %.3f far %.3f, far / near 0.5 km %.3f period %.3f\n",
               axis<3?"Planet":"Formation",'X'+axis%3,nearRatio,farRatio,fine,broad);
        assert(nearRatio>.85&&farRatio>.85&&fine<.25&&broad>.20);
    }
    float maxJump=0.f;
    for(int i=0;i<weatherCount;i++){
        simd_float4 jump=result[2*(total+ascent+weatherCount)+i];
        maxJump=fmaxf(maxJump,simd_reduce_max(jump));
    }
    printf("Maximum weather channel step across cube edges %.5f\n",maxJump);
    assert(maxJump<.01f);
    for(int layer=0;layer<2;layer++){
        simd_double3 changes={0};
        for(int i=0;i<weatherCount;i++){
            simd_float4 sample=result[2*(total+ascent)+(3+2*layer)*weatherCount+i];
            simd_double3 delta=__builtin_convertvector(sample.yzw-sample.x,simd_double3);
            changes+=delta*delta/weatherCount;
        }
        for(int i=0;i<3;i++)changes[i]=sqrt(changes[i]);
        printf("%s wind RMS change after wrap %.5f, one frame %.5f, five minutes %.5f\n",
               layer?"Upper":"Lower",changes.x,changes.y,changes.z);
        assert(changes.x<.001&&changes.y<.005&&changes.z>.02);
    }
    // Rust terrain::biome for the normalized directions in probeWeather.
    const float expected[]={.05616094f,.12583513f,.39958743f,.65137206f,.8f,.90875137f};
    simd_float4 *weather=result+2*(total+ascent);
    for(int belt=0;belt<2;belt++){
        simd_double4 motion={0};
        int count=0;
        for(int i=0;i<weatherCount;i++){
            double lat=fabs(2.*(i+.5)/weatherCount-1.);
            if(belt?lat<.52:lat>.34)continue;
            simd_double4 delta=__builtin_convertvector(weather[10*weatherCount+i],simd_double4);
            motion+=delta*delta;
            count++;
        }
        for(int k=0;k<4;k++)motion[k]=sqrt(motion[k]/count);
        printf("%s humidity RMS after 6 h at rest %.4f, downwind %.4f, upwind %.4f, after 1 day %.4f\n",
               belt?"Westerlies":"Trades",motion.x,motion.y,motion.z,motion.w);
        assert(motion.y>.005&&motion.y<.8*motion.x&&motion.x<motion.z&&motion.w>.05);
    }
    simd_float4 *climate=weather+4*weatherCount;
    for(int i=0;i<axes;i++)assert(fabsf(climate[i*azimuths].z-expected[i])<.0001f);
    float forest=climate[3*azimuths].w;
    assert(forest>climate[0].w+.1f&&forest>climate[5*azimuths].w+.05f);
    double sumLow=0,sumHigh=0,xx=0,yy=0,xy=0;
    for(int i=0;i<weatherCount;i++){
        double a=climate[i].x,b=climate[i].y;
        sumLow+=a;sumHigh+=b;xx+=a*a;yy+=b*b;xy+=a*b;
    }
    double variance=yy-sumHigh*sumHigh/weatherCount;
    double corr=(xy-sumLow*sumHigh/weatherCount)/sqrt((xx-sumLow*sumLow/weatherCount)*variance);
    printf("Low and high weather correlation %.3f, ice deviation %.3f\n",corr,sqrt(variance/weatherCount));
    assert(fabs(corr)<.25&&variance/weatherCount>.005);
    simd_float4 *fronts=weather+6*weatherCount;
    double moisture[2]={0}, iceField[2]={0}, scatter[2]={0};
    int areas[2]={0}, bends[2]={0};
    for(int i=0;i<weatherCount;i++){
        float distance=fronts[i].x, turn=fronts[i].y;
        if(distance<.06f||distance>.23f){
            int band=distance<.06f;
            areas[band]++;
            moisture[band]+=climate[i].x;
            iceField[band]+=climate[i].y;
        }
        if(turn<.03f||turn>.26f){
            int bent=turn>.26f;
            bends[bent]++;
            scatter[bent]+=fronts[i].z;
        }
    }
    for(int j=0;j<2;j++){
        assert(areas[j]>100&&bends[j]>100);
        moisture[j]/=areas[j];
        iceField[j]/=areas[j];
        scatter[j]/=bends[j];
    }
    printf("Away / near fronts: humidity %.3f / %.3f, ice %.3f / %.3f. Local displacement difference ratio %.3f\n",
           moisture[0],moisture[1],iceField[0],iceField[1],scatter[1]/scatter[0]);
    // Both layers favour fronts without stamping their spiral shape onto
    // the local wind. Reusing the curled coordinates here gave a 3.29 ratio.
    assert(moisture[1]>moisture[0]+.08&&iceField[1]>iceField[0]+.04);
    assert(scatter[1]>.5*scatter[0]&&scatter[1]<1.7*scatter[0]);
    simd_float4 *columns=weather+7*weatherCount;
    double meanClose=0.,meanFar=0.,lowBase=0.;
    int lowCount=0;
    for(int i=0;i<weatherCount;i++){
        simd_float4 v=columns[i];
        meanClose+=v.x/weatherCount;
        meanFar+=v.y/weatherCount;
        assert(v.z>=.94f&&v.z<=2.71f);
        if(v.w<-.2f){lowBase+=v.z;lowCount++;}
        if(v.w>.5f)assert(v.z>2.48f);
    }
    assert(lowCount>weatherCount/4);
    lowBase/=lowCount;
    printf("Cumulus mean vertical opacity near %.4f, distant %.4f, mean ocean base %.3f km\n",
           meanClose,meanFar,lowBase);
    assert(lowBase>1.&&lowBase<1.65);
    assert(meanClose>.12&&meanClose<.32&&fabs(meanClose-meanFar)<.035);
    // Two boundary crossings per dense span and 0.25 km per interval.
    // Check both width and coverage so a blanket cannot pass as a puff.
    simd_float4 *spans=weather+8*weatherCount;
    simd_double4 counts={0};
    for(int i=0;i<weatherCount;i++)counts+=__builtin_convertvector(spans[i],simd_double4);
    assert(counts.z>0.&&counts.w>0.);
    simd_double2 widths=.5*counts.xy/counts.zw;
    printf("Puff span at 30%% / 70%% of local depth %.3f / %.3f km, occupied fractions %.3f / %.3f\n",
           widths.x,widths.y,counts.x/(32*weatherCount),counts.y/(32*weatherCount));
    assert(widths.x>5.&&widths.y>3.5&&widths.y<widths.x);
    assert(counts.x>32*weatherCount*.15&&counts.x<32*weatherCount*.35);
    // Compare direct light only on thick columns. Divide out opacity so
    // holes in a white sheet cannot supply the contrast of a shaded bank.
    double meanDirect=0.,squared=0.,turn=0.;
    int thick=0;
    for(int i=0;i<weatherCount;i++){
        simd_float4 s=weather[11*weatherCount+i];
        assert(s.z==s.w&&s.z>=0.f&&s.z<=1.f);
        if(s.z>.15f)continue;
        double a=s.x/(1.-s.z), b=s.y/(1.-s.z);
        meanDirect+=a;
        squared+=a*a;
        turn+=(a-b)*(a-b);
        thick++;
    }
    assert(thick>weatherCount/12);
    meanDirect/=thick;
    double contrast=sqrt(squared/thick-meanDirect*meanDirect), reversal=sqrt(turn/thick);
    printf("Balanced nadir, %d thick columns, mean direct %.4f, deviation %.4f, sun reversal RMS %.4f\n",
           thick,meanDirect,contrast,reversal);
    assert(contrast>.08&&reversal>.04);
    // Bound shimmer at grazing incidence, retaining contrast so a
    // uniform or missing low deck cannot satisfy the pan check.
    double meanT=0.,meanT2=0.,pan=0.;
    for(int i=0;i<weatherCount;i++){
        simd_float4 s=weather[12*weatherCount+i];
        for(int j=0;j<3;j++)assert(s[j]>=0.f&&s[j]<=1.f);
        meanT+=s.y/weatherCount;
        meanT2+=s.y*s.y/weatherCount;
        double error=s.y-.5*(s.x+s.z);
        pan+=error*error/weatherCount;
    }
    double slantContrast=sqrt(meanT2-meanT*meanT);
    printf("Balanced slant, mean transmission %.4f, deviation %.4f, half-texel pan RMS %.4f\n",
           meanT,slantContrast,sqrt(pan));
    assert(slantContrast>.30&&sqrt(pan)<.10);
    simd_double2 shadow={0};
    for(int i=0;i<weatherCount;i++){
        simd_float4 s=weather[9*weatherCount+i];
        assert(s.w==1.f);
        simd_double2 diff=__builtin_convertvector(s.xz-s.y,simd_double2);
        shadow+=diff*diff/weatherCount;
    }
    shadow=(simd_double2){sqrt(shadow.x),sqrt(shadow.y)};
    printf("Ridge shadow RMS difference along sunlight %.5f, vertically %.5f, foreground transmission %.3f\n",
           shadow.x,shadow.y,samples[21].w);
    assert(shadow.x<.005&&shadow.y>.02&&samples[21].w==1.f);
    float below=result[2*count+1].w, limb=result[2*count+3].w, above=result[2*count+5].w;
    printf("Cloud transmission below / at / above the horizon %.3f / %.3f / %.3f\n",below,limb,above);
    assert(below==1.f&&fabsf(limb-.5f)<.03f&&above<.02f);
    // Short-path transmittance is nearly 1 even with large relative errors
    // in column mass. The terrain shader uses that mass directly for haze.
    double worstMass=0.;
    for(int i=total-low;i<total;i++){
        double mass=result[2*i].w;
        assert(isfinite(mass));
        worstMass=fmax(worstMass,fabs(mass/reference(rays[i],64).w-1.));
    }
    printf("%d rays at 0.55 m, max relative column error %.5f%%\n",low,100.*worstMass);
    // Each quality has a different spatial filter. Check both the absolute
    // deviation and the change between adjacent heights against High's field.
    const char *labels[]={"Off","Fast","Balanced","High"};
    for(int level=1;level<=3;level++){
        double spatial=0.,temporal=0.,previous=0.;
        int partial=0;
        for(int j=0;j<ascent;j++){
            int i=2*(total+j);
            assert(result[i].x==1.f);
            double expected=result[i].w;
            double actual=level==3?result[i+1].w:result[i][level];
            double error=actual-expected;
            assert(expected>=0.&&expected<=1.&&actual>=0.&&actual<=1.);
            if(actual>.01&&actual<.99)partial++;
            spatial+=error*error;
            if(j%frames)temporal+=(error-previous)*(error-previous);
            previous=error;
        }
        spatial=sqrt(spatial/ascent);
        temporal=sqrt(temporal/(ascent-tracks));
        printf("%s, %d ascent rays (%d partial), RMS transmission error %.5f, RMS change error %.5f\n",
               labels[level],ascent,partial,spatial,temporal);
        assert(partial>ascent/20);
        assert(spatial<(level==1?.16:.02));
        assert(temporal<(level==3?.01:.015));
    }
    double errors[count],refinement[count],worstT=0.;
    for(int i=0;i<count;i++){
        simd_double4 pixel=__builtin_convertvector(result[2*i],simd_double4);
        simd_float4 cloud=result[2*i+1];
        for(int k=0;k<4;k++)assert(isfinite(cloud[k]));
        assert(cloud.w>=0.f&&cloud.w<=1.f);
        // Downward views below the base terminate at ground. Looking away
        // above the layer, or missing its outer sphere, must be clear too.
        Ray r=rays[i];
        float side=simd_length(simd_cross(r.eye,r.ray));
        if((r.eye.y<(R+.95)&&r.ray.y<0&&side<R)||
           (r.eye.y>(R+4.5)&&(r.ray.y>0||side>(R+4.5))))
            assert(cloud.w==1.f);
        else if((r.eye.y<(R+.95)&&r.ray.y>0)||(r.eye.y>(R+4.5)&&r.ray.y<0&&side<(R+.95)))
            assert(cloud.w<.02f);
        simd_double4 expected=reference(rays[i],512);
        for(int k=0;k<4;k++)assert(isfinite(pixel[k])&&pixel[k]>=0.);
        for(int k=0;k<3;k++)
            worstT=fmax(worstT,fabs(exp(-beta[k]*pixel.w)-exp(-beta[k]*expected.w)));
        double y=luminance(expected);
        errors[i]=fabs(log2(luminance(pixel)/y));
        refinement[i]=fabs(log2(luminance(reference(rays[i],256))/y));
    }
    qsort(errors,count,sizeof(double),compare);
    qsort(refinement,count,sizeof(double),compare);
    int p95=(int)ceil(.95*count)-1;
    printf("%d rays, p95 luminance error %.4f stops (refinement %.4f), max transmission error %.4f\n",
           count,errors[p95],refinement[p95],worstT);
    return errors[p95]>.25 || refinement[p95]>.02 || worstT>.02 || worstMass>.005;
}}
