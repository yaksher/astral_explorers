// Linux diagnostic: measure the existing simplified libpng memory encoder
// on actual native capture/replay, including the null-buffer size query.
#define _GNU_SOURCE
#include <png.h>
#include <dlfcn.h>
#include <stdio.h>
#include <stdint.h>
#include <time.h>

static uint64_t tick(void){
    struct timespec t;
    clock_gettime(CLOCK_THREAD_CPUTIME_ID,&t);
    return (uint64_t)t.tv_sec*1000000000u+t.tv_nsec;
}

int png_image_write_to_memory(png_imagep im,void *buf,png_alloc_size_t *bytes,
                              int convert,const void *pixels,png_int_32 stride,const void *map){
    static int (*real)(png_imagep,void *,png_alloc_size_t *,int,const void *,png_int_32,const void *);
    if(!real)real=dlsym(RTLD_NEXT,"png_image_write_to_memory");
    unsigned w=im->width,h=im->height;
    uint64_t begin=tick();
    int ok=real(im,buf,bytes,convert,pixels,stride,map);
    uint64_t elapsed=tick()-begin;
    fprintf(stderr,"png_encode,%s,%u,%u,%d,%zu,%llu\n",
            buf?"write":"size",w,h,ok,(size_t)*bytes,(unsigned long long)elapsed);
    return ok;
}
