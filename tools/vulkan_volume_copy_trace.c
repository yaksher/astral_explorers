// Diagnostic Linux interposer: actual app-side SDL copy arguments and submit
// boundaries. Internal backend Vulkan calls are not asserted by this trace.
#define _GNU_SOURCE
#include <SDL3/SDL.h>
#include <dlfcn.h>
#include <stdio.h>
static unsigned calls,submits;
void SDL_CopyGPUTextureToTexture(SDL_GPUCopyPass *pass,const SDL_GPUTextureLocation *src,
                                 const SDL_GPUTextureLocation *dst,Uint32 w,Uint32 h,Uint32 d,bool cycle){
    static void (*real)(SDL_GPUCopyPass *,const SDL_GPUTextureLocation *,const SDL_GPUTextureLocation *,Uint32,Uint32,Uint32,bool);
    if(!real)real=dlsym(RTLD_NEXT,"SDL_CopyGPUTextureToTexture");
    fprintf(stderr,"app-copy,%u,after-submit,%u,mip,%u,%u,extent,%u,%u,%u,cycle,%d\n",
            calls++,submits,src->mip_level,dst->mip_level,w,h,d,cycle);
    real(pass,src,dst,w,h,d,cycle);
}
bool SDL_SubmitGPUCommandBuffer(SDL_GPUCommandBuffer *cmd){
    static bool (*real)(SDL_GPUCommandBuffer *);
    if(!real)real=dlsym(RTLD_NEXT,"SDL_SubmitGPUCommandBuffer");
    fprintf(stderr,"app-submit,%u,copy-count,%u\n",++submits,calls);
    return real(cmd);
}
