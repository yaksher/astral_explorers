// Native changed-payload copy-pass comparison. Reuse the exact captured
// KFR parser and driver definitions from the residency lifetime check.
#define main scenery_lifetime_main
#include "scenery_residency_driver.c"
#undef main
#include <time.h>
static uint64_t cpu_now(void){
    struct timespec t;clock_gettime(CLOCK_THREAD_CPUTIME_ID,&t);
    return (uint64_t)t.tv_sec*1000000000u+(uint64_t)t.tv_nsec;
}
typedef struct {
    SDL_GPUTransferBuffer *download;
    SDL_GPUFence *fence;
    const Payload *expected;
} TimedJob;
static bool queue_timed(Renderer *r,TimedJob *job,const Payload *p,
                        uint64_t revision,uint64_t *cpu,uint64_t *submit){
    if(job->fence)return false;
    job->expected=p;
    Packet packet=p->packet;packet.sceneryRevision=revision;
    // Actual different capture payloads and revision on every callback.
    if(!scenery_needs_upload(&r->scenery,false,revision,packet.patchCount,packet.treeCount,packet.spriteCount))
        return false;
    SDL_GPUCommandBuffer *cmd=SDL_AcquireGPUCommandBuffer(r->gpu);
    if(!cmd)return false;
    uint64_t start=cpu_now();
    SDL_GPUCopyPass *pass=SDL_BeginGPUCopyPass(cmd);
    bool ok=upload_scenery(r,pass,&packet);
    SDL_EndGPUCopyPass(pass);*cpu=cpu_now()-start;
    if(!ok){SDL_CancelGPUCommandBuffer(cmd);return false;}
    pass=SDL_BeginGPUCopyPass(cmd);
    for(size_t i=0;i<SCENERY_RANGES;i++)if(p->bytes[i]){
        SDL_GPUBufferRegion src={.buffer=r->buf[slots[i]],.size=p->bytes[i]};
        SDL_GPUTransferBufferLocation dst={.transfer_buffer=job->download,.offset=p->offset[i]};
        SDL_DownloadFromGPUBuffer(pass,&src,&dst);
    }
    SDL_EndGPUCopyPass(pass);
    start=cpu_now();job->fence=SDL_SubmitGPUCommandBufferAndAcquireFence(cmd);*submit=cpu_now()-start;
    return job->fence!=NULL;
}
static bool finish_timed(Renderer *r,TimedJob *job){
    if(!job->fence)return true;
    bool ok=SDL_WaitForGPUFences(r->gpu,true,&job->fence,1);
    SDL_ReleaseGPUFence(r->gpu,job->fence);job->fence=NULL;
    if(!ok)return false;
    const unsigned char *mapped=SDL_MapGPUTransferBuffer(r->gpu,job->download,false);
    if(!mapped)return false;
    const Payload *p=job->expected;
    for(size_t i=0;i<SCENERY_RANGES;i++)if(p->bytes[i])
        if(memcmp(mapped+p->offset[i],p->src[i],p->bytes[i]))ok=false;
    SDL_UnmapGPUTransferBuffer(r->gpu,job->download);
    return ok;
}
int main(int argc,char **argv){
    if(argc<4){fprintf(stderr,"usage: moving-scenery-driver PAIRS FILE.kfr FILE.kfr...\n");return 1;}
    char *tail;long pairs=strtol(argv[1],&tail,10);
    if(*tail||pairs<1||pairs>1000)return 1;
    unsigned depth=1;
    const char *depth_arg=getenv("ASTRAL_SCENERY_QUEUE_DEPTH");
    if(depth_arg){
        long d=strtol(depth_arg,&tail,10);
        if(*tail||d<1||d>3)return 1;
        depth=(unsigned)d;
    }
    fprintf(stderr,"queue-depth,%u\n",depth);
    size_t count=(size_t)argc-2;
    Payload *p=calloc(count,sizeof(*p));if(!p)return 1;
    uint32_t cap=0;
    for(size_t c=0;c<count;c++){
        if(!load(argv[c+2],&p[c])){fprintf(stderr,"bad KFR %s\n",argv[c+2]);return 1;}
        if(p[c].total>cap)cap=p[c].total;
        fprintf(stderr,"payload,%zu,%u,%u,%u,%u\n",c,p[c].total,p[c].bytes[0],p[c].bytes[1],p[c].bytes[2]);
    }
    SDL_SetMainReady();if(!SDL_Init(SDL_INIT_VIDEO))return 1;
    SDL_GPUDevice *gpu=SDL_CreateGPUDevice(SDL_GPU_SHADERFORMAT_SPIRV,
                         getenv("ASTRAL_EXPLORERS_VULKAN_DEBUG")!=NULL,"vulkan");
    if(!gpu||strcmp(SDL_GetGPUDeviceDriver(gpu),"vulkan"))return 1;
    const unsigned variants=2;
    Renderer r[2]={0};
    TimedJob jobs[2][3]={0};
    bool ok=true;
    for(unsigned v=0;v<variants;v++){
        r[v].gpu=gpu;
        r[v].force_fresh_scenery_staging=v==0;
        for(unsigned j=0;j<depth;j++){
            jobs[v][j].download=transfer(&r[v],SDL_GPU_TRANSFERBUFFERUSAGE_DOWNLOAD,cap);
            if(!jobs[v][j].download)ok=false;
        }
    }
    uint64_t revision=0;
    for(unsigned block=0;ok&&block<3;block++)for(long i=0;ok&&i<pairs+30;i++){
        for(size_t c=0;ok&&c<count;c++){
            ++revision;
            uint64_t cpu[2]={0},submit[2]={0};
            for(unsigned k=0;k<variants;k++){
                unsigned v=(k+block+(unsigned)i+(unsigned)c)%variants;
                TimedJob *job=&jobs[v][(revision-1)%depth];
                if(!finish_timed(&r[v],job)||!queue_timed(&r[v],job,&p[c],revision,&cpu[v],&submit[v])||
                   (depth==1&&!finish_timed(&r[v],job))){
                    fprintf(stderr,"readback mismatch block %u case %zu frame %ld variant %u: %s\n",
                            block,c,i,v,SDL_GetError());ok=false;break;
                }
            }
            if(ok&&i>=30)for(unsigned v=0;v<variants;v++)
                printf("moving,%u,%zu,%ld,%u,%llu,%llu,%u\n",block,c,i-30,v,
                       (unsigned long long)cpu[v],(unsigned long long)submit[v],p[c].total);
        }
    }
    for(unsigned v=0;v<variants;v++)for(unsigned j=0;j<depth;j++)
        ok=finish_timed(&r[v],&jobs[v][j])&&ok;
    SDL_WaitForGPUIdle(gpu);
    for(unsigned v=0;v<variants;v++){
        for(unsigned j=0;j<depth;j++)if(jobs[v][j].download)
            SDL_ReleaseGPUTransferBuffer(gpu,jobs[v][j].download);
        for(int i=0;i<BUF_COUNT;i++)if(r[v].buf[i])SDL_ReleaseGPUBuffer(gpu,r[v].buf[i]);
        fprintf(stderr,"retained-capacity,%u,%zu\n",v,r[v].scenery_stage_capacity);
        release_scenery_stage(&r[v]);
    }
    SDL_DestroyGPUDevice(gpu);SDL_Quit();
    for(size_t c=0;c<count;c++)free(p[c].record);free(p);
    if(ok)fprintf(stderr,"all changed scenery GPU destination bytes exact\n");
    return ok?0:1;
}
