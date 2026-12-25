// Static chart background orientation oracle, zero simulation state.
kernel void chartBasisProbe(texture2d<float,access::write> result [[texture(0)]],uint2 gid [[thread_position_in_grid]]){
    float s[92];for(uint i=0;i<92;i++)s[i]=0.f;
    s[1]=900.f;
    // Identity and three nontrivial proper right/up/forward bases. The
    // last has independent signed, non-axis-aligned components.
    if(gid.y/2==0){s[19]=1.f;s[23]=1.f;s[27]=1.f;}
    else if(gid.y/2==1){s[20]=1.f;s[24]=1.f;s[25]=1.f;}
    else if(gid.y/2==2){s[19]=-.6f;s[20]=.8f;s[22]=-.8f;s[23]=-.6f;s[27]=1.f;}
    else {s[19]=.6f;s[20]=.8f;s[22]=-.64f;s[23]=.48f;s[24]=.6f;s[25]=.48f;s[26]=-.36f;s[27]=.8f;}
    float x=(float(gid.x)+.5f)/256.f*1200.f-600.f;
    float y=fract(float(gid.x)*.6180339f)*800.f-400.f;
    float3 view=float3(x,y,1100.f);
    float3 ray=normalize(float3(view.xy,min(view.z,.9f*s[1])));
    float3 actual=chartBasis(s)*normalize(float3(view.xy,min(view.z,.9f*s[1])));
    // Independent literal column combination, not another matrix operator.
    float3 reference=ray.x*float3(s[19],s[20],s[21])+ray.y*float3(s[22],s[23],s[24])+ray.z*float3(s[25],s[26],s[27]);
    result.write(float4(gid.y%2==0?actual:reference,1.f),gid);
}
