// SDL's Vulkan backend requests 2D views of every 3D image, but does not
// enable that portability feature on MoltenVK. Use one array layer per
// Z slice. The sampler filters X and Y. Interpolate Z at each mip before
// blending levels, since the number of active slices halves at each mip.
float4 volumeLevel(Texture2DArray<float4> tex, SamplerState filterXY,
                   float3 uv, uint level) {
    uint width, height, layers, levels;
    tex.GetDimensions(level, width, height, layers, levels);
    float z = frac(uv.z) * width - 0.5f;
    uint lo = uint(floor(z) + width) % width;
    uint hi = (lo + 1) % width;
    return lerp(tex.SampleLevel(filterXY, float3(uv.xy, lo), level),
                tex.SampleLevel(filterXY, float3(uv.xy, hi), level), frac(z));
}

float4 sampleVolume(Texture2DArray<float4> tex, SamplerState filterXY,
                    float3 uv, float lod) {
    lod = clamp(lod, 0.f, 6.f);
    uint lower = uint(lod);
    return lerp(volumeLevel(tex, filterXY, uv, lower),
                volumeLevel(tex, filterXY, uv, min(lower + 1u, 6u)), frac(lod));
}

// grainLayer fades out before level 3.4, so the next mip always exists.
// Magnified grain needs just two adjacent slices of the base level.
float4 sampleGround(Texture2DArray<float4> tex, SamplerState filterXY,
                    float3 uv, float lod) {
    lod = max(0.f, lod);
    uint lower = uint(lod);
    float4 lo = volumeLevel(tex, filterXY, uv, lower);
    if (lod == 0.f) return lo;
    return lerp(lo, volumeLevel(tex, filterXY, uv, lower + 1u), frac(lod));
}

float4 sampleVolume(Texture2DArray<float4> tex, SamplerState filterXY, float3 uv) {
    uint width, height, layers;
    tex.GetDimensions(width, height, layers);
    float footprint = max(length(ddx(uv)), length(ddy(uv))) * width;
    return sampleVolume(tex, filterXY, uv, log2(max(footprint, 1.f)));
}
