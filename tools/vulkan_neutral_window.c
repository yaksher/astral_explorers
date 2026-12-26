// Neutral SDL Vulkan host lifecycle check. No Rust game, simulation or
// pilot callback. Linux test driver wraps only the actual window acquire
// and submit to request offscreen resizes and deliver a synthetic focus
// event; physical display/focus qualification is not implied.
#include "../native/vulkan/host.c"

typedef struct { float x,y; uint32_t color; } NeutralVertex;
typedef struct {
    SDL_Window *window;
    NeutralVertex vertices[6];
    unsigned draws,submits,acquires,focus;
    bool pending,injected,failed,capturing;
} Trial;
static Trial trial;

SDL_Window *__real_SDL_CreateWindow(const char *,int,int,SDL_WindowFlags);
SDL_Window *__wrap_SDL_CreateWindow(const char *title,int w,int h,SDL_WindowFlags flags){
    trial.window=__real_SDL_CreateWindow(title,w,h,flags);
    return trial.window;
}

bool __real_SDL_WaitAndAcquireGPUSwapchainTexture(SDL_GPUCommandBuffer *,SDL_Window *,SDL_GPUTexture **,Uint32 *,Uint32 *);
bool __wrap_SDL_WaitAndAcquireGPUSwapchainTexture(SDL_GPUCommandBuffer *cmd,SDL_Window *window,SDL_GPUTexture **out,Uint32 *w,Uint32 *h){
    bool ok=__real_SDL_WaitAndAcquireGPUSwapchainTexture(cmd,window,out,w,h);
    if(ok&&*out){
        unsigned i=trial.acquires++;
        printf("neutral acquire %u %ux%u\n",i,*w,*h);
        // This exact-dimension oracle is for SDL's offscreen driver,
        // which does not rescale logical points to Retina/HiDPI pixels.
        if(strcmp(SDL_GetCurrentVideoDriver(),"offscreen")==0){
            uint32_t ew=i==1?1280u:1080u,eh=i==1?800u:720u;
            if(*w!=ew||*h!=eh)trial.failed=true;
        }
    }
    return ok;
}

bool __real_SDL_SubmitGPUCommandBuffer(SDL_GPUCommandBuffer *);
bool __wrap_SDL_SubmitGPUCommandBuffer(SDL_GPUCommandBuffer *cmd){
    bool ok=__real_SDL_SubmitGPUCommandBuffer(cmd);
    if(!trial.pending)return ok; // startup bake is not a window frame
    trial.pending=false;
    if(!ok)return false;
    unsigned n=++trial.submits;
    // Main-thread resize after the current acquired image is submitted.
    if(n==1){
        if(!SDL_SetWindowSize(trial.window,1280,800))trial.failed=true;
        SDL_Event e={0};
        e.type=SDL_EVENT_WINDOW_FOCUS_LOST;
        e.window.windowID=SDL_GetWindowID(trial.window);
        if(!SDL_PushEvent(&e))trial.failed=true;
        else trial.injected=true;
    }else if(n==2){
        if(!SDL_SetWindowSize(trial.window,1080,720))trial.failed=true;
    }
    return ok;
}

static bool neutral(void *data,const Input *in,Packet *p,const float *adv){
    (void)adv;
    Trial *t=data;
    if(in->focusLost){
        if(t->injected)t->focus++;
        return !t->failed;
    }
    unsigned i=t->draws++;
    float w=t->capturing?320.f:(i==1?1280.f:1080.f);
    float h=t->capturing?240.f:(i==1?800.f:720.f);
    if(in->w!=w||in->h!=h||t->failed)return false;
    printf("neutral callback %u %.0fx%.0f\n",i,in->w,in->h);
    // Single asymmetric colored HUD rectangle; no mesh, terrain, effects,
    // thumbnails, flight controls or physics data.
    float x=in->w*.17f,y=in->h*.63f;
    const uint32_t c=0x28d8b8ff;
    NeutralVertex v[6]={{x,y,c},{x+32,y,c},{x+32,y+24,c},
                       {x,y,c},{x+32,y+24,c},{x,y+24,c}};
    memcpy(t->vertices,v,sizeof(v));
    *p=(Packet){0};
    p->shapes=t->vertices;p->shapeCount=6;
    p->scene[0]=in->w;p->scene[1]=in->h;
    p->scene[23]=0;p->scene[24]=0;p->scene[25]=1;
    p->scene[26]=1;p->scene[30]=1;
    p->scene[32]=in->w*.5f;p->scene[33]=in->h*.5f;
    p->scene[11]=p->scene[69]=p->scene[70]=-1;
    t->pending=!t->capturing;
    return true;
}
static bool capture_oracle(const char *path){
    png_image im={.version=PNG_IMAGE_VERSION};
    if(!png_image_begin_read_from_file(&im,path))return false;
    if(im.width!=320||im.height!=240){png_image_free(&im);return false;}
    im.format=PNG_FORMAT_BGRA;
    uint8_t *pixels=malloc(PNG_IMAGE_SIZE(im));
    bool ok=pixels&&png_image_finish_read(&im,NULL,pixels,0,NULL);
    png_image_free(&im);
    const uint8_t color[]={184,216,40,255};
    if(ok)ok=!memcmp(pixels+((size_t)163*320+70)*4,color,4)&&
              memcmp(pixels+((size_t)163*320+249)*4,color,4)!=0&&
              memcmp(pixels+((size_t)76*320+70)*4,color,4)!=0;
    free(pixels);return ok;
}
int main(int argc,char **argv){
    if(argc==2){
        const char *repeat=getenv("ASTRAL_EXPLORERS_VERIFY_CAPTURE");
        if(!repeat||strcmp(repeat,"3"))return 1;
        trial.capturing=true;
        Surface s={320,240,320.f,240.f};
        bool ok=kl_run_with_assets(&trial,neutral,argv[1],&s,CaptureOutput,NULL);
        ok=ok&&trial.draws==3&&capture_oracle(argv[1]);
        printf("neutral capture: three readbacks, asymmetric pixel oracle %s\n",ok?"pass":"fail");
        return ok?0:1;
    }
    if(argc!=1)return 1;
    if(!getenv("ASTRAL_EXPLORERS_VULKAN_SMOKE_FRAMES")||
       strcmp(getenv("ASTRAL_EXPLORERS_VULKAN_SMOKE_FRAMES"),"4")){
        fprintf(stderr,"set ASTRAL_EXPLORERS_VULKAN_SMOKE_FRAMES=4\n");
        return 1;
    }
    Surface s={1080,720,1080.f,720.f};
    bool ok=kl_run_with_assets(&trial,neutral,"Neutral Vulkan lifecycle",&s,WindowOutput,NULL);
    ok=ok&&!trial.failed&&trial.draws==4&&trial.submits==4&&trial.acquires==4&&trial.injected&&trial.focus>=1&&
        s.pointsWide==1080.f&&s.pointsHigh==720.f;
    printf("neutral lifecycle: draws=%u submits=%u acquires=%u synthetic_focus_callbacks=%u final=%ux%u status=%s\n",
           trial.draws,trial.submits,trial.acquires,trial.focus,s.width,s.height,ok?"pass":"fail");
    return ok?0:1;
}
