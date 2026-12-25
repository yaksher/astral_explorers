// Actual Vulkan UI storage transfer and draw probe. Trusted neutral editor
// KFR9s provide only their shape/glyph batches; no model/physics records.
#include "../../../native/vulkan/host.c"
#include <time.h>
#include <zlib.h>

typedef struct { size_t regions,bytes,transfers,allocs,alloc_bytes; } Counts;
static Counts counts;static bool counting,fail_snapshot;
void *__real_realloc(void *,size_t);
void *__wrap_realloc(void *p,size_t n){if(counting){counts.allocs++;counts.alloc_bytes+=n;if(fail_snapshot){fail_snapshot=false;return NULL;}}return __real_realloc(p,n);}
SDL_GPUTransferBuffer *__real_SDL_CreateGPUTransferBuffer(SDL_GPUDevice *,const SDL_GPUTransferBufferCreateInfo *);
SDL_GPUTransferBuffer *__wrap_SDL_CreateGPUTransferBuffer(SDL_GPUDevice *gpu,const SDL_GPUTransferBufferCreateInfo *info){if(counting)counts.transfers++;return __real_SDL_CreateGPUTransferBuffer(gpu,info);}
void __real_SDL_UploadToGPUBuffer(SDL_GPUCopyPass *,const SDL_GPUTransferBufferLocation *,const SDL_GPUBufferRegion *,bool);
void __wrap_SDL_UploadToGPUBuffer(SDL_GPUCopyPass *pass,const SDL_GPUTransferBufferLocation *a,const SDL_GPUBufferRegion *b,bool cycle){if(counting){counts.regions++;counts.bytes+=b->size;}__real_SDL_UploadToGPUBuffer(pass,a,b,cycle);}

typedef struct { unsigned char *record;Packet p;Surface s; } Record;
static uint32_t word(const unsigned char *p){return(uint32_t)p[0]|(uint32_t)p[1]<<8|(uint32_t)p[2]<<16|(uint32_t)p[3]<<24;}
static uint64_t ns(clockid_t clock){struct timespec t;clock_gettime(clock,&t);return(uint64_t)t.tv_sec*1000000000u+t.tv_nsec;}
static bool load(const char *path,Record *r){
    FILE *f=fopen(path,"rb");if(!f)return false;
    bool ok=false;if(fseek(f,0,SEEK_END))goto done;long length=ftell(f);
    if(length<408||length>128*1024*1024||fseek(f,0,SEEK_SET))goto done;
    size_t n=(size_t)length;unsigned char *b=malloc(n);r->record=b;
    if(!b||fread(b,1,n,f)!=n||memcmp(b,"KFR\x09",4)||crc32(0,b,(uInt)(n-4))!=word(b+n-4))goto done;
    r->s.width=word(b+4);r->s.height=word(b+8);memcpy(&r->s.pointsWide,b+12,8);
    if(!r->s.width||!r->s.height||r->s.width>8192||r->s.height>8192||
       (uint64_t)r->s.width*r->s.height>16777216||!isfinite(r->s.pointsWide)||!isfinite(r->s.pointsHigh)||r->s.pointsWide<1||r->s.pointsHigh<1)goto done;
    memcpy(r->p.scene,b+36,sizeof(r->p.scene));if(r->p.scene[2]!=0||r->p.scene[82]>0)goto done;
    size_t off=404,limit=n-4;const size_t stride[]={12,20,40,4,64,32,32,32,32,56,1,20,1,20,64};
    for(size_t i=0;i<sizeof(stride)/sizeof(stride[0]);i++){
        if(off>limit||limit-off<4)goto done;size_t count=word(b+off);off+=4;
        if(count>(limit-off)/stride[i])goto done;
        if(i==0){r->p.shapes=b+off;r->p.shapeCount=count;}
        if(i==1){r->p.letters=b+off;r->p.letterCount=count;}
        off+=count*stride[i];
    }
    ok=off==limit&&r->p.shapeCount&&r->p.letterCount;
done:
    fclose(f);if(!ok){free(r->record);r->record=NULL;}return ok;
}

typedef struct { SDL_GPUFence *fence;SDL_GPUTransferBuffer *read;const Packet *p;uint64_t cpu,wall;Counts counts; } Job;
static SDL_GPUCommandBuffer *encode(Renderer *r,Job *j,const Packet *p){
    size_t shape=p->shapeCount*12,letters=p->letterCount*20;
    j->p=p;j->read=shape+letters?transfer(r,SDL_GPU_TRANSFERBUFFERUSAGE_DOWNLOAD,shape+letters):NULL;
    if(shape+letters&&!j->read)return NULL;
    SDL_GPUCommandBuffer *cmd=SDL_AcquireGPUCommandBuffer(r->gpu);if(!cmd)return NULL;
    SDL_GPUCopyPass *pass=SDL_BeginGPUCopyPass(cmd);
    counts=(Counts){0};counting=true;uint64_t cpu=ns(CLOCK_THREAD_CPUTIME_ID),wall=ns(CLOCK_MONOTONIC);
    bool ok=upload_dynamic(r,pass,p,0);j->cpu=ns(CLOCK_THREAD_CPUTIME_ID)-cpu;j->wall=ns(CLOCK_MONOTONIC)-wall;
    counting=false;j->counts=counts;SDL_EndGPUCopyPass(pass);
    if(!ok){SDL_CancelGPUCommandBuffer(cmd);return NULL;}
    if(j->read){
        pass=SDL_BeginGPUCopyPass(cmd);
        if(shape){SDL_GPUBufferRegion a={.buffer=r->buf[SHAPES],.size=(Uint32)shape};SDL_GPUTransferBufferLocation b={.transfer_buffer=j->read};SDL_DownloadFromGPUBuffer(pass,&a,&b);}
        if(letters){SDL_GPUBufferRegion a={.buffer=r->buf[LETTERS],.size=(Uint32)letters};SDL_GPUTransferBufferLocation b={.transfer_buffer=j->read,.offset=(Uint32)shape};SDL_DownloadFromGPUBuffer(pass,&a,&b);}
        SDL_EndGPUCopyPass(pass);
    }
    return cmd;
}
static bool queue(Renderer *r,Job *j,const Packet *p){
    SDL_GPUCommandBuffer *cmd=encode(r,j,p);if(!cmd)return false;
    j->fence=SDL_SubmitGPUCommandBufferAndAcquireFence(cmd);return j->fence!=NULL;
}
static bool finish(Renderer *r,Job *j){
    bool ok=j->fence&&SDL_WaitForGPUFences(r->gpu,true,&j->fence,1);if(j->fence)SDL_ReleaseGPUFence(r->gpu,j->fence);j->fence=NULL;
    if(j->read){
        const uint8_t *b=ok?SDL_MapGPUTransferBuffer(r->gpu,j->read,false):NULL;size_t shape=j->p->shapeCount*12,letters=j->p->letterCount*20;
        ok=b&&(!shape||!memcmp(b,j->p->shapes,shape))&&(!letters||!memcmp(b+shape,j->p->letters,letters));
        if(b)SDL_UnmapGPUTransferBuffer(r->gpu,j->read);SDL_ReleaseGPUTransferBuffer(r->gpu,j->read);j->read=NULL;
    }
    return ok;
}
static bool once(Renderer *r,Job *j,const Packet *p){return queue(r,j,p)&&finish(r,j);}
static void clear(Renderer *r){
    clear_ui_ranges(r);
    for(int i=SHAPES;i<=LETTERS;i++){if(r->buf[i])SDL_ReleaseGPUBuffer(r->gpu,r->buf[i]);r->buf[i]=NULL;r->capacity[i]=0;}
}
static bool controls(Renderer *r,Record p[4]){
    Job q[3]={0};clear(r);const Packet *a=&p[0].p,*b=&p[1].p;
    bool ok=once(r,&q[0],a)&&q[0].counts.regions==2; // first sight
    ok=ok&&once(r,&q[0],a)&&q[0].counts.regions==2&&r->ui_ranges[0].valid&&r->ui_ranges[1].valid;
    ok=ok&&queue(r,&q[0],a)&&!q[0].counts.regions&&queue(r,&q[1],b)&&q[1].counts.regions==2&&queue(r,&q[2],a)&&q[2].counts.regions==2;
    for(unsigned i=0;i<3;i++)if(q[i].fence)ok=finish(r,&q[i])&&ok;
    // Stronger lifetime gate: leave an exact-reuse download encoded in
    // an ACTIVE, unsubmitted command buffer, then encode a same-sized
    // changed upload before the first submission. SDL's binding contract
    // must preserve that old reader; fence timing is irrelevant.
    if(ok){
        clear_ui_ranges(r);const Packet *old=&p[1].p,*changed=&p[2].p;
        ok=once(r,&q[0],old)&&once(r,&q[0],old)&&r->ui_ranges[0].valid&&r->ui_ranges[1].valid;
        SDL_GPUBuffer *shape=r->buf[SHAPES],*letters=r->buf[LETTERS];
        SDL_GPUCommandBuffer *first=ok?encode(r,&q[0],old):NULL;
        SDL_GPUCommandBuffer *second=first?encode(r,&q[1],changed):NULL;
        ok=ok&&first&&second&&!q[0].counts.regions&&q[1].counts.regions==2&&r->buf[SHAPES]==shape&&r->buf[LETTERS]==letters;
        if(first)q[0].fence=SDL_SubmitGPUCommandBufferAndAcquireFence(first);
        if(second)q[1].fence=SDL_SubmitGPUCommandBufferAndAcquireFence(second);
        ok=ok&&q[0].fence&&q[1].fence;
        for(unsigned i=0;i<2;i++)if(q[i].fence)ok=finish(r,&q[i])&&ok;
        if(ok)fprintf(stderr,"Active unsubmitted exact-reuse reader and same-handle changed upload both byte-exact\n");
    }
    // Re-arm after explicit retirement, then empty invalidation and return.
    clear_ui_ranges(r);ok=ok&&once(r,&q[0],a)&&once(r,&q[0],a)&&once(r,&q[0],a)&&q[0].counts.regions==0;
    Packet empty={0};ok=ok&&once(r,&q[0],&empty)&&!r->ui_ranges[0].snapshot&&!r->ui_ranges[1].snapshot&&once(r,&q[0],a)&&q[0].counts.regions==2;
    // Explicit snapshot allocation failure leaves GPU data unchanged.
    fail_snapshot=true;ok=ok&&once(r,&q[0],a)&&!fail_snapshot&&q[0].counts.regions==2&&!r->ui_ranges[0].valid;
    ok=ok&&once(r,&q[0],a)&&q[0].counts.regions==1;
    r->force_full_ui_uploads=true;ok=ok&&once(r,&q[0],a)&&q[0].counts.regions==2&&!r->ui_ranges[0].snapshot&&!r->ui_ranges[1].snapshot;r->force_full_ui_uploads=false;
    // Oversized storage-only control is not an actual rendered scene.
    size_t shape=a->shapeCount*12,copies=UI_RANGE_MAX/shape+1,total=shape*copies;
    uint8_t *big=malloc(total);if(ok&&big){for(size_t i=0;i<copies;i++)memcpy(big+i*shape,a->shapes,shape);Packet over=*a;over.shapes=big;over.shapeCount=total/12;
        ok=once(r,&q[0],&over)&&once(r,&q[0],&over)&&once(r,&q[0],&over)&&!r->ui_ranges[0].snapshot&&q[0].counts.regions==1;}
    else ok=false;free(big);clear(r);
    if(ok)fprintf(stderr,"Exact initial/reuse/changed/queued/empty/force/failure/oversize/cleanup controls passed\n");return ok;
}

static const Packet *pick(Packet a[6],unsigned workload,long i){
    unsigned j=(unsigned)(i+8);
    switch(workload){
    case 0:return &a[0]; // fixed neutral single decorative editor
    case 1:return &a[1+j%2]; // actual same-size different UI records
    case 2:return &a[(j%2)?3:0]; // actual size change
    case 3:return &a[4+j%2]; // independent shapes fixed, actual changing glyphs
    case 4:return &a[(j/96)%2?2:1]; // longer stationary sections of same-size records
    default:return &a[(j/2)%2?3:0]; // short two-frame changing-size dwells
    }
}
static bool timing(Record p[4],long samples,unsigned depth){
    if(p[1].p.shapeCount!=p[2].p.shapeCount||p[1].p.letterCount!=p[2].p.letterCount)return false;
    SDL_GPUDevice *gpu=SDL_CreateGPUDevice(SDL_GPU_SHADERFORMAT_SPIRV,getenv("ASTRAL_EXPLORERS_VULKAN_DEBUG")!=NULL,"vulkan");if(!gpu||strcmp(SDL_GetGPUDeviceDriver(gpu),"vulkan"))return false;
    Renderer r[2]={{.gpu=gpu,.force_full_ui_uploads=true},{.gpu=gpu}};bool ok=true;size_t checked=0;
    Packet a[6]={p[0].p,p[1].p,p[2].p,p[3].p,p[1].p,p[1].p};a[5].letters=p[2].p.letters;a[5].letterCount=p[2].p.letterCount;
    puts("workload,block,sample,variant,cpu_ns,wall_ns,regions,bytes,transfers,snapshot_reallocs,snapshot_requested_bytes");
    for(unsigned w=0;ok&&w<6;w++)for(unsigned block=0;ok&&block<3;block++)for(unsigned k=0;ok&&k<2;k++){
        unsigned v=(block+k)&1;clear(&r[v]);Job q[3]={0};
        for(long i=-8;ok&&i<samples;i++){
            unsigned slot=(unsigned)(i+8)%depth;if(q[slot].fence){ok=finish(&r[v],&q[slot]);checked++;}
            if(!ok)break;ok=queue(&r[v],&q[slot],pick(a,w,i));if(!ok)break;
            Job *j=&q[slot];Counts c=j->counts;
            if(w==0&&i>=0)ok=v?!c.regions&&!c.transfers: c.regions==2&&c.transfers==1;
            if(i>=0&&ok)printf("%u,%u,%ld,%c,%llu,%llu,%zu,%zu,%zu,%zu,%zu\n",w,block,i,v?'B':'A',(unsigned long long)j->cpu,(unsigned long long)j->wall,c.regions,c.bytes,c.transfers,c.allocs,c.alloc_bytes);
        }
        for(unsigned i=0;i<depth;i++)if(q[i].fence){ok=finish(&r[v],&q[i])&&ok;checked++;}
        ok=SDL_WaitForGPUIdle(gpu)&&ok;
    }
    if(ok)ok=controls(&r[1],p);
    SDL_WaitForGPUIdle(gpu);clear(&r[0]);clear(&r[1]);SDL_DestroyGPUDevice(gpu);
    if(ok)fprintf(stderr,"%zu complete exact UI-buffer samples incl warmups; arms isolated within depth %u\n",checked,depth);return ok;
}

static bool ui_render(Renderer *r,Record p[4],uint8_t **reference,bool candidate){
    const unsigned seq[]={0,0,0,0,1,2,2,0,0,0,3,3,3,3,3,0};
    clear(r);r->force_full_ui_uploads=!candidate;
    for(size_t i=0;i<sizeof(seq)/sizeof(seq[0]);i++){
        Record *f=&p[seq[i]];Packet packet=f->p;
        uint32_t w=f->s.width,h=f->s.height;if(i>=8&&i<11){w=w*3/4;h=h*3/4;}
        if(i==14){packet.shapeCount=packet.letterCount=0;}
        if(!targets(r,w,h))return false;Input in={.w=f->s.pointsWide,.h=f->s.pointsHigh};size_t bytes=(size_t)w*h*4;
        SDL_GPUTransferBuffer *read=transfer(r,SDL_GPU_TRANSFERBUFFERUSAGE_DOWNLOAD,bytes);SDL_GPUCommandBuffer *cmd=SDL_AcquireGPUCommandBuffer(r->gpu);
        if(!read||!cmd||!render(r,cmd,&packet,&in))return false;
        SDL_GPUCopyPass *pass=SDL_BeginGPUCopyPass(cmd);SDL_GPUTextureRegion a={.texture=r->color,.w=w,.h=h,.d=1};SDL_GPUTextureTransferInfo b={.transfer_buffer=read,.pixels_per_row=w,.rows_per_layer=h};SDL_DownloadFromGPUTexture(pass,&a,&b);SDL_EndGPUCopyPass(pass);
        SDL_GPUFence *fence=SDL_SubmitGPUCommandBufferAndAcquireFence(cmd);bool ok=fence&&SDL_WaitForGPUFences(r->gpu,true,&fence,1);if(fence)SDL_ReleaseGPUFence(r->gpu,fence);
        const uint8_t *mapped=ok?SDL_MapGPUTransferBuffer(r->gpu,read,false):NULL;ok=mapped!=NULL;
        if(ok){if(candidate)ok=!memcmp(reference[i],mapped,bytes);else{reference[i]=malloc(bytes);ok=reference[i]!=NULL;if(ok)memcpy(reference[i],mapped,bytes);}}
        if(mapped)SDL_UnmapGPUTransferBuffer(r->gpu,read);SDL_ReleaseGPUTransferBuffer(r->gpu,read);if(!ok)return false;
    }
    return true;
}
static void destroy(Renderer *r){
    if(!r->gpu)return;SDL_WaitForGPUIdle(r->gpu);clear_ui_ranges(r);release_scenery_stage(r);thumbnail_cache_clear(r);
    for(int i=0;i<PIPE_COUNT;i++)if(r->pipelines[i])SDL_ReleaseGPUGraphicsPipeline(r->gpu,r->pipelines[i]);
    if(r->sky_compute)SDL_ReleaseGPUComputePipeline(r->gpu,r->sky_compute);
    for(int i=0;i<TEX_COUNT;i++)release_texture(r,&r->tex[i]);release_texture(r,&r->color);release_texture(r,&r->msaa);release_texture(r,&r->depth);
    if(r->clamp)SDL_ReleaseGPUSampler(r->gpu,r->clamp);if(r->repeat)SDL_ReleaseGPUSampler(r->gpu,r->repeat);
    for(int i=0;i<BUF_COUNT;i++)if(r->buf[i])SDL_ReleaseGPUBuffer(r->gpu,r->buf[i]);SDL_DestroyGPUDevice(r->gpu);
}
int main(int argc,char **argv){
    if(argc!=7)return 1;Record p[4]={0};for(unsigned i=0;i<4;i++)if(!load(argv[3+i],&p[i])){fprintf(stderr,"invalid neutral UI KFR %s\n",argv[3+i]);return 1;}
    SDL_SetMainReady();if(!SDL_Init(SDL_INIT_VIDEO))return 1;bool ok=false;
    if(!strcmp(argv[1],"ui")){Renderer r={0};uint8_t *reference[16]={0};ok=setup(&r)&&ui_render(&r,p,reference,false)&&ui_render(&r,p,reference,true);for(unsigned i=0;i<16;i++)free(reference[i]);destroy(&r);if(ok)puts("16 complete neutral UI BGRA pairs exact (including resize/hide/show)");}
    else{long samples=strtol(argv[1],NULL,10),depth=strtol(argv[2],NULL,10);if(samples>0&&samples<=1000&&(depth==1||depth==3))ok=timing(p,samples,(unsigned)depth);}
    SDL_Quit();for(unsigned i=0;i<4;i++)free(p[i].record);return ok?0:1;
}
