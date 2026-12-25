#pragma once
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

// The producer advances revision for every newly populated scenery
// output. An empty intervening packet does not rewrite resident buffers.
typedef struct {
    bool ready;
    uint64_t revision;
    size_t patches,trees,sprites;
} SceneryResidency;

static inline bool scenery_needs_upload(const SceneryResidency *s,bool force,
                                        uint64_t revision,size_t patches,size_t trees,size_t sprites){
    if(!patches&&!trees&&!sprites)return false;
    return force||!s->ready||s->revision!=revision||
           s->patches!=patches||s->trees!=trees||s->sprites!=sprites;
}
static inline void scenery_uploaded(SceneryResidency *s,uint64_t revision,
                                    size_t patches,size_t trees,size_t sprites){
    *s=(SceneryResidency){.ready=true,.revision=revision,.patches=patches,.trees=trees,.sprites=sprites};
}
