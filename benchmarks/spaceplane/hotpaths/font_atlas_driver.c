// Actual neutral font startup path. old_font.inc is extracted unchanged
// from the exact base by tools/build_font_atlas_probe.py.
#include "../../../native/vulkan/host.c"
#include "old_font.inc"
#include <time.h>
#include <zlib.h>

typedef struct {size_t allocations,bytes,transfers,releases,texture_calls,uploads,upload_bytes;} Counts;
static Counts counts;static bool counting,fail_transfer,fail_map;
void *__real_malloc(size_t);void *__real_calloc(size_t,size_t);
void *__wrap_malloc(size_t n){if(counting){counts.allocations++;counts.bytes+=n;}return __real_malloc(n);}
void *__wrap_calloc(size_t n,size_t s){if(counting){counts.allocations++;counts.bytes+=n*s;}return __real_calloc(n,s);}
SDL_GPUTransferBuffer *__real_SDL_CreateGPUTransferBuffer(SDL_GPUDevice *,const SDL_GPUTransferBufferCreateInfo *);
SDL_GPUTransferBuffer *__wrap_SDL_CreateGPUTransferBuffer(SDL_GPUDevice *g,const SDL_GPUTransferBufferCreateInfo *i){
    if(counting){counts.transfers++;if(fail_transfer){fail_transfer=false;return NULL;}}return __real_SDL_CreateGPUTransferBuffer(g,i);
}
void *__real_SDL_MapGPUTransferBuffer(SDL_GPUDevice *,SDL_GPUTransferBuffer *,bool);
void *__wrap_SDL_MapGPUTransferBuffer(SDL_GPUDevice *g,SDL_GPUTransferBuffer *b,bool c){
    if(counting&&fail_map){fail_map=false;return NULL;}return __real_SDL_MapGPUTransferBuffer(g,b,c);
}
void __real_SDL_ReleaseGPUTransferBuffer(SDL_GPUDevice *,SDL_GPUTransferBuffer *);
void __wrap_SDL_ReleaseGPUTransferBuffer(SDL_GPUDevice *g,SDL_GPUTransferBuffer *b){if(counting)counts.releases++;__real_SDL_ReleaseGPUTransferBuffer(g,b);}
SDL_GPUTexture *__real_SDL_CreateGPUTexture(SDL_GPUDevice *,const SDL_GPUTextureCreateInfo *);
SDL_GPUTexture *__wrap_SDL_CreateGPUTexture(SDL_GPUDevice *g,const SDL_GPUTextureCreateInfo *i){if(counting)counts.texture_calls++;return __real_SDL_CreateGPUTexture(g,i);}
void __real_SDL_UploadToGPUTexture(SDL_GPUCopyPass *,const SDL_GPUTextureTransferInfo *,const SDL_GPUTextureRegion *,bool);
void __wrap_SDL_UploadToGPUTexture(SDL_GPUCopyPass *p,const SDL_GPUTextureTransferInfo *a,const SDL_GPUTextureRegion *b,bool c){if(counting){counts.uploads++;counts.upload_bytes+=(size_t)b->w*b->h*b->d;}__real_SDL_UploadToGPUTexture(p,a,b,c);}
static uint64_t ns(clockid_t clock){struct timespec t;clock_gettime(clock,&t);return(uint64_t)t.tv_sec*1000000000u+t.tv_nsec;}
enum { ATLAS_BYTES=FONT_ATLAS_W*FONT_ATLAS_H };
typedef struct {uint8_t *pixels;float advance[FONT_GLYPHS];} Reference;
typedef bool (*FontFn)(Renderer *,SDL_GPUCommandBuffer *);
static FontFn arms[]={legacy_font,font_heap,font};

static bool single(Renderer *r,unsigned arm,Reference *ref,bool compare,uint64_t *cpu,uint64_t *wall){
    release_texture(r,&r->tex[ATLAS]);memset(r->adv,0,sizeof(r->adv));
    SDL_GPUTransferBuffer *read=transfer(r,SDL_GPU_TRANSFERBUFFERUSAGE_DOWNLOAD,ATLAS_BYTES);
    SDL_GPUCommandBuffer *cmd=SDL_AcquireGPUCommandBuffer(r->gpu);if(!read||!cmd)return false;
    counts=(Counts){0};counting=true;uint64_t begin=ns(CLOCK_THREAD_CPUTIME_ID),start=ns(CLOCK_MONOTONIC);
    bool ok=arms[arm](r,cmd);*cpu=ns(CLOCK_THREAD_CPUTIME_ID)-begin;*wall=ns(CLOCK_MONOTONIC)-start;counting=false;
    if(!ok){SDL_CancelGPUCommandBuffer(cmd);SDL_ReleaseGPUTransferBuffer(r->gpu,read);return false;}
    SDL_GPUCopyPass *pass=SDL_BeginGPUCopyPass(cmd);
    SDL_GPUTextureRegion from={.texture=r->tex[ATLAS],.w=FONT_ATLAS_W,.h=FONT_ATLAS_H,.d=1};
    SDL_GPUTextureTransferInfo to={.transfer_buffer=read,.pixels_per_row=FONT_ATLAS_W,.rows_per_layer=FONT_ATLAS_H};
    SDL_DownloadFromGPUTexture(pass,&from,&to);SDL_EndGPUCopyPass(pass);
    SDL_GPUFence *fence=SDL_SubmitGPUCommandBufferAndAcquireFence(cmd);ok=fence&&SDL_WaitForGPUFences(r->gpu,true,&fence,1);if(fence)SDL_ReleaseGPUFence(r->gpu,fence);
    const uint8_t *mapped=ok?SDL_MapGPUTransferBuffer(r->gpu,read,false):NULL;ok=mapped!=NULL;
    if(ok){if(compare)ok=!memcmp(ref->pixels,mapped,ATLAS_BYTES)&&!memcmp(ref->advance,r->adv,sizeof(r->adv));else{memcpy(ref->pixels,mapped,ATLAS_BYTES);memcpy(ref->advance,r->adv,sizeof(r->adv));}}
    if(mapped)SDL_UnmapGPUTransferBuffer(r->gpu,read);SDL_ReleaseGPUTransferBuffer(r->gpu,read);
    return ok;
}
static bool normal_controls(Renderer *r,Reference *ref){
    uint64_t cpu,wall;bool ok=true;
    fail_transfer=true;ok=single(r,2,ref,true,&cpu,&wall)&&!fail_transfer&&counts.allocations==1&&counts.bytes==ATLAS_BYTES&&counts.transfers==2&&counts.releases==1;
    fail_map=true;ok=ok&&single(r,2,ref,true,&cpu,&wall)&&!fail_map&&counts.allocations==1&&counts.bytes==ATLAS_BYTES&&counts.transfers==2&&counts.releases==2;
    const char *previous=getenv("ASTRAL_FONT_REGULAR");char *saved=previous?strdup(previous):NULL;
    if(ok){
        release_texture(r,&r->tex[ATLAS]);SDL_GPUCommandBuffer *cmd=SDL_AcquireGPUCommandBuffer(r->gpu);
        setenv("ASTRAL_FONT_REGULAR","/nonexistent/neutral-font-does-not-exist.ttf",1);
        counts=(Counts){0};counting=true;bool result=cmd&&font(r,cmd);counting=false;
        if(cmd)SDL_CancelGPUCommandBuffer(cmd);
        ok=!result&&!r->tex[ATLAS]&&counts.transfers==1&&counts.releases==1;
        if(saved)setenv("ASTRAL_FONT_REGULAR",saved,1);else unsetenv("ASTRAL_FONT_REGULAR");
    }
    free(saved);if(ok)fputs("Exact injected transfer/map fallback and missing-font resource cleanup passed\n",stderr);return ok;
}
static bool mono_control(Renderer *r,const char *path,Reference *ref){
    FT_Library lib;FT_Face face;if(FT_Init_FreeType(&lib))return false;
    if(FT_New_Face(lib,path,0,&face)){FT_Done_FreeType(lib);return false;}
    bool ok=FT_Set_Pixel_Sizes(face,0,48)==0&&FT_Load_Char(face,'A',FT_LOAD_RENDER)==0;
    FT_GlyphSlot glyph=face->glyph;FT_Bitmap b=glyph->bitmap;unsigned i=65;
    int64_t x0=(i%16)*FONT_CELL_W+6+(int64_t)glyph->bitmap_left,y0=(i/16)*FONT_CELL_H+6+(int64_t)(face->size->metrics.ascender>>6)-glyph->bitmap_top;
    ok=ok&&b.pixel_mode==FT_PIXEL_MODE_MONO&&b.width==13&&b.rows==8&&abs(b.pitch)<(int)b.width;
    fprintf(stderr,"Actual neutral BDF glyph: pixel_mode=%u, width=%u, rows=%u, packed pitch=%d\n",b.pixel_mode,b.width,b.rows,b.pitch);
    const uint16_t rows[8]={0x1f00,0x2080,0x4040,0x8020,0xfff8,0x8020,0x8020,0x8020};
    FT_Done_Face(face);FT_Done_FreeType(lib);
    const char *previous=getenv("ASTRAL_FONT_REGULAR");char *saved=previous?strdup(previous):NULL;
    setenv("ASTRAL_FONT_REGULAR",path,1);uint64_t cpu,wall;
    ok=ok&&single(r,1,ref,false,&cpu,&wall)&&single(r,2,ref,true,&cpu,&wall);
    for(unsigned y=0;ok&&y<8;y++)for(unsigned x=0;ok&&x<13;x++){
        uint8_t expected=(rows[y]&(0x8000u>>x))?255:0;
        ok=x0+(int64_t)x>=0&&y0+(int64_t)y>=0&&x0+x<FONT_ATLAS_W&&y0+y<FONT_ATLAS_H&&ref->pixels[(size_t)(y0+y)*FONT_ATLAS_W+(size_t)(x0+x)]==expected;
    }
    if(saved)setenv("ASTRAL_FONT_REGULAR",saved,1);else unsetenv("ASTRAL_FONT_REGULAR");free(saved);
    if(ok)fputs("Actual packed BDF glyph: every explicit bit expands to correct atlas coverage, heap/direct exact\n",stderr);return ok;
}
static bool timing(Renderer *r,long samples,const char *mono){
    Reference ref={.pixels=malloc(ATLAS_BYTES)};if(!ref.pixels)return false;uint64_t cpu,wall;
    bool ok=single(r,0,&ref,false,&cpu,&wall);puts("block,sample,arm,thread_cpu_ns,wall_ns,host_allocs,host_requested_bytes,transfer_creates,transfer_releases,texture_creates,uploads,upload_bytes");
    for(unsigned block=0;ok&&block<5;block++)for(long i=-3;ok&&i<samples;i++)for(unsigned k=0;ok&&k<3;k++){
        unsigned arm=(block+(unsigned)(i+3)+k)%3;
        ok=single(r,arm,&ref,true,&cpu,&wall)&&counts.allocations==(arm==2?0:1)&&counts.bytes==(arm==2?0:ATLAS_BYTES)&&counts.transfers==1&&counts.releases==1&&counts.texture_calls==1&&counts.uploads==1&&counts.upload_bytes==ATLAS_BYTES;
        if(ok&&i>=0)printf("%u,%ld,%u,%llu,%llu,%zu,%zu,%zu,%zu,%zu,%zu,%zu\n",block,i,arm,(unsigned long long)cpu,(unsigned long long)wall,counts.allocations,counts.bytes,counts.transfers,counts.releases,counts.texture_calls,counts.uploads,counts.upload_bytes);
    }
    if(ok)ok=normal_controls(r,&ref);if(ok&&mono)ok=mono_control(r,mono,&ref);free(ref.pixels);
    if(ok)fprintf(stderr,"%ld exact retained regular font atlas/advance observations across 3 arms (plus warmups)\n",5*samples*3);return ok;
}

// Actual neutral UI draw: load only indoor KFR9 shape/glyph arrays; omit
// model, terrain, thumbnail and other records. Compare native BGRA after
// replacing direct atlas with the exact legacy atlas.
static uint32_t word(const uint8_t *b){return(uint32_t)b[0]|(uint32_t)b[1]<<8|(uint32_t)b[2]<<16|(uint32_t)b[3]<<24;}
static uint8_t *load_ui(const char *path,Packet *p,Surface *s){
    FILE *f=fopen(path,"rb");if(!f)return NULL;uint8_t *b=NULL;bool ok=false;
    if(fseek(f,0,SEEK_END))goto done;long n=ftell(f);if(n<408||n>128*1024*1024||fseek(f,0,SEEK_SET))goto done;
    b=malloc((size_t)n);if(!b||fread(b,1,(size_t)n,f)!=(size_t)n||memcmp(b,"KFR\x09",4)||crc32(0,b,(uInt)(n-4))!=word(b+n-4))goto done;
    s->width=word(b+4);s->height=word(b+8);memcpy(&s->pointsWide,b+12,8);
    if(!s->width||!s->height||s->width>8192||s->height>8192||(uint64_t)s->width*s->height>16777216||!isfinite(s->pointsWide)||!isfinite(s->pointsHigh)||s->pointsWide<1||s->pointsHigh<1)goto done;
    memcpy(p->scene,b+36,sizeof(p->scene));if(p->scene[2]!=0||p->scene[82]>0)goto done;
    size_t off=404,limit=(size_t)n-4;const size_t stride[]={12,20,40,4,64,32,32,32,32,56,1,20,1,20,64};
    for(size_t i=0;i<sizeof(stride)/sizeof(stride[0]);i++){
        if(off>limit||limit-off<4)goto done;size_t count=word(b+off);off+=4;if(count>(limit-off)/stride[i])goto done;
        if(i==0){p->shapes=b+off;p->shapeCount=count;}if(i==1){p->letters=b+off;p->letterCount=count;}off+=count*stride[i];
    }
    ok=off==limit&&p->shapeCount&&p->letterCount;
done:fclose(f);if(!ok){free(b);b=NULL;}return b;
}
static bool draw_once(Renderer *r,const Packet *p,Surface s,uint8_t *reference,bool compare){
    size_t bytes=(size_t)s.width*s.height*4;Input in={.w=s.pointsWide,.h=s.pointsHigh};
    SDL_GPUTransferBuffer *read=transfer(r,SDL_GPU_TRANSFERBUFFERUSAGE_DOWNLOAD,bytes);SDL_GPUCommandBuffer *cmd=SDL_AcquireGPUCommandBuffer(r->gpu);
    if(!read||!cmd||!targets(r,s.width,s.height)||!render(r,cmd,p,&in))return false;
    SDL_GPUCopyPass *pass=SDL_BeginGPUCopyPass(cmd);SDL_GPUTextureRegion from={.texture=r->color,.w=s.width,.h=s.height,.d=1};SDL_GPUTextureTransferInfo to={.transfer_buffer=read,.pixels_per_row=s.width,.rows_per_layer=s.height};SDL_DownloadFromGPUTexture(pass,&from,&to);SDL_EndGPUCopyPass(pass);
    SDL_GPUFence *fence=SDL_SubmitGPUCommandBufferAndAcquireFence(cmd);bool ok=fence&&SDL_WaitForGPUFences(r->gpu,true,&fence,1);if(fence)SDL_ReleaseGPUFence(r->gpu,fence);
    const uint8_t *mapped=ok?SDL_MapGPUTransferBuffer(r->gpu,read,false):NULL;ok=mapped!=NULL;if(ok){if(compare)ok=!memcmp(reference,mapped,bytes);else memcpy(reference,mapped,bytes);}if(mapped)SDL_UnmapGPUTransferBuffer(r->gpu,read);SDL_ReleaseGPUTransferBuffer(r->gpu,read);return ok;
}
static void destroy(Renderer *r){
    if(!r->gpu)return;SDL_WaitForGPUIdle(r->gpu);clear_ui_ranges(r);release_scenery_stage(r);thumbnail_cache_clear(r);
    for(int i=0;i<PIPE_COUNT;i++)if(r->pipelines[i])SDL_ReleaseGPUGraphicsPipeline(r->gpu,r->pipelines[i]);if(r->sky_compute)SDL_ReleaseGPUComputePipeline(r->gpu,r->sky_compute);
    for(int i=0;i<TEX_COUNT;i++)release_texture(r,&r->tex[i]);release_texture(r,&r->color);release_texture(r,&r->msaa);release_texture(r,&r->depth);
    if(r->clamp)SDL_ReleaseGPUSampler(r->gpu,r->clamp);if(r->repeat)SDL_ReleaseGPUSampler(r->gpu,r->repeat);for(int i=0;i<BUF_COUNT;i++)if(r->buf[i])SDL_ReleaseGPUBuffer(r->gpu,r->buf[i]);SDL_DestroyGPUDevice(r->gpu);
}
int main(int argc,char **argv){
    if(argc!=3)return 1;SDL_SetMainReady();if(!SDL_Init(SDL_INIT_VIDEO))return 1;bool ok=false;
    Renderer r={.force_full_ui_uploads=true};
    if(!strcmp(argv[1],"ui")){
        Packet p={0};Surface s={0};uint8_t *record=load_ui(argv[2],&p,&s),*reference=record?malloc((size_t)s.width*s.height*4):NULL;
        ok=reference&&setup(&r)&&draw_once(&r,&p,s,reference,false);float advances[FONT_GLYPHS];memcpy(advances,r.adv,sizeof(advances));
        if(ok){release_texture(&r,&r.tex[ATLAS]);SDL_GPUCommandBuffer *cmd=SDL_AcquireGPUCommandBuffer(r.gpu);ok=cmd&&legacy_font(&r,cmd)&&SDL_SubmitGPUCommandBuffer(cmd)&&SDL_WaitForGPUIdle(r.gpu)&&!memcmp(advances,r.adv,sizeof(advances));}
        if(ok)ok=draw_once(&r,&p,s,reference,true);free(record);free(reference);if(ok)puts("Complete actual neutral UI BGRA direct/legacy atlas exact");
    }else{
        long samples=strtol(argv[1],NULL,10);r.gpu=SDL_CreateGPUDevice(SDL_GPU_SHADERFORMAT_SPIRV,getenv("ASTRAL_EXPLORERS_VULKAN_DEBUG")!=NULL,"vulkan");
        if(r.gpu&&samples>0&&samples<=1000)ok=timing(&r,samples,strcmp(argv[2],"-")?argv[2]:NULL);
    }
    destroy(&r);SDL_Quit();return ok?0:1;
}
