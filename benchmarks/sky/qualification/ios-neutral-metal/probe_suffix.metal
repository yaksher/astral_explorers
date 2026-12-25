// Test-only disposable neutral graphics resources. Not part of game shaders.
kernel void ae_probeFillVolume(texture3d<float, access::write> out [[texture(0)]],
                               uint3 gid [[thread_position_in_grid]]) {
    out.write(float4(0.f,1.f,0.f,1.f),gid);
}
kernel void ae_probeFillSheet(texture2d<float, access::write> out [[texture(0)]],
                              uint2 gid [[thread_position_in_grid]]) {
    out.write(float4(1.f,0.f,1.f,1.f),gid);
}
kernel void ae_probeSamples(texture2d<float> air [[texture(0)]],
                            texture3d<float> cloud [[texture(1)]],
                            texturecube<float> weather [[texture(2)]],
                            texturecube<float> ice [[texture(3)]],
                            texture3d<float> ground [[texture(4)]],
                            texture2d<float> sheet [[texture(5)]],
                            texture2d_array<float> pages [[texture(6)]],
                            device float4 *result [[buffer(0)]]) {
    constexpr sampler linear(coord::normalized,filter::linear,mip_filter::linear,address::clamp_to_edge);
    result[0]=air.sample(linear,float2(.5f),level(0.f));
    result[1]=cloud.sample(linear,float3(.37f,.51f,.69f),level(3.f));
    result[2]=weather.sample(linear,normalize(float3(1.f,2.f,3.f)),level(2.f));
    result[3]=ice.sample(linear,normalize(float3(-3.f,2.f,-1.f)),level(2.f));
    result[4]=ground.sample(linear,float3(.5f),level(6.f));
    result[5]=sheet.sample(linear,float2(.5f),level(3.f));
    result[6]=pages.sample(linear,float2(.5f),0,level(9.f));
    result[7]=pages.sample(linear,float2(.5f),1,level(9.f));
}
// Asymmetric marker and reversed-depth test. Triangles cover the entire
// tiny offscreen render target; fragment test is constant within each mark.
vertex float4 ae_probeVertex(uint i [[vertex_id]],
                             constant float &z [[buffer(0)]]) {
    const float2 corners[3]={float2(-1.f,-1.f),float2(3.f,-1.f),float2(-1.f,3.f)};
    return float4(corners[i],z,1.f);
}
fragment float4 ae_probeFragment(float4 p [[position]],
                                 constant uint &mode [[buffer(0)]]) {
    if(mode==0) return float4(0.f,1.f,0.f,1.f);
    if(p.x>=19.f || p.y>=11.f) discard_fragment();
    return mode==1 ? float4(1.f,0.f,0.f,1.f) : float4(0.f,0.f,1.f,1.f);
}
