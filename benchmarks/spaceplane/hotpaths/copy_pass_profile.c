// Linux diagnostic for serial verified-replay processes. Attribute
// host-thread CPU to the actual buffer-upload copy pass and native
// acquire-through-submit interval, not fence wait or GPU execution.
// Every buffer upload remains in the real rendering path.
#define _GNU_SOURCE
#include <SDL3/SDL.h>
#include <dlfcn.h>
#include <time.h>
#include <stdio.h>
#include <stdint.h>

typedef struct {
    uint64_t begin_cpu, begin_wall, copy_cpu, copy_wall;
    uint64_t pass_cpu, pass_wall, pass_bytes, bytes;
    unsigned pass_uploads, uploads;
    bool downloaded;
    SDL_GPUCopyPass *pass;
} Sample;
static _Thread_local Sample sample;
static _Thread_local unsigned frame;

static uint64_t tick(clockid_t clock) {
    struct timespec t;
    clock_gettime(clock, &t);
    return (uint64_t)t.tv_sec*1000000000u+(uint64_t)t.tv_nsec;
}

SDL_GPUCommandBuffer *SDL_AcquireGPUCommandBuffer(SDL_GPUDevice *device) {
    static SDL_GPUCommandBuffer *(*real)(SDL_GPUDevice *);
    if (!real) real=dlsym(RTLD_NEXT,"SDL_AcquireGPUCommandBuffer");
    sample=(Sample){0};
    sample.begin_cpu=tick(CLOCK_THREAD_CPUTIME_ID);
    sample.begin_wall=tick(CLOCK_MONOTONIC);
    return real(device);
}

SDL_GPUCopyPass *SDL_BeginGPUCopyPass(SDL_GPUCommandBuffer *command) {
    static SDL_GPUCopyPass *(*real)(SDL_GPUCommandBuffer *);
    if (!real) real=dlsym(RTLD_NEXT,"SDL_BeginGPUCopyPass");
    sample.pass_cpu=tick(CLOCK_THREAD_CPUTIME_ID);
    sample.pass_wall=tick(CLOCK_MONOTONIC);
    sample.pass_bytes=0;
    sample.pass_uploads=0;
    return sample.pass=real(command);
}

void SDL_UploadToGPUBuffer(SDL_GPUCopyPass *pass,const SDL_GPUTransferBufferLocation *src,
                           const SDL_GPUBufferRegion *dst,bool cycle) {
    static void (*real)(SDL_GPUCopyPass *,const SDL_GPUTransferBufferLocation *,
                        const SDL_GPUBufferRegion *,bool);
    if (!real) real=dlsym(RTLD_NEXT,"SDL_UploadToGPUBuffer");
    if (sample.pass==pass) {
        sample.pass_bytes+=dst->size;
        ++sample.pass_uploads;
    }
    real(pass,src,dst,cycle);
}

void SDL_EndGPUCopyPass(SDL_GPUCopyPass *pass) {
    static void (*real)(SDL_GPUCopyPass *);
    if (!real) real=dlsym(RTLD_NEXT,"SDL_EndGPUCopyPass");
    real(pass);
    if (sample.pass==pass && sample.pass_uploads) {
        sample.copy_cpu+=tick(CLOCK_THREAD_CPUTIME_ID)-sample.pass_cpu;
        sample.copy_wall+=tick(CLOCK_MONOTONIC)-sample.pass_wall;
        sample.bytes+=sample.pass_bytes;
        sample.uploads+=sample.pass_uploads;
    }
    sample.pass=NULL;
}

void SDL_DownloadFromGPUTexture(SDL_GPUCopyPass *pass,const SDL_GPUTextureRegion *src,
                                const SDL_GPUTextureTransferInfo *dst) {
    static void (*real)(SDL_GPUCopyPass *,const SDL_GPUTextureRegion *,
                        const SDL_GPUTextureTransferInfo *);
    if (!real) real=dlsym(RTLD_NEXT,"SDL_DownloadFromGPUTexture");
    sample.downloaded=true;
    real(pass,src,dst);
}

SDL_GPUFence *SDL_SubmitGPUCommandBufferAndAcquireFence(SDL_GPUCommandBuffer *command) {
    static SDL_GPUFence *(*real)(SDL_GPUCommandBuffer *);
    if (!real) real=dlsym(RTLD_NEXT,"SDL_SubmitGPUCommandBufferAndAcquireFence");
    SDL_GPUFence *fence=real(command);
    if (sample.downloaded) {
        uint64_t cpu=tick(CLOCK_THREAD_CPUTIME_ID)-sample.begin_cpu;
        uint64_t wall=tick(CLOCK_MONOTONIC)-sample.begin_wall;
        fprintf(stderr,"copy_pass,%u,%u,%llu,%llu,%llu,%llu,%llu\n",
            frame++,sample.uploads,(unsigned long long)sample.bytes,
            (unsigned long long)sample.copy_cpu,(unsigned long long)sample.copy_wall,
            (unsigned long long)cpu,(unsigned long long)wall);
    }
    return fence;
}
