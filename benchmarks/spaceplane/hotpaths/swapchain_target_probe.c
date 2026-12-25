// Minimal actual SDL Vulkan swapchain format and write-only resolve preflight.
#define SDL_MAIN_HANDLED
#include <SDL3/SDL.h>
#include <SDL3/SDL_main.h>
#include <stdio.h>

int main(void){
    SDL_SetMainReady();
    if(!SDL_Init(SDL_INIT_VIDEO))return 1;
    SDL_Window *window=SDL_CreateWindow("Vulkan target probe",320,240,0);
    SDL_GPUDevice *gpu=SDL_CreateGPUDevice(SDL_GPU_SHADERFORMAT_SPIRV,true,"vulkan");
    bool ok=false,claimed=false;
    if(!window||!gpu||!SDL_ClaimWindowForGPUDevice(gpu,window))goto done;
    claimed=true;
    SDL_GPUTextureFormat fmt=SDL_GetGPUSwapchainTextureFormat(gpu,window);
    printf("driver=%s format=%d compatible_BGRA8_UNORM=%d\n",SDL_GetGPUDeviceDriver(gpu),fmt,fmt==SDL_GPU_TEXTUREFORMAT_B8G8R8A8_UNORM);
    if(fmt!=SDL_GPU_TEXTUREFORMAT_B8G8R8A8_UNORM){puts("format requires old blit path");ok=true;goto done;}
    for(int i=0;i<2;i++){
        if(i){
            if(!SDL_GPUTextureSupportsSampleCount(gpu,fmt,SDL_GPU_SAMPLECOUNT_4))goto done;
            if(!SDL_SetWindowSize(window,640,360))goto done;
            SDL_PumpEvents();
        }
        SDL_GPUCommandBuffer *cmd=SDL_AcquireGPUCommandBuffer(gpu);
        SDL_GPUTexture *swap=NULL,*msaa=NULL;Uint32 w=0,h=0;
        if(!cmd)goto done;
        if(!SDL_WaitAndAcquireGPUSwapchainTexture(cmd,window,&swap,&w,&h)){
            SDL_CancelGPUCommandBuffer(cmd);goto done;
        }
        if(!swap){SDL_SubmitGPUCommandBuffer(cmd);goto done;}
        if(i){
            SDL_GPUTextureCreateInfo ci={.type=SDL_GPU_TEXTURETYPE_2D,.format=fmt,.usage=SDL_GPU_TEXTUREUSAGE_COLOR_TARGET,
                .width=w,.height=h,.layer_count_or_depth=1,.num_levels=1,.sample_count=SDL_GPU_SAMPLECOUNT_4};
            msaa=SDL_CreateGPUTexture(gpu,&ci);
            if(!msaa){SDL_SubmitGPUCommandBuffer(cmd);goto done;}
        }
        SDL_GPUColorTargetInfo color={.texture=i?msaa:swap,.clear_color={.2f,.4f,.6f,1},.load_op=SDL_GPU_LOADOP_CLEAR,
            .store_op=i?SDL_GPU_STOREOP_RESOLVE:SDL_GPU_STOREOP_STORE,.resolve_texture=i?swap:NULL,
            .cycle=i!=0,.cycle_resolve_texture=false};
        SDL_GPURenderPass *pass=SDL_BeginGPURenderPass(cmd,&color,1,NULL);
        if(pass)SDL_EndGPURenderPass(pass);
        bool submitted=SDL_SubmitGPUCommandBuffer(cmd);
        bool complete=submitted&&SDL_WaitForGPUIdle(gpu);
        if(msaa)SDL_ReleaseGPUTexture(gpu,msaa);
        if(!pass||!complete)goto done;
        printf("actual %dx clear/resolve submission %ux%u passed\n",i?4:1,w,h);
    }
    ok=true;
done:
    if(!ok)fprintf(stderr,"%s\n",SDL_GetError());
    if(gpu){
        SDL_WaitForGPUIdle(gpu);
        if(claimed)SDL_ReleaseWindowFromGPUDevice(gpu,window);
        SDL_DestroyGPUDevice(gpu);
    }
    if(window)SDL_DestroyWindow(window);
    SDL_Quit();return ok?0:1;
}
