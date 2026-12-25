/* Standalone neutral compute readback: one texture, one transfer buffer,
 * one pipeline allocated once; reuse all of them for 32 independent passes.
 * No Rust game, native host callback, scene motion or simulation. */
#define _POSIX_C_SOURCE 200809L
#include <SDL3/SDL.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <stdint.h>
#include <time.h>

enum { W=256, H=8, REPEATS=32, WORDS=W*H*4 };
static float first[WORDS];
static uint64_t ticks[REPEATS];
static uint64_t cpu_ns(void){
    struct timespec t;
    if(clock_gettime(CLOCK_THREAD_CPUTIME_ID,&t))return 0;
    return (uint64_t)t.tv_sec*1000000000u+(uint64_t)t.tv_nsec;
}
static int cmp_u64(const void *a,const void *b){
    uint64_t x=*(const uint64_t*)a,y=*(const uint64_t*)b;
    return (x>y)-(x<y);
}
int main(int argc,char **argv){
    if(argc!=3){fprintf(stderr,"usage: %s shader.spv output.f32\n",argv[0]);return 1;}
    bool ok=false; size_t bytes=0;
    void *code=SDL_LoadFile(argv[1],&bytes);
    SDL_GPUDevice *gpu=NULL;
    SDL_GPUComputePipeline *pipe=NULL;
    SDL_GPUTexture *tex=NULL;
    SDL_GPUTransferBuffer *read=NULL;
    FILE *out=NULL;
    if(!code||!bytes||!SDL_Init(SDL_INIT_VIDEO))goto done;
    gpu=SDL_CreateGPUDevice(SDL_GPU_SHADERFORMAT_SPIRV,true,"vulkan");
    if(!gpu)goto done;
    SDL_GPUComputePipelineCreateInfo ci={.code_size=bytes,.code=code,.entrypoint="main",
        .format=SDL_GPU_SHADERFORMAT_SPIRV,.num_readwrite_storage_textures=1,
        .threadcount_x=8,.threadcount_y=8,.threadcount_z=1};
    pipe=SDL_CreateGPUComputePipeline(gpu,&ci);
    SDL_GPUTextureCreateInfo ti={.type=SDL_GPU_TEXTURETYPE_2D,.format=SDL_GPU_TEXTUREFORMAT_R32G32B32A32_FLOAT,
        .usage=SDL_GPU_TEXTUREUSAGE_COMPUTE_STORAGE_WRITE,.width=W,.height=H,
        .layer_count_or_depth=1,.num_levels=1,.sample_count=SDL_GPU_SAMPLECOUNT_1};
    tex=SDL_CreateGPUTexture(gpu,&ti);
    SDL_GPUTransferBufferCreateInfo bi={.usage=SDL_GPU_TRANSFERBUFFERUSAGE_DOWNLOAD,.size=sizeof first};
    read=SDL_CreateGPUTransferBuffer(gpu,&bi);
    if(!pipe||!tex||!read)goto done;
    for(unsigned i=0;i<REPEATS;i++){
        uint64_t begin=cpu_ns();
        SDL_GPUCommandBuffer *cmd=SDL_AcquireGPUCommandBuffer(gpu);
        if(!cmd)goto done;
        SDL_GPUStorageTextureReadWriteBinding binding={.texture=tex};
        SDL_GPUComputePass *pass=SDL_BeginGPUComputePass(cmd,&binding,1,NULL,0);
        if(!pass){SDL_CancelGPUCommandBuffer(cmd);goto done;}
        SDL_BindGPUComputePipeline(pass,pipe);
        SDL_DispatchGPUCompute(pass,W/8,H/8,1);
        SDL_EndGPUComputePass(pass);
        SDL_GPUCopyPass *copy=SDL_BeginGPUCopyPass(cmd);
        if(!copy){SDL_CancelGPUCommandBuffer(cmd);goto done;}
        SDL_GPUTextureRegion from={.texture=tex,.w=W,.h=H,.d=1};
        SDL_GPUTextureTransferInfo to={.transfer_buffer=read,.pixels_per_row=W,.rows_per_layer=H};
        SDL_DownloadFromGPUTexture(copy,&from,&to);SDL_EndGPUCopyPass(copy);
        SDL_GPUFence *fence=SDL_SubmitGPUCommandBufferAndAcquireFence(cmd);
        if(!fence)goto done;
        bool waited=SDL_WaitForGPUFences(gpu,true,&fence,1);
        SDL_ReleaseGPUFence(gpu,fence);
        if(!waited)goto done;
        const void *map=SDL_MapGPUTransferBuffer(gpu,read,false);
        if(!map)goto done;
        bool identical=true;
        if(i==0)memcpy(first,map,sizeof first);
        else identical=memcmp(first,map,sizeof first)==0;
        SDL_UnmapGPUTransferBuffer(gpu,read);
        if(!identical){fprintf(stderr,"readback differed at %u\n",i);goto done;}
        ticks[i]=cpu_ns()-begin;
    }
    if(!(out=fopen(argv[2],"wb")))goto done;
    if(fwrite(first,1,sizeof first,out)!=sizeof first)goto done;
    ok=true;
    qsort(ticks+1,REPEATS-1,sizeof(ticks[0]),cmp_u64);
    printf("%d identical neutral GPU probe passes, %zu B output; 1 texture, 1 transfer, 1 pipeline; warmed thread CPU p50 %.3f ms, p95 %.3f ms (submit/readback only, not GPU timing)\n",
           REPEATS,sizeof first,ticks[16]/1e6,ticks[30]/1e6);
done:
    if(out && fclose(out))ok=false;
    if(!ok)fprintf(stderr,"probe failed: %s\n",SDL_GetError());
    if(read)SDL_ReleaseGPUTransferBuffer(gpu,read);
    if(tex)SDL_ReleaseGPUTexture(gpu,tex);
    if(pipe)SDL_ReleaseGPUComputePipeline(gpu,pipe);
    if(gpu)SDL_DestroyGPUDevice(gpu);
    SDL_free(code);SDL_Quit();return ok?0:1;
}
