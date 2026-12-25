// Focused native transfer benchmark: use the real host upload functions
// and real unchanged stock KFR byte ranges, with actual Vulkan buffer
// uploads and readbacks. No renderer, terrain, shader or raster timings.
#include "../../../native/vulkan/host.c"
#include <time.h>
#include <zlib.h>

typedef struct {
    unsigned char *record;
    Packet p;
    size_t flex;
    const void *src[PACKED_UPLOAD_COUNT];
    size_t bytes[PACKED_UPLOAD_COUNT];
    uint32_t offsets[PACKED_UPLOAD_COUNT],total;
} Payload;
static const int slots[PACKED_UPLOAD_COUNT]={SHAPES,LETTERS,EFFECTS,FLEX};

static uint32_t word(const unsigned char *p){
    return (uint32_t)p[0]|(uint32_t)p[1]<<8|(uint32_t)p[2]<<16|(uint32_t)p[3]<<24;
}
static bool load_payload(const char *path,Payload *t){
    FILE *f=fopen(path,"rb");
    if(!f)return false;
    bool ok=false;
    if(fseek(f,0,SEEK_END))goto done;
    long length=ftell(f);
    if(length<408||length>128*1024*1024||fseek(f,0,SEEK_SET))goto done;
    size_t n=(size_t)length;
    unsigned char *b=malloc(n);
    t->record=b;
    if(!b||fread(b,1,n,f)!=n||memcmp(b,"KFR\x06",4))goto done;
    if(crc32(0,b,(uInt)(n-4))!=word(b+n-4))goto done;
    uint32_t raw=word(b+36+34*4);
    float show;
    memcpy(&show,&raw,sizeof(show));
    bool active=word(b+28)>0&&show>0;
    size_t limit=n-4,off=404,flex=active?word(b+32):0,poses=0;
    static const size_t stride[]={12,20,40,4,64,32,32,32,32,56,1,20,1};
    for(size_t i=0;i<sizeof(stride)/sizeof(stride[0]);i++){
        if(off>limit||limit-off<4)goto done;
        size_t count=word(b+off);off+=4;
        if(count>(limit-off)/stride[i])goto done;
        size_t bytes=count*stride[i];
        const unsigned char *p=b+off;
        if(i==0){t->p.shapes=p;t->p.shapeCount=count;t->src[0]=p;t->bytes[0]=bytes;}
        if(i==1){t->p.letters=p;t->p.letterCount=count;t->src[1]=p;t->bytes[1]=bytes;}
        if(i==4&&active)for(size_t j=0;j<count;j++){
            size_t first=word(p+j*64+56),amount=word(p+j*64+60);
            if(amount&&first+amount>flex)flex=first+amount;
        }
        if(i==5){t->p.flex=(const float (*)[8])p;t->src[3]=p;poses=count;}
        if(i==9){t->p.effects=(const Effect *)p;t->p.effectCount=count;t->src[2]=p;t->bytes[2]=bytes;}
        off+=bytes;
    }
    if(off!=limit||flex>poses)goto done;
    t->flex=flex;t->p.flexCount=flex;t->bytes[3]=flex*32;
    ok=packed_upload_layout(t->bytes,t->offsets,&t->total)&&t->total>0;
done:
    fclose(f);
    if(!ok){free(t->record);t->record=NULL;}
    return ok;
}

static uint64_t now(void){
    struct timespec t;
    clock_gettime(CLOCK_THREAD_CPUTIME_ID,&t);
    return (uint64_t)t.tv_sec*1000000000u+(uint64_t)t.tv_nsec;
}

typedef struct {
    Renderer r;
    SDL_GPUTransferBuffer *download;
} TestState;

static bool run_one(TestState *s,const Payload *p,bool packed,uint64_t *cpu,uint64_t *submit){
    Renderer *r=&s->r;
    SDL_GPUCommandBuffer *cmd=SDL_AcquireGPUCommandBuffer(r->gpu);
    if(!cmd)return false;
    uint64_t begin=now();
    SDL_GPUCopyPass *pass=SDL_BeginGPUCopyPass(cmd);
    bool ok=packed?upload_dynamic(r,pass,&p->p,p->flex):
        upload_separate(r,pass,slots,p->src,p->bytes);
    SDL_EndGPUCopyPass(pass);
    *cpu=now()-begin;
    if(!ok){SDL_CancelGPUCommandBuffer(cmd);return false;}
    // Compare every actual device-destination byte after each timed upload.
    // Readback encoding, fence wait, mapping and comparison are excluded
    // from the upload CPU timer and performed identically on the two sides.
    pass=SDL_BeginGPUCopyPass(cmd);
    for(size_t i=0;i<PACKED_UPLOAD_COUNT;i++)if(p->bytes[i]){
        SDL_GPUBufferRegion from={.buffer=r->buf[slots[i]],.size=(Uint32)p->bytes[i]};
        SDL_GPUTransferBufferLocation to={.transfer_buffer=s->download,.offset=p->offsets[i]};
        SDL_DownloadFromGPUBuffer(pass,&from,&to);
    }
    SDL_EndGPUCopyPass(pass);
    begin=now();
    SDL_GPUFence *f=SDL_SubmitGPUCommandBufferAndAcquireFence(cmd);
    *submit=now()-begin;
    if(!f)return false;
    ok=SDL_WaitForGPUFences(r->gpu,true,&f,1);
    SDL_ReleaseGPUFence(r->gpu,f);
    if(!ok)return false;
    const unsigned char *mapped=SDL_MapGPUTransferBuffer(r->gpu,s->download,false);
    if(!mapped)return false;
    for(size_t i=0;i<PACKED_UPLOAD_COUNT;i++)if(p->bytes[i])
        if(memcmp(mapped+p->offsets[i],p->src[i],p->bytes[i]))ok=false;
    SDL_UnmapGPUTransferBuffer(r->gpu,s->download);
    return ok;
}

int main(int argc,char **argv){
    // n pairs per block per scene, 30 excluded warmups. Reference and
    // candidate retain separate destination buffers on one driver device.
    if(argc<3){fprintf(stderr,"usage: packed-upload-driver PAIRS FILE.kfr...\n");return 1;}
    char *tail;
    long pairs=strtol(argv[1],&tail,10);
    if(*tail||pairs<1||pairs>1000)return 1;
    size_t count=(size_t)argc-2;
    Payload *payload=calloc(count,sizeof(*payload));
    if(!payload)return 1;
    uint32_t cap=0;
    bool ok=true;
    for(size_t j=0;j<count;j++){
        if(!load_payload(argv[j+2],&payload[j])){fprintf(stderr,"bad KFR: %s\n",argv[j+2]);ok=false;break;}
        if(payload[j].total>cap)cap=payload[j].total;
        fprintf(stderr,"payload,%zu,%u,%zu,%zu,%zu,%zu\n",j,payload[j].total,
                payload[j].bytes[0],payload[j].bytes[1],payload[j].bytes[2],payload[j].bytes[3]);
    }
    if(!ok){for(size_t j=0;j<count;j++)free(payload[j].record);free(payload);return 1;}
    // A tiny correctness-only additional range also fits, outside
    // measured stock payloads.
    if(cap>UINT32_MAX-sizeof(Effect)*2)return 1;
    cap+=(uint32_t)(sizeof(Effect)*2);
    SDL_SetMainReady();
    if(!SDL_Init(SDL_INIT_VIDEO)){SDL_Log("SDL init: %s",SDL_GetError());return 1;}
    SDL_GPUDevice *gpu=SDL_CreateGPUDevice(SDL_GPU_SHADERFORMAT_SPIRV,
                         getenv("ASTRAL_EXPLORERS_VULKAN_DEBUG")!=NULL,"vulkan");
    if(!gpu||strcmp(SDL_GetGPUDeviceDriver(gpu),"vulkan")){SDL_Log("GPU: %s",SDL_GetError());return 1;}
    TestState state[2]={0};
    for(int v=0;v<2;v++){
        state[v].r.gpu=gpu;
        state[v].r.force_full_ui_uploads=true;
        state[v].download=transfer(&state[v].r,SDL_GPU_TRANSFERBUFFERUSAGE_DOWNLOAD,cap);
        if(!state[v].download)ok=false;
    }
    for(unsigned block=0;ok&&block<3;block++)for(size_t c=0;ok&&c<count;c++){
        for(long i=0;ok&&i<pairs+30;i++){
            uint64_t cpu[2],submit[2];
            for(unsigned k=0;k<2;k++){
                unsigned v=(k+block+(unsigned)i)%2;
                if(!run_one(&state[v],&payload[c],v!=0,&cpu[v],&submit[v])){
                    fprintf(stderr,"upload/readback mismatch block %u case %zu frame %ld variant %u: %s\n",
                            block,c,i,v,SDL_GetError());ok=false;break;
                }
            }
            if(ok&&i>=30)printf("driver,%u,%zu,%ld,%llu,%llu,%llu,%llu\n",
                block,c,i-30,(unsigned long long)cpu[0],(unsigned long long)cpu[1],
                (unsigned long long)submit[0],(unsigned long long)submit[1]);
        }
    }
    // Also change the active stock payload on successive callbacks,
    // with no fresh renderer or cache reset between cases.
    for(size_t i=0;ok&&i<3*count;i++)for(int v=0;v<2;v++){
        uint64_t cpu,submit;
        if(!run_one(&state[v],&payload[i%count],v!=0,&cpu,&submit))ok=false;
    }
    // Generic opaque bytes exercise the fourth storage range, which is
    // empty in these stock captures. No shader interprets this data.
    // Also check the actual single-range fallback on stock shape bytes.
    uint32_t marker[28];
    for(size_t i=0;i<sizeof(marker)/sizeof(marker[0]);i++)marker[i]=(uint32_t)i*0x1234567u;
    size_t with_pose=0;
    for(size_t i=0;i<count;i++)if(payload[i].flex){with_pose=i;break;}
    Payload four=payload[with_pose],one={0};
    four.p.effects=(const Effect *)marker;four.p.effectCount=2;
    four.src[2]=marker;four.bytes[2]=sizeof(marker);
    // Destination readback staging reserves room for this extra range.
    if(!packed_upload_layout(four.bytes,four.offsets,&four.total)||four.total>cap)ok=false;
    one.p.shapes=payload[0].p.shapes;one.p.shapeCount=payload[0].p.shapeCount;
    one.src[0]=payload[0].src[0];one.bytes[0]=payload[0].bytes[0];
    if(!packed_upload_layout(one.bytes,one.offsets,&one.total))ok=false;
    // Leave these correctness-only controls out of the timed rows.
    for(int v=0;ok&&v<2;v++){
        uint64_t cpu,submit;
        if(!run_one(&state[v],&four,v!=0,&cpu,&submit)||
           !run_one(&state[v],&one,v!=0,&cpu,&submit))ok=false;
    }
    SDL_WaitForGPUIdle(gpu);
    for(int v=0;v<2;v++){
        if(state[v].download)SDL_ReleaseGPUTransferBuffer(gpu,state[v].download);
        for(int i=0;i<BUF_COUNT;i++)if(state[v].r.buf[i])SDL_ReleaseGPUBuffer(gpu,state[v].r.buf[i]);
    }
    SDL_DestroyGPUDevice(gpu);SDL_Quit();
    for(size_t j=0;j<count;j++)free(payload[j].record);
    free(payload);
    if(ok)fprintf(stderr,"all exact device destination readbacks passed\n");
    return ok?0:1;
}
