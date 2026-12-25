#pragma once
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

// Exact completed UI byte ranges. Only bounded indoor graphics batches
// qualify; the producer may reuse or mutate its address at any time.
// First observe a same-sized second frame before copying. After a
// mismatch, sample at most once per 64 updates until a stable run returns.
enum { UI_RANGE_MAX=256*1024, UI_RETRY_FRAMES=63 };
typedef struct {
    uint8_t *snapshot;
    size_t bytes,capacity;
    unsigned cooldown;
    bool valid;
} UiRangeResidency;

static inline void ui_range_clear(UiRangeResidency *s){
    free(s->snapshot);*s=(UiRangeResidency){0};
}

static inline bool ui_range_skip(UiRangeResidency *s,const void *src,size_t bytes,bool eligible,bool *remember){
    *remember=false;
    if(!eligible||!bytes||bytes>UI_RANGE_MAX){ui_range_clear(s);return false;}
    if(bytes!=s->bytes){
        if(s->valid)s->cooldown=UI_RETRY_FRAMES;
        else if(s->cooldown)s->cooldown--;
        s->bytes=bytes;s->valid=false;return false;
    }
    if(s->valid){
        if(!memcmp(s->snapshot,src,bytes))return true;
        s->valid=false;s->cooldown=UI_RETRY_FRAMES;return false;
    }
    if(s->cooldown){s->cooldown--;return false;}
    *remember=true;return false;
}

// Called only after all selected uploads have been encoded successfully.
// Allocation failure simply disables the exact-reuse opportunity.
static inline void ui_range_record(UiRangeResidency *s,const void *src,size_t bytes){
    if(s->capacity<bytes){
        uint8_t *snapshot=realloc(s->snapshot,bytes);
        if(!snapshot){s->valid=false;s->cooldown=UI_RETRY_FRAMES;return;}
        s->snapshot=snapshot;s->capacity=bytes;
    }
    memcpy(s->snapshot,src,bytes);s->valid=true;
}
