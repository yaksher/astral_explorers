#define _POSIX_C_SOURCE 200809L
#include <SDL3/SDL.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <math.h>
enum {W=720,H=450,SW=256,SH=12};
#define PIXELS ((size_t)W*H)
#define FIELD_BYTES (PIXELS*16)
typedef struct {uint32_t eligible;float scene[92];} Record;
static SDL_GPUDevice *gpu;
static SDL_GPUTexture *texture(SDL_GPUTextureType type,Uint32 w,Uint32 h,Uint32 layers,Uint32 usage){
    SDL_GPUTextureCreateInfo i={.type=type,.format=SDL_GPU_TEXTUREFORMAT_R32G32B32A32_FLOAT,.usage=usage,.width=w,.height=h,.layer_count_or_depth=layers,.num_levels=1,.sample_count=SDL_GPU_SAMPLECOUNT_1};return SDL_CreateGPUTexture(gpu,&i);
}
static SDL_GPUComputePipeline *pipeline(const char *path,Uint32 samplers,Uint32 outputs,Uint32 uniforms){
    size_t n=0;void *code=SDL_LoadFile(path,&n);if(!code||!n)return NULL;
    SDL_GPUComputePipelineCreateInfo i={.code_size=n,.code=code,.entrypoint="main",.format=SDL_GPU_SHADERFORMAT_SPIRV,.num_samplers=samplers,.num_readwrite_storage_textures=outputs,.num_uniform_buffers=uniforms,.threadcount_x=8,.threadcount_y=8,.threadcount_z=1};
    SDL_GPUComputePipeline *p=SDL_CreateGPUComputePipeline(gpu,&i);SDL_free(code);return p;
}
static SDL_GPUTransferBuffer *transfer(Uint32 n,SDL_GPUTransferBufferUsage use){SDL_GPUTransferBufferCreateInfo i={.usage=use,.size=n};return SDL_CreateGPUTransferBuffer(gpu,&i);}
static bool submit(SDL_GPUCommandBuffer *cmd){SDL_GPUFence *f=SDL_SubmitGPUCommandBufferAndAcquireFence(cmd);if(!f)return false;bool ok=SDL_WaitForGPUFences(gpu,true,&f,1);SDL_ReleaseGPUFence(gpu,f);return ok;}
static bool init_inputs(SDL_GPUTexture **in,SDL_GPUTransferBuffer *up){
    void *m=SDL_MapGPUTransferBuffer(gpu,up,false);if(!m)return false;memset(m,0,16);SDL_UnmapGPUTransferBuffer(gpu,up);
    SDL_GPUCommandBuffer *cmd=SDL_AcquireGPUCommandBuffer(gpu);if(!cmd)return false;
    SDL_GPUCopyPass *copy=SDL_BeginGPUCopyPass(cmd);if(!copy){SDL_CancelGPUCommandBuffer(cmd);return false;}
    SDL_GPUTextureTransferInfo from={.transfer_buffer=up,.pixels_per_row=1,.rows_per_layer=1};
    for(unsigned i=0;i<4;i++)for(unsigned j=0;j<(i>=2?6u:1u);j++){SDL_GPUTextureRegion to={.texture=in[i],.layer=j,.w=1,.h=1,.d=1};SDL_UploadToGPUTexture(copy,&from,&to,false);}
    SDL_EndGPUCopyPass(copy);return submit(cmd);
}
static bool dispatch(SDL_GPUComputePipeline *pipe, SDL_GPUTexture **out,Uint32 nout,SDL_GPUTextureSamplerBinding *in,Uint32 nin,const float *scene,Uint32 w,Uint32 h,SDL_GPUTransferBuffer *read,Uint32 stride){
    SDL_GPUCommandBuffer *cmd=SDL_AcquireGPUCommandBuffer(gpu);if(!cmd)return false;
    SDL_GPUStorageTextureReadWriteBinding b[3]={{0}};for(unsigned j=0;j<nout;j++)b[j].texture=out[j];
    SDL_GPUComputePass *pass=SDL_BeginGPUComputePass(cmd,b,nout,NULL,0);if(!pass){SDL_CancelGPUCommandBuffer(cmd);return false;}
    SDL_BindGPUComputePipeline(pass,pipe);SDL_BindGPUComputeSamplers(pass,0,in,nin);if(scene)SDL_PushGPUComputeUniformData(cmd,0,scene,92*sizeof(float));SDL_DispatchGPUCompute(pass,(w+7)/8,(h+7)/8,1);SDL_EndGPUComputePass(pass);
    SDL_GPUCopyPass *copy=SDL_BeginGPUCopyPass(cmd);if(!copy){SDL_CancelGPUCommandBuffer(cmd);return false;}
    for(unsigned j=0;j<nout;j++){SDL_GPUTextureRegion from={.texture=out[j],.w=w,.h=h,.d=1};SDL_GPUTextureTransferInfo to={.transfer_buffer=read,.offset=j*stride,.pixels_per_row=w,.rows_per_layer=h};SDL_DownloadFromGPUTexture(copy,&from,&to);}
    SDL_EndGPUCopyPass(copy);return submit(cmd);
}
static bool check_fields(SDL_GPUTransferBuffer *read,Uint32 w,Uint32 h,bool expected,Uint32 *nondefault){
    const uint32_t *p=SDL_MapGPUTransferBuffer(gpu,read,false);if(!p)return false;
    static const uint32_t defaults[3][4]={{0,0,0,0},{0,0,0,0x3f800000},{0x3f800000,0x3f800000,0x3f800000,0x3f800000}};
    *nondefault=0;for(unsigned j=0;j<3;j++)for(size_t i=0;i<(size_t)w*h;i++)if(memcmp(p+j*(FIELD_BYTES/4)+4*i,defaults[j],16))(*nondefault)++;
    SDL_UnmapGPUTransferBuffer(gpu,read);return expected?*nondefault==0:*nondefault>0;
}
static bool check_samples(SDL_GPUTransferBuffer *read){
    const uint32_t *p=SDL_MapGPUTransferBuffer(gpu,read,false);if(!p)return false;bool ok=true;
    for(unsigned j=0;j<SH;j+=2)for(unsigned i=0;i<SW;i++)if(memcmp(p+4*(j*SW+i),p+4*((j+1)*SW+i),16))ok=false;
    SDL_UnmapGPUTransferBuffer(gpu,read);return ok;
}
int main(void){
    bool ok=false;SDL_GPUComputePipeline *sky=NULL,*sample=NULL;SDL_GPUSampler *clamp=NULL,*repeat=NULL;SDL_GPUTransferBuffer *up=NULL,*read=NULL;SDL_GPUTexture *in[4]={0},*full[3]={0},*tiny[3]={0},*sample_out=NULL;size_t n=0;Record *records=SDL_LoadFile("chosen-scenes.bin",&n);
    if(!records||!n||n%sizeof(Record)||!SDL_Init(SDL_INIT_VIDEO))goto done;
    gpu=SDL_CreateGPUDevice(SDL_GPU_SHADERFORMAT_SPIRV,true,"vulkan");if(!gpu)goto done;
    sky=pipeline("skyView.spv",4,3,1);sample=pipeline("emptySamples.spv",6,1,0);if(!sky||!sample)goto done;
    SDL_GPUSamplerCreateInfo si={.min_filter=SDL_GPU_FILTER_LINEAR,.mag_filter=SDL_GPU_FILTER_LINEAR,.mipmap_mode=SDL_GPU_SAMPLERMIPMAPMODE_LINEAR,.address_mode_u=SDL_GPU_SAMPLERADDRESSMODE_CLAMP_TO_EDGE,.address_mode_v=SDL_GPU_SAMPLERADDRESSMODE_CLAMP_TO_EDGE,.address_mode_w=SDL_GPU_SAMPLERADDRESSMODE_CLAMP_TO_EDGE,.max_lod=16};clamp=SDL_CreateGPUSampler(gpu,&si);si.address_mode_u=si.address_mode_v=si.address_mode_w=SDL_GPU_SAMPLERADDRESSMODE_REPEAT;repeat=SDL_CreateGPUSampler(gpu,&si);if(!clamp||!repeat)goto done;
    in[0]=texture(SDL_GPU_TEXTURETYPE_2D,1,1,1,SDL_GPU_TEXTUREUSAGE_SAMPLER);in[1]=texture(SDL_GPU_TEXTURETYPE_3D,1,1,1,SDL_GPU_TEXTUREUSAGE_SAMPLER);in[2]=texture(SDL_GPU_TEXTURETYPE_CUBE,1,1,6,SDL_GPU_TEXTUREUSAGE_SAMPLER);in[3]=texture(SDL_GPU_TEXTURETYPE_CUBE,1,1,6,SDL_GPU_TEXTUREUSAGE_SAMPLER);
    for(unsigned j=0;j<4;j++)if(!in[j])goto done;
    Uint32 use=SDL_GPU_TEXTUREUSAGE_SAMPLER|SDL_GPU_TEXTUREUSAGE_COMPUTE_STORAGE_WRITE;
    for(unsigned j=0;j<3;j++){full[j]=texture(SDL_GPU_TEXTURETYPE_2D,W,H,1,use);tiny[j]=texture(SDL_GPU_TEXTURETYPE_2D,1,1,1,use);if(!full[j]||!tiny[j])goto done;}
    sample_out=texture(SDL_GPU_TEXTURETYPE_2D,SW,SH,1,use);up=transfer(16,SDL_GPU_TRANSFERBUFFERUSAGE_UPLOAD);read=transfer(3*FIELD_BYTES,SDL_GPU_TRANSFERBUFFERUSAGE_DOWNLOAD);if(!sample_out||!up||!read||!init_inputs(in,up))goto done;
    SDL_GPUTextureSamplerBinding si4[4]={{in[0],clamp},{in[1],repeat},{in[2],clamp},{in[3],clamp}};
    SDL_GPUTextureSamplerBinding si6[6]={{full[0],clamp},{full[1],clamp},{full[2],clamp},{tiny[0],clamp},{tiny[1],clamp},{tiny[2],clamp}};
    unsigned positives=0,negatives=0;
    for(size_t i=0;i<n/sizeof(Record);i++){
        bool expect=records[i].eligible!=0;Uint32 nondefault=0;
        if(!dispatch(sky,full,3,si4,4,records[i].scene,W,H,read,FIELD_BYTES)||!check_fields(read,W,H,expect,&nondefault)){fprintf(stderr,"fixture %zu expected=%d nondefault=%u\n",i,expect,nondefault);goto done;}
        printf("fixture %zu eligible=%d full nondefault texels=%u\n",i,expect,nondefault);
        if(expect){positives++;
            if(!dispatch(sky,tiny,3,si4,4,records[i].scene,1,1,read,FIELD_BYTES)||!check_fields(read,1,1,true,&nondefault))goto done;
            if(!dispatch(sample,&sample_out,1,si6,6,NULL,SW,SH,read,FIELD_BYTES)||!check_samples(read)){fprintf(stderr,"fixture %zu sample mismatch\n",i);goto done;}
        }else negatives++;
    }
    printf("PASS: %u eligible fields, %u nonempty controls, %u compared paired sample vectors\n",positives,negatives,positives*SW*(SH/2));ok=true;
done:
    if(!ok)fprintf(stderr,"probe failed: %s\n",SDL_GetError());
    if(read)SDL_ReleaseGPUTransferBuffer(gpu,read);if(up)SDL_ReleaseGPUTransferBuffer(gpu,up);
    if(sample_out)SDL_ReleaseGPUTexture(gpu,sample_out);
    for(unsigned j=0;j<3;j++){if(full[j])SDL_ReleaseGPUTexture(gpu,full[j]);if(tiny[j])SDL_ReleaseGPUTexture(gpu,tiny[j]);}
    for(unsigned j=0;j<4;j++)if(in[j])SDL_ReleaseGPUTexture(gpu,in[j]);
    if(clamp)SDL_ReleaseGPUSampler(gpu,clamp);if(repeat)SDL_ReleaseGPUSampler(gpu,repeat);if(sky)SDL_ReleaseGPUComputePipeline(gpu,sky);if(sample)SDL_ReleaseGPUComputePipeline(gpu,sample);if(gpu)SDL_DestroyGPUDevice(gpu);SDL_free(records);SDL_Quit();return ok?0:1;
}
