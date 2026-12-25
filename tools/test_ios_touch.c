// Source-linked, neutral UIKit input adapter state machine; no graphics or
// simulation dependencies. Compile with cc -std=c11 -Wall -Wextra -Werror.
#include "../native/ios_touch.h"
#include <assert.h>
#include <stdio.h>
int main(void){
    TouchState s={0};TouchBatch b={0};
    TouchResult a=touch_event(&s,&b,101,12.5f,23.75f,TouchDown);
    assert(a.id&&a.primary&&b.pointerID==a.id&&b.count==1);
    assert(b.events[0].x==12.5f&&b.events[0].y==23.75f);
    TouchResult z=touch_event(&s,&b,102,30,40,TouchDown);
    assert(z.id!=a.id&&!z.primary&&b.count==2);
    touch_consumed(&s,&b);
    assert(b.pointerID==a.id&&b.count==0);
    assert(touch_event(&s,&b,101,13,24,TouchMove).primary);
    assert(touch_event(&s,&b,101,14,25,TouchUp).primary);
    assert(b.pointerID==a.id&&b.events[1].phase==TouchUp);
    touch_consumed(&s,&b);assert(!b.pointerID);
    assert(!touch_event(&s,&b,102,31,41,TouchMove).primary);
    assert(!touch_event(&s,&b,104,50,60,TouchDown).primary);
    touch_event(&s,&b,102,32,42,TouchUp);
    touch_event(&s,&b,104,51,61,TouchCancel);
    assert(s.active==0);
    touch_consumed(&s,&b);
    TouchResult fresh=touch_event(&s,&b,101,10,10,TouchDown);
    assert(fresh.primary&&fresh.id!=a.id);
    touch_event(&s,&b,101,10,10,TouchUp);
    assert(!touch_event(&s,&b,103,10,10,TouchDown).primary); // pending release
    touch_consumed(&s,&b);assert(!b.pointerID);
    touch_event(&s,&b,103,10,10,TouchUp);touch_consumed(&s,&b);
    // Overflow fails closed, blocks the old sequence until all contacts end.
    fresh=touch_event(&s,&b,201,0,0,TouchDown);assert(fresh.primary);
    for(unsigned n=1;n<TouchCapacity;n++)touch_event(&s,&b,201,n,n,TouchMove);
    assert(b.count==TouchCapacity);
    assert(!touch_event(&s,&b,201,99,99,TouchMove).id);
    assert(b.cancelled&&!b.count&&!b.pointerID&&s.blocked);
    touch_consumed(&s,&b);assert(!b.cancelled&&s.blocked);
    assert(!touch_event(&s,&b,202,0,0,TouchDown).id);
    touch_event(&s,&b,201,0,0,TouchUp);
    touch_event(&s,&b,202,0,0,TouchUp);
    assert(!s.blocked&&!s.active);
    fresh=touch_event(&s,&b,203,0,0,TouchDown);assert(fresh.primary);
    assert(!touch_event(&s,&b,203,NAN,0,TouchMove).id);
    assert(b.cancelled&&!b.pointerID);
    // Lifecycle / safe-area resize forgetting outstanding touch IDs.
    uint64_t last=s.nextID;touch_reset(&s,&b);
    assert(!s.active&&b.cancelled&&!b.count&&!b.pointerID);
    touch_consumed(&s,&b);
    assert(!touch_event(&s,&b,203,0,0,TouchUp).id);
    fresh=touch_event(&s,&b,203,1,2,TouchDown);
    assert(fresh.primary&&fresh.id>last);
    touch_event(&s,&b,203,1,2,TouchCancel);
    assert(b.events[1].phase==TouchCancel);
    touch_consumed(&s,&b);assert(!b.pointerID);
    // Duplicate begins are ignored, excess simultaneous contacts never
    // become primary, and the bounded slot roster recovers after all end.
    touch_reset(&s,&b);touch_consumed(&s,&b);
    for(unsigned i=1;i<=TouchCapacity;i++)touch_event(&s,&b,300+i,0,0,TouchDown);
    assert(!touch_event(&s,&b,301,0,0,TouchDown).id&&s.active==TouchCapacity);
    touch_event(&s,&b,700,0,0,TouchDown);assert(b.cancelled&&s.active==TouchCapacity+1);
    touch_consumed(&s,&b);
    for(unsigned i=1;i<=TouchCapacity;i++)touch_event(&s,&b,300+i,0,0,TouchUp);
    touch_event(&s,&b,700,0,0,TouchUp);assert(!s.active&&!s.blocked);
    fresh=touch_event(&s,&b,701,0,0,TouchDown);assert(fresh.primary);
    puts("touch ABI, point coordinates, ordered events, primary ownership, overflow and lifecycle reset passed");
}
