// Linux diagnostic interposer for one serial verified-replay process.
// Counts only the three SDL transfer calls; not device allocation counts.
// Build and preload only for separate, untimed count runs.
#define _GNU_SOURCE
#include <SDL3/SDL.h>
#include <dlfcn.h>
#include <time.h>
#include <stdio.h>
static unsigned long long count[3], ns[3];
static unsigned long long now(void) {
 struct timespec ts; clock_gettime(CLOCK_THREAD_CPUTIME_ID,&ts);
 return (unsigned long long)ts.tv_sec*1000000000ull+ts.tv_nsec;
}
SDL_GPUTransferBuffer* SDL_CreateGPUTransferBuffer(SDL_GPUDevice *device,const SDL_GPUTransferBufferCreateInfo *info) {
 static SDL_GPUTransferBuffer* (*f)(SDL_GPUDevice*,const SDL_GPUTransferBufferCreateInfo*);
 if(!f) f=dlsym(RTLD_NEXT,"SDL_CreateGPUTransferBuffer");
 unsigned long long t=now(); SDL_GPUTransferBuffer*r=f(device,info);
 ns[0]+=now()-t;count[0]++;return r;
}
void* SDL_MapGPUTransferBuffer(SDL_GPUDevice *device, SDL_GPUTransferBuffer *buf,bool cycle) {
 static void*(*f)(SDL_GPUDevice*,SDL_GPUTransferBuffer*,bool);
 if(!f) f=dlsym(RTLD_NEXT,"SDL_MapGPUTransferBuffer");
 unsigned long long t=now();void*r=f(device,buf,cycle);
 ns[1]+=now()-t;count[1]++;return r;
}
void SDL_ReleaseGPUTransferBuffer(SDL_GPUDevice *device,SDL_GPUTransferBuffer *buf) {
 static void(*f)(SDL_GPUDevice*,SDL_GPUTransferBuffer*);
 if(!f) f=dlsym(RTLD_NEXT,"SDL_ReleaseGPUTransferBuffer");
 unsigned long long t=now();f(device,buf);
 ns[2]+=now()-t;count[2]++;
}
__attribute__((destructor)) static void summary(void) {
 fprintf(stderr,"transfers,%llu,%llu,%llu,%llu,%llu,%llu\n",count[0],ns[0],count[1],ns[1],count[2],ns[2]);
}
