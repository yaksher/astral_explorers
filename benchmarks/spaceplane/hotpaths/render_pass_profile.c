// Linux diagnostic: actual command encoding CPU, not raster or fence
// time. Each pass is timed as a whole to avoid clock calls per draw.
// Uniform redundancy is byte-equal within the same command buffer/slot.
#define _GNU_SOURCE
#include <SDL3/SDL.h>
#include <dlfcn.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <time.h>

typedef struct { unsigned n;unsigned char bytes[368]; } Uniform;
typedef struct {
    uint64_t begin,pass_begin,render,copy,compute;
    unsigned draws,pipelines,uniforms,uniform_bytes,duplicates,duplicate_bytes;
    unsigned render_passes,copy_passes,compute_passes;
    bool downloaded;
    Uniform uniform[3][4];
} Sample;
static _Thread_local Sample s;
static _Thread_local unsigned frame;

static uint64_t tick(void){
    struct timespec t;
    clock_gettime(CLOCK_THREAD_CPUTIME_ID,&t);
    return (uint64_t)t.tv_sec*1000000000u+(uint64_t)t.tv_nsec;
}

SDL_GPUCommandBuffer *SDL_AcquireGPUCommandBuffer(SDL_GPUDevice *device){
    static SDL_GPUCommandBuffer *(*real)(SDL_GPUDevice *);
    if(!real)real=dlsym(RTLD_NEXT,"SDL_AcquireGPUCommandBuffer");
    s=(Sample){0};s.begin=tick();return real(device);
}
SDL_GPURenderPass *SDL_BeginGPURenderPass(SDL_GPUCommandBuffer *cmd,
                 const SDL_GPUColorTargetInfo *color,Uint32 n,const SDL_GPUDepthStencilTargetInfo *depth){
    static SDL_GPURenderPass *(*real)(SDL_GPUCommandBuffer *,const SDL_GPUColorTargetInfo *,Uint32,const SDL_GPUDepthStencilTargetInfo *);
    if(!real)real=dlsym(RTLD_NEXT,"SDL_BeginGPURenderPass");
    s.pass_begin=tick();s.render_passes++;
    return real(cmd,color,n,depth);
}
void SDL_EndGPURenderPass(SDL_GPURenderPass *pass){
    static void (*real)(SDL_GPURenderPass *);
    if(!real)real=dlsym(RTLD_NEXT,"SDL_EndGPURenderPass");
    real(pass);s.render+=tick()-s.pass_begin;
}
SDL_GPUCopyPass *SDL_BeginGPUCopyPass(SDL_GPUCommandBuffer *cmd){
    static SDL_GPUCopyPass *(*real)(SDL_GPUCommandBuffer *);
    if(!real)real=dlsym(RTLD_NEXT,"SDL_BeginGPUCopyPass");
    s.pass_begin=tick();s.copy_passes++;return real(cmd);
}
void SDL_EndGPUCopyPass(SDL_GPUCopyPass *pass){
    static void (*real)(SDL_GPUCopyPass *);
    if(!real)real=dlsym(RTLD_NEXT,"SDL_EndGPUCopyPass");
    real(pass);s.copy+=tick()-s.pass_begin;
}
SDL_GPUComputePass *SDL_BeginGPUComputePass(SDL_GPUCommandBuffer *cmd,
                       const SDL_GPUStorageTextureReadWriteBinding *textures,Uint32 nt,
                       const SDL_GPUStorageBufferReadWriteBinding *buffers,Uint32 nb){
    static SDL_GPUComputePass *(*real)(SDL_GPUCommandBuffer *,const SDL_GPUStorageTextureReadWriteBinding *,Uint32,const SDL_GPUStorageBufferReadWriteBinding *,Uint32);
    if(!real)real=dlsym(RTLD_NEXT,"SDL_BeginGPUComputePass");
    s.pass_begin=tick();s.compute_passes++;return real(cmd,textures,nt,buffers,nb);
}
void SDL_EndGPUComputePass(SDL_GPUComputePass *pass){
    static void (*real)(SDL_GPUComputePass *);
    if(!real)real=dlsym(RTLD_NEXT,"SDL_EndGPUComputePass");
    real(pass);s.compute+=tick()-s.pass_begin;
}
void SDL_BindGPUGraphicsPipeline(SDL_GPURenderPass *pass,SDL_GPUGraphicsPipeline *pipe){
    static void (*real)(SDL_GPURenderPass *,SDL_GPUGraphicsPipeline *);
    if(!real)real=dlsym(RTLD_NEXT,"SDL_BindGPUGraphicsPipeline");
    s.pipelines++;real(pass,pipe);
}
void SDL_DrawGPUPrimitives(SDL_GPURenderPass *pass,Uint32 n,Uint32 inst,Uint32 first,Uint32 firstinst){
    static void (*real)(SDL_GPURenderPass *,Uint32,Uint32,Uint32,Uint32);
    if(!real)real=dlsym(RTLD_NEXT,"SDL_DrawGPUPrimitives");
    s.draws++;real(pass,n,inst,first,firstinst);
}
void SDL_DrawGPUIndexedPrimitives(SDL_GPURenderPass *pass,Uint32 n,Uint32 inst,Uint32 first,Sint32 offset,Uint32 firstinst){
    static void (*real)(SDL_GPURenderPass *,Uint32,Uint32,Uint32,Sint32,Uint32);
    if(!real)real=dlsym(RTLD_NEXT,"SDL_DrawGPUIndexedPrimitives");
    s.draws++;real(pass,n,inst,first,offset,firstinst);
}
static void uniform(unsigned stage,Uint32 slot,const void *data,Uint32 n){
    s.uniforms++;s.uniform_bytes+=n;
    if(slot>=4)return;
    Uniform *u=&s.uniform[stage][slot];
    if(n==0||n>sizeof(u->bytes)){u->n=0;return;}
    if(u->n==n&&!memcmp(u->bytes,data,n)){
        s.duplicates++;s.duplicate_bytes+=n;
    }else{u->n=n;memcpy(u->bytes,data,n);}
}
#define UNIFORM(stage,k) \
void SDL_PushGPU##stage##UniformData(SDL_GPUCommandBuffer *cmd,Uint32 slot,const void *data,Uint32 n){ \
    static void (*real)(SDL_GPUCommandBuffer *,Uint32,const void *,Uint32); \
    if(!real)real=dlsym(RTLD_NEXT,"SDL_PushGPU" #stage "UniformData"); \
    uniform(k,slot,data,n);real(cmd,slot,data,n); \
}
UNIFORM(Vertex,0)
UNIFORM(Fragment,1)
UNIFORM(Compute,2)

void SDL_DownloadFromGPUTexture(SDL_GPUCopyPass *pass,const SDL_GPUTextureRegion *src,const SDL_GPUTextureTransferInfo *dst){
    static void (*real)(SDL_GPUCopyPass *,const SDL_GPUTextureRegion *,const SDL_GPUTextureTransferInfo *);
    if(!real)real=dlsym(RTLD_NEXT,"SDL_DownloadFromGPUTexture");
    s.downloaded=true;real(pass,src,dst);
}
SDL_GPUFence *SDL_SubmitGPUCommandBufferAndAcquireFence(SDL_GPUCommandBuffer *cmd){
    static SDL_GPUFence *(*real)(SDL_GPUCommandBuffer *);
    if(!real)real=dlsym(RTLD_NEXT,"SDL_SubmitGPUCommandBufferAndAcquireFence");
    uint64_t before=tick();
    SDL_GPUFence *fence=real(cmd);
    uint64_t end=tick();
    if(s.downloaded)
        fprintf(stderr,"render_pass,%u,%u,%u,%u,%u,%u,%u,%u,%u,%u,%llu,%llu,%llu,%llu,%llu\n",
            frame++,s.render_passes,s.copy_passes,s.compute_passes,s.draws,s.pipelines,s.uniforms,s.uniform_bytes,s.duplicates,s.duplicate_bytes,
            (unsigned long long)s.render,(unsigned long long)s.copy,(unsigned long long)s.compute,
            (unsigned long long)(end-before),(unsigned long long)(end-s.begin));
    return fence;
}
