// Cache identity for the three visual skyView fields (not terrain shading).
#ifndef ASTRAL_SKY_CACHE_H
#define ASTRAL_SKY_CACHE_H
#include <stdbool.h>
#include <stdint.h>
#include <string.h>
#include <math.h>

static inline bool sky_scene_equal(const float a[92],const float b[92]){
    // The exact key and every other invalidation rule are unchanged.
    if(!memcmp(a,b,92*sizeof(float)))return true;
#ifdef ASTRAL_EXPLORERS_DEV_SHADERS
    // A replacement shader is free to read any scene word.
    return false;
#else
    // Only chart views, with a known integral packed atmosphere key and cloud
    // preset, qualify. See chartView/airStyle/cloudQuality in sky.metal.
    if(b[2]!=2.f || !(b[42]>=0.f && b[42]<=32767.f) ||
       !(b[30]>=0.f && b[30]<=3.f))return false;
    uint32_t key=(uint32_t)b[42],quality=(uint32_t)b[30];
    if((float)key!=b[42] || (float)quality!=b[30])return false;
    uint32_t style=key&127u;
    // Other worlds return before cloudWind. Earth with CloudsOff returns
    // fixed transmission from marchClouds and skips both cirrus paths.
    // Active Earth presets, unknown styles and other scenes stay exact.
    if(style>19u || (style==0u && quality!=0u))return false;
    if(!(a[7]>=0.f && a[7]<=1.f && b[7]>=0.f && b[7]<=1.f))return false;
    if(memcmp(a,b,7*sizeof(float)) ||
       memcmp(a+8,b+8,84*sizeof(float)))return false;
    // A malformed packet never gains new cache equivalences.
    for(unsigned i=0;i<92;i++)if(!isfinite(b[i]))return false;
    return true;
#endif
}
#endif
