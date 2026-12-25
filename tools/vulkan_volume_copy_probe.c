// Generic SDL Vulkan 3D texture relocation/copy isolation.
// No game, shaders, terrain, vehicle or simulation. Keep two neutral
// 96^3 RGBA32F mip chains resident while resizing MSAA color/depth
// targets. Compare direct mip uploads against explicit side-sized
// one-level source copies, and check every volume word afterward.
// The caller must reject validation errors in either output stream.
#define SDL_MAIN_HANDLED
#include <SDL3/SDL.h>
#include <SDL3/SDL_main.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

enum { EDGE=96,LEVELS=7,WORD_BYTES=16 };
static uint32_t pattern(unsigned tag,unsigned level){
    return UINT32_C(0x3e800000)+(tag<<20)+(level<<16);
}
static size_t level_size(unsigned level){
    size_t side=EDGE>>level;return side*side*side*WORD_BYTES;
}
static size_t total_size(void){
    size_t n=0;for(unsigned i=0;i<LEVELS;i++)n+=level_size(i);return n;
}
static SDL_GPUTexture *volume(SDL_GPUDevice *gpu,unsigned side,unsigned levels,SDL_GPUTextureUsageFlags usage){
    SDL_GPUTextureCreateInfo ci={.type=SDL_GPU_TEXTURETYPE_3D,.format=SDL_GPU_TEXTUREFORMAT_R32G32B32A32_FLOAT,
        .usage=usage,.width=side,.height=side,.layer_count_or_depth=side,.num_levels=levels,.sample_count=SDL_GPU_SAMPLECOUNT_1};
    return SDL_CreateGPUTexture(gpu,&ci);
}
static SDL_GPUTransferBuffer *transfer(SDL_GPUDevice *gpu,SDL_GPUTransferBufferUsage usage,size_t size){
    SDL_GPUTransferBufferCreateInfo ci={.usage=usage,.size=(Uint32)size};
    return SDL_CreateGPUTransferBuffer(gpu,&ci);
}
static void release(SDL_GPUDevice *gpu,SDL_GPUTexture **t){if(*t){SDL_ReleaseGPUTexture(gpu,*t);*t=NULL;}}

static bool make_volume(SDL_GPUDevice *gpu,SDL_GPUTexture **result,unsigned tag,bool explicit_copy){
    SDL_GPUTexture *dst=volume(gpu,EDGE,LEVELS,SDL_GPU_TEXTUREUSAGE_SAMPLER);
    SDL_GPUTexture *tmp[LEVELS]={0};
    SDL_GPUTransferBuffer *upload=transfer(gpu,SDL_GPU_TRANSFERBUFFERUSAGE_UPLOAD,total_size());
    bool ok=dst&&upload;
    if(ok){
        uint32_t *data=SDL_MapGPUTransferBuffer(gpu,upload,false);
        if(!data)ok=false;
        else{
            size_t offset=0;
            for(unsigned level=0;level<LEVELS;level++){
                size_t words=level_size(level)/4;
                for(size_t j=0;j<words;j++)data[offset+j]=pattern(tag,level);
                offset+=words;
            }
            SDL_UnmapGPUTransferBuffer(gpu,upload);
        }
    }
    if(ok&&explicit_copy)
        for(unsigned i=0;i<LEVELS;i++){
            tmp[i]=volume(gpu,EDGE>>i,1,SDL_GPU_TEXTUREUSAGE_SAMPLER|SDL_GPU_TEXTUREUSAGE_COMPUTE_STORAGE_WRITE);
            if(!tmp[i]){ok=false;break;}
        }
    if(ok){
        SDL_GPUCommandBuffer *cmd=SDL_AcquireGPUCommandBuffer(gpu);
        if(!cmd)ok=false;
        else{
            SDL_GPUCopyPass *pass=SDL_BeginGPUCopyPass(cmd);
            uint32_t offset=0;
            for(unsigned level=0;level<LEVELS;level++){
                uint32_t side=EDGE>>level;
                SDL_GPUTextureTransferInfo from={.transfer_buffer=upload,.offset=offset,.pixels_per_row=side,.rows_per_layer=side};
                SDL_GPUTextureRegion to={.texture=explicit_copy?tmp[level]:dst,
                    .mip_level=explicit_copy?0:level,.w=side,.h=side,.d=side};
                SDL_UploadToGPUTexture(pass,&from,&to,false);
                offset+=(uint32_t)level_size(level);
            }
            SDL_EndGPUCopyPass(pass);
            if(explicit_copy){
                pass=SDL_BeginGPUCopyPass(cmd);
                for(unsigned level=0;level<LEVELS;level++){
                    uint32_t side=EDGE>>level;
                    SDL_GPUTextureLocation from={.texture=tmp[level]},to={.texture=dst,.mip_level=level};
                    fprintf(stderr,"app volume copy tag=%u mip=%u extent=%ux%ux%u\n",tag,level,side,side,side);
                    SDL_CopyGPUTextureToTexture(pass,&from,&to,side,side,side,false);
                }
                SDL_EndGPUCopyPass(pass);
            }
            for(unsigned i=0;i<LEVELS;i++)release(gpu,&tmp[i]);
            ok=SDL_SubmitGPUCommandBuffer(cmd)&&SDL_WaitForGPUIdle(gpu);
        }
    }
    for(unsigned i=0;i<LEVELS;i++)release(gpu,&tmp[i]);
    if(upload)SDL_ReleaseGPUTransferBuffer(gpu,upload);
    if(ok)*result=dst;else release(gpu,&dst);
    return ok;
}

static bool verify_volume(SDL_GPUDevice *gpu,SDL_GPUTexture *t,unsigned tag){
    SDL_GPUTransferBuffer *read=transfer(gpu,SDL_GPU_TRANSFERBUFFERUSAGE_DOWNLOAD,total_size());
    SDL_GPUCommandBuffer *cmd=SDL_AcquireGPUCommandBuffer(gpu);
    if(!read||!cmd){if(cmd)SDL_CancelGPUCommandBuffer(cmd);if(read)SDL_ReleaseGPUTransferBuffer(gpu,read);return false;}
    SDL_GPUCopyPass *pass=SDL_BeginGPUCopyPass(cmd);
    uint32_t offset=0;
    for(unsigned level=0;level<LEVELS;level++){
        uint32_t side=EDGE>>level;
        SDL_GPUTextureRegion from={.texture=t,.mip_level=level,.w=side,.h=side,.d=side};
        SDL_GPUTextureTransferInfo to={.transfer_buffer=read,.offset=offset,.pixels_per_row=side,.rows_per_layer=side};
        SDL_DownloadFromGPUTexture(pass,&from,&to);offset+=(uint32_t)level_size(level);
    }
    SDL_EndGPUCopyPass(pass);
    SDL_GPUFence *fence=SDL_SubmitGPUCommandBufferAndAcquireFence(cmd);
    bool ok=fence&&SDL_WaitForGPUFences(gpu,true,&fence,1);
    if(fence)SDL_ReleaseGPUFence(gpu,fence);
    if(ok){
        const uint32_t *p=SDL_MapGPUTransferBuffer(gpu,read,false);
        ok=p!=NULL;
        size_t off=0;
        for(unsigned level=0;ok&&level<LEVELS;level++){
            size_t words=level_size(level)/4;
            for(size_t j=0;j<words;j++)if(p[off+j]!=pattern(tag,level)){ok=false;break;}
            off+=words;
        }
        if(p)SDL_UnmapGPUTransferBuffer(gpu,read);
    }
    SDL_ReleaseGPUTransferBuffer(gpu,read);
    printf("neutral volume tag=%u all mip words %s\n",tag,ok?"exact":"mismatch");
    return ok;
}

typedef struct { SDL_GPUTexture *color,*msaa,*depth;unsigned w,h; } Targets;
static SDL_GPUTexture *target(SDL_GPUDevice *gpu,unsigned w,unsigned h,SDL_GPUTextureFormat fmt,SDL_GPUTextureUsageFlags usage,SDL_GPUSampleCount samples){
    SDL_GPUTextureCreateInfo ci={.type=SDL_GPU_TEXTURETYPE_2D,.format=fmt,.usage=usage,
        .width=w,.height=h,.layer_count_or_depth=1,.num_levels=1,.sample_count=samples};
    return SDL_CreateGPUTexture(gpu,&ci);
}
static void clear_targets(SDL_GPUDevice *gpu,Targets *t){
    release(gpu,&t->color);release(gpu,&t->msaa);release(gpu,&t->depth);t->w=t->h=0;
}
static bool resize_targets(SDL_GPUDevice *gpu,Targets *t,unsigned w,unsigned h,SDL_GPUSampleCount samples){
    if(t->w==w&&t->h==h)return true;
    clear_targets(gpu,t);
    t->color=target(gpu,w,h,SDL_GPU_TEXTUREFORMAT_B8G8R8A8_UNORM,SDL_GPU_TEXTUREUSAGE_COLOR_TARGET|SDL_GPU_TEXTUREUSAGE_SAMPLER,SDL_GPU_SAMPLECOUNT_1);
    t->depth=target(gpu,w,h,SDL_GPU_TEXTUREFORMAT_D32_FLOAT,SDL_GPU_TEXTUREUSAGE_DEPTH_STENCIL_TARGET,samples);
    if(samples!=SDL_GPU_SAMPLECOUNT_1)t->msaa=target(gpu,w,h,SDL_GPU_TEXTUREFORMAT_B8G8R8A8_UNORM,SDL_GPU_TEXTUREUSAGE_COLOR_TARGET,samples);
    if(!t->color||!t->depth||(samples!=SDL_GPU_SAMPLECOUNT_1&&!t->msaa))return false;
    t->w=w;t->h=h;return true;
}
static bool resize_frames(SDL_GPUDevice *gpu,SDL_Window *window,Targets *t,SDL_GPUSampleCount samples,unsigned rounds){
    for(unsigned i=0;i<rounds*4;i++){
        unsigned phase=i%4,w=phase==1?1280:1080,h=phase==1?800:720;
        if(!SDL_SetWindowSize(window,(int)w,(int)h))return false;
        SDL_PumpEvents();
        SDL_GPUCommandBuffer *cmd=SDL_AcquireGPUCommandBuffer(gpu);
        if(!cmd)return false;
        SDL_GPUTexture *swap=NULL;Uint32 pw=0,ph=0;
        if(!SDL_WaitAndAcquireGPUSwapchainTexture(cmd,window,&swap,&pw,&ph)){SDL_CancelGPUCommandBuffer(cmd);return false;}
        if(!swap){SDL_SubmitGPUCommandBuffer(cmd);return false;}
        if(!resize_targets(gpu,t,pw,ph,samples)){SDL_SubmitGPUCommandBuffer(cmd);return false;}
        SDL_GPUColorTargetInfo color={.texture=t->msaa?t->msaa:t->color,.clear_color={.1f,.2f,.3f,1},
            .load_op=SDL_GPU_LOADOP_CLEAR,.store_op=t->msaa?SDL_GPU_STOREOP_RESOLVE:SDL_GPU_STOREOP_STORE,
            .resolve_texture=t->msaa?t->color:NULL,.cycle=true,.cycle_resolve_texture=t->msaa!=NULL};
        SDL_GPUDepthStencilTargetInfo depth={.texture=t->depth,.clear_depth=0,.load_op=SDL_GPU_LOADOP_CLEAR,
            .store_op=SDL_GPU_STOREOP_DONT_CARE,.stencil_load_op=SDL_GPU_LOADOP_DONT_CARE,
            .stencil_store_op=SDL_GPU_STOREOP_DONT_CARE,.cycle=true};
        SDL_GPURenderPass *pass=SDL_BeginGPURenderPass(cmd,&color,1,&depth);
        if(!pass){SDL_SubmitGPUCommandBuffer(cmd);return false;}
        SDL_EndGPURenderPass(pass);
        SDL_GPUBlitInfo blit={.source={.texture=t->color,.w=pw,.h=ph},.destination={.texture=swap,.w=pw,.h=ph},
            .load_op=SDL_GPU_LOADOP_DONT_CARE,.filter=SDL_GPU_FILTER_NEAREST};
        SDL_BlitGPUTexture(cmd,&blit);
        fprintf(stderr,"neutral resize submit %u %ux%u\n",i,pw,ph);
        if(!SDL_SubmitGPUCommandBuffer(cmd))return false;
    }
    return SDL_WaitForGPUIdle(gpu);
}

int main(int argc,char **argv){
    if(argc!=4|| (strcmp(argv[1],"copy")&&strcmp(argv[1],"direct")) ||
       (strcmp(argv[2],"1")&&strcmp(argv[2],"4"))){fprintf(stderr,"usage: volume-probe copy|direct 1|4 ROUNDS\n");return 1;}
    char *end=NULL;unsigned long rounds=strtoul(argv[3],&end,10);
    if(!*argv[3]||*end||!rounds||rounds>4)return 1;
    SDL_GPUSampleCount samples=!strcmp(argv[2],"4")?SDL_GPU_SAMPLECOUNT_4:SDL_GPU_SAMPLECOUNT_1;
    bool copy=!strcmp(argv[1],"copy");
    SDL_SetMainReady();
    if(!SDL_Init(SDL_INIT_VIDEO))return 1;
    SDL_Window *window=SDL_CreateWindow("Neutral mip volume probe",1080,720,SDL_WINDOW_RESIZABLE);
    SDL_GPUDevice *gpu=SDL_CreateGPUDevice(SDL_GPU_SHADERFORMAT_SPIRV,true,"vulkan");
    SDL_GPUTexture *v[2]={0};
    Targets t={0};bool claimed=false,ok=false;
    if(!window||!gpu||!SDL_ClaimWindowForGPUDevice(gpu,window))goto done;
    claimed=true;
    if(!SDL_GPUTextureSupportsSampleCount(gpu,SDL_GPU_TEXTUREFORMAT_B8G8R8A8_UNORM,samples)||
       !SDL_GPUTextureSupportsSampleCount(gpu,SDL_GPU_TEXTUREFORMAT_D32_FLOAT,samples))goto done;
    ok=make_volume(gpu,&v[0],0,copy)&&make_volume(gpu,&v[1],1,copy)&&
       verify_volume(gpu,v[0],0)&&verify_volume(gpu,v[1],1)&&
       resize_frames(gpu,window,&t,samples,(unsigned)rounds)&&
       verify_volume(gpu,v[0],0)&&verify_volume(gpu,v[1],1);
done:
    if(!ok)fprintf(stderr,"probe failed: %s\n",SDL_GetError());
    if(gpu){
        SDL_WaitForGPUIdle(gpu);clear_targets(gpu,&t);
        release(gpu,&v[0]);release(gpu,&v[1]);
        if(claimed)SDL_ReleaseWindowFromGPUDevice(gpu,window);
        SDL_DestroyGPUDevice(gpu);
    }
    if(window)SDL_DestroyWindow(window);
    SDL_Quit();return ok?0:1;
}
