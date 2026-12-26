#include <metal_stdlib>
using namespace metal;

// All optical lengths in km. Match Earth's density profile in flight.rs, relative
// to sea level. The RGB cross sections approximate a wavelength^-4 spectrum.
constant float valeRadius = 6371.0084f;
constant float airHeight = 70.f;
constant float airScaleHeight = 5.5f;
constant float3 rayleigh = float3(.010f,.022f,.049f);

inline float airDensity(float h){
    float x=h/airHeight;
    float taper=saturate(1.f-x*x);
    return exp(-h/airScaleHeight)*taper*taper;
}

// Optical length to space. Parameterize the sun above the *local horizon*
// so filtering never mixes lit rays with rays blocked by the planet. Give
// the dense lower atmosphere more rows. The profile never changes with view.
kernel void bakeAir(texture2d<float,access::write> table [[texture(0)]],
                    uint2 gid [[thread_position_in_grid]]){
    float2 uv=float2(gid)/float2(table.get_width()-1,table.get_height()-1);
    float h=airHeight*uv.y*uv.y;
    float r=valeRadius+h;
    float along=mix(-sqrt(h*(2.f*valeRadius+h)),r,uv.x);
    float top=valeRadius+airHeight;
    float step=(sqrt(along*along+(top-r)*(top+r))-along)/96.f;
    float mass=0.f;
    for(int i=0;i<96;++i){
        float t=(float(i)+.5f)*step;
        mass+=airDensity(sqrt(r*r+t*(2.f*along+t))-valeRadius);
    }
    table.write(float4(mass*step),gid);
}

// Rayleigh transmission for a visible solar ray. Keep occultation
// separate so the air march and the ice can filter different footprints.
inline float3 solarTransmission(float h,float along,float horizon,texture2d<float> table){
    float2 uv=float2(max(0.f,along-horizon)/(valeRadius+h-horizon),sqrt(h/airHeight));
    float2 size=float2(table.get_width(),table.get_height());
    constexpr sampler linearClamp(coord::normalized,filter::linear,address::clamp_to_edge);
    float mass=table.sample(linearClamp,(uv*(size-1.f)+.5f)/size,level(0.f)).r;
    return exp(-rayleigh*mass);
}

inline float3 sunlight(float h,float along,texture2d<float> table,float shadowWidth=0.f){
    float horizon=-sqrt(h*(2.f*valeRadius+h));
    // Fraction of this step outside the planet's shadow cylinder. A hard
    // midpoint test leaves visible stripes at sunset on long grazing rays.
    float lit=along>=0.f?1.f:saturate(.5f+(horizon*horizon-along*along)/max(.0001f,shadowWidth));
    if(lit<=0.f)return float3(0);
    return lit*solarTransmission(h,along,horizon,table);
}

// The footprint is the distance across a sky texel at the tangent point.
// Transition before the bright part of the atmosphere becomes subtexel.
inline float limbFilter(float along,float radius,float depth,float footprint){
    return smoothstep(.09f*depth,.32f*depth,footprint)*smoothstep(.07f*radius,.16f*radius,along);
}

// Work about the point of closest approach. Even from the Moon, the sampled
// positions stay within one atmosphere radius of Earth's centre.
struct AirPath {
    float3 closest;
    float start, end, skyFraction, groundEnd;
};
inline AirPath airPath(float3 eye,float3 ray,float pixel,float eyeHeight,
                       float radius=valeRadius,float depth=airHeight){
    float3 closest=cross(ray,cross(eye,ray));
    float side2=dot(closest,closest);
    float origin=dot(ray,eye);
    float top=radius+depth;
    float extent=sqrt(max(0.f,top*top-side2));
    // Close to the surface, subtracting two squared planetary radii
    // makes the ground distance jitter with azimuth. Use the precise
    // camera clearance from the CPU. Keep the impact vector at long range.
    float delta=eyeHeight>0.f&&eyeHeight<depth
        ? eyeHeight*(2.f*radius+eyeHeight)-origin*origin
        : side2-radius*radius;
    // Only rays looking toward the planet can straddle its limb. Linearize
    // the squared impact distance over the sky texel's angular footprint.
    float width=-3.f*radius*origin*pixel;
    float sky=origin<0.f&&delta<0.f ? 0.f : 1.f;
    if(abs(delta)<width)sky=smoothstep(-width,width,delta);
    float groundEnd=-sqrt(max(0.f,-delta));
    // Extend tangent radiance and extinction into the outer filter taps.
    // The fragment shader resolves coverage from the true pixel ray.
    // Keep the ground chord and near-camera integrals intact.
    float footprint=min(-origin*pixel,.1f*radius);
    if(depth>0.f && footprint>.09f*depth && side2>radius*radius){
        float side=sqrt(side2);
        float h=side-radius;
        float thin=limbFilter(-origin,radius,depth,footprint);
        // Bring in the coverage mask before fully extending the tangent.
        float pad=2.f*footprint*thin*thin;
        if(h<depth+pad && pad>0.f){
            float impact=side-min(h,pad);
            closest*=impact/side;
            extent=sqrt(max(0.f,(top-impact)*(top+impact)));
        }
    }
    return {closest,max(origin,-extent),sky==0.f?groundEnd:extent,sky,groundEnd};
}

// Return in-scattered radiance per unit solar irradiance and column density.
// The exact extinction over each constant-density step also weights its
// contribution. Cluster samples toward the denser end on steep paths.
inline float4 integrateAir(AirPath path,float3 ray,float3 sun,texture2d<float> table,int steps){
    float span=path.end-path.start;
    if(span<=0.f)return float4(0);
    float3 transmission=1.f, light=0.f;
    float mass=0.f;
    float bias=clamp((path.start+path.end)/span,-1.f,1.f);
    float mu=dot(ray,sun);
    float t=path.start;
    for(int i=1;i<=steps;++i){
        float x=float(i)/float(steps);
        float next=path.start+span*(x+bias*x*(x-1.f));
        float3 p=path.closest+(.5f*(t+next))*ray;
        float h=max(0.f,length(p)-valeRadius);
        mass+=airDensity(h)*(next-t);
        float3 remaining=exp(-rayleigh*mass);
        float along=dot(p,sun);
        float width=abs(t+next-2.f*along*mu)*(next-t);
        light+=(transmission-remaining)*sunlight(h,along,table,width);
        transmission=remaining;
        t=next;
    }
    return float4(light*(3.f/(16.f*M_PI_F))*(1.f+mu*mu),mass);
}

inline float4 clearAir(AirPath path,float3 ray,float3 sun,texture2d<float> table){
    // One sky texel can straddle the horizon. Filter the two optical
    // columns separately there, leaving the full-resolution disc intact.
    if(path.skyFraction>0.f&&path.skyFraction<1.f){
        AirPath ground=path;
        ground.end=path.groundEnd;
        return mix(integrateAir(ground,ray,sun,table,20),integrateAir(path,ray,sun,table,20),
                   path.skyFraction);
    }
    return integrateAir(path,ray,sun,table,path.end-path.start<1.f?2:20);
}
