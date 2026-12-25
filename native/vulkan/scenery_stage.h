#pragma once
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

// Retain at most one application-owned staging arena of this capacity.
// Oversized/unaligned ranges fall back to independent fresh uploads.
enum { SCENERY_STAGE_RANGES=3, SCENERY_STAGE_LIMIT=8*1024*1024,
       SCENERY_STAGE_IDLE_LIMIT=120 };

static inline bool scenery_stage_layout(const size_t bytes[SCENERY_STAGE_RANGES],
                                        uint32_t offsets[SCENERY_STAGE_RANGES],
                                        uint32_t *total){
    uint32_t n=0;
    for(size_t i=0;i<SCENERY_STAGE_RANGES;i++){
        if(bytes[i]%4||bytes[i]>(size_t)SCENERY_STAGE_LIMIT-n)return false;
        offsets[i]=n;n+=(uint32_t)bytes[i];
    }
    *total=n;return n>0;
}

static inline size_t scenery_stage_size(size_t bytes){
    if(!bytes||bytes>SCENERY_STAGE_LIMIT)return 0;
    size_t cap=64*1024;
    while(cap<bytes)cap*=2;
    return cap;
}
