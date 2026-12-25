// UIKit-specific ABI tail. All event state is bounded and owned by the main
// thread. Neither UITouch objects nor pointers escape into Rust.
#pragma once
#include <stdbool.h>
#include <stdint.h>
#include <stddef.h>
#include <string.h>
#include <math.h>
enum { TouchDown=0, TouchMove=1, TouchUp=2, TouchCancel=3, TouchCapacity=32 };
typedef struct { uint64_t id; float x,y; uint32_t phase,reserved; } TouchEvent;
typedef struct {
    uint64_t pointerID; // 0 if no primary; includes the pending release frame.
    uint32_t count,cancelled;
    TouchEvent events[TouchCapacity];
} TouchBatch;
_Static_assert(sizeof(TouchEvent)==24 && offsetof(TouchEvent,phase)==16,"TouchEvent ABI");
_Static_assert(sizeof(TouchBatch)==784 && offsetof(TouchBatch,events)==16,"TouchBatch ABI");
typedef struct { uintptr_t token; uint64_t id; } TouchSlot;
typedef struct {
    TouchSlot slots[TouchCapacity];
    uint64_t nextID;
    unsigned active;
    bool blocked;
} TouchState;
typedef struct { uint64_t id; bool primary; } TouchResult;

static inline void touch_cancel(TouchState *s,TouchBatch *b) {
    s->blocked=s->active>0;
    b->pointerID=0;
    b->count=0;
    b->cancelled=1;
}
static inline TouchResult touch_event(TouchState *s,TouchBatch *b,uintptr_t token,
                                      float x,float y,uint32_t phase) {
    TouchResult result={0};
    if(!token || phase>TouchCancel)return result;
    unsigned found=TouchCapacity,empty=TouchCapacity;
    for(unsigned j=0;j<TouchCapacity;j++){
        if(s->slots[j].token==token){found=j;break;}
        if(!s->slots[j].token && empty==TouchCapacity)empty=j;
    }
    if(phase==TouchDown){
        if(found!=TouchCapacity)return result;
        ++s->active;
        if(empty==TouchCapacity){touch_cancel(s,b);return result;}
        found=empty;
        if(++s->nextID==0)++s->nextID;
        s->slots[found]=(TouchSlot){token,s->nextID};
        // No promotion during a multi-touch sequence or before consumption
        // of a prior pointer release.
        if(s->active==1 && !s->blocked && !b->cancelled && !b->pointerID)
            b->pointerID=s->nextID;
    }else if(found==TouchCapacity){
        // UIKit can deliver the end of a contact we did not have room for.
        if((phase==TouchUp || phase==TouchCancel) && s->blocked && s->active)--s->active;
        if(!s->active)s->blocked=false;
        return result;
    }
    uint64_t id=s->slots[found].id;
    if(!isfinite(x) || !isfinite(y) || b->count==TouchCapacity)touch_cancel(s,b);
    if(!s->blocked && !b->cancelled){
        b->events[b->count++]=(TouchEvent){id,x,y,phase,0};
        result=(TouchResult){id,id==b->pointerID};
    }
    if(phase==TouchUp || phase==TouchCancel){
        s->slots[found]=(TouchSlot){0};
        --s->active;
        if(!s->active)s->blocked=false;
    }
    return result;
}
// Called only after the synchronous Rust callback has consumed its events.
static inline void touch_consumed(TouchState *s,TouchBatch *b){
    bool stillDown=false;
    if(b->pointerID)for(unsigned j=0;j<TouchCapacity;j++)
        if(s->slots[j].id==b->pointerID){stillDown=true;break;}
    if(!stillDown)b->pointerID=0;
    b->count=0;b->cancelled=0;
}
static inline void touch_reset(TouchState *s,TouchBatch *b){
    // On lifecycle loss UIKit may never deliver subsequent end events.
    // Preserve the monotonic ID sequence, forget all active contacts.
    uint64_t next=s->nextID;
    memset(s,0,sizeof(*s));s->nextID=next;
    touch_cancel(s,b);
}
