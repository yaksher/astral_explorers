// Exact normal-target surrogate for the write-only swapchain and isolated
// real SDL same-format full-frame blit cost. Reuse the trusted stock KFR
// fixture loader/renderer cleanup from the thumbnail driver.
#define main thumbnail_pages_driver_main
#include "thumbnail_pages_driver.c"
#undef main

typedef struct {
    SDL_GPUFence *fence;
    SDL_GPUTransferBuffer *read;
    SDL_GPUTexture *output;
} PresentJob;

static SDL_GPUTexture *output_texture(Renderer *r,uint32_t w,uint32_t h){
    return texture(r,SDL_GPU_TEXTURETYPE_2D,SDL_GPU_TEXTUREFORMAT_B8G8R8A8_UNORM,
                   SDL_GPU_TEXTUREUSAGE_COLOR_TARGET|SDL_GPU_TEXTUREUSAGE_SAMPLER,w,h,1,1);
}
static bool queue_render(Renderer *r,PresentJob *j,Record *f,bool direct){
    uint32_t w=f->s.width,h=f->s.height;
    if(!targets_for(r,w,h,!direct)||((r->color!=NULL)==direct))return false;
    j->output=output_texture(r,w,h);
    j->read=transfer(r,SDL_GPU_TRANSFERBUFFERUSAGE_DOWNLOAD,(size_t)w*h*4);
    SDL_GPUCommandBuffer *cmd=SDL_AcquireGPUCommandBuffer(r->gpu);
    if(!j->output||!j->read||!cmd)return false;
    Input input={.w=f->s.pointsWide,.h=f->s.pointsHigh,.x=-1,.y=-1};
    bool ok=render_to(r,cmd,&f->p,&input,direct?j->output:NULL);
    if(!ok){SDL_CancelGPUCommandBuffer(cmd);return false;}
    if(!direct)blit_present(r,cmd,j->output,w,h);
    SDL_GPUCopyPass *copy=SDL_BeginGPUCopyPass(cmd);
    SDL_GPUTextureRegion from={.texture=j->output,.w=w,.h=h,.d=1};
    SDL_GPUTextureTransferInfo to={.transfer_buffer=j->read,.pixels_per_row=w,.rows_per_layer=h};
    SDL_DownloadFromGPUTexture(copy,&from,&to);SDL_EndGPUCopyPass(copy);
    j->fence=SDL_SubmitGPUCommandBufferAndAcquireFence(cmd);
    return j->fence!=NULL;
}
static bool finish_render(Renderer *r,PresentJob *j,const uint8_t *expected,size_t bytes){
    if(!j->fence)return false;
    bool ok=SDL_WaitForGPUFences(r->gpu,true,&j->fence,1);
    SDL_ReleaseGPUFence(r->gpu,j->fence);j->fence=NULL;
    if(ok){
        const void *pixels=SDL_MapGPUTransferBuffer(r->gpu,j->read,false);
        ok=pixels&&!memcmp(pixels,expected,bytes);
        if(pixels)SDL_UnmapGPUTransferBuffer(r->gpu,j->read);
    }
    SDL_ReleaseGPUTransferBuffer(r->gpu,j->read);j->read=NULL;
    release_texture(r,&j->output);
    return ok;
}
static bool full(int argc,char **argv){
    if(argc<4||argc%2)return false;
    if(!direct_present(SDL_GPU_TEXTUREFORMAT_B8G8R8A8_UNORM,false)||
       direct_present(SDL_GPU_TEXTUREFORMAT_B8G8R8A8_UNORM,true)||
       direct_present(SDL_GPU_TEXTUREFORMAT_R8G8B8A8_UNORM,false)||
       direct_present(SDL_GPU_TEXTUREFORMAT_B8G8R8A8_UNORM_SRGB,false))return false;
    Renderer r={.force_scenery_uploads=true};
    bool ok=setup(&r);
    for(int i=2;ok&&i<argc;i+=2){
        Record f={0};
        if(!load(argv[i],&f)){fprintf(stderr,"bad trusted KFR %s\n",argv[i]);ok=false;break;}
        uint8_t *expected=read_png(argv[i+1],f.s);
        if(!expected){free(f.record);ok=false;break;}
        r.model_ready=r.albedo_ready=r.thumbnail_ready=false;
        f.p.thumbnailRevision=(uint64_t)i;f.p.sceneryRevision=(uint64_t)i;
        size_t bytes=(size_t)f.s.width*f.s.height*4;
        PresentJob j[2]={0};
        // Queue the old intermediate/blit first, then release that
        // intermediate while its prior reader may still be pending.
        // The direct path uses a separate same-format normal output.
        // These test textures are readable; actual swapchains are not.
        ok=queue_render(&r,&j[0],&f,false)&&queue_render(&r,&j[1],&f,true);
        for(unsigned v=0;v<2;v++)if(j[v].fence)
            ok=finish_render(&r,&j[v],expected,bytes)&&ok;
        if(ok)printf("exact full old/direct BGRA: %s (%ux%u), pending color release\n",argv[i],f.s.width,f.s.height);
        else fprintf(stderr,"full old/direct output mismatch: %s\n",argv[i]);
        free(expected);free(f.record);
        // Explicit same-size fallback recreation and resized direct
        // target allocation, without touching a swapchain handle.
        if(ok)ok=targets_for(&r,f.s.width,f.s.height,true)&&r.color&&
                 targets_for(&r,320,240,false)&&!r.color&&r.width==320&&r.height==240&&
                 r.depth&&(r.samples==SDL_GPU_SAMPLECOUNT_1||r.msaa);
    }
    cleanup(&r);
    return ok;
}

typedef struct { uint64_t blit_cpu,encode_cpu,wait_wall,total_wall; } BlitTime;
static bool transfer_sample(Renderer *r,SDL_GPUTexture *destination,SDL_GPUTransferBuffer *read,
                            const uint8_t *pixels,uint32_t w,uint32_t h,bool blit,BlitTime *t){
    uint64_t start_wall=tick(CLOCK_MONOTONIC),start_cpu=tick(CLOCK_THREAD_CPUTIME_ID);
    SDL_GPUCommandBuffer *cmd=SDL_AcquireGPUCommandBuffer(r->gpu);
    if(!cmd)return false;
    if(blit){
        uint64_t begin=tick(CLOCK_THREAD_CPUTIME_ID);
        blit_present(r,cmd,destination,w,h);
        t->blit_cpu=tick(CLOCK_THREAD_CPUTIME_ID)-begin;
    }else t->blit_cpu=0;
    SDL_GPUCopyPass *copy=SDL_BeginGPUCopyPass(cmd);
    SDL_GPUTextureRegion from={.texture=blit?destination:r->color,.w=w,.h=h,.d=1};
    SDL_GPUTextureTransferInfo to={.transfer_buffer=read,.pixels_per_row=w,.rows_per_layer=h};
    SDL_DownloadFromGPUTexture(copy,&from,&to);SDL_EndGPUCopyPass(copy);
    SDL_GPUFence *fence=SDL_SubmitGPUCommandBufferAndAcquireFence(cmd);
    t->encode_cpu=tick(CLOCK_THREAD_CPUTIME_ID)-start_cpu;
    uint64_t submitted=tick(CLOCK_MONOTONIC);
    if(!fence)return false;
    bool ok=SDL_WaitForGPUFences(r->gpu,true,&fence,1);
    uint64_t done=tick(CLOCK_MONOTONIC);
    t->wait_wall=done-submitted;t->total_wall=done-start_wall;
    SDL_ReleaseGPUFence(r->gpu,fence);
    if(ok){
        const void *mapped=SDL_MapGPUTransferBuffer(r->gpu,read,false);
        ok=mapped&&!memcmp(mapped,pixels,(size_t)w*h*4);
        if(mapped)SDL_UnmapGPUTransferBuffer(r->gpu,read);
    }
    return ok;
}
static bool transfer_path(long samples,int argc,char **argv){
    Renderer r={0};r.gpu=SDL_CreateGPUDevice(SDL_GPU_SHADERFORMAT_SPIRV,getenv("ASTRAL_EXPLORERS_VULKAN_DEBUG")!=NULL,"vulkan");
    if(!r.gpu||strcmp(SDL_GetGPUDeviceDriver(r.gpu),"vulkan"))return false;
    bool ok=true;
    puts("case,block,pair,variant,width,height,blit_cpu_ns,encode_cpu_ns,wait_wall_ns,total_wall_ns");
    for(int i=3;ok&&i<argc;i++){
        png_image im={.version=PNG_IMAGE_VERSION};
        if(!png_image_begin_read_from_file(&im,argv[i])){ok=false;break;}
        im.format=PNG_FORMAT_BGRA;
        uint32_t w=im.width,h=im.height;size_t bytes=PNG_IMAGE_SIZE(im);
        uint8_t *pixels=malloc(bytes);
        ok=pixels&&png_image_finish_read(&im,NULL,pixels,0,NULL);
        png_image_free(&im);
        if(!ok){free(pixels);break;}
        r.color=output_texture(&r,w,h);
        SDL_GPUTexture *dest=output_texture(&r,w,h);
        SDL_GPUTransferBuffer *read=transfer(&r,SDL_GPU_TRANSFERBUFFERUSAGE_DOWNLOAD,bytes);
        SDL_GPUCommandBuffer *cmd=SDL_AcquireGPUCommandBuffer(r.gpu);
        ok=r.color&&dest&&read&&cmd&&upload_texture(&r,cmd,r.color,pixels,w,h,1,4);
        if(ok)ok=SDL_SubmitGPUCommandBuffer(cmd)&&SDL_WaitForGPUIdle(r.gpu);
        else if(cmd)SDL_CancelGPUCommandBuffer(cmd);
        for(int block=0;ok&&block<3;block++)for(long j=-6;ok&&j<samples;j++){
            BlitTime t[2];
            for(unsigned k=0;ok&&k<2;k++){
                unsigned v=(k+block+(j&1))&1;
                ok=transfer_sample(&r,dest,read,pixels,w,h,v==0,&t[v]);
            }
            if(ok&&j>=0)for(unsigned v=0;v<2;v++)
                printf("%s,%d,%ld,%c,%u,%u,%llu,%llu,%llu,%llu\n",strrchr(argv[i],'/')?strrchr(argv[i],'/')+1:argv[i],block,j,v?'B':'A',w,h,
                       (unsigned long long)t[v].blit_cpu,(unsigned long long)t[v].encode_cpu,
                       (unsigned long long)t[v].wait_wall,(unsigned long long)t[v].total_wall);
        }
        SDL_WaitForGPUIdle(r.gpu);
        if(read)SDL_ReleaseGPUTransferBuffer(r.gpu,read);
        release_texture(&r,&dest);release_texture(&r,&r.color);free(pixels);
        if(ok)fprintf(stderr,"exact actual source PNG after every blit/direct readback: %s\n",argv[i]);
    }
    cleanup(&r);
    return ok;
}

int main(int argc,char **argv){
    if(argc<4){fprintf(stderr,"usage: direct-present-driver full KFR PNG [KFR PNG ...] OR blit PAIRS PNG [PNG ...]\n");return 1;}
    SDL_SetMainReady();if(!SDL_Init(SDL_INIT_VIDEO))return 1;
    bool ok=false;
    if(!strcmp(argv[1],"full"))ok=full(argc,argv);
    else if(!strcmp(argv[1],"blit")){
        char *end=NULL;long n=strtol(argv[2],&end,10);
        if(*argv[2]&&!*end&&n>0&&n<=1000)ok=transfer_path(n,argc,argv);
    }
    SDL_Quit();return ok?0:1;
}
