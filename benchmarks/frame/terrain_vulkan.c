// Exercise the production SDL GPU upload path with a single command buffer.
// Evicted textures must survive until the queued downloads have completed.
#include "../../native/vulkan/host.c"

static void require(bool ok,const char *what){
    if(!ok){fprintf(stderr,"Terrain textures: %s (%s)\n",what,SDL_GetError());exit(1);}
}

static unsigned writes;
static bool reject;
static SlopeLayout test_slopes(uint32_t body,uint8_t *out,size_t bytes){
    if(body>=3)return (SlopeLayout){0};
    SlopeLayout shape={16,body==2?4:2};
    if(out){
        require(bytes==160*shape.channels,"slope chain size");
        memset(out,body+3,bytes);
        if(reject)return (SlopeLayout){0};
        writes++;
    }
    return shape;
}

static void download(SDL_GPUCopyPass *pass,SDL_GPUTexture *source,SDL_GPUTransferBuffer *read,unsigned offset){
    SDL_GPUTextureRegion from={.texture=source,.mip_level=1,.w=8,.h=4,.d=1};
    SDL_GPUTextureTransferInfo to={.transfer_buffer=read,.offset=offset,.pixels_per_row=8,.rows_per_layer=4};
    SDL_DownloadFromGPUTexture(pass,&from,&to);
}

int main(void){
    SDL_SetMainReady();
    require(SDL_Init(SDL_INIT_VIDEO),"SDL video");
    Renderer r={0};
    r.gpu=SDL_CreateGPUDevice(SDL_GPU_SHADERFORMAT_SPIRV,true,"vulkan");
    require(r.gpu!=NULL,"Vulkan device");
    uint8_t rgba[160*4],gray[160],rg[160*2];
    memset(rgba,45,sizeof(rgba));memset(gray,15,sizeof(gray));memset(gray+128,28,32);
    for(unsigned i=0;i<160;i++){
        rg[2*i]=i<128?24:39;
        rg[2*i+1]=i<128?80:120;
    }
    TerrainImage images[]={{rgba,0,16,4,sizeof(rgba)},{gray,1,16,1,sizeof(gray)},{rg,2,16,2,sizeof(rg)}};
    RenderAssets assets={.images=images,.count=3,.slopes=test_slopes};
    images[2].channels=3;images[2].bytes=160*3;
    require(!terrain_index(&r.terrain,&assets),"reject RGB surface");
    images[2].channels=2;images[2].bytes=sizeof(rg);
    require(terrain_index(&r.terrain,&assets),"index");
    SDL_GPUCommandBuffer *cmd=SDL_AcquireGPUCommandBuffer(r.gpu);
    SDL_GPUTransferBuffer *read=transfer(&r,SDL_GPU_TRANSFERBUFFERUSAGE_DOWNLOAD,1024);
    require(cmd && read,"setup");
    require(use_terrain(&r,cmd,0) && use_terrain(&r,cmd,1),"first pair");
    unsigned old=r.terrain.current;
    SDL_GPUTexture *map=r.terrain_maps[old],*slope=r.slopes[old];
    SDL_GPUCopyPass *copy=SDL_BeginGPUCopyPass(cmd);
    require(copy && map && slope,"read older target");
    download(copy,map,read,0);
    download(copy,slope,read,256);
    SDL_EndGPUCopyPass(copy);
    require(use_terrain(&r,cmd,0) && writes==2,"cache hit");
    reject=true;
    require(!use_terrain(&r,cmd,2) && r.terrain.current!=old && r.terrain.tag[old]==2 &&
            r.terrain_maps[old]==map && r.slopes[old]==slope,"rollback incomplete pair");
    reject=false;
    require(use_terrain(&r,cmd,2) && r.terrain.current==old && writes==3,"replace older target");
    copy=SDL_BeginGPUCopyPass(cmd);
    require(copy!=NULL,"read survey");
    download(copy,r.slopes[old],read,512);
    require(r.terrain_maps[old]!=NULL,"RG surface");
    download(copy,r.terrain_maps[old],read,768);
    SDL_EndGPUCopyPass(copy);
    require(use_terrain(&r,cmd,0) && writes==3 && use_terrain(&r,cmd,1) && writes==4,"revisit");
    require(use_terrain(&r,cmd,3) && !r.terrain_maps[r.terrain.current] &&
            !r.slopes[r.terrain.current],"unmapped");
    require(SDL_SubmitGPUCommandBuffer(cmd) && SDL_WaitForGPUIdle(r.gpu),"complete transfers");
    const uint8_t *data=SDL_MapGPUTransferBuffer(r.gpu,read,false);
    require(data && !memcmp(data,gray+128,32),"retained albedo mip");
    for(unsigned i=0;i<64;i++)require(data[256+i]==4,"retained RG slope");
    for(unsigned i=0;i<128;i++)require(data[512+i]==5,"retained RGBA slope");
    require(!memcmp(data+768,rg+256,64),"retained RG tone and coverage mip");
    SDL_UnmapGPUTransferBuffer(r.gpu,read);
    SDL_ReleaseGPUTransferBuffer(r.gpu,read);
    for(unsigned i=0;i<TerrainResident;i++){
        release_texture(&r,&r.terrain_maps[i]);
        release_texture(&r,&r.slopes[i]);
    }
    SDL_DestroyGPUDevice(r.gpu);
    SDL_Quit();
    puts("Vulkan terrain pair reuse, rollback, eviction and mip readback passed");
    return 0;
}
