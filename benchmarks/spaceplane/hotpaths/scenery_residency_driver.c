// Actual SDL Vulkan storage-buffer lifetime check for the host's exact
// scenery residency policy. Uses unmodified scenery batches from stock
// KFR captures, no shaders or scene/terrain generation in this test.
#include "../../../native/vulkan/host.c"
#include <zlib.h>

enum { SCENERY_RANGES=3 };
typedef struct {
    unsigned char *record;
    Packet packet;
    const void *src[SCENERY_RANGES];
    uint32_t bytes[SCENERY_RANGES],offset[SCENERY_RANGES],total;
} Payload;
static const int slots[]={TERRAIN_BUF,TREE_BUF,SPRITES};
static uint32_t word(const unsigned char *p){
    return (uint32_t)p[0]|(uint32_t)p[1]<<8|(uint32_t)p[2]<<16|(uint32_t)p[3]<<24;
}
static bool load(const char *path,Payload *p){
    FILE *f=fopen(path,"rb");if(!f)return false;
    bool ok=false;
    if(fseek(f,0,SEEK_END))goto done;
    long length=ftell(f);
    if(length<408||length>128*1024*1024||fseek(f,0,SEEK_SET))goto done;
    size_t n=(size_t)length;unsigned char *b=malloc(n);p->record=b;
    if(!b||fread(b,1,n,f)!=n||memcmp(b,"KFR\x06",4)||crc32(0,b,(uInt)(n-4))!=word(b+n-4))goto done;
    size_t off=404,limit=n-4;
    const size_t stride[]={12,20,40,4,64,32,32,32,32,56,1,20,1};
    for(size_t i=0;i<sizeof(stride)/sizeof(stride[0]);i++){
        if(off>limit||limit-off<4)goto done;
        size_t count=word(b+off);off+=4;
        if(count>(limit-off)/stride[i])goto done;
        size_t bytes=count*stride[i];
        if(i>=6&&i<=8){
            size_t j=i-6;p->src[j]=b+off;p->offset[j]=p->total;
            if(bytes>UINT32_MAX-p->total)goto done;
            p->bytes[j]=(uint32_t)bytes;p->total+=(uint32_t)bytes;
            if(i==6){if(count%81)goto done;p->packet.terrain=b+off;p->packet.patchCount=count/81;}
            if(i==7){p->packet.trees=b+off;p->packet.treeCount=count;}
            if(i==8){p->packet.sprites=b+off;p->packet.spriteCount=count;}
        }
        off+=bytes;
    }
    ok=off==limit&&p->total>0;
done:
    fclose(f);if(!ok){free(p->record);p->record=NULL;}return ok;
}
typedef struct {
    SDL_GPUFence *fence;
    SDL_GPUTransferBuffer *download;
    const Payload *expected;
} Job;

static bool queue(Renderer *r,Job *j,const Payload *p,uint64_t revision,bool force,bool expected_upload){
    Packet packet=p->packet;packet.sceneryRevision=revision;r->force_scenery_uploads=force;
    if(scenery_needs_upload(&r->scenery,force,revision,packet.patchCount,packet.treeCount,packet.spriteCount)!=expected_upload)
        return false;
    j->expected=p;
    j->download=transfer(r,SDL_GPU_TRANSFERBUFFERUSAGE_DOWNLOAD,p->total);
    if(!j->download)return false;
    SDL_GPUCommandBuffer *cmd=SDL_AcquireGPUCommandBuffer(r->gpu);
    if(!cmd)return false;
    SDL_GPUCopyPass *pass=SDL_BeginGPUCopyPass(cmd);
    bool ok=upload_scenery(r,pass,&packet);
    SDL_EndGPUCopyPass(pass);
    if(!ok){SDL_CancelGPUCommandBuffer(cmd);return false;}
    pass=SDL_BeginGPUCopyPass(cmd);
    for(size_t i=0;i<SCENERY_RANGES;i++)if(p->bytes[i]){
        SDL_GPUBufferRegion src={.buffer=r->buf[slots[i]],.size=p->bytes[i]};
        SDL_GPUTransferBufferLocation dst={.transfer_buffer=j->download,.offset=p->offset[i]};
        SDL_DownloadFromGPUBuffer(pass,&src,&dst);
    }
    SDL_EndGPUCopyPass(pass);
    j->fence=SDL_SubmitGPUCommandBufferAndAcquireFence(cmd);
    return j->fence!=NULL;
}

static bool finish(Renderer *r,Job *j){
    if(!j->fence)return false;
    bool ok=SDL_WaitForGPUFences(r->gpu,true,&j->fence,1);
    SDL_ReleaseGPUFence(r->gpu,j->fence);j->fence=NULL;
    if(ok){
        const unsigned char *mapped=SDL_MapGPUTransferBuffer(r->gpu,j->download,false);
        if(!mapped)ok=false;
        else{
            const Payload *p=j->expected;
            for(size_t i=0;i<SCENERY_RANGES;i++)if(p->bytes[i])
                if(memcmp(mapped+p->offset[i],p->src[i],p->bytes[i]))ok=false;
            SDL_UnmapGPUTransferBuffer(r->gpu,j->download);
        }
    }
    SDL_ReleaseGPUTransferBuffer(r->gpu,j->download);j->download=NULL;
    return ok;
}

int main(int argc,char **argv){
    if(argc!=5){fprintf(stderr,"usage: scenery-driver map.kfr pad.kfr coast.kfr ascent.kfr\n");return 1;}
    Payload p[4]={0};
    for(int i=0;i<4;i++)if(!load(argv[i+1],&p[i])){
        fprintf(stderr,"bad KFR %s\n",argv[i+1]);return 1;
    }
    if(!p[1].bytes[0]){
        fprintf(stderr,"pad capture requires terrain for the oversize test\n");
        for(int i=0;i<4;i++)free(p[i].record);
        return 1;
    }
    SDL_SetMainReady();if(!SDL_Init(SDL_INIT_VIDEO))return 1;
    Renderer r={0};
    r.gpu=SDL_CreateGPUDevice(SDL_GPU_SHADERFORMAT_SPIRV,true,"vulkan");
    if(!r.gpu||strcmp(SDL_GetGPUDeviceDriver(r.gpu),"vulkan"))return 1;
    Job q[3]={0};
    // Queue exact reuse and a larger changed output while the original
    // readers are in flight. Growth releases old backing buffers via SDL;
    // later readback must still see the original bytes of each submission.
    bool ok=queue(&r,&q[0],&p[0],1,false,true)&&queue(&r,&q[1],&p[0],1,false,false)&&
            queue(&r,&q[2],&p[1],2,false,true);
    for(int i=0;i<3;i++)if(q[i].fence)ok=finish(&r,&q[i])&&ok;
    // An empty frame must not overwrite the currently resident generation.
    if(ok){
        Packet empty={.sceneryRevision=99};
        SDL_GPUCommandBuffer *cmd=SDL_AcquireGPUCommandBuffer(r.gpu);
        if(!cmd)ok=false;
        else{
            SDL_GPUCopyPass *pass=SDL_BeginGPUCopyPass(cmd);
            ok=upload_scenery(&r,pass,&empty)&&!r.scenery_stage;SDL_EndGPUCopyPass(pass);
            SDL_CancelGPUCommandBuffer(cmd);
        }
        ok=ok&&queue(&r,&q[0],&p[1],2,false,false);
        if(q[0].fence)ok=finish(&r,&q[0])&&ok;
    }
    // Cycling into changed views and exact reuse of the new generation,
    // with queued GPU readers and distinct downloaded byte buffers.
    if(ok)ok=queue(&r,&q[0],&p[2],3,false,true)&&queue(&r,&q[1],&p[3],4,false,true)&&
             queue(&r,&q[2],&p[3],4,false,false);
    for(int i=0;i<3;i++)if(q[i].fence)ok=finish(&r,&q[i])&&ok;
    // Defensive count mismatch under the same token, then forced replay.
    if(ok)ok=queue(&r,&q[0],&p[0],4,false,true)&&queue(&r,&q[1],&p[0],4,true,true)&&
             queue(&r,&q[2],&p[0],4,false,false);
    for(int i=0;i<3;i++)if(q[i].fence)ok=finish(&r,&q[i])&&ok;
    // Long exact-repeat idleness drops the staging arena, not the
    // resident GPU destination bytes. The next reuse still reads them.
    if(ok){
        Packet same=p[0].packet;same.sceneryRevision=4;
        for(unsigned i=0;ok&&i<SCENERY_STAGE_IDLE_LIMIT;i++)ok=upload_scenery(&r,NULL,&same);
        ok=ok&&!r.scenery_stage&&r.scenery_stage_capacity==0&&queue(&r,&q[0],&p[0],4,false,false);
        if(q[0].fence)ok=finish(&r,&q[0])&&ok;
    }
    // Oversized opaque storage control: repeat the actual pad terrain
    // bytes solely to exercise the staging bound, not a rendered scene.
    // An active small arena must be released, and the independent upload
    // path must preserve every byte even beyond the retained cap.
    Payload big={0};
    size_t copies=SCENERY_STAGE_LIMIT/p[1].bytes[0]+1;
    size_t large=(size_t)p[1].bytes[0]*copies;
    unsigned char *opaque=large<=UINT32_MAX?malloc(large):NULL;
    if(ok&&opaque){
        for(size_t i=0;i<copies;i++)memcpy(opaque+i*p[1].bytes[0],p[1].src[0],p[1].bytes[0]);
        big.src[0]=opaque;big.bytes[0]=big.total=(uint32_t)large;
        big.packet.terrain=opaque;big.packet.patchCount=p[1].packet.patchCount*copies;
        ok=queue(&r,&q[0],&p[0],5,false,true)&&r.scenery_stage!=NULL;
        if(q[0].fence)ok=finish(&r,&q[0])&&ok;
        if(ok)ok=queue(&r,&q[0],&big,6,false,true)&&!r.scenery_stage;
        if(q[0].fence)ok=finish(&r,&q[0])&&ok;
        if(ok)ok=queue(&r,&q[0],&p[0],7,false,true)&&r.scenery_stage!=NULL;
        if(q[0].fence)ok=finish(&r,&q[0])&&ok;
    }else ok=false;
    free(opaque);
    SDL_WaitForGPUIdle(r.gpu);
    release_scenery_stage(&r);
    for(int i=0;i<BUF_COUNT;i++)if(r.buf[i])SDL_ReleaseGPUBuffer(r.gpu,r.buf[i]);
    for(int i=0;i<3;i++)if(q[i].download)SDL_ReleaseGPUTransferBuffer(r.gpu,q[i].download);
    SDL_DestroyGPUDevice(r.gpu);SDL_Quit();
    for(int i=0;i<4;i++)free(p[i].record);
    if(ok)puts("14 exact queued scenery readbacks passed: reuse, growth, empty gap, cycle, count mismatch, forced upload, idle release, oversize fallback");
    return ok?0:1;
}
