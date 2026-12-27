// SDL3 desktop adapter. The Rust presentation packet is identical to
// Metal. SDL_GPU is pinned to Vulkan and only SPIR-V is provided.
#define SDL_MAIN_HANDLED
#include <SDL3/SDL.h>
#include <SDL3/SDL_main.h>
#include <ft2build.h>
#include FT_FREETYPE_H
#include <png.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <math.h>
#include <limits.h>
#include "bridge.h"
#include "../terrain_maps.h"
#include "../sky_cache.h"
#include "address_input.h"
#include "packed_upload.h"
#include "scenery_residency.h"
#include "ui_residency.h"
#include "font_bitmap.h"
#include "scenery_stage.h"
#include "shader_bytes.h"
#if defined(ASTRAL_EMPTY_SKY_EXPERIMENT) && !defined(ASTRAL_EXPLORERS_DEV_SHADERS)
#include "empty_sky_experiment.h"
#define EMPTY_SKY_TEST_PATH 1
#endif

#ifdef _WIN32
#define WIN32_LEAN_AND_MEAN
#include <winsock2.h>
#include <windows.h>
#include <iphlpapi.h>
#include <psapi.h>
#include <fcntl.h>
#include <io.h>
#else
#include <ifaddrs.h>
#include <net/if.h>
#include <arpa/inet.h>
#include <unistd.h>
#ifdef __APPLE__
#include <mach/mach.h>
#include <pthread/qos.h>
#endif
#endif
#include "device_report.h"

bool kl_flag_png(const uint8_t *bytes, size_t length, uint8_t *out, uint32_t width, uint32_t height) {
    png_image im={0};
    im.version=PNG_IMAGE_VERSION;
    if(!png_image_begin_read_from_memory(&im,bytes,length))return false;
    im.format=PNG_FORMAT_RGBA;
    bool ok=im.width==width && im.height==height &&
        png_image_finish_read(&im,NULL,out,0,NULL);
    png_image_free(&im);
    if(ok) {
        for(size_t i=0;i<(size_t)width*height*4;i+=4)
            for(int c=0;c<3;c++)out[i+c]=(out[i+c]*out[i+3]+127)/255;
    }
    return ok;
}

void kl_frame_worker(void) {
#ifdef __APPLE__
    (void)pthread_set_qos_class_self_np(QOS_CLASS_USER_INTERACTIVE,0);
#endif
}

uint32_t kl_lan_address(void) {
#ifdef _WIN32
    ULONG n=0;
    GetAdaptersAddresses(AF_INET,GAA_FLAG_SKIP_ANYCAST|GAA_FLAG_SKIP_MULTICAST|GAA_FLAG_SKIP_DNS_SERVER,NULL,NULL,&n);
    IP_ADAPTER_ADDRESSES *list=malloc(n);
    if(!list)return 0;
    uint32_t addr=0;
    if(GetAdaptersAddresses(AF_INET,GAA_FLAG_SKIP_ANYCAST|GAA_FLAG_SKIP_MULTICAST|GAA_FLAG_SKIP_DNS_SERVER,NULL,list,&n)==NO_ERROR)
        for(IP_ADAPTER_ADDRESSES *a=list;a&&!addr;a=a->Next) {
            if(a->OperStatus!=IfOperStatusUp||a->IfType==IF_TYPE_SOFTWARE_LOOPBACK)continue;
            for(IP_ADAPTER_UNICAST_ADDRESS *u=a->FirstUnicastAddress;u;u=u->Next)
                if(u->Address.lpSockaddr->sa_family==AF_INET){addr=ntohl(((struct sockaddr_in*)u->Address.lpSockaddr)->sin_addr.s_addr);break;}
        }
    free(list);return addr;
#else
    struct ifaddrs *list=NULL;
    if(getifaddrs(&list)!=0)return 0;
    uint32_t addr=0;
    for(struct ifaddrs *a=list;a;a=a->ifa_next)
        if(a->ifa_addr&&a->ifa_addr->sa_family==AF_INET&&(a->ifa_flags&IFF_UP)&&!(a->ifa_flags&IFF_LOOPBACK)){
            addr=ntohl(((struct sockaddr_in*)a->ifa_addr)->sin_addr.s_addr);break;
        }
    freeifaddrs(list);return addr;
#endif
}
uint64_t kl_resident_bytes(void) {
#ifdef _WIN32
    PROCESS_MEMORY_COUNTERS p={0};
    return GetProcessMemoryInfo(GetCurrentProcess(),&p,sizeof(p))?p.WorkingSetSize:0;
#elif defined(__APPLE__)
    mach_task_basic_info_data_t info;
    mach_msg_type_number_t count=MACH_TASK_BASIC_INFO_COUNT;
    kern_return_t status=task_info(mach_task_self(),MACH_TASK_BASIC_INFO,(task_info_t)&info,&count);
    return status==KERN_SUCCESS?info.resident_size:0;
#else
    FILE *f=fopen("/proc/self/statm","r");
    unsigned long total=0,rss=0;
    if(!f)return 0;
    int ok=fscanf(f,"%lu %lu",&total,&rss);fclose(f);
    return ok==2?(uint64_t)rss*(uint64_t)sysconf(_SC_PAGESIZE):0;
#endif
}
enum { BG,SHAPE,FONT,VEHICLE,NAV,TERRAIN,TREE,BILLBOARD,COURSE,EFFECT,THUMBNAIL,SHADOW,
       TERRAIN_HOME,TERRAIN_LUNAR,TERRAIN_OTHER,PIPE_COUNT };
enum { AIR,NOISE,GROUND,TREES,WEATHER,CIRRUS,SKY,SURFACE_LIGHT,SKY_CLOUD,ATLAS,ALBEDO,THUMBS,SHADOW_MASK,UNMAPPED,TEX_COUNT };
enum { LAST_BAKE=WEATHER+SKY_HAS_CIRRUS, SKY_SAMPLERS=3+SKY_HAS_CIRRUS };
enum { SHAPES,LETTERS,MODEL,INDEX,TERRAIN_BUF,TREE_BUF,SPRITES,EFFECTS,GRID,FLEX,STRAIGHT,BUF_COUNT };
enum { THUMB_EDGE=128,THUMB_BYTES=THUMB_EDGE*THUMB_EDGE*4,THUMB_ANCHOR_MAX=32,THUMB_OVERRIDE_MAX=4 };
enum { SHADOW_EDGE=1024 };
typedef struct {
    SDL_GPUTexture *texture;
    uint8_t *pixels;
    uint32_t page;
} ThumbnailOverride;
typedef struct {
    uint8_t *anchor;
    size_t pages,overrides;
    ThumbnailOverride entry[THUMB_OVERRIDE_MAX];
} ThumbnailCache;
typedef struct {
    SDL_GPUDevice *gpu;
    SDL_Window *window;
    SDL_GPUGraphicsPipeline *pipelines[PIPE_COUNT];
    SDL_GPUComputePipeline *sky_compute;
    SDL_GPUTexture *tex[TEX_COUNT],*color,*msaa,*depth,*opaque_color;
    SDL_GPUSampleCount samples;
    SDL_GPUSampler *clamp,*repeat,*globe;
    TerrainCache terrain;
    SDL_GPUTexture *terrain_maps[TerrainResident],*slopes[TerrainResident];
    SDL_GPUBuffer *buf[BUF_COUNT];
    size_t capacity[BUF_COUNT];
    uint64_t model_revision,albedo_revision,thumbnail_revision;
    bool model_ready,albedo_ready,thumbnail_ready,sky_valid,force_sky;
    bool force_scenery_uploads,force_fresh_scenery_staging,force_full_thumbnails,force_full_ui_uploads;
    UiRangeResidency ui_ranges[2];

#ifdef EMPTY_SKY_TEST_PATH
    // Diagnostic-only immutable fields. No ordinary kl_run_with_assets enablement.
    SDL_GPUTexture *empty_sky[3];
    bool empty_sky_ready,empty_sky_enabled,empty_sky_selected;
#endif
    ThumbnailCache thumbnails;
    SceneryResidency scenery;
    SDL_GPUTransferBuffer *scenery_stage;
    size_t scenery_stage_capacity;
    unsigned scenery_stage_idle;
    float last_sky_scene[92];
    uint32_t width,height,sky_w,sky_h;
    float adv[384];
} Renderer;

static bool fail(const char *what){fprintf(stderr,"Vulkan: %s: %s\n",what,SDL_GetError());return false;}
static SDL_GPUTexture *texture(Renderer *r,SDL_GPUTextureType type,SDL_GPUTextureFormat fmt,SDL_GPUTextureUsageFlags usage,uint32_t w,uint32_t h,uint32_t layers,uint32_t mips) {
    SDL_GPUTextureCreateInfo ci={.type=type,.format=fmt,.usage=usage,.width=w,.height=h,.layer_count_or_depth=layers,.num_levels=mips,.sample_count=SDL_GPU_SAMPLECOUNT_1};
    return SDL_CreateGPUTexture(r->gpu,&ci);
}
static SDL_GPUTexture *field(Renderer *r,SDL_GPUTextureType type,uint32_t w,uint32_t h,uint32_t layers,uint32_t mips) {
    return texture(r,type,SDL_GPU_TEXTUREFORMAT_R32G32B32A32_FLOAT,SDL_GPU_TEXTUREUSAGE_SAMPLER|SDL_GPU_TEXTUREUSAGE_COMPUTE_STORAGE_WRITE|(mips>1?SDL_GPU_TEXTUREUSAGE_COLOR_TARGET:0),w,h,layers,mips);
}
static void release_texture(Renderer *r,SDL_GPUTexture **t){if(*t){SDL_ReleaseGPUTexture(r->gpu,*t);*t=NULL;}}
static SDL_GPUTransferBuffer *transfer(Renderer *r,SDL_GPUTransferBufferUsage usage,size_t bytes) {
    if(!bytes||bytes>UINT32_MAX)return NULL;
    SDL_GPUTransferBufferCreateInfo ci={.usage=usage,.size=(Uint32)bytes};
    return SDL_CreateGPUTransferBuffer(r->gpu,&ci);
}
static bool reserve_upload(Renderer *r,SDL_GPUBuffer **dst,size_t *cap,size_t bytes,SDL_GPUBufferUsageFlags usage) {
    if(bytes>UINT32_MAX)return false;
    if(*cap<bytes){
        size_t newcap=bytes;
        if(bytes<UINT32_MAX/2)newcap=bytes+bytes/2;
        SDL_GPUBufferCreateInfo ci={.size=(Uint32)newcap,.usage=usage};
        SDL_GPUBuffer *newbuf=SDL_CreateGPUBuffer(r->gpu,&ci);
        if(!newbuf)return false;
        if(*dst)SDL_ReleaseGPUBuffer(r->gpu,*dst);
        *dst=newbuf;*cap=newcap;
    }
    return *dst!=NULL;
}
static SDL_GPUBuffer *upload(Renderer *r,SDL_GPUCopyPass *pass,SDL_GPUBuffer **dst,size_t *cap,const void *src,size_t bytes,SDL_GPUBufferUsageFlags usage) {
    if(!bytes)return *dst;
    if(!reserve_upload(r,dst,cap,bytes,usage))return NULL;
    SDL_GPUTransferBuffer *st=transfer(r,SDL_GPU_TRANSFERBUFFERUSAGE_UPLOAD,bytes);
    if(!st)return NULL;
    void *p=SDL_MapGPUTransferBuffer(r->gpu,st,false);
    if(!p){SDL_ReleaseGPUTransferBuffer(r->gpu,st);return NULL;}
    memcpy(p,src,bytes);SDL_UnmapGPUTransferBuffer(r->gpu,st);
    SDL_GPUTransferBufferLocation from={.transfer_buffer=st};
    SDL_GPUBufferRegion to={.buffer=*dst,.size=(Uint32)bytes};
    SDL_UploadToGPUBuffer(pass,&from,&to,true);
    SDL_ReleaseGPUTransferBuffer(r->gpu,st);
    return *dst;
}
// These independent graphics storage ranges are rebuilt each frame. Pack
// one fresh transfer allocation, not one persistent cycled staging buffer.
// The destinations keep their individual capacities and cycle behavior.
static bool upload_separate(Renderer *r,SDL_GPUCopyPass *pass,const int slot[PACKED_UPLOAD_COUNT],
                            const void *const src[PACKED_UPLOAD_COUNT],const size_t bytes[PACKED_UPLOAD_COUNT]){
    bool ok=true;
    for(size_t i=0;i<PACKED_UPLOAD_COUNT;i++)
        if(bytes[i]&&!upload(r,pass,&r->buf[slot[i]],&r->capacity[slot[i]],src[i],bytes[i],
                             SDL_GPU_BUFFERUSAGE_GRAPHICS_STORAGE_READ))ok=false;
    return ok;
}
static bool upload_dynamic_ranges(Renderer *r,SDL_GPUCopyPass *pass,const int slot[PACKED_UPLOAD_COUNT],
                                  const void *const src[PACKED_UPLOAD_COUNT],const size_t bytes[PACKED_UPLOAD_COUNT]){
    unsigned active=0;
    for(size_t i=0;i<PACKED_UPLOAD_COUNT;i++)active+=bytes[i]!=0;
    uint32_t offsets[PACKED_UPLOAD_COUNT],total;
    if(active<2||!packed_upload_layout(bytes,offsets,&total))
        return upload_separate(r,pass,slot,src,bytes);
    for(size_t i=0;i<PACKED_UPLOAD_COUNT;i++)
        if(bytes[i]&&!reserve_upload(r,&r->buf[slot[i]],&r->capacity[slot[i]],bytes[i],
                                    SDL_GPU_BUFFERUSAGE_GRAPHICS_STORAGE_READ))return false;
    SDL_GPUTransferBuffer *st=transfer(r,SDL_GPU_TRANSFERBUFFERUSAGE_UPLOAD,total);
    if(!st)return upload_separate(r,pass,slot,src,bytes);
    unsigned char *mapped=SDL_MapGPUTransferBuffer(r->gpu,st,false);
    if(!mapped){
        SDL_ReleaseGPUTransferBuffer(r->gpu,st);
        return upload_separate(r,pass,slot,src,bytes);
    }
    for(size_t i=0;i<PACKED_UPLOAD_COUNT;i++)
        if(bytes[i])memcpy(mapped+offsets[i],src[i],bytes[i]);
    SDL_UnmapGPUTransferBuffer(r->gpu,st);
    for(size_t i=0;i<PACKED_UPLOAD_COUNT;i++)if(bytes[i]){
        SDL_GPUTransferBufferLocation from={.transfer_buffer=st,.offset=offsets[i]};
        SDL_GPUBufferRegion to={.buffer=r->buf[slot[i]],.size=(Uint32)bytes[i]};
        SDL_UploadToGPUBuffer(pass,&from,&to,true);
    }
    SDL_ReleaseGPUTransferBuffer(r->gpu,st);
    return true;
}
static void clear_ui_ranges(Renderer *r){
    for(size_t i=0;i<2;i++)ui_range_clear(&r->ui_ranges[i]);
}
static bool upload_dynamic(Renderer *r,SDL_GPUCopyPass *pass,const Packet *p,size_t flex){
    const int slot[PACKED_UPLOAD_COUNT]={SHAPES,LETTERS,EFFECTS,FLEX};
    const void *src[PACKED_UPLOAD_COUNT]={p->shapes,p->letters,p->effects,p->flex};
    size_t bytes[PACKED_UPLOAD_COUNT]={p->shapeCount*12,p->letterCount*20,
                                      p->effectCount*sizeof(Effect),flex*32};
    bool remember[2]={false,false};
    // Purely visual stationary indoor UI; outdoor/effects/pose views and
    // forced replay keep the original full upload path.
    bool eligible=!r->force_full_ui_uploads&&p->scene[2]==0&&!p->effectCount&&!flex;
    if(!eligible){
        if(r->ui_ranges[0].bytes||r->ui_ranges[1].bytes)clear_ui_ranges(r);
        return upload_dynamic_ranges(r,pass,slot,src,bytes);
    }
    for(size_t i=0;i<2;i++){
        UiRangeResidency *state=&r->ui_ranges[i];
        if(state->valid&&bytes[i]==state->bytes&&(!r->buf[slot[i]]||r->capacity[slot[i]]<bytes[i]))ui_range_clear(state);
        if(ui_range_skip(state,src[i],bytes[i],true,&remember[i]))bytes[i]=0;
    }
    bool ok=upload_dynamic_ranges(r,pass,slot,src,bytes);
    if(ok)for(size_t i=0;i<2;i++)if(remember[i])ui_range_record(&r->ui_ranges[i],src[i],bytes[i]);
    return ok;
}
static bool upload_texture(Renderer *r,SDL_GPUCommandBuffer *cmd,SDL_GPUTexture *t,const void *src,uint32_t w,uint32_t h,uint32_t layers,uint32_t bpp){
    size_t stride=(size_t)w*h*bpp,bytes=stride*layers;
    SDL_GPUTransferBuffer *st=transfer(r,SDL_GPU_TRANSFERBUFFERUSAGE_UPLOAD,bytes);
    if(!st)return false;
    void *p=SDL_MapGPUTransferBuffer(r->gpu,st,false);
    if(!p){SDL_ReleaseGPUTransferBuffer(r->gpu,st);return false;}
    memcpy(p,src,bytes);SDL_UnmapGPUTransferBuffer(r->gpu,st);
    SDL_GPUCopyPass *pass=SDL_BeginGPUCopyPass(cmd);
    for(uint32_t i=0;i<layers;++i){
        SDL_GPUTextureTransferInfo from={.transfer_buffer=st,.offset=(Uint32)(stride*i),.pixels_per_row=w,.rows_per_layer=h};
        SDL_GPUTextureRegion to={.texture=t,.layer=i,.w=w,.h=h,.d=1};
        SDL_UploadToGPUTexture(pass,&from,&to,false);
    }
    SDL_EndGPUCopyPass(pass);SDL_ReleaseGPUTransferBuffer(r->gpu,st);return true;
}
// Each transfer holds the complete spherical mip chain. Copy each level
// from its own offset so the GPU never averages across a polar boundary.
static bool upload_globe(Renderer *r,SDL_GPUCommandBuffer *cmd,const TerrainImage *image,SDL_GPUTexture **out){
    unsigned w=image->width,levels=terrain_mips(w);
    SDL_GPUTextureFormat fmt=image->channels==4?SDL_GPU_TEXTUREFORMAT_R8G8B8A8_UNORM:
                             image->channels==2?SDL_GPU_TEXTUREFORMAT_R8G8_UNORM:SDL_GPU_TEXTUREFORMAT_R8_UNORM;
    SDL_GPUTexture *map=texture(r,SDL_GPU_TEXTURETYPE_2D,fmt,SDL_GPU_TEXTUREUSAGE_SAMPLER,w,w/2,1,levels);
    if(!map)return false;
    *out=map;
    SDL_GPUTransferBuffer *st=transfer(r,SDL_GPU_TRANSFERBUFFERUSAGE_UPLOAD,image->bytes);
    if(!st)return false;
    void *p=SDL_MapGPUTransferBuffer(r->gpu,st,false);
    if(!p){SDL_ReleaseGPUTransferBuffer(r->gpu,st);return false;}
    bool ok=true;
    if(image->pixels)memcpy(p,image->pixels,image->bytes);
    else {
        SlopeLayout actual=r->terrain.write(image->body,p,image->bytes);
        ok=actual.width==w && actual.channels==image->channels;
    }
    SDL_UnmapGPUTransferBuffer(r->gpu,st);
    SDL_GPUCopyPass *pass=ok?SDL_BeginGPUCopyPass(cmd):NULL;
    if(!pass){SDL_ReleaseGPUTransferBuffer(r->gpu,st);return false;}
    unsigned offset=0;
    for(unsigned k=0;k<levels;k++,w>>=1){
        SDL_GPUTextureTransferInfo from={.transfer_buffer=st,.offset=offset,.pixels_per_row=w,.rows_per_layer=w/2};
        SDL_GPUTextureRegion to={.texture=map,.mip_level=k,.w=w,.h=w/2,.d=1};
        SDL_UploadToGPUTexture(pass,&from,&to,false);
        offset+=w*(w/2)*image->channels;
    }
    SDL_EndGPUCopyPass(pass);
    SDL_ReleaseGPUTransferBuffer(r->gpu,st);
    return true;
}
static bool use_terrain(Renderer *r,SDL_GPUCommandBuffer *cmd,unsigned body){
    TerrainCache *cache=&r->terrain;
    unsigned slot=terrain_candidate(cache,body);
    SDL_GPUTexture *map=NULL,*slopes=NULL;
    if(cache->tag[slot]!=body+1){
        const TerrainImage *source=cache->images[body];
        if(source&&!upload_globe(r,cmd,source,&map))goto failed;
        SlopeLayout grid=cache->write?cache->write(body,NULL,0):(SlopeLayout){0};
        if(grid.width){
            TerrainImage image={NULL,body,grid.width,grid.channels,terrain_slope_bytes(grid)};
            if(!image.bytes||!upload_globe(r,cmd,&image,&slopes))goto failed;
        }
        // SDL defers destruction while previous frames still use the old pair.
        release_texture(r,&r->terrain_maps[slot]);
        release_texture(r,&r->slopes[slot]);
        r->terrain_maps[slot]=map;
        r->slopes[slot]=slopes;
        cache->tag[slot]=body+1;
    }
    cache->current=slot;
    return true;
failed:
    release_texture(r,&map);
    release_texture(r,&slopes);
    return false;
}
static SDL_GPUShader *shader(Renderer *r,const uint32_t *code,size_t size,SDL_GPUShaderStage stage,uint32_t samplers,uint32_t buffers,uint32_t uniforms) {
    SDL_GPUShaderCreateInfo ci={.code_size=size,.code=(const Uint8*)code,.entrypoint="main",.format=SDL_GPU_SHADERFORMAT_SPIRV,.stage=stage,.num_samplers=samplers,.num_storage_buffers=buffers,.num_uniform_buffers=uniforms};
    return SDL_CreateGPUShader(r->gpu,&ci);
}
#define VS(x,b,u) shader(r,x##_spv,sizeof(x##_spv),SDL_GPU_SHADERSTAGE_VERTEX,0,b,u)
#define FS(x,t,u) shader(r,x##_spv,sizeof(x##_spv),SDL_GPU_SHADERSTAGE_FRAGMENT,t,0,u)
static bool pipeline(Renderer *r,int id,SDL_GPUShader *v,SDL_GPUShader *f) {
    bool ok=false;
    if(v&&f){
        bool shadow=id==SHADOW;
        bool blend=id==SHAPE||id==FONT||id==VEHICLE||id==NAV||id==BILLBOARD||id==EFFECT||id==THUMBNAIL||shadow;
        bool premultiply=id==EFFECT||id==THUMBNAIL||shadow;
        bool overlay=id==SHAPE||id==FONT||id==NAV||id==THUMBNAIL||shadow;
        SDL_GPUBlendOp blend_op=shadow?SDL_GPU_BLENDOP_MAX:SDL_GPU_BLENDOP_ADD;
        SDL_GPUBlendFactor dst_blend=shadow?SDL_GPU_BLENDFACTOR_ONE:SDL_GPU_BLENDFACTOR_ONE_MINUS_SRC_ALPHA;
        SDL_GPUColorTargetDescription color={.format=shadow?SDL_GPU_TEXTUREFORMAT_R16G16_FLOAT:SDL_GPU_TEXTUREFORMAT_B8G8R8A8_UNORM,.blend_state={
            .src_color_blendfactor=premultiply?SDL_GPU_BLENDFACTOR_ONE:SDL_GPU_BLENDFACTOR_SRC_ALPHA,
            .dst_color_blendfactor=dst_blend,.color_blend_op=blend_op,
            .src_alpha_blendfactor=SDL_GPU_BLENDFACTOR_ONE,.dst_alpha_blendfactor=dst_blend,.alpha_blend_op=blend_op,.enable_blend=blend}};
        SDL_GPUGraphicsPipelineCreateInfo ci={.vertex_shader=v,.fragment_shader=f,
            .primitive_type=(id==NAV||id==THUMBNAIL)?SDL_GPU_PRIMITIVETYPE_TRIANGLESTRIP:SDL_GPU_PRIMITIVETYPE_TRIANGLELIST,
            .rasterizer_state={.fill_mode=SDL_GPU_FILLMODE_FILL,.cull_mode=SDL_GPU_CULLMODE_NONE,.enable_depth_clip=true},
            .multisample_state={.sample_count=shadow?SDL_GPU_SAMPLECOUNT_1:r->samples},
            .depth_stencil_state={.compare_op=id==BG?SDL_GPU_COMPAREOP_EQUAL:SDL_GPU_COMPAREOP_GREATER,
              .enable_depth_test=!overlay,.enable_depth_write=!overlay&&id!=BG&&id!=EFFECT},
            .target_info={.color_target_descriptions=&color,.num_color_targets=1,.depth_stencil_format=SDL_GPU_TEXTUREFORMAT_D32_FLOAT,.has_depth_stencil_target=!shadow}};
        ok=(r->pipelines[id]=SDL_CreateGPUGraphicsPipeline(r->gpu,&ci))!=NULL;
    }
    if(v)SDL_ReleaseGPUShader(r->gpu,v);
    if(f)SDL_ReleaseGPUShader(r->gpu,f);
    if(!ok)fprintf(stderr,"Vulkan pipeline %d: %s\n",id,SDL_GetError());
    return ok;
}
static SDL_GPUComputePipeline *compute(Renderer *r,const uint32_t *code,size_t bytes,uint32_t samplers,uint32_t rw,uint32_t uniforms,uint32_t x,uint32_t y,uint32_t z){
    SDL_GPUComputePipelineCreateInfo ci={.code_size=bytes,.code=(const Uint8*)code,.entrypoint="main",.format=SDL_GPU_SHADERFORMAT_SPIRV,
       .num_samplers=samplers,.num_readwrite_storage_textures=rw,.num_uniform_buffers=uniforms,.threadcount_x=x,.threadcount_y=y,.threadcount_z=z};
    return SDL_CreateGPUComputePipeline(r->gpu,&ci);
}
#define COMPUTE(x,t,rw,u,a,b,c) compute(r,x##_spv,sizeof(x##_spv),t,rw,u,a,b,c)
static void bake(SDL_GPUCommandBuffer *cmd,SDL_GPUComputePipeline *p,SDL_GPUTexture *t,uint32_t layer,uint32_t gx,uint32_t gy,uint32_t gz){
    SDL_GPUStorageTextureReadWriteBinding binding={.texture=t,.layer=layer};
    SDL_GPUComputePass *pass=SDL_BeginGPUComputePass(cmd,&binding,1,NULL,0);
    SDL_BindGPUComputePipeline(pass,p);SDL_DispatchGPUCompute(pass,gx,gy,gz);SDL_EndGPUComputePass(pass);
}
// SDL 3.2's built-in 3D mipmap path may create illegal 2D views and
// blit with the base depth at smaller mip levels. Keep every storage
// texture one mip deep and make each volume copy's extent explicit.
// MoltenVK uses array layers instead. Each 2D storage view selects one
// slice, and the sampled texture retains only the active slices per level.
#define VOLUME_TYPE (ARRAY_VOLUMES?SDL_GPU_TEXTURETYPE_2D_ARRAY:SDL_GPU_TEXTURETYPE_3D)
#define VOLUME_GROUP_Z (ARRAY_VOLUMES?1:4)
static bool bake_volume(Renderer *r,SDL_GPUCommandBuffer *cmd,SDL_GPUComputePipeline *base,SDL_GPUComputePipeline *mip,SDL_GPUTexture *volume,SDL_GPUTextureFormat format){
    SDL_GPUTexture *levels[7]={0};
    for(uint32_t level=0;level<7;level++){
        uint32_t side=96u>>level, layers=ARRAY_VOLUMES?side:1, depth=ARRAY_VOLUMES?1:side;
        levels[level]=texture(r,VOLUME_TYPE,format,SDL_GPU_TEXTUREUSAGE_SAMPLER|SDL_GPU_TEXTUREUSAGE_COMPUTE_STORAGE_WRITE,side,side,side,1);
        if(!levels[level]){
            for(uint32_t i=0;i<level;i++)release_texture(r,&levels[i]);
            return false;
        }
        for(uint32_t z=0;z<layers;z++){
            SDL_GPUStorageTextureReadWriteBinding dest={.texture=levels[level],.layer=z};
            SDL_GPUComputePass *pass=SDL_BeginGPUComputePass(cmd,&dest,1,NULL,0);
            SDL_BindGPUComputePipeline(pass,level?mip:base);
            if(level){
                SDL_GPUTextureSamplerBinding source={.texture=levels[level-1],.sampler=r->clamp};
                SDL_BindGPUComputeSamplers(pass,0,&source,1);
                uint32_t size[4]={side,side,side,z};
                SDL_PushGPUComputeUniformData(cmd,0,size,sizeof(size));
            }else if(ARRAY_VOLUMES){
                uint32_t slice[4]={z,0,0,0};
                SDL_PushGPUComputeUniformData(cmd,0,slice,sizeof(slice));
            }
            SDL_DispatchGPUCompute(pass,(side+3)/4,(side+3)/4,(depth+3)/4);
            SDL_EndGPUComputePass(pass);
        }
    }
    // Finish the compute chain before copying any mip. Interleaving copies
    // with dependent dispatches left sporadic zero slices on MoltenVK.
    SDL_GPUCopyPass *copy=SDL_BeginGPUCopyPass(cmd);
    for(uint32_t level=0;level<7;level++){
        uint32_t side=96u>>level, layers=ARRAY_VOLUMES?side:1, depth=ARRAY_VOLUMES?1:side;
        for(uint32_t z=0;z<layers;z++){
            SDL_GPUTextureLocation from={.texture=levels[level],.layer=z},to={.texture=volume,.layer=z,.mip_level=level};
            SDL_CopyGPUTextureToTexture(copy,&from,&to,side,side,depth,false);
        }
    }
    SDL_EndGPUCopyPass(copy);
    for(uint32_t i=0;i<7;i++)release_texture(r,&levels[i]);
    return true;
}
static SDL_GPUSampler *sampler(Renderer *r,bool repeating,bool globe) {
    SDL_GPUSamplerAddressMode a=repeating?SDL_GPU_SAMPLERADDRESSMODE_REPEAT:SDL_GPU_SAMPLERADDRESSMODE_CLAMP_TO_EDGE;
    SDL_GPUSamplerCreateInfo ci={.min_filter=SDL_GPU_FILTER_LINEAR,.mag_filter=SDL_GPU_FILTER_LINEAR,.mipmap_mode=SDL_GPU_SAMPLERMIPMAPMODE_LINEAR,.address_mode_u=a,.address_mode_v=a,.address_mode_w=a,.max_lod=16};
    if(globe)ci.address_mode_v=SDL_GPU_SAMPLERADDRESSMODE_CLAMP_TO_EDGE;
    return SDL_CreateGPUSampler(r->gpu,&ci);
}
static const char *font_path(int i,char *buffer,size_t n) {
    const char *env=getenv(i==0?"ASTRAL_FONT_REGULAR":i==1?"ASTRAL_FONT_BOLD":"ASTRAL_FONT_MONO");
    if(env)return env;
#ifdef _WIN32
    const char *windir=getenv("WINDIR");if(!windir)windir="C:\\Windows";
    snprintf(buffer,n,"%s/Fonts/%s",windir,i==0?"segoeui.ttf":i==1?"segoeuib.ttf":"consola.ttf");
    return buffer;
#elif defined(__APPLE__)
    (void)buffer;(void)n;
    return i==0?"/System/Library/Fonts/Supplemental/Arial.ttf":i==1?"/System/Library/Fonts/Supplemental/Arial Bold.ttf":"/System/Library/Fonts/Menlo.ttc";
#else
    (void)buffer;(void)n;
    return i==0?"/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf":i==1?"/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf":"/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf";
#endif
}
static bool raster_font(Renderer *r,uint8_t *pixels){
    FT_Library lib;FT_Face face;bool ok=false;
    memset(pixels,0,(size_t)FONT_ATLAS_W*FONT_ATLAS_H);
    if(FT_Init_FreeType(&lib))return false;
    for(int f=0;f<3;f++){
        char path[1024];const char *name=font_path(f,path,sizeof(path));
        if(FT_New_Face(lib,name,0,&face)){fprintf(stderr,"Could not open font %s; set ASTRAL_FONT_*\n",name);goto finish;}
        FT_Set_Pixel_Sizes(face,0,48);
        bool warned=false;
        for(int c=32;c<127;c++){
            unsigned i=f*128+c;
            if(FT_Load_Char(face,c,FT_LOAD_RENDER))continue;
            FT_GlyphSlot g=face->glyph;
            r->adv[i]=g->advance.x/64.f;
            int64_t x0=(i%16)*FONT_CELL_W+6+(int64_t)g->bitmap_left;
            int64_t y0=(i/16)*FONT_CELL_H+6+(int64_t)(face->size->metrics.ascender>>6)-g->bitmap_top;
            if(!font_bitmap_copy(pixels,i,x0,y0,&g->bitmap)&&!warned){
                fprintf(stderr,"Unsupported or invalid glyph bitmap in %s; coverage skipped\n",name);warned=true;
            }
        }
        FT_Done_Face(face);
    }
    ok=true;
finish:FT_Done_FreeType(lib);return ok;
}
static SDL_GPUTexture *font_texture(Renderer *r){
    return texture(r,SDL_GPU_TEXTURETYPE_2D,SDL_GPU_TEXTUREFORMAT_R8_UNORM,SDL_GPU_TEXTUREUSAGE_SAMPLER,FONT_ATLAS_W,FONT_ATLAS_H,1,1);
}
static bool font_heap(Renderer *r,SDL_GPUCommandBuffer *cmd){
    uint8_t *pixels=malloc((size_t)FONT_ATLAS_W*FONT_ATLAS_H);
    if(!pixels)return false;
    bool ok=raster_font(r,pixels);
    if(ok){
        r->tex[ATLAS]=font_texture(r);
        ok=r->tex[ATLAS]&&upload_texture(r,cmd,r->tex[ATLAS],pixels,FONT_ATLAS_W,FONT_ATLAS_H,1,1);
    }
    free(pixels);return ok;
}
static bool font(Renderer *r,SDL_GPUCommandBuffer *cmd){
    // Fresh, single-use upload staging can own the entire atlas from the
    // start. No second full-size CPU bitmap or gather copy is needed.
    SDL_GPUTransferBuffer *stage=transfer(r,SDL_GPU_TRANSFERBUFFERUSAGE_UPLOAD,(size_t)FONT_ATLAS_W*FONT_ATLAS_H);
    uint8_t *pixels=stage?SDL_MapGPUTransferBuffer(r->gpu,stage,false):NULL;
    if(!pixels){
        if(stage)SDL_ReleaseGPUTransferBuffer(r->gpu,stage);
        return font_heap(r,cmd);
    }
    bool ok=raster_font(r,pixels);
    SDL_UnmapGPUTransferBuffer(r->gpu,stage);
    if(ok){
        r->tex[ATLAS]=font_texture(r);ok=r->tex[ATLAS]!=NULL;
        if(ok){
            SDL_GPUTextureTransferInfo from={.transfer_buffer=stage,.pixels_per_row=FONT_ATLAS_W,.rows_per_layer=FONT_ATLAS_H};
            SDL_GPUTextureRegion to={.texture=r->tex[ATLAS],.w=FONT_ATLAS_W,.h=FONT_ATLAS_H,.d=1};
            SDL_GPUCopyPass *pass=SDL_BeginGPUCopyPass(cmd);
            SDL_UploadToGPUTexture(pass,&from,&to,false);SDL_EndGPUCopyPass(pass);
        }
    }
    SDL_ReleaseGPUTransferBuffer(r->gpu,stage);return ok;
}
static bool setup(Renderer *r){
    r->gpu=SDL_CreateGPUDevice(SDL_GPU_SHADERFORMAT_SPIRV,getenv("ASTRAL_EXPLORERS_VULKAN_DEBUG")!=NULL,"vulkan");
    if(!r->gpu)return fail("create GPU device");
    if(strcmp(SDL_GetGPUDeviceDriver(r->gpu),"vulkan"))return fail("not Vulkan");
    fprintf(stderr,"SDL GPU driver: %s\n",SDL_GetGPUDeviceDriver(r->gpu));
    const char *samples=getenv("ASTRAL_EXPLORERS_VULKAN_MSAA");
    r->samples=SDL_GPU_SAMPLECOUNT_1;
    if(samples&&strcmp(samples,"1")&&strcmp(samples,"4")){fprintf(stderr,"ASTRAL_EXPLORERS_VULKAN_MSAA expects 1 or 4\n");return false;}
    if((!samples||!strcmp(samples,"4"))&&
       SDL_GPUTextureSupportsSampleCount(r->gpu,SDL_GPU_TEXTUREFORMAT_B8G8R8A8_UNORM,SDL_GPU_SAMPLECOUNT_4)&&
       SDL_GPUTextureSupportsSampleCount(r->gpu,SDL_GPU_TEXTUREFORMAT_D32_FLOAT,SDL_GPU_SAMPLECOUNT_4))r->samples=SDL_GPU_SAMPLECOUNT_4;
    fprintf(stderr,"Vulkan MSAA: %d\n",r->samples==SDL_GPU_SAMPLECOUNT_4?4:1);
    if(r->window&&!SDL_ClaimWindowForGPUDevice(r->gpu,r->window))return fail("claim window");
    if(getenv("ASTRAL_EXPLORERS_VULKAN_REPORT"))
        report_device(r->gpu,r->window,samples);
    r->clamp=sampler(r,false,false);r->repeat=sampler(r,true,false);r->globe=sampler(r,true,true);
    if(!r->clamp||!r->repeat||!r->globe)return fail("samplers");
    if(!pipeline(r,BG,VS(bgVertex,0,0),FS(bgFragment,2,1))||
       !pipeline(r,SHAPE,VS(shapeVertex,1,1),FS(shapeFragment,0,0))||
       !pipeline(r,FONT,VS(fontVertex,1,1),FS(fontFragment,1,0))||
       !pipeline(r,VEHICLE,VS(vehicleVertex,2,2),FS(vehicleFragment,2,2))||
       !pipeline(r,NAV,VS(navVertex,0,1),FS(navFragment,0,1))||
       !pipeline(r,TERRAIN,VS(terrainVertex,1,1),FS(terrainFragment,9,2))||
       !pipeline(r,TERRAIN_HOME,VS(terrainVertex,1,1),FS(terrainHomeFragment,9,2))||
       !pipeline(r,TERRAIN_LUNAR,VS(terrainVertex,1,1),FS(terrainLunarFragment,9,2))||
       !pipeline(r,TERRAIN_OTHER,VS(terrainVertex,1,1),FS(terrainOtherFragment,9,2))||
       !pipeline(r,TREE,VS(treeVertex,1,1),FS(treeFragment,4,1))||
       !pipeline(r,BILLBOARD,VS(billboardVertex,1,1),FS(billboardFragment,5,1))||
       !pipeline(r,COURSE,VS(vehicleVertex,2,2),FS(courseFragment,0,1))||
       !pipeline(r,EFFECT,VS(effectVertex,1,1),FS(effectFragment,2,0))||
       !pipeline(r,THUMBNAIL,VS(thumbnailVertex,0,2),FS(thumbnailFragment,1,0))||
       !pipeline(r,SHADOW,VS(vehicleVertex,2,2),FS(shadowFragment,0,0)))return false;
    r->tex[AIR]=field(r,SDL_GPU_TEXTURETYPE_2D,256,128,1,1);
    r->tex[UNMAPPED]=texture(r,SDL_GPU_TEXTURETYPE_2D,SDL_GPU_TEXTUREFORMAT_R8_UNORM,
                             SDL_GPU_TEXTUREUSAGE_SAMPLER,1,1,1,1);
    if(!r->tex[UNMAPPED])return fail("terrain fallback");
    r->tex[NOISE]=texture(r,VOLUME_TYPE,SDL_GPU_TEXTUREFORMAT_R32G32B32A32_FLOAT,SDL_GPU_TEXTUREUSAGE_SAMPLER,96,96,96,7);
    // Ground grain uses two UNORM channels. Match the sampled texture,
    // temporary storage views and both compute image declarations exactly.
    bool rg=SDL_GPUTextureSupportsFormat(r->gpu,SDL_GPU_TEXTUREFORMAT_R8G8_UNORM,VOLUME_TYPE,
                                        SDL_GPU_TEXTUREUSAGE_SAMPLER|SDL_GPU_TEXTUREUSAGE_COMPUTE_STORAGE_WRITE);
    SDL_GPUTextureFormat grain=rg?SDL_GPU_TEXTUREFORMAT_R8G8_UNORM:SDL_GPU_TEXTUREFORMAT_R8G8B8A8_UNORM;
    if(getenv("ASTRAL_EXPLORERS_VULKAN_REPORT"))report_field("ground volume",rg?"RG8":"RGBA8");
    r->tex[GROUND]=texture(r,VOLUME_TYPE,grain,SDL_GPU_TEXTUREUSAGE_SAMPLER,96,96,96,7);
    r->tex[WEATHER]=field(r,SDL_GPU_TEXTURETYPE_CUBE,512,512,6,10);
    r->tex[TREES]=field(r,SDL_GPU_TEXTURETYPE_2D,512,384,1,4);
    if(SKY_HAS_CIRRUS)r->tex[CIRRUS]=field(r,SDL_GPU_TEXTURETYPE_CUBE,512,512,6,10);
    for(int i=AIR;i<=LAST_BAKE;i++)if(!r->tex[i])return fail("create baked field");
    SDL_GPUComputePipeline *bakes[LAST_BAKE+1]={
        [AIR]=COMPUTE(bakeAir,0,1,0,8,8,1),
        [NOISE]=COMPUTE(bakeClouds,0,1,ARRAY_VOLUMES,4,4,VOLUME_GROUP_Z),
        [GROUND]=rg ? COMPUTE(bakeGroundRG,0,1,ARRAY_VOLUMES,4,4,VOLUME_GROUP_Z)
                    : COMPUTE(bakeGround,0,1,ARRAY_VOLUMES,4,4,VOLUME_GROUP_Z),
        [TREES]=COMPUTE(bakeTrees,0,1,0,8,8,1),
        [WEATHER]=COMPUTE(bakeWeather,0,1,1,8,8,1),
#if SKY_HAS_CIRRUS
        [CIRRUS]=COMPUTE(bakeCirrus,0,1,1,8,8,1),
#endif
    };
    r->sky_compute=COMPUTE(skyView,SKY_SAMPLERS,3,1,8,8,1);
    SDL_GPUComputePipeline *mip=COMPUTE(mipmap,1,1,1,4,4,VOLUME_GROUP_Z);
    SDL_GPUComputePipeline *grain_mip=rg ? COMPUTE(mipGroundRG,1,1,1,4,4,VOLUME_GROUP_Z)
                                        : COMPUTE(mipGround,1,1,1,4,4,VOLUME_GROUP_Z);
    bool ok=r->sky_compute!=NULL&&mip!=NULL&&grain_mip!=NULL;
    for(int i=AIR;i<=LAST_BAKE;i++)ok=ok&&bakes[i]!=NULL;
    if(ok){
        SDL_GPUCommandBuffer *cmd=SDL_AcquireGPUCommandBuffer(r->gpu);
        if(!cmd)ok=false;
        else {
            bake(cmd,bakes[AIR],r->tex[AIR],0,32,16,1);
            ok=bake_volume(r,cmd,bakes[NOISE],mip,r->tex[NOISE],SDL_GPU_TEXTUREFORMAT_R32G32B32A32_FLOAT)
                &&bake_volume(r,cmd,bakes[GROUND],grain_mip,r->tex[GROUND],grain);
            for(int cube=WEATHER;cube<=LAST_BAKE;cube++){
                for(uint32_t i=0;i<6;i++){
                    uint32_t face[4]={i,0,0,0};
                    SDL_PushGPUComputeUniformData(cmd,0,face,sizeof(face));
                    bake(cmd,bakes[cube],r->tex[cube],i,64,64,1);
                }
            }
            bake(cmd,bakes[TREES],r->tex[TREES],0,64,48,1);
            for(int i=TREES;i<=LAST_BAKE;i++)SDL_GenerateMipmapsForGPUTexture(cmd,r->tex[i]);
            ok=ok&&font(r,cmd);
            uint16_t grid[8*8*6];
            for(int y=0;y<8;y++)for(int x=0;x<8;x++){
                int i=(y*8+x)*6,a=y*9+x;
                grid[i]=a;grid[i+1]=a+1;grid[i+2]=a+10;grid[i+3]=a;grid[i+4]=a+10;grid[i+5]=a+9;
            }
            SDL_GPUCopyPass *pass=SDL_BeginGPUCopyPass(cmd);
            ok=ok&&upload(r,pass,&r->buf[GRID],&r->capacity[GRID],grid,sizeof(grid),SDL_GPU_BUFFERUSAGE_INDEX);
            const float straight[8]={0};
            ok=ok&&upload(r,pass,&r->buf[STRAIGHT],&r->capacity[STRAIGHT],straight,sizeof(straight),SDL_GPU_BUFFERUSAGE_GRAPHICS_STORAGE_READ);
            SDL_EndGPUCopyPass(pass);
            if(ok)ok=SDL_SubmitGPUCommandBuffer(cmd)&&SDL_WaitForGPUIdle(r->gpu);
            else SDL_CancelGPUCommandBuffer(cmd);
        }
    }
    for(int i=AIR;i<=LAST_BAKE;i++)if(bakes[i])SDL_ReleaseGPUComputePipeline(r->gpu,bakes[i]);
    if(mip)SDL_ReleaseGPUComputePipeline(r->gpu,mip);
    if(grain_mip)SDL_ReleaseGPUComputePipeline(r->gpu,grain_mip);
    return ok||fail("bake startup fields/font");
}
static bool targets_for(Renderer *r,uint32_t w,uint32_t h,bool offscreen){
    if(r->width==w&&r->height==h){
        // A format change can switch presentation paths without a resize.
        if(offscreen&&!r->color)
            r->color=texture(r,SDL_GPU_TEXTURETYPE_2D,SDL_GPU_TEXTUREFORMAT_B8G8R8A8_UNORM,SDL_GPU_TEXTUREUSAGE_COLOR_TARGET|SDL_GPU_TEXTUREUSAGE_SAMPLER,w,h,1,1);
        if(!offscreen)release_texture(r,&r->color);
        return (!offscreen||r->color)||fail("frame targets");
    }
    release_texture(r,&r->color);release_texture(r,&r->msaa);release_texture(r,&r->depth);
    release_texture(r,&r->opaque_color);
    if(offscreen)
        r->color=texture(r,SDL_GPU_TEXTURETYPE_2D,SDL_GPU_TEXTUREFORMAT_B8G8R8A8_UNORM,SDL_GPU_TEXTUREUSAGE_COLOR_TARGET|SDL_GPU_TEXTUREUSAGE_SAMPLER,w,h,1,1);
    SDL_GPUTextureCreateInfo desc={.type=SDL_GPU_TEXTURETYPE_2D,.format=SDL_GPU_TEXTUREFORMAT_D32_FLOAT,.usage=SDL_GPU_TEXTUREUSAGE_DEPTH_STENCIL_TARGET,.width=w,.height=h,.layer_count_or_depth=1,.num_levels=1,.sample_count=r->samples};
    r->depth=SDL_CreateGPUTexture(r->gpu,&desc);
    if(r->samples!=SDL_GPU_SAMPLECOUNT_1){
        desc.format=SDL_GPU_TEXTUREFORMAT_B8G8R8A8_UNORM;desc.usage=SDL_GPU_TEXTUREUSAGE_COLOR_TARGET;
        r->msaa=SDL_CreateGPUTexture(r->gpu,&desc);
        if(!r->msaa)return fail("multisample target");
    }
    if((offscreen&&!r->color)||!r->depth)return fail("frame targets");
    r->width=w;r->height=h;return true;
}
static bool targets(Renderer *r,uint32_t w,uint32_t h){return targets_for(r,w,h,true);}
static bool direct_present(SDL_GPUTextureFormat format,bool force_blit){
    // Retain the original blit (including any format conversion) unless
    // the acquired image exactly matches every existing color pipeline.
    return !force_blit&&format==SDL_GPU_TEXTUREFORMAT_B8G8R8A8_UNORM;
}
static void blit_color(SDL_GPUCommandBuffer *cmd,SDL_GPUTexture *source,SDL_GPUTexture *destination,uint32_t w,uint32_t h,bool cycle){
    SDL_GPUBlitInfo blit={.source={.texture=source,.w=w,.h=h},.destination={.texture=destination,.w=w,.h=h},.load_op=SDL_GPU_LOADOP_DONT_CARE,.filter=SDL_GPU_FILTER_NEAREST,.cycle=cycle};
    SDL_BlitGPUTexture(cmd,&blit);
}
static void blit_present(Renderer *r,SDL_GPUCommandBuffer *cmd,SDL_GPUTexture *swap,uint32_t w,uint32_t h){
    blit_color(cmd,r->color,swap,w,h,false);
}
#ifdef EMPTY_SKY_TEST_PATH
static void release_empty_sky(Renderer *r){
    r->empty_sky_ready=r->empty_sky_enabled=r->empty_sky_selected=false;
    for(unsigned j=0;j<3;j++)release_texture(r,&r->empty_sky[j]);
}
// Only the source-linked qualification driver may provide a certificate
// after pinning and checking the sole, exact qualified software Vulkan device.
// No runtime environment switch in kl_run_with_assets; unqualified calls stay full sky.
static bool init_empty_sky_experiment(Renderer *r,bool certified){
    r->empty_sky_enabled=false;
    if(!certified||r->force_sky||!r->gpu)return false;
    const char *driver=SDL_GetGPUDeviceDriver(r->gpu);
    if(!driver||strcmp(driver,"vulkan"))return false;
    if(r->empty_sky_ready){r->empty_sky_enabled=true;return true;}
    for(unsigned j=0;j<3;j++){
        r->empty_sky[j]=field(r,SDL_GPU_TEXTURETYPE_2D,1,1,1,1);
        if(!r->empty_sky[j]){release_empty_sky(r);return false;}
    }
    SDL_GPUCommandBuffer *cmd=SDL_AcquireGPUCommandBuffer(r->gpu);
    if(!cmd){release_empty_sky(r);return false;}
    SDL_GPUStorageTextureReadWriteBinding out[3]={{.texture=r->empty_sky[0]},
        {.texture=r->empty_sky[1]},{.texture=r->empty_sky[2]}};
    SDL_GPUTextureSamplerBinding in[]={{r->tex[AIR],r->clamp},{r->tex[NOISE],r->repeat},
        {r->tex[WEATHER],r->clamp},{r->tex[CIRRUS],r->clamp}};
    SDL_GPUComputePass *pass=SDL_BeginGPUComputePass(cmd,out,3,NULL,0);
    if(!pass){SDL_CancelGPUCommandBuffer(cmd);release_empty_sky(r);return false;}
    // The original sky shader's existing inside-sphere chart return writes
    // the exact three constants. Never write these textures a second time.
    float scene[92]={0};scene[0]=scene[1]=64.f;scene[2]=2.f;
    scene[16]=scene[17]=32.f;scene[18]=64.f;scene[38]=1000.f;
    SDL_BindGPUComputePipeline(pass,r->sky_compute);SDL_BindGPUComputeSamplers(pass,0,in,SKY_SAMPLERS);
    SDL_PushGPUComputeUniformData(cmd,0,scene,sizeof(scene));
    SDL_DispatchGPUCompute(pass,1,1,1);SDL_EndGPUComputePass(pass);
    SDL_GPUFence *fence=SDL_SubmitGPUCommandBufferAndAcquireFence(cmd);
    if(!fence){release_empty_sky(r);return false;}
    bool ok=SDL_WaitForGPUFences(r->gpu,true,&fence,1);SDL_ReleaseGPUFence(r->gpu,fence);
    if(!ok){release_empty_sky(r);return false;}
    // Publish only after successful completion. On init failure, ordinary
    // full textures and their cache state were never touched.
    r->empty_sky_ready=r->empty_sky_enabled=true;
    return true;
}
#endif
static bool sky(Renderer *r,SDL_GPUCommandBuffer *cmd,const Packet *p) {
    float f=fminf(.5f,1152.f/fmaxf(r->width,r->height));uint32_t w=(uint32_t)ceilf(r->width*f),h=(uint32_t)ceilf(r->height*f);
    if(r->sky_w!=w||r->sky_h!=h){
        for(int i=SKY;i<=SKY_CLOUD;i++){release_texture(r,&r->tex[i]);r->tex[i]=field(r,SDL_GPU_TEXTURETYPE_2D,w,h,1,1);if(!r->tex[i])return false;}
        r->sky_w=w;r->sky_h=h;r->sky_valid=false;
    }
    if(!r->force_sky&&r->sky_valid&&sky_scene_equal(r->last_sky_scene,p->scene))return true;
    SDL_GPUStorageTextureReadWriteBinding outputs[3]={{.texture=r->tex[SKY],.cycle=true},{.texture=r->tex[SURFACE_LIGHT],.cycle=true},{.texture=r->tex[SKY_CLOUD],.cycle=true}};
    SDL_GPUTextureSamplerBinding sources[]={{r->tex[AIR],r->clamp},{r->tex[NOISE],r->repeat},
        {r->tex[WEATHER],r->clamp},{r->tex[CIRRUS],r->clamp}};
    SDL_GPUComputePass *pass=SDL_BeginGPUComputePass(cmd,outputs,3,NULL,0);
    SDL_BindGPUComputePipeline(pass,r->sky_compute);SDL_BindGPUComputeSamplers(pass,0,sources,SKY_SAMPLERS);
    SDL_PushGPUComputeUniformData(cmd,0,p->scene,sizeof(p->scene));
    SDL_DispatchGPUCompute(pass,(w+7)/8,(h+7)/8,1);SDL_EndGPUComputePass(pass);
    memcpy(r->last_sky_scene,p->scene,sizeof(p->scene));r->sky_valid=true;return true;
}
static SDL_GPUTexture *new_pages(Renderer *r,SDL_GPUCommandBuffer *cmd,const uint8_t *src,size_t count,uint32_t edge){
    uint32_t n=(uint32_t)(count?count:1),mips=edge==512?10:8;
    if(count>UINT32_MAX)return NULL;
    SDL_GPUTexture *t=texture(r,SDL_GPU_TEXTURETYPE_2D_ARRAY,SDL_GPU_TEXTUREFORMAT_R8G8B8A8_UNORM,SDL_GPU_TEXTUREUSAGE_SAMPLER|SDL_GPU_TEXTUREUSAGE_COLOR_TARGET,edge,edge,n,mips);
    if(!t)return NULL;
    uint8_t *blank=NULL;
    if(!count){blank=calloc((size_t)edge*edge,4);src=blank;if(!blank){release_texture(r,&t);return NULL;}}
    bool ok=upload_texture(r,cmd,t,src,edge,edge,n,4);
    free(blank);
    if(!ok){release_texture(r,&t);return NULL;}
    SDL_GenerateMipmapsForGPUTexture(cmd,t);
    return t;
}
static bool pages(Renderer *r,SDL_GPUCommandBuffer *cmd,int slot,const uint8_t *src,size_t count,uint32_t edge){
    release_texture(r,&r->tex[slot]);
    r->tex[slot]=new_pages(r,cmd,src,count,edge);
    return r->tex[slot]!=NULL;
}
static void thumbnail_override_release(Renderer *r,ThumbnailOverride *entry){
    release_texture(r,&entry->texture);
    free(entry->pixels);*entry=(ThumbnailOverride){0};
}
static void thumbnail_cache_clear(Renderer *r){
    ThumbnailCache *c=&r->thumbnails;
    for(size_t i=0;i<THUMB_OVERRIDE_MAX;i++)thumbnail_override_release(r,&c->entry[i]);
    free(c->anchor);*c=(ThumbnailCache){0};
}
// Keep the original exact array as the anchor. A sparse revision uses at
// most four one-layer array textures instead of regenerating every page's
// mip chain. All textures are immutable after upload; released overrides
// remain valid for queued readers under SDL's resource lifetime contract.
static bool thumbnail_full(Renderer *r,SDL_GPUCommandBuffer *cmd,const uint8_t *src,size_t count,bool arm){
    thumbnail_cache_clear(r);
    if(!pages(r,cmd,THUMBS,src,count,THUMB_EDGE))return false;
    if(!r->force_full_thumbnails&&count&&count<=THUMB_ANCHOR_MAX){
        // The first array or a changed page count needs no extra allocation
        // or copy. Arm only after a second same-sized revision, evidence
        // that this visible array is changing rather than a static capture.
        r->thumbnails.pages=count;
        if(arm){
            uint8_t *anchor=malloc(count*THUMB_BYTES);
            if(anchor){memcpy(anchor,src,count*THUMB_BYTES);r->thumbnails.anchor=anchor;}
        }
    }
    return true;
}
static bool thumbnail_pages(Renderer *r,SDL_GPUCommandBuffer *cmd,const uint8_t *src,size_t count){
    ThumbnailCache *c=&r->thumbnails;
    if(r->force_full_thumbnails||!c->anchor||c->pages!=count)
        return thumbnail_full(r,cmd,src,count,c->pages==count);
    uint32_t changed[THUMB_OVERRIDE_MAX];size_t n=0;
    for(size_t i=0;i<count;i++)if(memcmp(c->anchor+i*THUMB_BYTES,src+i*THUMB_BYTES,THUMB_BYTES)){
        if(n==THUMB_OVERRIDE_MAX)return thumbnail_full(r,cmd,src,count,false);
        changed[n++]=(uint32_t)i;
    }
    // Retire overrides whose pages return to the anchor's bytes.
    for(size_t i=0;i<THUMB_OVERRIDE_MAX;i++)if(c->entry[i].texture){
        bool keep=false;
        for(size_t j=0;j<n;j++)keep|=c->entry[i].page==changed[j];
        if(!keep)thumbnail_override_release(r,&c->entry[i]);
    }
    for(size_t j=0;j<n;j++){
        uint32_t page=changed[j];const uint8_t *pixels=src+(size_t)page*THUMB_BYTES;
        ThumbnailOverride *entry=NULL,*empty=NULL;
        for(size_t i=0;i<THUMB_OVERRIDE_MAX;i++){
            ThumbnailOverride *e=&c->entry[i];
            if(e->texture&&e->page==page){entry=e;break;}
            if(!e->texture&&!empty)empty=e;
        }
        if(entry&&!memcmp(entry->pixels,pixels,THUMB_BYTES))continue;
        if(!entry)entry=empty;
        if(!entry)return thumbnail_full(r,cmd,src,count,false);
        uint8_t *copy=entry->pixels?entry->pixels:malloc(THUMB_BYTES);
        if(!copy)return thumbnail_full(r,cmd,src,count,false);
        SDL_GPUTexture *t=new_pages(r,cmd,pixels,1,THUMB_EDGE);
        if(!t){
            if(!entry->pixels)free(copy);
            return thumbnail_full(r,cmd,src,count,false);
        }
        release_texture(r,&entry->texture);
        memcpy(copy,pixels,THUMB_BYTES);
        *entry=(ThumbnailOverride){.texture=t,.pixels=copy,.page=page};
    }
    c->overrides=n;
    return true;
}
static SDL_GPUTexture *thumbnail_layer(Renderer *r,uint32_t *page){
    if(r->thumbnails.overrides)
        for(size_t i=0;i<THUMB_OVERRIDE_MAX;i++){
            const ThumbnailOverride *e=&r->thumbnails.entry[i];
            if(e->texture&&e->page==*page){*page=0;return e->texture;}
        }
    return r->tex[THUMBS];
}
static void bindtex(Renderer *r,SDL_GPURenderPass *pass,SDL_GPUTexture *const *t,const bool *repeat,int n){
    SDL_GPUTextureSamplerBinding b[6];
    for(int i=0;i<n;i++){b[i].texture=t[i];b[i].sampler=repeat&&repeat[i]?r->repeat:r->clamp;}
    SDL_BindGPUFragmentSamplers(pass,0,b,n);
}
static void bindbuf(SDL_GPURenderPass *pass,SDL_GPUBuffer *buf){SDL_BindGPUVertexStorageBuffers(pass,0,&buf,1);}
// SDL owns backing storage until queued readers retire, including a
// released old arena when the capacity grows.
static void release_scenery_stage(Renderer *r){
    if(r->scenery_stage)SDL_ReleaseGPUTransferBuffer(r->gpu,r->scenery_stage);
    r->scenery_stage=NULL;r->scenery_stage_capacity=0;r->scenery_stage_idle=0;
}
static bool reserve_scenery_stage(Renderer *r,size_t bytes){
    if(r->scenery_stage&&r->scenery_stage_capacity>=bytes)return true;
    size_t cap=scenery_stage_size(bytes);
    if(!cap)return false;
    SDL_GPUTransferBuffer *stage=transfer(r,SDL_GPU_TRANSFERBUFFERUSAGE_UPLOAD,cap);
    if(!stage)return false;
    release_scenery_stage(r);r->scenery_stage=stage;r->scenery_stage_capacity=cap;
    return true;
}
static bool upload_scenery_fresh(Renderer *r,SDL_GPUCopyPass *copy,const Packet *p){
    bool ok=true;
    if(p->patchCount&&!upload(r,copy,&r->buf[TERRAIN_BUF],&r->capacity[TERRAIN_BUF],
                             p->terrain,p->patchCount*81*32,SDL_GPU_BUFFERUSAGE_GRAPHICS_STORAGE_READ))ok=false;
    if(p->treeCount&&!upload(r,copy,&r->buf[TREE_BUF],&r->capacity[TREE_BUF],
                            p->trees,p->treeCount*32,SDL_GPU_BUFFERUSAGE_GRAPHICS_STORAGE_READ))ok=false;
    if(p->spriteCount&&!upload(r,copy,&r->buf[SPRITES],&r->capacity[SPRITES],
                              p->sprites,p->spriteCount*32,SDL_GPU_BUFFERUSAGE_GRAPHICS_STORAGE_READ))ok=false;
    return ok;
}
static bool upload_scenery_staged(Renderer *r,SDL_GPUCopyPass *copy,const Packet *p){
    const int slot[SCENERY_STAGE_RANGES]={TERRAIN_BUF,TREE_BUF,SPRITES};
    const void *src[SCENERY_STAGE_RANGES]={p->terrain,p->trees,p->sprites};
    const size_t bytes[SCENERY_STAGE_RANGES]={p->patchCount*81*32,p->treeCount*32,p->spriteCount*32};
    uint32_t offsets[SCENERY_STAGE_RANGES],total;
    if(!scenery_stage_layout(bytes,offsets,&total))return false;
    for(size_t i=0;i<SCENERY_STAGE_RANGES;i++)
        if(bytes[i]&&!reserve_upload(r,&r->buf[slot[i]],&r->capacity[slot[i]],bytes[i],
                                    SDL_GPU_BUFFERUSAGE_GRAPHICS_STORAGE_READ))return false;
    if(!reserve_scenery_stage(r,total))return false;
    // A changed view must write every referenced byte. Cycling maps a new
    // backing allocation when an earlier submission still uses the arena.
    unsigned char *mapped=SDL_MapGPUTransferBuffer(r->gpu,r->scenery_stage,true);
    if(!mapped)return false;
    for(size_t i=0;i<SCENERY_STAGE_RANGES;i++)if(bytes[i])memcpy(mapped+offsets[i],src[i],bytes[i]);
    SDL_UnmapGPUTransferBuffer(r->gpu,r->scenery_stage);
    for(size_t i=0;i<SCENERY_STAGE_RANGES;i++)if(bytes[i]){
        SDL_GPUTransferBufferLocation from={.transfer_buffer=r->scenery_stage,.offset=offsets[i]};
        SDL_GPUBufferRegion to={.buffer=r->buf[slot[i]],.size=(Uint32)bytes[i]};
        SDL_UploadToGPUBuffer(copy,&from,&to,true);
    }
    return true;
}
// A completed producer batch is immutable until its revision changes.
// Destination cycling and exact reuse retain their previous semantics.
static bool upload_scenery(Renderer *r,SDL_GPUCopyPass *copy,const Packet *p){
    if(!p->patchCount&&!p->treeCount&&!p->spriteCount){
        release_scenery_stage(r);return true;
    }
    if(!scenery_needs_upload(&r->scenery,r->force_scenery_uploads,p->sceneryRevision,
                             p->patchCount,p->treeCount,p->spriteCount)){
        // Do not retain a large CPU staging allocation on a long pause.
        if(r->scenery_stage&&++r->scenery_stage_idle>=SCENERY_STAGE_IDLE_LIMIT)
            release_scenery_stage(r);
        return true;
    }
    r->scenery_stage_idle=0;
    bool ok=!r->force_fresh_scenery_staging&&upload_scenery_staged(r,copy,p);
    if(!ok){
        // No packed upload has been encoded if preparation/mapping failed.
        release_scenery_stage(r);ok=upload_scenery_fresh(r,copy,p);
    }
    if(ok)scenery_uploaded(&r->scenery,p->sceneryRevision,p->patchCount,p->treeCount,p->spriteCount);
    return ok;
}
static void bind_hull_pose(Renderer *r,SDL_GPUCommandBuffer *cmd,SDL_GPURenderPass *pass,bool flex,uint32_t first){
    SDL_GPUBuffer *buffers[]={r->buf[MODEL],r->buf[flex?FLEX:STRAIGHT]};
    SDL_BindGPUVertexStorageBuffers(pass,0,buffers,2);
    uint32_t base[4]={flex?first:0};
    SDL_PushGPUVertexUniformData(cmd,1,base,sizeof(base));
}

static void bind_hull_indices(Renderer *r,SDL_GPURenderPass *pass){
    SDL_GPUBufferBinding index={.buffer=r->buf[INDEX]};
    SDL_BindGPUIndexBuffer(pass,&index,SDL_GPU_INDEXELEMENTSIZE_32BIT);
}

static void draw_debris(Renderer *r,SDL_GPUCommandBuffer *cmd,SDL_GPURenderPass *pass,const Packet *p,float scene[92]){
    scene[70]=-1;
    for(size_t i=0;i<p->debrisCount;i++){
        const DebrisDraw *d=&p->debris[i];
        bind_hull_pose(r,cmd,pass,d->flexCount!=0,d->flexStart);
        memcpy(scene+56,d->pose,sizeof(d->pose));
        SDL_PushGPUVertexUniformData(cmd,0,scene,sizeof(p->scene));
        SDL_DrawGPUIndexedPrimitives(pass,d->count,1,d->first,0,0);
    }
}

static bool draw_shadow(Renderer *r,SDL_GPUCommandBuffer *cmd,const Packet *p){
    SDL_GPUTexture **mask=&r->tex[SHADOW_MASK];
    if(!*mask)*mask=texture(r,SDL_GPU_TEXTURETYPE_2D,SDL_GPU_TEXTUREFORMAT_R16G16_FLOAT,
        SDL_GPU_TEXTUREUSAGE_COLOR_TARGET|SDL_GPU_TEXTUREUSAGE_SAMPLER,SHADOW_EDGE,SHADOW_EDGE,1,1);
    if(!*mask)return fail("create craft shadow mask");
    SDL_GPUColorTargetInfo target={.texture=*mask,.clear_color={0,0,0,0},.load_op=SDL_GPU_LOADOP_CLEAR,
        .store_op=SDL_GPU_STOREOP_STORE,.cycle=true};
    SDL_GPURenderPass *pass=SDL_BeginGPURenderPass(cmd,&target,1,NULL);
    if(!pass)return fail("begin craft shadow pass");
    SDL_BindGPUGraphicsPipeline(pass,r->pipelines[SHADOW]);
    bind_hull_indices(r,pass);
    bind_hull_pose(r,cmd,pass,p->flexCount!=0,0);
    float scene[92];
    memcpy(scene,p->scene,sizeof(scene));
    scene[2]=-1.f;
    SDL_PushGPUVertexUniformData(cmd,0,scene,sizeof(scene));
    if(p->activeCount)SDL_DrawGPUIndexedPrimitives(pass,(Uint32)p->activeCount,1,0,0,0);
    draw_debris(r,cmd,pass,p,scene);
    SDL_EndGPURenderPass(pass);
    return true;
}

static bool render_to(Renderer *r,SDL_GPUCommandBuffer *cmd,const Packet *p,const Input *input,SDL_GPUTexture *present){
    bool outside=p->scene[2]!=0,show=p->scene[34]>0&&(p->activeCount||p->debrisCount);
    bool show_mesh=show||p->portrait;
    if(p->patchCount&&!use_terrain(r,cmd,terrain_slot(p->scene)))return fail("terrain textures");
    if(show_mesh&&(!r->albedo_ready||p->albedoRevision!=r->albedo_revision)){
        if(!pages(r,cmd,ALBEDO,p->albedo,p->albedoCount,512))return fail("albedo");
        r->albedo_ready=true;r->albedo_revision=p->albedoRevision;
    }
    if(!p->thumbnailCount&&r->thumbnails.pages){
        // The base array may not represent the last revision once its
        // temporary overrides are gone. The next visible draw rebuilds it.
        if(r->thumbnails.overrides)r->thumbnail_ready=false;
        thumbnail_cache_clear(r);
    }
    if(p->thumbnailCount&&(!r->thumbnail_ready||p->thumbnailRevision!=r->thumbnail_revision)){
        if(!thumbnail_pages(r,cmd,p->thumbnailPixels,p->thumbnailPages))return fail("thumbnails");
        r->thumbnail_ready=true;r->thumbnail_revision=p->thumbnailRevision;
    }
    // One contiguous pose upload covers the main model and all subdraws;
    // a second small immutable buffer represents the straight/no-pose case.
    size_t flex=show?p->flexCount:0;
    if(show)for(size_t i=0;i<p->debrisCount;i++){
        const DebrisDraw *d=&p->debris[i];
        if(d->flexCount&&(size_t)d->flexStart+d->flexCount>flex)flex=(size_t)d->flexStart+d->flexCount;
    }
    SDL_GPUCopyPass *copy=SDL_BeginGPUCopyPass(cmd);
    bool ok=upload_dynamic(r,copy,p,flex);
#define UP(slot,data,n,elem,use) do{if((n)&&!upload(r,copy,&r->buf[slot],&r->capacity[slot],data,(size_t)(n)*(elem),use))ok=false;}while(0)
#define STORE SDL_GPU_BUFFERUSAGE_GRAPHICS_STORAGE_READ
    if(!upload_scenery(r,copy,p))ok=false;
    if(show_mesh&&(!r->model_ready||r->model_revision!=p->revision)){
        UP(MODEL,p->model,p->modelCount,sizeof(HullVertex),STORE);UP(INDEX,p->indices,p->indexCount,4,SDL_GPU_BUFFERUSAGE_INDEX);
        r->model_ready=ok;r->model_revision=p->revision;
    }
    SDL_EndGPUCopyPass(copy);
    if(!ok)return false;
#ifdef EMPTY_SKY_TEST_PATH
    SDL_GPUTexture *sky_tex=r->tex[AIR],*light=r->tex[AIR],*cloud=r->tex[AIR];
    r->empty_sky_selected=false;
    if(outside&&r->empty_sky_ready&&r->empty_sky_enabled&&!r->force_sky&&empty_sky_certified_map(p->scene)){
        // Select immutable resources for this draw only. The persistent
        // full-field cache, dimensions and scene words stay unchanged.
        sky_tex=r->empty_sky[0];light=r->empty_sky[1];cloud=r->empty_sky[2];
        r->empty_sky_selected=true;
    }else if(outside){
        if(!sky(r,cmd,p))return false;
        sky_tex=r->tex[SKY];light=r->tex[SURFACE_LIGHT];cloud=r->tex[SKY_CLOUD];
    }
#else
    if(outside&&!sky(r,cmd,p))return false;
#endif
    bool cast_shadow=show&&p->scene[2]==1.f&&p->scene[42]>0.f;
    if(cast_shadow&&!draw_shadow(r,cmd,p))return false;
    SDL_GPUTexture *shadow=cast_shadow?r->tex[SHADOW_MASK]:r->tex[AIR];
    bool heat=p->lights[1]>0.f;
    if(r->opaque_color&&p->scene[83]==0.f)release_texture(r,&r->opaque_color);
    if(heat&&!r->opaque_color){
        r->opaque_color=texture(r,SDL_GPU_TEXTURETYPE_2D,SDL_GPU_TEXTUREFORMAT_B8G8R8A8_UNORM,
            SDL_GPU_TEXTUREUSAGE_COLOR_TARGET|SDL_GPU_TEXTUREUSAGE_SAMPLER,r->width,r->height,1,1);
        if(!r->opaque_color)return fail("create opaque color snapshot");
    }
    // The acquired swapchain image belongs solely to this command and
    // must never cycle. At 4x resolve the completed frame directly into it.
    SDL_GPUTexture *output=present?present:r->color;
    SDL_GPUColorTargetInfo color={.texture=r->msaa?r->msaa:output,.clear_color={0,0,0,1},.load_op=SDL_GPU_LOADOP_CLEAR,.store_op=r->msaa?SDL_GPU_STOREOP_RESOLVE:SDL_GPU_STOREOP_STORE,.resolve_texture=r->msaa?output:NULL,.cycle=r->msaa!=NULL||!present,.cycle_resolve_texture=r->msaa!=NULL&&!present};
    SDL_GPUDepthStencilTargetInfo depth={.texture=r->depth,.clear_depth=0,.load_op=SDL_GPU_LOADOP_CLEAR,.store_op=SDL_GPU_STOREOP_DONT_CARE,.stencil_load_op=SDL_GPU_LOADOP_DONT_CARE,.stencil_store_op=SDL_GPU_STOREOP_DONT_CARE,.cycle=true};
    if(heat){
        depth.store_op=SDL_GPU_STOREOP_STORE;
        if(r->msaa){
            color.store_op=SDL_GPU_STOREOP_RESOLVE_AND_STORE;
            color.resolve_texture=r->opaque_color;
            color.cycle_resolve_texture=true;
        }else{
            color.texture=r->opaque_color;
            color.cycle=true;
        }
    }
    SDL_GPURenderPass *pass=SDL_BeginGPURenderPass(cmd,&color,1,&depth);
    if(!pass)return fail("begin world pass");
    SDL_GPUViewport viewport={0,0,(float)r->width,(float)r->height,0,1};
    if(p->portrait){
        // Reversed depth places the portrait in front of any world sample.
        viewport.max_depth=.5f;
        SDL_SetGPUViewport(pass,&viewport);
    }
#ifndef EMPTY_SKY_TEST_PATH
    SDL_GPUTexture *sky_tex=outside?r->tex[SKY]:r->tex[AIR],*light=outside?r->tex[SURFACE_LIGHT]:r->tex[AIR],*cloud=outside?r->tex[SKY_CLOUD]:r->tex[AIR];
#endif
#define PIPE(id) SDL_BindGPUGraphicsPipeline(pass,r->pipelines[id])
#define FRAG_SCENE() SDL_PushGPUFragmentUniformData(cmd,0,p->scene,sizeof(p->scene))
#define FRAG_LIGHTS() SDL_PushGPUFragmentUniformData(cmd,1,p->lights,sizeof(p->lights))
#define VERT_SCENE(sc) SDL_PushGPUVertexUniformData(cmd,0,sc,sizeof(p->scene))
#define DRAW(n,instances,first) SDL_DrawGPUPrimitives(pass,(Uint32)(n),(Uint32)(instances),(Uint32)(first),0)
    if(p->patchCount){
        float ground_scene[92];
        terrain_vertex_scene(ground_scene,p->scene);
        static const int terrain_pass[TerrainFamilyCount]={TERRAIN,TERRAIN_HOME,TERRAIN_LUNAR,TERRAIN_OTHER};
        enum TerrainFamily family=terrain_family(p->terrain,p->patchCount);
        PIPE(terrain_pass[family]);FRAG_SCENE();FRAG_LIGHTS();VERT_SCENE(ground_scene);
        SDL_GPUTexture *t[]={sky_tex,light,r->tex[NOISE],r->tex[GROUND],cloud,shadow};bool rep[]={false,false,true,true,false,false};
        bindtex(r,pass,t,rep,6);bindbuf(pass,r->buf[TERRAIN_BUF]);
        SDL_GPUTexture *map=r->terrain_maps[r->terrain.current],*slopes=r->slopes[r->terrain.current];
        SDL_GPUTextureSamplerBinding material[]={{map?map:r->tex[UNMAPPED],r->globe},
            {r->tex[WEATHER],r->clamp},{slopes?slopes:r->tex[UNMAPPED],r->globe}};
        SDL_BindGPUFragmentSamplers(pass,6,material,3);
        SDL_GPUBufferBinding grid={.buffer=r->buf[GRID]};SDL_BindGPUIndexBuffer(pass,&grid,SDL_GPU_INDEXELEMENTSIZE_16BIT);
        SDL_DrawGPUIndexedPrimitives(pass,8*8*6,(Uint32)p->patchCount,0,0,0);
        SDL_GPUTexture *trees[]={sky_tex,light,r->tex[NOISE],r->tex[WEATHER],r->tex[TREES]};
        bool treeRepeat[]={false,false,true,false,false};
        if(p->treeCount){PIPE(TREE);FRAG_SCENE();VERT_SCENE(p->scene);bindtex(r,pass,trees,treeRepeat,4);bindbuf(pass,r->buf[TREE_BUF]);DRAW(144,p->treeCount,0);}
        if(p->spriteCount){PIPE(BILLBOARD);FRAG_SCENE();VERT_SCENE(p->scene);bindtex(r,pass,trees,treeRepeat,5);bindbuf(pass,r->buf[SPRITES]);DRAW(6,p->spriteCount,0);}
    }
    PIPE(BG);FRAG_SCENE();SDL_GPUTexture *bg[]={sky_tex,cloud};bindtex(r,pass,bg,NULL,2);DRAW(3,1,0);
    if(show){
        PIPE(VEHICLE);FRAG_SCENE();FRAG_LIGHTS();VERT_SCENE(p->scene);
        SDL_GPUTexture *surfaces[]={r->tex[ALBEDO],shadow};bool repeat[]={true,false};bindtex(r,pass,surfaces,repeat,2);
        bind_hull_pose(r,cmd,pass,p->flexCount!=0,0);
        bind_hull_indices(r,pass);
        size_t hull=p->activeCount;
        while(hull>=3){
            const uint32_t *tri=p->indices+hull-3;
            if(p->model[tri[0]].part!=0x40000001u||p->model[tri[1]].part!=0x40000001u||p->model[tri[2]].part!=0x40000001u)break;
            hull-=3;
        }
        if(hull)SDL_DrawGPUIndexedPrimitives(pass,(Uint32)hull,1,0,0,0);
        if(p->scene[2]==0&&p->scene[74]>0){
            unsigned hover=(unsigned)p->scene[74];size_t first=hull,end=0;
            for(size_t i=0;i+2<hull;i+=3){
                const HullVertex *v=&p->model[p->indices[i]];
                if((v->part&0xf0000000u)||v->logical!=hover-1)continue;
                if(first==hull)first=i;
                end=i+3;
            }
            if(end)SDL_DrawGPUIndexedPrimitives(pass,(Uint32)(end-first),13,(Uint32)first,0,1);
        }
        if(hull<p->activeCount){PIPE(COURSE);FRAG_SCENE();VERT_SCENE(p->scene);bind_hull_pose(r,cmd,pass,p->flexCount!=0,0);SDL_DrawGPUIndexedPrimitives(pass,(Uint32)(p->activeCount-hull),1,(Uint32)hull,0,0);}
        if(p->debrisCount){
            PIPE(VEHICLE);FRAG_SCENE();FRAG_LIGHTS();bindtex(r,pass,surfaces,repeat,2);
            float scene[92];memcpy(scene,p->scene,sizeof(scene));
            draw_debris(r,cmd,pass,p,scene);
        }
    }
    if(heat){
        SDL_EndGPURenderPass(pass);
        // Keep the opaque color snapshot read-only while effects and UI
        // draw into the preserved world attachments.
        if(!r->msaa)blit_color(cmd,r->opaque_color,output,r->width,r->height,!present);
        color.texture=r->msaa?r->msaa:output;
        color.load_op=SDL_GPU_LOADOP_LOAD;
        color.store_op=r->msaa?SDL_GPU_STOREOP_RESOLVE:SDL_GPU_STOREOP_STORE;
        color.resolve_texture=r->msaa?output:NULL;
        color.cycle=false;
        color.cycle_resolve_texture=r->msaa!=NULL&&!present;
        depth.load_op=SDL_GPU_LOADOP_LOAD;
        depth.store_op=SDL_GPU_STOREOP_DONT_CARE;
        depth.cycle=false;
        pass=SDL_BeginGPURenderPass(cmd,&color,1,&depth);
        if(!pass)return fail("begin refraction pass");
        if(p->portrait)SDL_SetGPUViewport(pass,&viewport);
    }
    if(p->effectCount){
        size_t trails=0;
        while(trails<p->effectCount && p->effects[trails].kind==15)trails++;
        size_t ordinary=trails;
        while(ordinary<p->effectCount && p->effects[ordinary].kind!=6 && p->effects[ordinary].kind!=7)ordinary++;
        PIPE(EFFECT);VERT_SCENE(p->scene);bindbuf(pass,r->buf[EFFECTS]);
        SDL_GPUTexture *t[]={r->tex[NOISE],heat?r->opaque_color:r->tex[AIR]};
        bool rep[]={true,false};bindtex(r,pass,t,rep,2);
        if(heat&&ordinary>trails)
            SDL_DrawGPUPrimitives(pass,6*6,(Uint32)(ordinary-trails),32*6,(Uint32)trails);
        if(trails)DRAW(6,trails,0);
        if(ordinary>trails)
            SDL_DrawGPUPrimitives(pass,32*6,(Uint32)(ordinary-trails),0,(Uint32)trails);
        if(ordinary<p->effectCount)
            SDL_DrawGPUPrimitives(pass,12,(Uint32)(p->effectCount-ordinary),0,(Uint32)ordinary);
    }
    if(p->scene[82]>0){PIPE(NAV);VERT_SCENE(p->scene);FRAG_SCENE();DRAW(4,1,0);}
    float size[4]={input->w,input->h,0,0};
    size_t first=0;
    const Portrait *portrait=p->portrait;
    for(size_t i=0;;){
        size_t end=i==p->thumbnailCount?p->shapeCount:p->thumbnails[i].before;
        bool pilot=portrait&&portrait->before<=end;
        if(pilot)end=portrait->before;
        if(end>first){PIPE(SHAPE);SDL_PushGPUVertexUniformData(cmd,0,size,sizeof(size));bindbuf(pass,r->buf[SHAPES]);DRAW(end-first,1,first);}
        if(pilot){
            const float *b=portrait->bounds;
            float sx=viewport.w/input->w,sy=viewport.h/input->h;
            SDL_GPUViewport inset={b[0]*sx,b[1]*sy,b[2]*sx,b[3]*sy,.5f,1.f};
            SDL_SetGPUViewport(pass,&inset);
            PIPE(VEHICLE);
            SDL_GPUTexture *surfaces[]={r->tex[ALBEDO],r->tex[AIR]};bool repeat[]={true,false};bindtex(r,pass,surfaces,repeat,2);
            bind_hull_pose(r,cmd,pass,false,0);
            bind_hull_indices(r,pass);
            float scene[92];portrait_scene(portrait,scene);
            SDL_PushGPUFragmentUniformData(cmd,0,scene,sizeof(scene));
            FRAG_LIGHTS();
            for(size_t j=0;j<p->portraitCount;j++){
                const DebrisDraw *d=p->portraitDraws+j;
                memcpy(scene+56,d->pose,sizeof(d->pose));VERT_SCENE(scene);
                SDL_DrawGPUIndexedPrimitives(pass,d->count,1,d->first,0,0);
            }
            SDL_SetGPUViewport(pass,&viewport);
            portrait=NULL;
        }else{
            if(i==p->thumbnailCount)break;
            PIPE(THUMBNAIL);uint32_t icon[8]={0};memcpy(icon,&p->thumbnails[i],sizeof(Thumbnail));
            SDL_GPUTexture *t[]={thumbnail_layer(r,&icon[4])};
            SDL_PushGPUVertexUniformData(cmd,0,icon,sizeof(icon));SDL_PushGPUVertexUniformData(cmd,1,size,sizeof(size));
            bindtex(r,pass,t,NULL,1);DRAW(4,1,0);
            i++;
        }
        first=end;
    }
    if(p->letterCount){PIPE(FONT);SDL_PushGPUVertexUniformData(cmd,0,size,sizeof(size));bindbuf(pass,r->buf[LETTERS]);SDL_GPUTexture *t[]={r->tex[ATLAS]};bindtex(r,pass,t,NULL,1);DRAW(p->letterCount,1,0);}
    SDL_EndGPURenderPass(pass);
    return ok;
}
static bool render(Renderer *r,SDL_GPUCommandBuffer *cmd,const Packet *p,const Input *input){
    return render_to(r,cmd,p,input,NULL);
}

// Use libpng's documented compressed-stream bound for ordinary captures.
// A fixed allocation ceiling avoids a large speculative reservation
// for high-resolution captures. malloc failure or a bound miss
// falls back to the original exact-size, two-encode path.
static png_alloc_size_t png_capture_capacity(png_image im){
    if(!im.width||!im.height||im.width>8192||im.height>8192)return 0;
#ifdef PNG_IMAGE_PNG_SIZE_MAX
    png_alloc_size_t cap=PNG_IMAGE_PNG_SIZE_MAX(im);
    if(cap<=16u*1024u*1024u)return cap;
#endif
    return 0;
}
static bool png_save(const char *path,const uint8_t *pixels,uint32_t w,uint32_t h){
    png_image im={0};im.version=PNG_IMAGE_VERSION;im.width=w;im.height=h;im.format=PNG_FORMAT_BGRA;
    png_alloc_size_t size=png_capture_capacity(im);
    void *bytes=size?malloc(size):NULL;
    bool ok=false;
    if(bytes){
        png_alloc_size_t cap=size;
        ok=png_image_write_to_memory(&im,bytes,&size,0,pixels,0,NULL)!=0;
        if(!ok){
            free(bytes);bytes=NULL;
            if(size<=cap){fprintf(stderr,"PNG: %s\n",im.message);return false;}
            // A different zlib implementation may exceed the documented
            // bound. Reset the image and retain the old exact sizing.
            png_image_free(&im);
            im=(png_image){.version=PNG_IMAGE_VERSION,.width=w,.height=h,.format=PNG_FORMAT_BGRA};
        }
    }
    if(!bytes){
        size=0;
        if(!png_image_write_to_memory(&im,NULL,&size,0,pixels,0,NULL)){fprintf(stderr,"PNG: %s\n",im.message);return false;}
        bytes=malloc(size);if(!bytes)return false;
        ok=png_image_write_to_memory(&im,bytes,&size,0,pixels,0,NULL)!=0;
    }
    if(ok){SDL_IOStream *file=SDL_IOFromFile(path,"wb");if(!file)ok=false;else{ok=SDL_WriteIO(file,bytes,size)==size;ok=SDL_CloseIO(file)&&ok;}}
    free(bytes);return ok;
}
static bool write_bgra(const void *pixels,size_t bytes){
#ifdef _WIN32
    // The CRT otherwise inserts a carriage return before each 0x0a.
    const int fd=_fileno(stdout);
    if(fd<0||fflush(stdout)!=0)return false;
    const int previous=_setmode(fd,_O_BINARY);
    if(previous==-1)return false;
#endif
    bool ok=fwrite(pixels,1,bytes,stdout)==bytes;
    if(fflush(stdout)!=0)ok=false;
#ifdef _WIN32
    if(_setmode(fd,previous)==-1)ok=false;
#endif
    return ok;
}
static bool capture(Renderer *r,void *ctx,Callback cb,const char *path,Surface *s,uint32_t mode){
    const char *replay_repeat=getenv("ASTRAL_EXPLORERS_VERIFY_REPLAY");
    const char *capture_repeat=getenv("ASTRAL_EXPLORERS_VERIFY_CAPTURE");
    const char *repeat=replay_repeat?replay_repeat:capture_repeat;long n=1;
    if(repeat){
        char *tail;n=strtol(repeat,&tail,10);
        if((replay_repeat&&capture_repeat)||
           (replay_repeat&&mode!=ReplayOutput)||(capture_repeat&&mode!=CaptureOutput)||
           *tail||n<2||n>36000){fprintf(stderr,"Invalid %s repetition count\n",replay_repeat?"replay":"capture");return false;}
    }
    // Diagnostic wall time for *serial verified replay readbacks*, not GPU timestamp queries.
    const char *timings=getenv("ASTRAL_EXPLORERS_REPLAY_TIMINGS");
    if(timings&&(!replay_repeat||strcmp(timings,"1"))){fprintf(stderr,"Replay timings need verified replay and value 1\n");return false;}
    const char *panel=getenv("ASTRAL_EXPLORERS_PANEL");
    if(mode==CaptureOutput&&panel&&!strcmp(panel,"1"))*s=(Surface){3456,2234,1728,1117};
    if(!s->width||!s->height||s->width>8192||s->height>8192||!targets(r,s->width,s->height))return false;
    size_t bytes=(size_t)s->width*s->height*4;
    SDL_GPUTransferBuffer *read=transfer(r,SDL_GPU_TRANSFERBUFFERUSAGE_DOWNLOAD,bytes);
    uint8_t *first=malloc(bytes);bool ok=read&&first;
    struct ReplayTime {uint64_t submit,wait,total;};
    struct ReplayTime *times=timings?calloc((size_t)n,sizeof(*times)):NULL;
    ok=ok&&(!timings||times);
    Input input={.w=s->pointsWide,.h=s->pointsHigh,.x=-1,.y=-1};
    for(long i=0;i<n&&ok;i++){
        uint64_t begin=times?SDL_GetTicksNS():0;
        Packet p={0};if(!cb(ctx,&input,&p,r->adv)){ok=false;break;}
        SDL_GPUCommandBuffer *cmd=SDL_AcquireGPUCommandBuffer(r->gpu);
        if(!cmd){ok=false;break;}
        if(!render(r,cmd,&p,&input)){SDL_CancelGPUCommandBuffer(cmd);ok=false;break;}
        SDL_GPUCopyPass *copy=SDL_BeginGPUCopyPass(cmd);
        SDL_GPUTextureRegion from={.texture=r->color,.w=s->width,.h=s->height,.d=1};
        SDL_GPUTextureTransferInfo to={.transfer_buffer=read,.pixels_per_row=s->width,.rows_per_layer=s->height};
        SDL_DownloadFromGPUTexture(copy,&from,&to);SDL_EndGPUCopyPass(copy);
        SDL_GPUFence *fence=SDL_SubmitGPUCommandBufferAndAcquireFence(cmd);
        if(!fence){ok=false;break;}
        uint64_t submitted=times?SDL_GetTicksNS():0;
        ok=SDL_WaitForGPUFences(r->gpu,true,&fence,1);
        uint64_t ready=times?SDL_GetTicksNS():0;
        SDL_ReleaseGPUFence(r->gpu,fence);
        if(!ok)break;
        const void *pixels=SDL_MapGPUTransferBuffer(r->gpu,read,false);
        if(!pixels){ok=false;break;}
        if(i==0)memcpy(first,pixels,bytes);
        else if(memcmp(first,pixels,bytes)){fprintf(stderr,"Vulkan %s differs at repetition %ld\n",mode==ReplayOutput?"replay":"capture",i);ok=false;}
        SDL_UnmapGPUTransferBuffer(r->gpu,read);
        if(times)times[i]=(struct ReplayTime){submitted-begin,ready-submitted,SDL_GetTicksNS()-begin};
    }
    if(ok){
        if(n>1)fprintf(stderr,"%ld identical Vulkan %s frames\n",n,mode==ReplayOutput?"replay":"capture");
        const char *report=getenv("ASTRAL_EXPLORERS_FIRST_FRAME");
        if(report){
            fprintf(stderr,"ASTRAL_EXPLORERS_FIRST_FRAME %llu\n",(unsigned long long)kl_resident_bytes());
            if(!strcmp(report,"bgra")&&!write_bgra(first,bytes)){
                fprintf(stderr,"Could not write raw BGRA to stdout\n");ok=false;
            }
        }
        if(ok)ok=png_save(path,first,s->width,s->height);
    }
    if(ok&&times)for(long i=0;i<n;i++)
        fprintf(stderr,"replay_ns,%ld,%llu,%llu,%llu\n",i,(unsigned long long)times[i].submit,(unsigned long long)times[i].wait,(unsigned long long)times[i].total);
    free(times);
    if(read)SDL_ReleaseGPUTransferBuffer(r->gpu,read);
    free(first);return ok;
}

static unsigned key(SDL_Keycode k) {
    switch(k){
        case SDLK_LEFT:return 128;case SDLK_RIGHT:return 129;case SDLK_UP:return 130;case SDLK_DOWN:return 131;
        case SDLK_LSHIFT:case SDLK_RSHIFT:return 132;case SDLK_LCTRL:case SDLK_RCTRL:return 133;
        case SDLK_BACKSPACE:return 8;case SDLK_DELETE:return 127;case SDLK_RETURN:case SDLK_KP_ENTER:return 13;case SDLK_ESCAPE:return 27;
        case SDLK_TAB:return 9;
        case SDLK_KP_PLUS:return '+';case SDLK_KP_MINUS:return '-';
        default:if(k>='a'&&k<='z')k-=32;return k>0&&k<128?(unsigned)k:0;
    }
}
static void append(uint8_t *dst,size_t cap,const char *s,size_t n){
    size_t used=0;while(used<cap&&dst[used])used++;
    if(n<=cap-used)memcpy(dst+used,s,n);
}
static void address_paste(Input *in){
    char *text=SDL_GetClipboardText();
    address_replace(in,text);
    SDL_free(text);
}
static void edit(Input *in,unsigned k){uint8_t c=(uint8_t)k;append(in->textEdits,sizeof(in->textEdits),(char*)&c,1);}
static void reset_edges(Input *in){
    memset(in->hits,0,sizeof(in->hits));memset(in->textEdits,0,sizeof(in->textEdits));memset(in->addressEdits,0,sizeof(in->addressEdits));
    in->pilotChanged=false;in->pressed=false;in->released=false;in->rightPressed=false;in->scroll=0;
    in->mouseDx=in->mouseDy=0;
}
// SDL owns cursor hiding and continuous motion at window edges. If the
// backend declines capture, keep ordinary pointer input until a new request.
// A refused release that leaves the window captured is a host failure: stop
// delivering input and tear down the window instead of reporting stale mode.
static bool relative_mouse(SDL_Window *window,bool want,bool *failed){
    if(!want)*failed=false;
    if(*failed)want=false;
    if(SDL_GetWindowRelativeMouseMode(window)==want)return true;
    bool changed=SDL_SetWindowRelativeMouseMode(window,want);
    if(!changed){
        fprintf(stderr,"SDL relative mouse mode: %s\n",SDL_GetError());
        if(want){
            *failed=true;
            if(SDL_GetWindowRelativeMouseMode(window)&&!SDL_SetWindowRelativeMouseMode(window,false))
                fprintf(stderr,"SDL relative mouse release: %s\n",SDL_GetError());
        }
    }
    // Discard motion from the previous mode, including the initiating click.
    SDL_GetRelativeMouseState(NULL,NULL);
    return changed||!SDL_GetWindowRelativeMouseMode(window);
}
#include "lifecycle.h"

static bool window_loop(Renderer *r,void *ctx,Callback cb,Surface *s){
    Input in={0};bool running=true,ok=true;uint64_t last=SDL_GetTicksNS();
    bool capture_failed=false;
    const bool force_blit=getenv("ASTRAL_EXPLORERS_FORCE_PRESENT_BLIT")!=NULL;
    unsigned long frames=0,limit=0;const char *smoke=getenv("ASTRAL_EXPLORERS_VULKAN_SMOKE_FRAMES");
    if(smoke){char *end;limit=strtoul(smoke,&end,10);if(*end||!limit)return false;}
    const char *exercise=getenv("ASTRAL_EXPLORERS_VULKAN_LIFECYCLE");
    WindowCheck check={0};
    if(exercise){
        check.require_focus=!strcmp(exercise,"focus");
        if(!check.require_focus&&strcmp(exercise,"resize")){
            fprintf(stderr,"Vulkan lifecycle expects resize or focus\n");return false;
        }
        if(limit!=4){fprintf(stderr,"Vulkan lifecycle requires four smoke frames\n");return false;}
        check.id=SDL_GetWindowID(r->window);
        check.started=SDL_GetTicks();
        if(check.require_focus&&!SDL_RaiseWindow(r->window))return fail("focus window");
    }
    // Optional, bounded host-wall trace. Do not synchronize the GPU or print
    // inside the measured window. Submission is not a physical presentation.
    struct WindowTime { uint64_t loop,acquire,callback,encode,submit; uint32_t w,h; int scene; };
    struct WindowTime *times=NULL;
    if(getenv("ASTRAL_EXPLORERS_VULKAN_WINDOW_TIMINGS")){
        if(!limit||limit>36000){fprintf(stderr,"Window timings require 1..36000 Vulkan smoke frames\n");return false;}
        times=calloc(limit,sizeof(*times));if(!times)return false;
    }
    SDL_StartTextInput(r->window);
    while(running&&ok){
        uint64_t begin=times?SDL_GetTicksNS():0;
        SDL_Event e;
        while(running&&ok&&SDL_PollEvent(&e)){
            if(exercise)check_event(&check,&e,frames);
            switch(e.type){
                case SDL_EVENT_QUIT:case SDL_EVENT_WINDOW_CLOSE_REQUESTED:running=false;break;
                case SDL_EVENT_WINDOW_FOCUS_LOST:{
                    bool released=relative_mouse(r->window,false,&capture_failed);
                    memset(in.keys,0,sizeof(in.keys));reset_edges(&in);in.down=false;in.rightDown=false;in.pressControl=false;
                    Input release={.focusLost=true};Packet unused={0};
                    bool notified=cb(ctx,&release,&unused,r->adv);
                    ok=released&&notified;break;}
                case SDL_EVENT_KEY_DOWN:case SDL_EVENT_KEY_UP:{
                    unsigned k=key(e.key.key);bool down=e.type==SDL_EVENT_KEY_DOWN;
                    if(k&&down){
                        if(!in.keys[k]){
                            in.hits[k]=1;
                            if(k=='.')in.hits[134]=(e.key.mod&SDL_KMOD_ALT)!=0;
                            if(k==9)in.hits[136]=(e.key.mod&SDL_KMOD_SHIFT)!=0;
                            if(!(e.key.mod&(SDL_KMOD_CTRL|SDL_KMOD_GUI))&&(k==8||k==127)){uint8_t c=k;append(in.addressEdits,sizeof(in.addressEdits),(char*)&c,1);}
                            if((e.key.mod&(SDL_KMOD_CTRL|SDL_KMOD_GUI))&&k=='V')address_paste(&in);
                        }
                        if((e.key.mod&(SDL_KMOD_CTRL|SDL_KMOD_GUI))&&k=='A')edit(&in,1);
                        else if(!(e.key.mod&(SDL_KMOD_CTRL|SDL_KMOD_GUI))){
                            if(k==128)edit(&in,2);else if(k==129)edit(&in,6);else if(k==8||k==13||k==27||k==127)edit(&in,k);
                        }
                    }
                    if(k)in.keys[k]=down;
                    in.keys[132]=(e.key.mod&SDL_KMOD_SHIFT)!=0;in.keys[133]=(e.key.mod&SDL_KMOD_CTRL)!=0;
                    in.keys[138]=(e.key.mod&SDL_KMOD_ALT)!=0;
                    break;}
                case SDL_EVENT_TEXT_INPUT:
                    append(in.textEdits,sizeof(in.textEdits),e.text.text,strlen(e.text.text));
                    address_text(&in,e.text.text);break;
                case SDL_EVENT_MOUSE_BUTTON_DOWN:case SDL_EVENT_MOUSE_BUTTON_UP:{
                    bool down=e.type==SDL_EVENT_MOUSE_BUTTON_DOWN;
                    if(down){in.x=e.button.x;in.y=e.button.y;}
                    if(e.button.button==SDL_BUTTON_LEFT){in.down=down;if(down){in.pressed=true;in.hits[137]=e.button.clicks==2;SDL_Keymod mod=SDL_GetModState();in.hits[135]=(mod&SDL_KMOD_ALT)!=0;in.pressControl=(mod&SDL_KMOD_CTRL)!=0;}else in.released=true;}
                    if(e.button.button==SDL_BUTTON_MIDDLE){in.keys[139]=down;if(down){in.hits[139]=1;in.hits[140]=e.button.clicks==2;}}
                    if(e.button.button==SDL_BUTTON_RIGHT){in.rightDown=down;if(down)in.rightPressed=true;}
                    break;}
                case SDL_EVENT_MOUSE_WHEEL:in.scroll+=e.wheel.y*(e.wheel.direction==SDL_MOUSEWHEEL_FLIPPED?-1.f:1.f);break;
                case SDL_EVENT_DROP_FILE:if(e.drop.data){
                    size_t len=strlen(e.drop.data);
                    if(len<sizeof(in.pilotPath)&&len>=6&&!SDL_strcasecmp(e.drop.data+len-6,".pilot")){memcpy(in.pilotPath,e.drop.data,len+1);in.pilotChanged=true;}
                    break;}
                    break;
                default:break;
            }
        }
        if(!running||!ok)break;
        int w,h;
        if(!SDL_GetWindowSize(r->window,&w,&h)){ok=fail("window size");break;}
        bool ready=true;
        if(exercise&&!check_ready(&check,r->window,frames,w,h,&ready)){ok=false;break;}
        SDL_WindowFlags flags=SDL_GetWindowFlags(r->window);
        bool active=(flags&SDL_WINDOW_INPUT_FOCUS)&&!(flags&SDL_WINDOW_MINIMIZED);
        if(!active&&!relative_mouse(r->window,false,&capture_failed)){ok=false;break;}
        if(w<=0||h<=0||(flags&SDL_WINDOW_MINIMIZED)||!ready){SDL_Delay(30);continue;}
        in.w=(float)w;in.h=(float)h;
        uint64_t now=SDL_GetTicksNS();in.dt=fminf((float)(now-last)*1e-9f,.1f);last=now;
        uint64_t acquire_start=times?SDL_GetTicksNS():0;
        SDL_GPUCommandBuffer *cmd=SDL_AcquireGPUCommandBuffer(r->gpu);
        if(!cmd){ok=false;break;}
        SDL_GPUTexture *swap=NULL;uint32_t pw=0,ph=0;
        if(!SDL_WaitAndAcquireGPUSwapchainTexture(cmd,r->window,&swap,&pw,&ph)){SDL_CancelGPUCommandBuffer(cmd);ok=false;break;}
        if(!swap){SDL_SubmitGPUCommandBuffer(cmd);SDL_Delay(10);continue;}
        Packet p={0};
        uint64_t acquired=times?SDL_GetTicksNS():0;
        bool direct=direct_present(SDL_GetGPUSwapchainTextureFormat(r->gpu,r->window),force_blit);
        ok=targets_for(r,pw,ph,!direct);
        // Only consume accumulated motion when Rust will get a frame.
        in.mouseCaptured=active&&SDL_GetWindowRelativeMouseMode(r->window);
        if(in.mouseCaptured){
            in.x=in.y=-1;
            SDL_GetRelativeMouseState(&in.mouseDx,&in.mouseDy);
        }else if(!in.pressed&&!in.rightPressed&&!in.hits[139])SDL_GetMouseState(&in.x,&in.y);
        uint64_t cb_start=times?SDL_GetTicksNS():0;
        ok=ok&&cb(ctx,&in,&p,r->adv);
        uint64_t cb_done=times?SDL_GetTicksNS():0;
        ok=relative_mouse(r->window,ok&&active&&p.captureMouse,&capture_failed)&&ok;
        ok=ok&&render_to(r,cmd,&p,&in,direct?swap:NULL);
        reset_edges(&in);
        if(ok&&!direct)blit_present(r,cmd,swap,pw,ph);
        // Once acquired, the swapchain belongs to this command; submit even
        // on a failed callback so SDL can retire and release it correctly.
        uint64_t encoded=times?SDL_GetTicksNS():0;
        ok=SDL_SubmitGPUCommandBuffer(cmd)&&ok;
        if(times&&ok){
            uint64_t end=SDL_GetTicksNS();
            times[frames]=(struct WindowTime){end-begin,acquired-acquire_start,cb_done-cb_start,encoded-cb_done,end-encoded,pw,ph,(int)p.scene[2]};
        }
        s->width=pw;s->height=ph;s->pointsWide=w;s->pointsHigh=h;
        if(exercise&&ok)ok=check_submit(&check,r->window,frames,w,h,pw,ph);
        if(ok&&limit&&++frames>=limit){fprintf(stderr,"Presented %lu Vulkan smoke frames\n",frames);running=false;}
    }
    ok=relative_mouse(r->window,false,&capture_failed)&&ok;
    if(exercise&&frames!=limit)ok=false;
    if(times&&ok)for(unsigned long i=0;i<frames;i++){
        struct WindowTime t=times[i];
        fprintf(stderr,"window_ns,%lu,%u,%u,%d,%llu,%llu,%llu,%llu,%llu\n",i,t.w,t.h,t.scene,
            (unsigned long long)t.loop,(unsigned long long)t.acquire,(unsigned long long)t.callback,
            (unsigned long long)t.encode,(unsigned long long)t.submit);
    }
    free(times);SDL_StopTextInput(r->window);return ok;
}
bool kl_run_with_assets(void *ctx,Callback cb,const char *title,Surface *s,uint32_t mode,const RenderAssets *assets){
    if(getenv("ASTRAL_EXPLORERS_PROFILE")){fprintf(stderr,"Metal frame profiler is not supported by the Vulkan backend yet\n");return false;}
    SDL_SetMainReady();
    if(!SDL_Init(SDL_INIT_VIDEO))return fail("SDL video");
    Renderer r={0};r.force_sky=mode==ReplayOutput;
    // Replay deliberately stresses uploads of the full immutable recording.
    // The force flag is also a matched live-capture measurement control.
    r.force_scenery_uploads=mode==ReplayOutput||getenv("ASTRAL_EXPLORERS_FORCE_SCENERY_UPLOADS")!=NULL;
    r.force_fresh_scenery_staging=getenv("ASTRAL_EXPLORERS_FORCE_FRESH_SCENERY_STAGING")!=NULL;
    r.force_full_thumbnails=getenv("ASTRAL_EXPLORERS_FORCE_FULL_THUMBNAILS")!=NULL;
    r.force_full_ui_uploads=mode==ReplayOutput||getenv("ASTRAL_EXPLORERS_FORCE_FULL_UI_UPLOADS")!=NULL;
    bool ok=false;
    if(!terrain_index(&r.terrain,assets)){fail("terrain assets");goto done;}
    if(mode==WindowOutput){
        r.window=SDL_CreateWindow(title,s->width,s->height,SDL_WINDOW_RESIZABLE|SDL_WINDOW_HIGH_PIXEL_DENSITY);
        if(!r.window){fail("window");goto done;}
        SDL_SetWindowMinimumSize(r.window,1050,680);
    }
    if(!setup(&r))goto done;
    ok=mode==WindowOutput?window_loop(&r,ctx,cb,s):capture(&r,ctx,cb,title,s,mode);
done:
    if(r.gpu){
        SDL_WaitForGPUIdle(r.gpu);
        release_scenery_stage(&r);
        thumbnail_cache_clear(&r);
        clear_ui_ranges(&r);
        for(int i=0;i<PIPE_COUNT;i++)if(r.pipelines[i])SDL_ReleaseGPUGraphicsPipeline(r.gpu,r.pipelines[i]);
        if(r.sky_compute)SDL_ReleaseGPUComputePipeline(r.gpu,r.sky_compute);
#ifdef EMPTY_SKY_TEST_PATH
        release_empty_sky(&r);
#endif
        for(int i=0;i<TEX_COUNT;i++)release_texture(&r,&r.tex[i]);
        for(int i=0;i<TerrainResident;i++){
            release_texture(&r,&r.terrain_maps[i]);
            release_texture(&r,&r.slopes[i]);
        }
        release_texture(&r,&r.color);release_texture(&r,&r.msaa);release_texture(&r,&r.depth);
        release_texture(&r,&r.opaque_color);
        for(int i=0;i<BUF_COUNT;i++)if(r.buf[i])SDL_ReleaseGPUBuffer(r.gpu,r.buf[i]);
        if(r.clamp)SDL_ReleaseGPUSampler(r.gpu,r.clamp);
        if(r.repeat)SDL_ReleaseGPUSampler(r.gpu,r.repeat);
        if(r.globe)SDL_ReleaseGPUSampler(r.gpu,r.globe);
        if(r.window)SDL_ReleaseWindowFromGPUDevice(r.gpu,r.window);
        SDL_DestroyGPUDevice(r.gpu);
    }
    if(r.window)SDL_DestroyWindow(r.window);
    SDL_QuitSubSystem(SDL_INIT_VIDEO);return ok;
}
