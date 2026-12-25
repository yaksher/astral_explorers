/* Source-linked native static map qualification; not a gameplay entry point.
 * The ordinary kl_run never invokes the test-only initializer. */
#define _POSIX_C_SOURCE 200809L
#define _DEFAULT_SOURCE
#include <SDL3/SDL.h>
#include <time.h>
static unsigned fail_tiny_after;
static SDL_GPUTexture *test_create_texture(SDL_GPUDevice *gpu,const SDL_GPUTextureCreateInfo *info){
    if(fail_tiny_after&&info->width==1&&info->height==1&&--fail_tiny_after==0)return NULL;
    return SDL_CreateGPUTexture(gpu,info);
}
#define SDL_CreateGPUTexture test_create_texture
#define ASTRAL_EMPTY_SKY_EXPERIMENT 1
#include "../../../../native/vulkan/host.c"
#undef SDL_CreateGPUTexture
#include <assert.h>

enum {MAX_FIXTURES=8, W=1440,H=900, SMALL_W=1080,SMALL_H=675};
typedef struct {Packet packet;uint32_t id;bool eligible;} Fixture;
typedef struct {unsigned fixture;uint32_t w,h;bool force;} Step;
static const Step seq[]={
    {5,W,H,false}, /* Earth: full field */
    {0,W,H,false}, /* Moon: empty, preserve full cache */
    {5,W,H,false}, /* same original Earth cache */
    {2,W,H,false}, /* Mercury: empty */
    {1,SMALL_W,SMALL_H,false}, /* resize on empty */
    {4,SMALL_W,SMALL_H,false}, /* Saturn: full field, new dimensions */
    {3,SMALL_W,SMALL_H,false}, /* Moon, ambiguous: full fallback */
    {1,SMALL_W,SMALL_H,true}, /* forced full reference */
    {1,SMALL_W,SMALL_H,false},
};
typedef struct {uint64_t cpu,wall;bool selected;} Times;
static uint64_t ns(clockid_t clock){struct timespec t;if(clock_gettime(clock,&t))abort();return (uint64_t)t.tv_sec*1000000000u+(uint64_t)t.tv_nsec;}
static uint32_t rd32(const unsigned char *p){uint32_t n;memcpy(&n,p,4);return n;}
static bool read_fixtures(const unsigned char *b,size_t n,Fixture *f,unsigned *count){
    if(n<4)return false;
    *count=rd32(b);b+=4;n-=4;
    if(*count!=6||*count>MAX_FIXTURES)return false;
    for(unsigned i=0;i<*count;i++){
        if(n<12+sizeof(f[i].packet.scene))return false;
        f[i].id=rd32(b);f[i].eligible=rd32(b+4)==1;uint32_t patches=rd32(b+8);
        if(!patches||patches>30000)return false;
        memcpy(f[i].packet.scene,b+12,sizeof(f[i].packet.scene));
        size_t header=12+sizeof(f[i].packet.scene);size_t bytes=(size_t)patches*81*32;
        if(n-header<bytes)return false;
        f[i].packet.terrain=b+header;f[i].packet.patchCount=patches;f[i].packet.sceneryRevision=(uint64_t)f[i].id+1;
        if(empty_sky_certified_map(f[i].packet.scene)!=f[i].eligible)return false;
        b+=header+bytes;n-=header+bytes;
    }
    return n==0;
}
static bool draw_frame(Renderer *r,SDL_GPUTransferBuffer *read,const Fixture *f,Step step,uint8_t *output,Times *t){
    r->force_sky=step.force;
    Input input={.w=1440.,.h=900.,.x=-1,.y=-1};
    const size_t bytes=(size_t)step.w*step.h*4;
    uint64_t begin=ns(CLOCK_MONOTONIC),cpu=ns(CLOCK_THREAD_CPUTIME_ID);
    if(!targets(r,step.w,step.h))return false;
    SDL_GPUCommandBuffer *cmd=SDL_AcquireGPUCommandBuffer(r->gpu);if(!cmd)return false;
    if(!render(r,cmd,&f->packet,&input)){SDL_CancelGPUCommandBuffer(cmd);return false;}
    SDL_GPUCopyPass *copy=SDL_BeginGPUCopyPass(cmd);if(!copy){SDL_CancelGPUCommandBuffer(cmd);return false;}
    SDL_GPUTextureRegion from={.texture=r->color,.w=step.w,.h=step.h,.d=1};
    SDL_GPUTextureTransferInfo to={.transfer_buffer=read,.pixels_per_row=step.w,.rows_per_layer=step.h};
    SDL_DownloadFromGPUTexture(copy,&from,&to);SDL_EndGPUCopyPass(copy);
    SDL_GPUFence *fence=SDL_SubmitGPUCommandBufferAndAcquireFence(cmd);if(!fence)return false;
    bool ok=SDL_WaitForGPUFences(r->gpu,true,&fence,1);SDL_ReleaseGPUFence(r->gpu,fence);if(!ok)return false;
    const uint8_t *data=SDL_MapGPUTransferBuffer(r->gpu,read,false);if(!data)return false;
    if(output)memcpy(output,data,bytes);
    SDL_UnmapGPUTransferBuffer(r->gpu,read);
    *t=(Times){ns(CLOCK_THREAD_CPUTIME_ID)-cpu,ns(CLOCK_MONOTONIC)-begin,r->empty_sky_selected};
    return t->selected==(r->empty_sky_enabled&&r->empty_sky_ready&&!step.force&&f->eligible);
}
static bool quality_checks(Renderer *r,SDL_GPUTransferBuffer *read,const Fixture *f){
    size_t n=sizeof(seq)/sizeof(seq[0]);uint8_t *old=malloc(n*(size_t)W*H*4),*new=malloc((size_t)W*H*4);bool ok=false;
    if(!old||!new)goto done;
    // Uncertified and a deliberately failed second optional 1x1 allocation
    // both leave no resources and must keep the ordinary complete rendering.
    if(init_empty_sky_experiment(r,false)||r->empty_sky_ready)goto done;
    fail_tiny_after=2;
    if(init_empty_sky_experiment(r,true)||r->empty_sky_ready||r->empty_sky[0]||r->empty_sky[1]||r->empty_sky[2])goto done;
    Times t;
    if(!draw_frame(r,read,&f[0],(Step){0,W,H,false},new,&t)||t.selected)goto done;
    printf("uncertified and injected-init-failure fallback passed\n");
    if(!init_empty_sky_experiment(r,true))goto done;
    r->empty_sky_enabled=false;r->sky_valid=false;
    for(size_t i=0;i<n;i++){
        Step st=seq[i];uint8_t *p=old+i*(size_t)W*H*4;
        if(!draw_frame(r,read,&f[st.fixture],st,p,&t)||t.selected)goto done;
        if(i==1&&!png_save("baseline-moon.png",p,st.w,st.h))goto done;
        if(i==5&&!png_save("baseline-saturn-resized.png",p,st.w,st.h))goto done;
    }
    r->empty_sky_enabled=true;r->sky_valid=false;
    float saved[92];uint32_t saved_w=0,saved_h=0;
    for(size_t i=0;i<n;i++){
        Step st=seq[i];size_t bytes=(size_t)st.w*st.h*4;
        if(!draw_frame(r,read,&f[st.fixture],st,new,&t)||memcmp(new,old+i*(size_t)W*H*4,bytes)){
            fprintf(stderr,"full frame mismatch step %zu\n",i);goto done;
        }
        if(i==0){memcpy(saved,r->last_sky_scene,sizeof(saved));saved_w=r->sky_w;saved_h=r->sky_h;}
        if(i==1||i==2||i==3||i==4){
            if(!r->sky_valid||r->sky_w!=saved_w||r->sky_h!=saved_h||memcmp(saved,r->last_sky_scene,sizeof(saved)))goto done;
        }
        if(i==5&&(r->sky_w==saved_w||r->sky_h==saved_h))goto done;
        if(i==1&&!png_save("candidate-moon.png",new,st.w,st.h))goto done;
        if(i==5&&!png_save("candidate-saturn-resized.png",new,st.w,st.h))goto done;
        printf("frame %zu fixture=%u %ux%u selected=%d force=%d bytes=%zu exact\n",i,f[st.fixture].id,st.w,st.h,t.selected,st.force,bytes);
    }
    printf("PASS exact %zu full frames; cache preservation, resize and forced fallback\n",n);ok=true;
done:free(old);free(new);return ok;
}
static bool timed_checks(Renderer *r,SDL_GPUTransferBuffer *read,const Fixture *f){
    if(!init_empty_sky_experiment(r,true))return false;
    // Three alternating paired blocks, same frozen packets, no simulation.
    // Positive-only path changes scene every frame; mixed exercises normal fallback.
    const unsigned pos[]={0,1,2,0,1,2,0,1,2,0,1,2};
    const unsigned mix[]={0,3,1,4,2,0,3,1,4,2,0,5};
    const unsigned *orders[]={pos,mix};
    const char *labels[]={"positive-changes","mixed-changes"};
    Times t;
    for(unsigned k=0;k<2;k++){
        for(unsigned warm=0;warm<2;warm++){
            r->empty_sky_enabled=warm!=0;r->sky_valid=false;
            for(unsigned i=0;i<6;i++)if(!draw_frame(r,read,&f[orders[k][i]],(Step){0,W,H,false},NULL,&t))return false;
        }
        for(unsigned round=0;round<3;round++)for(unsigned side=0;side<2;side++){
            bool enabled=(side^(round&1u))!=0;
            r->empty_sky_enabled=enabled;r->sky_valid=false;
            for(unsigned i=0;i<12;i++){
                unsigned at=orders[k][i];
                if(!draw_frame(r,read,&f[at],(Step){at,W,H,false},NULL,&t))return false;
                printf("timing,%s,%u,%s,%u,%u,%d,%llu,%llu\n",labels[k],round,enabled?"candidate":"baseline",i,f[at].id,t.selected,(unsigned long long)t.cpu,(unsigned long long)t.wall);
            }
            fflush(stdout);
        }
    }
    return true;
}
static void cleanup(Renderer *r){
    if(!r->gpu)return;
    SDL_WaitForGPUIdle(r->gpu);release_scenery_stage(r);thumbnail_cache_clear(r);clear_ui_ranges(r);
    for(int i=0;i<PIPE_COUNT;i++)if(r->pipelines[i])SDL_ReleaseGPUGraphicsPipeline(r->gpu,r->pipelines[i]);
    if(r->sky_compute)SDL_ReleaseGPUComputePipeline(r->gpu,r->sky_compute);
    release_empty_sky(r);
    for(int i=0;i<TEX_COUNT;i++)release_texture(r,&r->tex[i]);
    release_texture(r,&r->color);release_texture(r,&r->msaa);release_texture(r,&r->depth);
    for(int i=0;i<BUF_COUNT;i++)if(r->buf[i])SDL_ReleaseGPUBuffer(r->gpu,r->buf[i]);
    if(r->clamp)SDL_ReleaseGPUSampler(r->gpu,r->clamp);
    if(r->repeat)SDL_ReleaseGPUSampler(r->gpu,r->repeat);
    SDL_DestroyGPUDevice(r->gpu);
}
int main(int argc,char **argv){
    /* The external qualification script checks exact single llvmpipe ICD.
     * No ordinary application or environment-only activation exists. */
    if(argc!=3||strcmp(argv[1],"--sole-qualified-llvmpipe")||
       !getenv("VK_DRIVER_FILES")||getenv("SDL_VULKAN_LIBRARY")||
       (strcmp(argv[2],"quality")&&strcmp(argv[2],"timing")))return 1;
    SDL_SetMainReady();if(!SDL_Init(SDL_INIT_VIDEO))return 1;
    Renderer r={0};size_t len=0;unsigned count=0;unsigned char *data=SDL_LoadFile("packets.bin",&len);Fixture f[MAX_FIXTURES]={{0}};
    SDL_GPUTransferBuffer *read=NULL;bool ok=false;
    if(!data||!read_fixtures(data,len,f,&count)||!setup(&r))goto done;
    read=transfer(&r,SDL_GPU_TRANSFERBUFFERUSAGE_DOWNLOAD,W*H*4);if(!read)goto done;
    ok=!strcmp(argv[2],"quality")?quality_checks(&r,read,f):timed_checks(&r,read,f);
done:
    if(!ok)fprintf(stderr,"neutral native probe failed: %s\n",SDL_GetError());
    if(read)SDL_ReleaseGPUTransferBuffer(r.gpu,read);
    cleanup(&r);SDL_free(data);SDL_Quit();return ok?0:1;
}
