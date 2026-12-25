// Linux actual window path probe. Observe only references to the acquired
// write-only swapchain target, never read it or retain it past submission.
#define _GNU_SOURCE
#include <SDL3/SDL.h>
#include <dlfcn.h>
#include <stdio.h>

static _Thread_local SDL_GPUTexture *swap;
static _Thread_local SDL_GPUTextureFormat format;
static _Thread_local unsigned stores,resolves,blits,bad,frame;
static _Thread_local bool in_blit;

bool SDL_WaitAndAcquireGPUSwapchainTexture(SDL_GPUCommandBuffer *cmd,SDL_Window *window,
                                           SDL_GPUTexture **out,Uint32 *w,Uint32 *h){
    static bool (*real)(SDL_GPUCommandBuffer *,SDL_Window *,SDL_GPUTexture **,Uint32 *,Uint32 *);
    if(!real)real=dlsym(RTLD_NEXT,"SDL_WaitAndAcquireGPUSwapchainTexture");
    bool ok=real(cmd,window,out,w,h);
    swap=ok?*out:NULL;format=SDL_GPU_TEXTUREFORMAT_INVALID;stores=resolves=blits=bad=0;
    return ok;
}
SDL_GPUTextureFormat SDL_GetGPUSwapchainTextureFormat(SDL_GPUDevice *gpu,SDL_Window *window){
    static SDL_GPUTextureFormat (*real)(SDL_GPUDevice *,SDL_Window *);
    if(!real)real=dlsym(RTLD_NEXT,"SDL_GetGPUSwapchainTextureFormat");
    SDL_GPUTextureFormat f=real(gpu,window);
    if(swap)format=f;
    return f;
}
SDL_GPURenderPass *SDL_BeginGPURenderPass(SDL_GPUCommandBuffer *cmd,const SDL_GPUColorTargetInfo *color,
                                        Uint32 n,const SDL_GPUDepthStencilTargetInfo *depth){
    static SDL_GPURenderPass *(*real)(SDL_GPUCommandBuffer *,const SDL_GPUColorTargetInfo *,Uint32,const SDL_GPUDepthStencilTargetInfo *);
    if(!real)real=dlsym(RTLD_NEXT,"SDL_BeginGPURenderPass");
    if(swap&&!in_blit)for(Uint32 i=0;i<n;i++){
        if(color[i].texture==swap){
            stores++;
            bad+=color[i].cycle||color[i].store_op!=SDL_GPU_STOREOP_STORE||color[i].load_op!=SDL_GPU_LOADOP_CLEAR;
        }
        if(color[i].resolve_texture==swap){
            resolves++;
            bad+=color[i].cycle_resolve_texture||color[i].store_op!=SDL_GPU_STOREOP_RESOLVE;
        }
    }
    return real(cmd,color,n,depth);
}
void SDL_BlitGPUTexture(SDL_GPUCommandBuffer *cmd,const SDL_GPUBlitInfo *blit){
    static void (*real)(SDL_GPUCommandBuffer *,const SDL_GPUBlitInfo *);
    if(!real)real=dlsym(RTLD_NEXT,"SDL_BlitGPUTexture");
    if(swap){
        if(blit->destination.texture==swap){blits++;bad+=blit->cycle;}
        bad+=blit->source.texture==swap;
    }
    bool prior=in_blit;in_blit=true;
    real(cmd,blit);
    in_blit=prior;
}
bool SDL_SubmitGPUCommandBuffer(SDL_GPUCommandBuffer *cmd){
    static bool (*real)(SDL_GPUCommandBuffer *);
    if(!real)real=dlsym(RTLD_NEXT,"SDL_SubmitGPUCommandBuffer");
    bool ok=real(cmd);
    if(swap){
        fprintf(stderr,"present_path,%u,%u,%u,%u,%u,%u,%u\n",frame++,format,stores,resolves,blits,bad,ok);
        swap=NULL;
    }
    return ok;
}
