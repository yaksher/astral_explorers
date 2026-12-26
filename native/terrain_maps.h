#pragma once
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <string.h>

// Immutable assets passed once at startup. Mirror src/platform/terrain_maps.rs.
typedef struct {
    const uint8_t *pixels;
    uint32_t body,width,channels,bytes;
} TerrainImage;
typedef struct { uint32_t width,channels; } SlopeLayout;
typedef SlopeLayout (*TerrainSlopes)(uint32_t body,uint8_t *pixels,size_t bytes);
typedef struct {
    const char *shader;
    const TerrainImage *images;
    size_t count;
    TerrainSlopes slopes;
} RenderAssets;
_Static_assert(sizeof(TerrainImage)==sizeof(void*)+16 && offsetof(TerrainImage,body)==sizeof(void*),
               "TerrainImage layout mismatch");
_Static_assert(sizeof(RenderAssets)==4*sizeof(size_t),"RenderAssets layout mismatch");

// The high eight bits of a nonnegative terrain key are the body ID.
// Keep palette sharing independent of image selection.
enum { TerrainSlots=256, TerrainResident=2 };

// Each 9 x 9 patch belongs to one world. Inspect its first GroundVertex
// without requiring the KFR buffer to be aligned. The material bound for
// the camera alone cannot tell us whether other worlds share this draw.
enum TerrainFamily { TerrainMixed, TerrainHome, TerrainLunar, TerrainOther, TerrainFamilyCount };
static inline enum TerrainFamily terrain_family(const void *vertices,size_t patches){
    const uint8_t *data=vertices;
    enum TerrainFamily family=TerrainMixed;
    for(size_t i=0;i<patches;i++){
        int16_t biome;
        memcpy(&biome,data+i*81*32+28,sizeof(biome));
        enum TerrainFamily next;
        if(biome>=0)next=TerrainHome;
        else if(biome==-129)next=TerrainLunar;
        else if(((-biome)&127)>=2)next=TerrainOther;
        else return TerrainMixed;
        if(i && next!=family)return TerrainMixed;
        family=next;
    }
    return family;
}

// Specialize a copy for the terrain vertex stage. Compute the lens once
// per draw so shader compilers cannot rearrange reciprocals on opposite
// sides of a subpixel ridge. The fragment stage still needs the original
// water or ring parameters in the last four slots of the frame packet.
static inline void terrain_vertex_scene(float out[92],const float scene[92]){
    const float *lens=scene+(scene[2]==2.f?16:32);
    memcpy(out,scene,88*sizeof(float));
    out[88]=(2.f*lens[0]-scene[0])/scene[0];
    out[89]=(scene[1]-2.f*lens[1])/scene[1];
    out[90]=2.f*lens[2]/scene[0];
    out[91]=2.f*lens[2]/scene[1];
}

static inline unsigned terrain_slot(const float *scene){
    float key=scene[scene[2]==2.f?46:10];
    return key>=0.f && key<32768.f ? ((unsigned)key>>7) : 0;
}

static inline unsigned terrain_mips(unsigned w){
    unsigned n=0;
    for(;w>=8;w>>=1)n++;
    return n;
}
static inline unsigned terrain_slope_bytes(SlopeLayout layout){
    unsigned w=layout.width,c=layout.channels;
    return w>=8 && w<=8192 && !(w&(w-1)) && (c==2||c==4) ? 2*(w*w-16)/3*c : 0;
}
static inline unsigned terrain_levels(const TerrainImage *image){
    unsigned w=image->width,c=image->channels;
    if(!image->pixels || image->body>=TerrainSlots || w<8 || w>8192 || (w&(w-1)) ||
       (c!=1 && c!=2 && c!=4) || image->bytes!=2*(w*w-16)/3*c)return 0;
    return terrain_mips(w);
}

// Borrow the immutable image table for the lifetime of kl_run_with_assets.
// Each resident slot owns both textures for one globe. A zero tag is empty.
typedef struct {
    const TerrainImage *images[TerrainSlots];
    TerrainSlopes write;
    unsigned tag[TerrainResident],current;
} TerrainCache;
static inline bool terrain_index(TerrainCache *cache,const RenderAssets *assets){
    TerrainCache next={0};
    if(assets){
        if(assets->count>TerrainSlots || (assets->count && !assets->images))return false;
        next.write=assets->slopes;
        for(size_t i=0;i<assets->count;i++){
            const TerrainImage *image=&assets->images[i];
            if(!terrain_levels(image) || next.images[image->body])return false;
            next.images[image->body]=image;
        }
    }
    *cache=next;
    return true;
}
// Keep the flight primary and a chart target hot. On a miss replace the
// older pair, changing neither the tag nor recency until both uploads succeed.
static inline unsigned terrain_candidate(const TerrainCache *cache,unsigned body){
    unsigned slot=cache->current;
    return cache->tag[slot]==body+1 ? slot : slot^1;
}
