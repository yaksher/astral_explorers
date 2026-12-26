#pragma once
#include <stddef.h>
#include <stdint.h>

// Immutable assets passed once at startup. Mirror src/platform/terrain_maps.rs.
typedef struct {
    const uint8_t *pixels;
    uint32_t body,width,channels,bytes;
} TerrainImage;
typedef struct {
    const char *shader;
    const TerrainImage *images;
    size_t count;
} RenderAssets;
_Static_assert(sizeof(TerrainImage)==sizeof(void*)+16 && offsetof(TerrainImage,body)==sizeof(void*),
               "TerrainImage layout mismatch");
_Static_assert(sizeof(RenderAssets)==3*sizeof(size_t),"RenderAssets layout mismatch");

// The high eight bits of a nonnegative terrain key are the body ID.
// Keep palette sharing independent of image selection.
enum { TerrainSlots=256 };
static inline unsigned terrain_slot(const float *scene){
    float key=scene[scene[2]==2.f?46:10];
    return key>=0.f && key<32768.f ? ((unsigned)key>>7) : 0;
}

static inline unsigned terrain_levels(const TerrainImage *image){
    unsigned w=image->width,c=image->channels;
    if(!image->pixels || image->body>=TerrainSlots || w<8 || w>8192 || (w&(w-1)) ||
       (c!=1 && c!=4) || image->bytes!=2*(w*w-16)/3*c)return 0;
    unsigned n=0;
    for(;w>=8;w>>=1)n++;
    return n;
}
