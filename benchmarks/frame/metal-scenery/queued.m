// Three real Metal commands must be outstanding before the GPU can read a slot.
// Compare each byte of the active upload with a fresh copy from the same packet.
#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
#include <assert.h>
#ifdef ORIGINAL_OFFSETS
#include "lookup.h"
static size_t metal_align(size_t n){return (n+255)&~(size_t)255;}
#else
#include "metal_scenery.h"
#endif

static id<MTLDevice> device;
static id<MTLCommandQueue> queue;
static id<MTLSharedEvent> gate;
static id<MTLBuffer> storage[3],readback[3];
static id<MTLCommandBuffer> pending[3];
static NSMutableData *expected[3];
static MetalScenery resident;
static unsigned frame;

void check_start(void){
    device=MTLCreateSystemDefaultDevice();
    queue=[device newCommandQueue];
    gate=[device newSharedEvent];
    assert(device && queue && gate);
    puts("frame,scenario,slot,revision,patches,trees,sprites,bytes,copied,grew,capacity,shape_bytes,glyph_bytes,pose_bytes,effect_bytes");
}

static void retire(void){
    gate.signaledValue=(frame+2)/3;
    for(unsigned i=0;i<3;i++){
        if(!pending[i])continue;
        [pending[i] waitUntilCompleted];
        assert(pending[i].status==MTLCommandBufferStatusCompleted);
        assert(!memcmp(expected[i].bytes,readback[i].contents,expected[i].length));
        pending[i]=nil;
        readback[i]=nil;
        expected[i]=nil;
    }
}

void check_end(void){
    retire();
}

// The render thread fills these varying payloads independently every frame.
static void change(char *actual,char *reference,size_t offset,size_t bytes,unsigned field){
    memset(actual+offset,(frame+1)*field,bytes);
    memset(reference+offset,(frame+1)*field,bytes);
}

size_t check_packet(unsigned scenario,uint64_t revision,size_t patches,const void *terrain,
                    size_t trees,const void *models,size_t sprites,const void *billboards){
    @autoreleasepool {
        unsigned slot=frame%3;
        assert(!pending[slot]);
        size_t shapes=(frame>=6 && frame<9?40000:3+frame%13*23)*12;
        size_t glyphs=(frame%5)*20*36;
        size_t poses=(frame%11)*32*21;
        size_t effects=(frame%8)*56;
#ifdef ORIGINAL_OFFSETS
        shapes=((frame>=6 && frame<9)?40000:((frame/12)%2 && frame>=36?302:3)+frame%5)*12;
        glyphs=(1+frame%5)*20;
        size_t hud=metal_align(shapes),offset=hud+metal_align(glyphs);
        struct { size_t poses,shapes,glyphs,effects,total; } f={
            offset+2592*patches+32*(trees+sprites),0,hud,0,0};
        f.effects=metal_align(f.poses+poses);
        f.total=f.effects+effects;
        assert(offset>=hud+glyphs && hud>=shapes && f.effects>=f.poses+poses);
#else
        size_t offset=0;
        MetalFrameLayout f=metal_frame_layout(patches,trees,sprites,poses,shapes,glyphs,effects);
#endif
        size_t prefix=patches*2592+trees*32+sprites*32;
        size_t old=metal_align(metal_align(metal_align(shapes)+glyphs)+prefix+poses)+effects;
        assert(f.total==old && f.poses==offset+prefix);
#ifndef ORIGINAL_OFFSETS
        assert(old==f.total && f.poses==prefix && f.shapes>=prefix+poses);
        assert(f.glyphs>=f.shapes+shapes && f.effects>=f.glyphs+glyphs);
        assert(!(f.shapes%256 || f.glyphs%256 || f.effects%256));
#endif
        bool grew=!storage[slot] || storage[slot].length<f.total;
        if(grew){
            storage[slot]=[device newBufferWithLength:MAX(262144,f.total+f.total/2)
                                               options:MTLResourceStorageModeShared];
            resident.slots&=~(1u<<slot);
        }
        assert(storage[slot] && storage[slot].length>=f.total);
        for(unsigned j=0;j<slot;j++)assert(storage[j]!=storage[slot]);
        char *dst=storage[slot].contents;
#ifdef ORIGINAL_OFFSETS
        // Match the host's write order, including UI growth into an old prefix.
        memset(dst,19,shapes);
        memset(dst+hud,21,glyphs);
        Packet p={revision,patches,trees,sprites};
        size_t copied=metal_scenery_missing(&resident,slot,offset,&p)?prefix:0;
        if(copied){
            if(patches)memcpy(dst+offset,terrain,patches*2592);
            if(trees)memcpy(dst+offset+patches*2592,models,trees*32);
            if(sprites)memcpy(dst+offset+patches*2592+trees*32,billboards,sprites*32);
        }
#else
        size_t copied=metal_store_scenery(&resident,slot,revision,f,dst,terrain,models,billboards);
#endif
        if(grew||!revision)assert(copied==prefix);
        // Seed only padding from the actual slot. Overwrite every live byte.
        expected[slot]=[NSMutableData dataWithBytes:dst length:f.total];
        char *ref=expected[slot].mutableBytes;
        if(patches)memcpy(ref+offset,terrain,patches*2592);
        if(trees)memcpy(ref+offset+patches*2592,models,trees*32);
        if(sprites)memcpy(ref+offset+patches*2592+trees*32,billboards,sprites*32);
        change(dst,ref,f.shapes,shapes,3);
        change(dst,ref,f.glyphs,glyphs,5);
        change(dst,ref,f.poses,poses,7);
        change(dst,ref,f.effects,effects,11);
        assert(!memcmp(dst,ref,f.total));

        id<MTLCommandBuffer> cmd=[queue commandBuffer];
        [cmd encodeWaitForEvent:gate value:frame/3+1];
        readback[slot]=[device newBufferWithLength:f.total options:MTLResourceStorageModeShared];
        id<MTLBlitCommandEncoder> enc=[cmd blitCommandEncoder];
        assert(enc && readback[slot]);
        [enc copyFromBuffer:storage[slot] sourceOffset:0 toBuffer:readback[slot]
           destinationOffset:0 size:f.total];
        [enc endEncoding];
        pending[slot]=cmd;
        [cmd commit];
        printf("%u,%u,%u,%llu,%zu,%zu,%zu,%zu,%zu,%u,%lu,%zu,%zu,%zu,%zu\n",frame,scenario,slot,
               (unsigned long long)revision,patches,trees,sprites,prefix,copied,grew,
               (unsigned long)storage[slot].length,shapes,glyphs,poses,effects);
        if(++frame%3==0)retire();
        return copied;
    }
}
