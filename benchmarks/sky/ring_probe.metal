// Test-only neutral scenery kernel. Uses the actual translated production
// ring/exposure functions, no game state, simulation or camera motion.
kernel void sceneryProbe(texture2d<float,access::write> result [[texture(0)]],
                         uint2 gid [[thread_position_in_grid]]){
    float s[92];
    for(uint j=0;j<92;j++)s[j]=0.f;
    s[2]=2.f; // map: chart axes already world-aligned
    s[18]=900.f;
    s[87]=-float(WorldSaturn); // zero art pole tilt in this controlled scene
    s[90]=4.f;
    s[91]=1.f;
    float3 sun=normalize(float3(1.f,0.f,.1f));
    s[39]=sun.x;s[40]=sun.y;s[41]=sun.z;
    const float3 bg=float3(.07f,.11f,.17f);
    float x=(float(gid.x)+.5f)/256.f*5.2f-2.6f;
    float3 ray=normalize(float3(x,0,4));
    float4 value;
    if(gid.y==0){
        // Opposite sides of the same resolved ring: lit and planet-shadowed.
        value=float4(rings(bg,ray,100.f,s),1.f);
    }else if(gid.y==1){
        // Opaque foreground must prevent the same ring from leaking through.
        value=float4(rings(bg,ray,2.f,s),1.f);
    }else if(gid.y==2){
        // Reversing the artistic sunlight reverses the dark region.
        s[39]=-sun.x;s[41]=-sun.z;
        value=float4(rings(bg,ray,100.f,s),1.f);
    }else if(gid.y==3){
        // A sampled visual sphere, dayside points whose sunward rays may
        // cross the ring plane. Positions are in normalized scenery radii.
        float z=-(float(gid.x)+.5f)/256.f;
        float3 p=float3(sqrt(max(0.f,1.f-z*z)),0.f,z);
        float3 delta=p+float3(0,0,4);
        sun=normalize(float3(.916515139f,0,.4f));
        s[39]=sun.x;s[41]=sun.z;
        float shadow=ringShadow(normalize(delta),length(delta),.005f,s);
        // Cross the terminator under the opaque B ring. Keep the ray in
        // the same band so its edge cannot mask a discontinuous cutoff.
        float day=.4f*(float(gid.x)+.5f)/256.f-.2f;
        sun=float3(sqrt(.96f),0.f,.2f);
        s[39]=sun.x;s[41]=sun.z;
        float3 tangent=float3(.3f*sun.z,sqrt(.91f),-.3f*sun.x);
        delta=day*sun+sqrt(1.f-day*day)*tangent+float3(0,0,4);
        float sunset=ringShadow(normalize(delta),length(delta),.0005f,s);
        value=float4(shadow,sunset,day,1.f);
    }else if(gid.y==4){
        // Distinct narrow and broad dust bands; independent linear opacity
        // and color checks before later tonemapping/compositing.
        float r=1.f+(float(gid.x)+.5f)/256.f*1.65f;
        value=ringDust(WorldSaturn,float3(r,0,0),.012f);
    }else if(gid.y==5){
        float mass=(float(gid.x)+.5f)/256.f*160.f;
        float c=(float(gid.x)+.5f)/256.f*2.f;
        value=float4(surfaceExposure(mass),rollOff(float3(c,c*.5f,c*.25f)));
    }else if(gid.y==6){
        s[87]=0.f;
        value=float4(rings(bg,ray,100.f,s),1.f);
    }else{
        // Edge-on ray: no finite intersection (parallel to the ring plane).
        value=float4(rings(bg,float3(1,0,0),100.f,s),1.f);
    }
    result.write(value,gid);
}
