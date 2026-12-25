// Linux native texture-path probe for trusted, actual stock KFR6 captures.
// Uses the production native renderer and real SDL Vulkan resources, compares
// every layer/mip byte and actual full rendered BGRA pixels. Timing is the
// thumbnail update call only, not readback, rendering or fence wait.
#include "../../../native/vulkan/host.c"
#include <time.h>
#include <zlib.h>

enum { MIPS=8, DEPTH_MAX=3 };
// Linker wrappers count only calls made by the host's timed update
// interval; all calls still execute the actual SDL entry point.
typedef struct { size_t regions,bytes,layers,mip_calls; } TextureCounts;
static TextureCounts counts;
static bool counting,fail_texture;
static size_t fail_malloc_size;
void *__real_malloc(size_t);
void *__wrap_malloc(size_t n){
    if(fail_malloc_size&&n==fail_malloc_size){fail_malloc_size=0;return NULL;}
    return __real_malloc(n);
}
SDL_GPUTexture *__real_SDL_CreateGPUTexture(SDL_GPUDevice *,const SDL_GPUTextureCreateInfo *);
SDL_GPUTexture *__wrap_SDL_CreateGPUTexture(SDL_GPUDevice *gpu,const SDL_GPUTextureCreateInfo *info){
    if(counting)counts.layers+=info->layer_count_or_depth;
    if(fail_texture){fail_texture=false;return NULL;}
    return __real_SDL_CreateGPUTexture(gpu,info);
}
void __real_SDL_UploadToGPUTexture(SDL_GPUCopyPass *,const SDL_GPUTextureTransferInfo *,const SDL_GPUTextureRegion *,bool);
void __wrap_SDL_UploadToGPUTexture(SDL_GPUCopyPass *pass,const SDL_GPUTextureTransferInfo *from,const SDL_GPUTextureRegion *to,bool cycle){
    if(counting){counts.regions++;counts.bytes+=(size_t)to->w*to->h*to->d*4;}
    __real_SDL_UploadToGPUTexture(pass,from,to,cycle);
}
void __real_SDL_GenerateMipmapsForGPUTexture(SDL_GPUCommandBuffer *,SDL_GPUTexture *);
void __wrap_SDL_GenerateMipmapsForGPUTexture(SDL_GPUCommandBuffer *cmd,SDL_GPUTexture *t){
    if(counting)counts.mip_calls++;
    __real_SDL_GenerateMipmapsForGPUTexture(cmd,t);
}
typedef struct {
    unsigned char *record;
    Packet p;
    Surface s;
    size_t bytes;
} Record;

static uint32_t word(const unsigned char *p){
    return (uint32_t)p[0]|(uint32_t)p[1]<<8|(uint32_t)p[2]<<16|(uint32_t)p[3]<<24;
}
static uint64_t tick(clockid_t clock){
    struct timespec t;clock_gettime(clock,&t);
    return (uint64_t)t.tv_sec*1000000000u+t.tv_nsec;
}
static bool load(const char *path,Record *r){
    FILE *f=fopen(path,"rb");if(!f)return false;
    bool ok=false;
    if(fseek(f,0,SEEK_END))goto done;
    long length=ftell(f);
    if(length<408||length>128*1024*1024||fseek(f,0,SEEK_SET))goto done;
    size_t n=(size_t)length;unsigned char *b=malloc(n);r->record=b;
    if(!b||fread(b,1,n,f)!=n||memcmp(b,"KFR\x06",4)||crc32(0,b,(uInt)(n-4))!=word(b+n-4))goto done;
    r->s.width=word(b+4);r->s.height=word(b+8);memcpy(&r->s.pointsWide,b+12,8);
    if(!r->s.width||!r->s.height||r->s.width>8192||r->s.height>8192||
       (uint64_t)r->s.width*r->s.height>16777216||!isfinite(r->s.pointsWide)||!isfinite(r->s.pointsHigh)||
       r->s.pointsWide<1||r->s.pointsHigh<1)goto done;
    Packet *p=&r->p;
    p->revision=(uint64_t)word(b+20)|((uint64_t)word(b+24)<<32);
    p->activeCount=word(b+28);p->flexCount=word(b+32);memcpy(p->scene,b+36,sizeof(p->scene));
    size_t off=404,limit=n-4,poses=0;
    const size_t stride[]={12,20,40,4,64,32,32,32,32,56,1,20,1};
    for(size_t i=0;i<sizeof(stride)/sizeof(stride[0]);i++){
        if(off>limit||limit-off<4)goto done;
        size_t count=word(b+off);off+=4;
        if(count>(limit-off)/stride[i])goto done;
        const void *data=b+off;
        switch(i){
        case 0:p->shapes=data;p->shapeCount=count;break;
        case 1:p->letters=data;p->letterCount=count;break;
        case 2:p->model=data;p->modelCount=count;break;
        case 3:p->indices=data;p->indexCount=count;break;
        case 4:p->debris=data;p->debrisCount=count;break;
        case 5:p->flex=data;poses=count;break;
        case 6:if(count%81)goto done;p->terrain=data;p->patchCount=count/81;break;
        case 7:p->trees=data;p->treeCount=count;break;
        case 8:p->sprites=data;p->spriteCount=count;break;
        case 9:p->effects=data;p->effectCount=count;break;
        case 10:if(count%(512u*512u*4u))goto done;p->albedo=data;p->albedoCount=count/(512u*512u*4u);break;
        case 11:p->thumbnails=data;p->thumbnailCount=count;break;
        case 12:if(count%THUMB_BYTES)goto done;p->thumbnailPixels=data;p->thumbnailPages=count/THUMB_BYTES;r->bytes=count;break;
        }
        off+=count*stride[i];
    }
    if(off!=limit||(p->thumbnailCount&&!p->thumbnailPages)||p->thumbnailPages>512||p->activeCount>p->indexCount||p->flexCount>poses)goto done;
    for(size_t i=0;i<p->indexCount;i++)if(p->indices[i]>=p->modelCount)goto done;
    for(size_t i=0;i<p->debrisCount;i++){
        const DebrisDraw *d=&p->debris[i];
        if((size_t)d->first+d->count>p->indexCount||(size_t)d->flexStart+d->flexCount>poses)goto done;
    }
    size_t before=0;
    for(size_t i=0;i<p->thumbnailCount;i++){
        const Thumbnail *t=&p->thumbnails[i];
        if(t->page>=p->thumbnailPages||t->before<before||t->before>p->shapeCount)goto done;
        before=t->before;
    }
    ok=true;
done:
    fclose(f);
    if(!ok){free(r->record);r->record=NULL;}
    return ok;
}
static size_t mip_bytes(void){
    size_t total=0;
    for(unsigned w=THUMB_EDGE;w;w>>=1)total+=(size_t)w*w*4;
    return total;
}
typedef struct {
    SDL_GPUFence *fence;
    SDL_GPUTransferBuffer *read;
    const uint8_t *pixels;
    size_t pages;
    uint64_t cpu,wall;
    size_t overrides;
    TextureCounts counts;
} Job;
static bool queue_texture(Renderer *r,Job *j,const uint8_t *pixels,size_t count){
    j->pixels=pixels;j->pages=count;
    size_t total=count*mip_bytes();
    j->read=transfer(r,SDL_GPU_TRANSFERBUFFERUSAGE_DOWNLOAD,total);
    if(!j->read)return false;
    SDL_GPUCommandBuffer *cmd=SDL_AcquireGPUCommandBuffer(r->gpu);
    if(!cmd)return false;
    counts=(TextureCounts){0};counting=true;
    uint64_t wall=tick(CLOCK_MONOTONIC),cpu=tick(CLOCK_THREAD_CPUTIME_ID);
    bool ok=r->force_full_thumbnails?pages(r,cmd,THUMBS,pixels,count,THUMB_EDGE):thumbnail_pages(r,cmd,pixels,count);
    j->cpu=tick(CLOCK_THREAD_CPUTIME_ID)-cpu;j->wall=tick(CLOCK_MONOTONIC)-wall;
    counting=false;j->counts=counts;
    j->overrides=r->thumbnails.overrides;
    if(!ok){SDL_CancelGPUCommandBuffer(cmd);return false;}
    SDL_GPUCopyPass *pass=SDL_BeginGPUCopyPass(cmd);
    uint32_t offset=0;
    for(size_t i=0;i<count;i++){
        uint32_t page=(uint32_t)i;
        SDL_GPUTexture *t=thumbnail_layer(r,&page);
        for(unsigned mip=0,w=THUMB_EDGE;mip<MIPS;mip++,w>>=1){
            SDL_GPUTextureRegion from={.texture=t,.mip_level=mip,.layer=page,.w=w,.h=w,.d=1};
            SDL_GPUTextureTransferInfo to={.transfer_buffer=j->read,.offset=offset,.pixels_per_row=w,.rows_per_layer=w};
            SDL_DownloadFromGPUTexture(pass,&from,&to);
            offset+=w*w*4;
        }
    }
    SDL_EndGPUCopyPass(pass);
    j->fence=SDL_SubmitGPUCommandBufferAndAcquireFence(cmd);
    return j->fence!=NULL;
}
static bool finish_texture(SDL_GPUDevice *gpu,Job *a,Job *b){
    if(!a->fence||!b->fence||a->pages!=b->pages||a->pixels!=b->pixels)return false;
    SDL_GPUFence *f[]={a->fence,b->fence};
    bool ok=SDL_WaitForGPUFences(gpu,true,f,2);
    SDL_ReleaseGPUFence(gpu,f[0]);SDL_ReleaseGPUFence(gpu,f[1]);a->fence=b->fence=NULL;
    const unsigned char *x=SDL_MapGPUTransferBuffer(gpu,a->read,false),*y=SDL_MapGPUTransferBuffer(gpu,b->read,false);
    size_t stride=mip_bytes();
    ok=ok&&x&&y&&!memcmp(x,y,a->pages*stride);
    for(size_t i=0;ok&&i<a->pages;i++)ok=!memcmp(x+i*stride,a->pixels+i*THUMB_BYTES,THUMB_BYTES);
    if(x)SDL_UnmapGPUTransferBuffer(gpu,a->read);
    if(y)SDL_UnmapGPUTransferBuffer(gpu,b->read);
    SDL_ReleaseGPUTransferBuffer(gpu,a->read);SDL_ReleaseGPUTransferBuffer(gpu,b->read);a->read=b->read=NULL;
    return ok;
}
static bool finish_single(SDL_GPUDevice *gpu,Job *j,uint8_t *reference,bool compare){
    if(!j->fence)return false;
    bool ok=SDL_WaitForGPUFences(gpu,true,&j->fence,1);
    SDL_ReleaseGPUFence(gpu,j->fence);j->fence=NULL;
    const uint8_t *data=SDL_MapGPUTransferBuffer(gpu,j->read,false);
    size_t stride=mip_bytes(),total=j->pages*stride;
    ok=ok&&data;
    if(ok){
        if(compare)ok=!memcmp(reference,data,total);
        else memcpy(reference,data,total);
    }
    for(size_t i=0;ok&&i<j->pages;i++)ok=!memcmp(data+i*stride,j->pixels+i*THUMB_BYTES,THUMB_BYTES);
    if(data)SDL_UnmapGPUTransferBuffer(gpu,j->read);
    SDL_ReleaseGPUTransferBuffer(gpu,j->read);j->read=NULL;
    return ok;
}
// Separate serial control: retire the first variant completely before
// timing the other, avoiding cross-variant pending GPU work.
static bool pair_serial(Renderer r[2],Job j[2],const uint8_t *pixels,size_t count,unsigned order){
    uint8_t *reference=malloc(count*mip_bytes());
    if(!reference)return false;
    bool ok=true;
    for(unsigned k=0;ok&&k<2;k++){
        unsigned v=(order+k)&1;
        ok=queue_texture(&r[v],&j[v],pixels,count)&&finish_single(r[v].gpu,&j[v],reference,k!=0);
    }
    free(reference);
    return ok;
}
static size_t different(const uint8_t *a,const uint8_t *b,size_t count){
    size_t n=0;
    for(size_t i=0;i<count;i++)n+=memcmp(a+i*THUMB_BYTES,b+i*THUMB_BYTES,THUMB_BYTES)!=0;
    return n;
}
static bool pair(Renderer r[2],Job j[2],const uint8_t *pixels,size_t count,unsigned order){
    for(unsigned k=0;k<2;k++){
        unsigned v=(order+k)&1;
        if(!queue_texture(&r[v],&j[v],pixels,count))return false;
    }
    return true;
}
static void clear(Renderer *r){
    thumbnail_cache_clear(r);
    release_texture(r,&r->tex[THUMBS]);
}

static bool texture_pairs(Record p[3],long samples,unsigned depth,bool debug){
    size_t pages=p[0].p.thumbnailPages;
    if(pages!=p[1].p.thumbnailPages||pages!=p[2].p.thumbnailPages||pages<=THUMB_OVERRIDE_MAX||pages>THUMB_ANCHOR_MAX||
       different(p[0].p.thumbnailPixels,p[1].p.thumbnailPixels,pages)!=1||
       different(p[0].p.thumbnailPixels,p[2].p.thumbnailPixels,pages)!=1||
       different(p[1].p.thumbnailPixels,p[2].p.thumbnailPixels,pages)!=1)return false;
    SDL_GPUDevice *gpu=SDL_CreateGPUDevice(SDL_GPU_SHADERFORMAT_SPIRV,debug,"vulkan");
    if(!gpu||strcmp(SDL_GetGPUDeviceDriver(gpu),"vulkan"))return false;
    Renderer r[2]={{.gpu=gpu,.force_full_thumbnails=true},{.gpu=gpu}};
    bool ok=true,serial=depth==0;
    if(serial)depth=1;
    Job j[DEPTH_MAX][2]={0};
    size_t finished=0;
    puts("block,pair,phase,variant,thread_cpu_ns,wall_ns,overrides,pages,upload_regions,upload_bytes,new_layers,mip_calls");
    for(unsigned block=0;ok&&block<3;block++){
        // First full array is unarmed. A second same-count revision
        // establishes the actual phase-zero anchor, then alternate two
        // different non-anchor stock phases. No zero-upload anchor return
        // is counted as a moving-page timing win.
        clear(&r[0]);clear(&r[1]);
        ok=pair(r,j[0],p[2].p.thumbnailPixels,pages,block)&&!r[1].thumbnails.anchor&&
           finish_texture(gpu,&j[0][0],&j[0][1])&&
           pair(r,j[0],p[0].p.thumbnailPixels,pages,block)&&r[1].thumbnails.anchor&&
           finish_texture(gpu,&j[0][0],&j[0][1]);
        if(!ok||r[1].thumbnails.overrides){ok=false;break;}
        for(long i=-6;ok&&i<samples;i++){
            unsigned slot=(unsigned)(i+6)%depth,phase=1+(unsigned)(i+6)%2;
            if(j[slot][0].fence){ok=finish_texture(gpu,&j[slot][0],&j[slot][1]);finished++;}
            if(!ok)break;
            if(serial){
                ok=pair_serial(r,j[slot],p[phase].p.thumbnailPixels,pages,(unsigned)(i+block)&1);
                finished++;
            }else ok=pair(r,j[slot],p[phase].p.thumbnailPixels,pages,(unsigned)(i+block)&1);
            if(!ok||j[slot][1].overrides!=1){ok=false;break;}
            for(unsigned v=0;v<2;v++){
                size_t layers=v?1:pages;
                const Job *x=&j[slot][v];
                if(x->counts.regions!=layers||x->counts.bytes!=layers*THUMB_BYTES||
                   x->counts.layers!=layers||x->counts.mip_calls!=1){ok=false;break;}
                if(i>=0)printf("%u,%ld,%u,%c,%llu,%llu,%zu,%zu,%zu,%zu,%zu,%zu\n",block,i,phase,v?'B':'A',
                               (unsigned long long)x->cpu,(unsigned long long)x->wall,x->overrides,pages,
                               x->counts.regions,x->counts.bytes,x->counts.layers,x->counts.mip_calls);
            }
        }
        for(unsigned i=0;i<depth;i++)if(j[i][0].fence){ok=finish_texture(gpu,&j[i][0],&j[i][1])&&ok;finished++;}
    }
    // Exact anchor return, sparse/repeated override, different count,
    // >4 dirty pages, and bounded cache bypass. Controls are not timed.
    uint8_t *many=malloc(pages*THUMB_BYTES),*four=malloc(pages*THUMB_BYTES),
            *three=malloc(pages*THUMB_BYTES),*large=malloc((THUMB_ANCHOR_MAX+1u)*THUMB_BYTES);
    if(ok&&many&&four&&three&&large){
        memcpy(many,p[0].p.thumbnailPixels,pages*THUMB_BYTES);
        for(size_t i=0;i<THUMB_OVERRIDE_MAX+1u;i++)many[i*THUMB_BYTES]^=1;
        memcpy(four,many,pages*THUMB_BYTES);four[THUMB_OVERRIDE_MAX*THUMB_BYTES]^=1;
        memcpy(three,four,pages*THUMB_BYTES);three[0]^=1;
        for(size_t i=0;i<THUMB_ANCHOR_MAX+1u;i++)
            memcpy(large+i*THUMB_BYTES,p[0].p.thumbnailPixels+(i%pages)*THUMB_BYTES,THUMB_BYTES);
        ok=pair(r,j[0],p[0].p.thumbnailPixels,pages,0)&&!j[0][1].overrides&&
           pair(r,j[1],p[1].p.thumbnailPixels,pages,1)&&j[1][1].overrides==1&&
           pair(r,j[2],p[1].p.thumbnailPixels,pages,0)&&j[2][1].overrides==1;
        for(unsigned i=0;i<3;i++)if(j[i][0].fence)ok=finish_texture(gpu,&j[i][0],&j[i][1])&&ok;
        if(ok)ok=pair(r,j[0],four,pages,1)&&j[0][1].overrides==THUMB_OVERRIDE_MAX&&
                 pair(r,j[1],three,pages,0)&&j[1][1].overrides==THUMB_OVERRIDE_MAX-1&&
                 pair(r,j[2],many,pages,1)&&!j[2][1].overrides;
        for(unsigned i=0;i<3;i++)if(j[i][0].fence)ok=finish_texture(gpu,&j[i][0],&j[i][1])&&ok;
        if(ok)ok=pair(r,j[0],p[0].p.thumbnailPixels,pages-1,0)&&!j[0][1].overrides&&
                 pair(r,j[1],large,THUMB_ANCHOR_MAX+1u,1)&&!r[1].thumbnails.anchor&&
                 pair(r,j[2],p[0].p.thumbnailPixels,pages,0)&&!r[1].thumbnails.anchor;
        for(unsigned i=0;i<3;i++)if(j[i][0].fence)ok=finish_texture(gpu,&j[i][0],&j[i][1])&&ok;
        if(ok){
            // Fail the prospective small override's host allocation,
            // then the next override's texture creation, and finally a
            // full array's optional anchor snapshot. SDL still performs
            // the original real full-array upload in each fallback.
            ok=pair(r,j[0],p[0].p.thumbnailPixels,pages,0)&&r[1].thumbnails.anchor&&
               finish_texture(gpu,&j[0][0],&j[0][1])&&
               queue_texture(&r[0],&j[0][0],p[1].p.thumbnailPixels,pages);
            fail_malloc_size=THUMB_BYTES;
            ok=ok&&queue_texture(&r[1],&j[0][1],p[1].p.thumbnailPixels,pages)&&
               !fail_malloc_size&&!r[1].thumbnails.anchor&&finish_texture(gpu,&j[0][0],&j[0][1]);
            if(ok){
                ok=pair(r,j[0],p[1].p.thumbnailPixels,pages,0)&&r[1].thumbnails.anchor&&
                   finish_texture(gpu,&j[0][0],&j[0][1])&&
                   queue_texture(&r[0],&j[0][0],p[2].p.thumbnailPixels,pages);
                fail_texture=true;
                ok=ok&&queue_texture(&r[1],&j[0][1],p[2].p.thumbnailPixels,pages)&&
                   !fail_texture&&!r[1].thumbnails.anchor&&finish_texture(gpu,&j[0][0],&j[0][1]);
            }
            if(ok){
                clear(&r[1]);
                ok=pair(r,j[0],p[0].p.thumbnailPixels,pages,0)&&!r[1].thumbnails.anchor&&
                   finish_texture(gpu,&j[0][0],&j[0][1])&&
                   queue_texture(&r[0],&j[0][0],p[0].p.thumbnailPixels,pages);
                fail_malloc_size=pages*THUMB_BYTES;
                ok=ok&&queue_texture(&r[1],&j[0][1],p[0].p.thumbnailPixels,pages)&&
                   !fail_malloc_size&&!r[1].thumbnails.anchor&&finish_texture(gpu,&j[0][0],&j[0][1]);
            }
        }
    }else ok=false;
    free(many);free(four);free(three);free(large);
    SDL_WaitForGPUIdle(gpu);clear(&r[0]);clear(&r[1]);
    SDL_DestroyGPUDevice(gpu);
    if(ok)fprintf(stderr,"%zu %s full-mip comparisons plus 15 controls passed; %zu actual pages\n",finished,serial?"serial":"queued",pages);
    return ok;
}

// Independent cold/count-change control: both variants start without a
// cached array before every update, so the candidate pays its snapshot
// construction cost. Every full mip is still compared.
static bool cold_reloads(Record p[3],long samples){
    SDL_GPUDevice *gpu=SDL_CreateGPUDevice(SDL_GPU_SHADERFORMAT_SPIRV,false,"vulkan");
    if(!gpu||strcmp(SDL_GetGPUDeviceDriver(gpu),"vulkan"))return false;
    Renderer r[2]={{.gpu=gpu,.force_full_thumbnails=true},{.gpu=gpu}};
    bool ok=true;Job j[2]={0};
    puts("block,pair,phase,variant,thread_cpu_ns,wall_ns,overrides,pages,upload_regions,upload_bytes,new_layers,mip_calls");
    for(unsigned block=0;ok&&block<3;block++)for(long i=-3;ok&&i<samples;i++){
        unsigned phase=(unsigned)(i+3)%3;
        size_t pages=p[phase].p.thumbnailPages;
        clear(&r[0]);clear(&r[1]);
        ok=pair_serial(r,j,p[phase].p.thumbnailPixels,pages,(unsigned)(i+block)&1);
        if(!ok||r[1].thumbnails.overrides||r[1].thumbnails.anchor||r[1].thumbnails.pages!=pages){ok=false;break;}
        for(unsigned v=0;v<2;v++){
            const Job *x=&j[v];
            if(x->counts.regions!=pages||x->counts.bytes!=pages*THUMB_BYTES||
               x->counts.layers!=pages||x->counts.mip_calls!=1){ok=false;break;}
            if(i>=0)printf("%u,%ld,%u,%c,%llu,%llu,%zu,%zu,%zu,%zu,%zu,%zu\n",block,i,phase,v?'B':'A',
                           (unsigned long long)x->cpu,(unsigned long long)x->wall,x->overrides,pages,
                           x->counts.regions,x->counts.bytes,x->counts.layers,x->counts.mip_calls);
        }
    }
    SDL_WaitForGPUIdle(gpu);clear(&r[0]);clear(&r[1]);SDL_DestroyGPUDevice(gpu);
    if(ok)fprintf(stderr,"%ld cold full-mip comparisons passed\n",3*samples);
    return ok;
}

static void cleanup(Renderer *r){
    if(!r->gpu)return;
    SDL_WaitForGPUIdle(r->gpu);
    release_scenery_stage(r);thumbnail_cache_clear(r);
    for(int i=0;i<PIPE_COUNT;i++)if(r->pipelines[i])SDL_ReleaseGPUGraphicsPipeline(r->gpu,r->pipelines[i]);
    if(r->sky_compute)SDL_ReleaseGPUComputePipeline(r->gpu,r->sky_compute);
    for(int i=0;i<TEX_COUNT;i++)release_texture(r,&r->tex[i]);
    release_texture(r,&r->color);release_texture(r,&r->msaa);release_texture(r,&r->depth);
    if(r->clamp)SDL_ReleaseGPUSampler(r->gpu,r->clamp);
    if(r->repeat)SDL_ReleaseGPUSampler(r->gpu,r->repeat);
    for(int i=0;i<BUF_COUNT;i++)if(r->buf[i])SDL_ReleaseGPUBuffer(r->gpu,r->buf[i]);
    SDL_DestroyGPUDevice(r->gpu);
}

static uint8_t *read_png(const char *path,Surface s){
    png_image im={.version=PNG_IMAGE_VERSION};
    if(!png_image_begin_read_from_file(&im,path))return NULL;
    if(im.width!=s.width||im.height!=s.height){png_image_free(&im);return NULL;}
    im.format=PNG_FORMAT_BGRA;
    uint8_t *pixels=malloc(PNG_IMAGE_SIZE(im));
    bool ok=pixels&&png_image_finish_read(&im,NULL,pixels,0,NULL);
    png_image_free(&im);
    if(!ok){free(pixels);return NULL;}
    return pixels;
}
static bool full_render(Record p[3],char *png[3]){
    Renderer r={.force_scenery_uploads=true};
    bool ok=setup(&r);
    uint8_t *expected[3]={0};
    for(unsigned i=0;ok&&i<3;i++){expected[i]=read_png(png[i],p[i].s);ok=expected[i]!=NULL;}
    // One synthetic no-thumbnail frame between exact repeated phase2
    // revisions exercises visibility-gap invalidation; it is not a stock
    // screenshot. The other seven frames each use an actual KFR/PNG.
    const unsigned phase[]={0,1,2,1,0,2,2,2};
    const unsigned revision[]={1,2,3,4,5,6,6,6};
    const unsigned overrides[]={0,0,1,0,1,1,0,0};
    uint8_t *gap=NULL;
    for(unsigned v=0;ok&&v<2;v++){
        clear(&r);r.thumbnail_ready=false;r.force_full_thumbnails=v==0;
        for(unsigned i=0;ok&&i<sizeof(phase)/sizeof(phase[0]);i++){
            Record *f=&p[phase[i]];Packet packet=f->p;packet.thumbnailRevision=revision[i];
            bool empty=i==6;
            if(empty){packet.thumbnailCount=0;packet.thumbnailPages=0;}
            Input input={.w=f->s.pointsWide,.h=f->s.pointsHigh,.x=-1,.y=-1};
            if(!targets(&r,f->s.width,f->s.height)){ok=false;break;}
            size_t bytes=(size_t)f->s.width*f->s.height*4;
            SDL_GPUTransferBuffer *read=transfer(&r,SDL_GPU_TRANSFERBUFFERUSAGE_DOWNLOAD,bytes);
            SDL_GPUCommandBuffer *cmd=SDL_AcquireGPUCommandBuffer(r.gpu);
            if(!read||!cmd){ok=false;break;}
            if(!render(&r,cmd,&packet,&input)){SDL_CancelGPUCommandBuffer(cmd);ok=false;break;}
            if(v&&(r.thumbnails.overrides!=overrides[i]||
                   (empty&&(r.thumbnails.anchor||r.thumbnail_ready)))){
                SDL_CancelGPUCommandBuffer(cmd);ok=false;break;
            }
            SDL_GPUCopyPass *copy=SDL_BeginGPUCopyPass(cmd);
            SDL_GPUTextureRegion from={.texture=r.color,.w=f->s.width,.h=f->s.height,.d=1};
            SDL_GPUTextureTransferInfo to={.transfer_buffer=read,.pixels_per_row=f->s.width,.rows_per_layer=f->s.height};
            SDL_DownloadFromGPUTexture(copy,&from,&to);SDL_EndGPUCopyPass(copy);
            SDL_GPUFence *fence=SDL_SubmitGPUCommandBufferAndAcquireFence(cmd);
            ok=fence&&SDL_WaitForGPUFences(r.gpu,true,&fence,1);
            if(fence)SDL_ReleaseGPUFence(r.gpu,fence);
            if(ok){
                const void *pixels=SDL_MapGPUTransferBuffer(r.gpu,read,false);
                if(empty&&!v&&pixels){gap=malloc(bytes);if(gap)memcpy(gap,pixels,bytes);ok=gap!=NULL;}
                else ok=pixels&&(!empty||gap)&&!memcmp(pixels,empty?gap:expected[phase[i]],bytes);
                if(pixels)SDL_UnmapGPUTransferBuffer(r.gpu,read);
            }
            SDL_ReleaseGPUTransferBuffer(r.gpu,read);
            if(!ok)fprintf(stderr,"full render mismatch variant %u phase %u\n",v,phase[i]);
        }
    }
    for(unsigned i=0;i<3;i++)free(expected[i]);
    free(gap);cleanup(&r);
    if(ok)puts("14 actual stock phase render readbacks match original CLI PNG pixels; synthetic visibility gap also exact");
    return ok;
}

int main(int argc,char **argv){
    if(argc!=6&&argc!=8){fprintf(stderr,"usage: thumbnail-pages-driver PAIRS DEPTH(0-3|cold) anchor.kfr phase1.kfr phase2.kfr OR full anchor.kfr phase1.kfr phase2.kfr anchor.png phase1.png phase2.png\n");return 1;}
    bool full=!strcmp(argv[1],"full");
    if((full&&argc!=8)||(!full&&argc!=6))return 1;
    uint16_t little=1;if(*(uint8_t *)&little!=1)return 1;
    Record p[3]={0};unsigned start=full?2:3;
    for(unsigned i=0;i<3;i++)if(!load(argv[start+i],&p[i])){fprintf(stderr,"bad trusted KFR %s\n",argv[start+i]);return 1;}
    SDL_SetMainReady();if(!SDL_Init(SDL_INIT_VIDEO))return 1;
    bool ok=false;
    if(full)ok=full_render(p,argv+5);
    else{
        char *end=NULL,*depth_end=NULL;long n=strtol(argv[1],&end,10);
        unsigned long depth=strtoul(argv[2],&depth_end,10);
        if(!*end&&n>0&&n<=1000){
            if(!strcmp(argv[2],"cold"))ok=cold_reloads(p,n);
            else if(*argv[2]&&!*depth_end&&depth<=DEPTH_MAX)
                ok=texture_pairs(p,n,(unsigned)depth,getenv("ASTRAL_EXPLORERS_VULKAN_DEBUG")!=NULL);
        }
    }
    SDL_Quit();for(unsigned i=0;i<3;i++)free(p[i].record);
    return ok?0:1;
}
