// Linux matched test of the actual native PNG writer, using the pixels of
// verified stock captures. Timing includes encoding and SDL file output,
// excludes fixture load/comparison/GPU rendering. GNU ld wrappers count
// encodes and inject only the exceptional allocation/bound-miss controls.
#include "../../../native/vulkan/host.c"
#include <time.h>

static unsigned encodes,queries;
static bool fail_alloc,miss_bound;
void *__real_malloc(size_t);
void *__wrap_malloc(size_t n){
    if(fail_alloc){fail_alloc=false;return NULL;}
    return __real_malloc(n);
}
int __real_png_image_write_to_memory(png_imagep,void *,png_alloc_size_t *,int,const void *,png_int_32,const void *);
int __wrap_png_image_write_to_memory(png_imagep im,void *buf,png_alloc_size_t *bytes,
                                     int convert,const void *pixels,png_int_32 stride,const void *map){
    encodes++;queries+=buf==NULL;
    if(miss_bound&&buf){miss_bound=false;(*bytes)++;return 0;}
    return __real_png_image_write_to_memory(im,buf,bytes,convert,pixels,stride,map);
}

// Exact b139c24 implementation, paired in the same binary and process.
static bool original(const char *path,const uint8_t *pixels,uint32_t w,uint32_t h){
    png_image im={0};im.version=PNG_IMAGE_VERSION;im.width=w;im.height=h;im.format=PNG_FORMAT_BGRA;
    png_alloc_size_t size=0;
    if(!png_image_write_to_memory(&im,NULL,&size,0,pixels,0,NULL)){fprintf(stderr,"PNG: %s\n",im.message);return false;}
    void *bytes=malloc(size);if(!bytes)return false;
    bool ok=png_image_write_to_memory(&im,bytes,&size,0,pixels,0,NULL)!=0;
    if(ok){SDL_IOStream *file=SDL_IOFromFile(path,"wb");if(!file)ok=false;else{ok=SDL_WriteIO(file,bytes,size)==size;ok=SDL_CloseIO(file)&&ok;}}
    free(bytes);return ok;
}

static uint64_t tick(clockid_t clock){
    struct timespec t;
    clock_gettime(clock,&t);
    return (uint64_t)t.tv_sec*1000000000u+t.tv_nsec;
}

static bool same(const char *a,const char *b){
    FILE *x=fopen(a,"rb"),*y=fopen(b,"rb");bool ok=x&&y;
    unsigned char l[8192],r[8192];
    while(ok){
        size_t n=fread(l,1,sizeof(l),x),m=fread(r,1,sizeof(r),y);
        if(n!=m||memcmp(l,r,n)||ferror(x)||ferror(y)){ok=false;break;}
        if(!n)break;
    }
    if(x)fclose(x);
    if(y)fclose(y);
    return ok;
}

typedef struct { uint64_t cpu,wall;unsigned calls,query; } Sample;
static bool timed(bool candidate,const char *out,const uint8_t *pixels,uint32_t w,uint32_t h,Sample *s){
    encodes=queries=0;
    uint64_t wc=tick(CLOCK_MONOTONIC),cpu=tick(CLOCK_THREAD_CPUTIME_ID);
    bool ok=(candidate?png_save:original)(out,pixels,w,h);
    *s=(Sample){tick(CLOCK_THREAD_CPUTIME_ID)-cpu,tick(CLOCK_MONOTONIC)-wc,encodes,queries};
    return ok;
}

static bool verify_failure_controls(const char *out,const char *exact,const uint8_t *pixels,uint32_t w,uint32_t h){
    // Failing speculative malloc takes the original two-pass path, rather
    // than failing an otherwise successful capture.
    Sample s;
    fail_alloc=true;
    if(!timed(true,out,pixels,w,h,&s)||fail_alloc||s.calls!=2||s.query!=1||!same(out,exact))return false;
    // Simulated documented too-small return, then actual libpng fallback.
    miss_bound=true;
    if(!timed(true,out,pixels,w,h,&s)||miss_bound||s.calls!=3||s.query!=1||!same(out,exact))return false;
    // Invalid image must not open/truncate an existing successful capture.
    if(original(out,pixels,0,h)||!same(out,exact)||png_save(out,pixels,0,h)||!same(out,exact))return false;
    // Real filesystem error on the same destination for both paths.
    if(original("/dev/full",pixels,w,h)||png_save("/dev/full",pixels,w,h))return false;
    return true;
}

// A synthetic tiled image made from the stock pixels tests the bounded
// high-resolution fallback only; it is not measured or a visual workload.
static bool verify_large(const char *a,const char *b,const uint8_t *pixels,uint32_t w,uint32_t h){
    enum { EDGE=2048 };
    uint8_t *large=malloc((size_t)EDGE*EDGE*4);
    if(!large)return false;
    for(unsigned y=0;y<EDGE;y++)for(unsigned x=0;x<EDGE;x++)
        memcpy(large+((size_t)y*EDGE+x)*4,pixels+((size_t)(y%h)*w+x%w)*4,4);
    Sample old,newer;
    bool ok=timed(false,a,large,EDGE,EDGE,&old)&&timed(true,b,large,EDGE,EDGE,&newer)&&
            old.calls==2&&old.query==1&&newer.calls==2&&newer.query==1&&same(a,b);
    free(large);
    return ok;
}

int main(int argc,char **argv){
    if(argc<5){fprintf(stderr,"usage: png-capture-driver PAIRS A.png B.png CAPTURE.png [CAPTURE.png ...]\n");return 1;}
    char *end=NULL;long n=strtol(argv[1],&end,10);
    if(*end||n<0||n>1000)return 1;
    const char *a=argv[2],*b=argv[3];
    if(!strcmp(a,b))return 1;
    SDL_SetMainReady();
    if(!SDL_Init(0))return 1;
    png_image limits={.version=PNG_IMAGE_VERSION,.width=1440,.height=900,.format=PNG_FORMAT_BGRA};
    if(!png_capture_capacity(limits)||png_capture_capacity(limits)>16u*1024u*1024u)return 1;
    limits.width=3840;limits.height=2160;
    if(png_capture_capacity(limits))return 1;
    limits.width=UINT32_MAX;limits.height=UINT32_MAX;
    if(png_capture_capacity(limits))return 1;
    limits.width=0;limits.height=900;
    if(png_capture_capacity(limits))return 1;
    puts("case,block,pair,variant,thread_cpu_ns,wall_ns,encodes,size_queries,capacity");
    for(int i=4;i<argc;i++){
        png_image im={.version=PNG_IMAGE_VERSION};
        if(!strcmp(argv[i],a)||!strcmp(argv[i],b)||!png_image_begin_read_from_file(&im,argv[i]))return 1;
        im.format=PNG_FORMAT_BGRA;
        uint32_t w=im.width,h=im.height;
        uint8_t *pixels=malloc(PNG_IMAGE_SIZE(im));
        if(!pixels||!png_image_finish_read(&im,NULL,pixels,0,NULL))return 1;
        png_image_free(&im);
        png_image capacity_image={.version=PNG_IMAGE_VERSION,.width=w,.height=h,.format=PNG_FORMAT_BGRA};
        png_alloc_size_t capacity=png_capture_capacity(capacity_image);
        if(n==0){
            if(!png_save(b,pixels,w,h)||!same(b,argv[i])||
               (capacity&&!verify_failure_controls(b,argv[i],pixels,w,h))||
               !verify_large(a,b,pixels,w,h))return 1;
            fprintf(stderr,"exact PNG controls: %s %ux%u capacity=%zu\n",argv[i],w,h,(size_t)capacity);
            free(pixels);
            continue;
        }
        for(int block=0;block<3;block++)for(long j=-2;j<n;j++){
            Sample s[2];
            for(int k=0;k<2;k++){
                int v=(k+block+(j&1))&1;
                if(!timed(v,v?b:a,pixels,w,h,&s[v]))return 1;
            }
            if(!same(a,b)||!same(a,argv[i])||s[0].calls!=2||s[0].query!=1||
               s[1].calls!=(capacity?1:2)||s[1].query!=(capacity?0:1))return 1;
            if(j>=0)for(int v=0;v<2;v++)
                printf("%s,%d,%ld,%c,%llu,%llu,%u,%u,%zu\n",strrchr(argv[i],'/')?strrchr(argv[i],'/')+1:argv[i],block,j,v?'B':'A',
                       (unsigned long long)s[v].cpu,(unsigned long long)s[v].wall,s[v].calls,s[v].query,(size_t)capacity);
        }
        fprintf(stderr,"exact PNG writes: %s %ux%u capacity=%zu\n",argv[i],w,h,(size_t)capacity);
        free(pixels);
    }
    SDL_Quit();
    return 0;
}
