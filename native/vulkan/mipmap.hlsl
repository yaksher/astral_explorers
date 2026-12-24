// SDL 3.2's Vulkan automatic mip generator uses incorrect Z extents for
// 3D images. Downsample into a one-level temporary and explicitly copy to
// the matching mip of the sampled image instead.
SamplerState linearClamp;
[[vk::binding(0,2)]] cbuffer Size { uint4 dimensions; };
#ifdef ARRAY_VOLUMES
#include "volume.hlsl"
[[vk::binding(0,0)]] Texture2DArray<float4> previous;
[[vk::binding(0,1)]] RWTexture2D<float4> nextLevel;
[numthreads(4,4,1)]
void main(uint3 id : SV_DispatchThreadID) {
    if(any(id.xy>=dimensions.xy)) return;
    float3 uv=(float3(id.xy,dimensions.w)+0.5f)/float3(dimensions.xyz);
    nextLevel[id.xy]=volumeLevel(previous,linearClamp,uv,0);
}
#else
[[vk::binding(0,0)]] Texture3D<float4> previous;
[[vk::binding(0,1)]] RWTexture3D<float4> nextLevel;
[numthreads(4,4,4)]
void main(uint3 id : SV_DispatchThreadID) {
    if(any(id>=dimensions.xyz)) return;
    nextLevel[id]=previous.SampleLevel(linearClamp,(float3(id)+0.5f)/float3(dimensions.xyz),0.f);
}
#endif
