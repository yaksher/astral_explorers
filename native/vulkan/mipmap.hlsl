// SDL 3.2's Vulkan automatic mip generator uses incorrect Z extents for
// 3D images. Downsample into a one-level temporary and explicitly copy to
// the matching mip of the sampled image instead.
[[vk::binding(0,0)]] Texture3D<float4> previous;
SamplerState linearClamp;
[[vk::binding(0,1)]] RWTexture3D<float4> nextLevel;
[[vk::binding(0,2)]] cbuffer Size { uint4 dimensions; };
[numthreads(4,4,4)]
void main(uint3 id : SV_DispatchThreadID) {
    if(any(id>=dimensions.xyz)) return;
    nextLevel[id]=previous.SampleLevel(linearClamp,(float3(id)+0.5f)/float3(dimensions.xyz),0.f);
}
