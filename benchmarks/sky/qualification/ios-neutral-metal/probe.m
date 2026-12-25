// Standalone iOS/macOS neutral graphics qualification. No game, renderer
// packet producer, controls or simulation linked. Only static sky kernels.
#import "probe.h"
#import <TargetConditionals.h>
#include <math.h>
#include <stdint.h>
#include <string.h>

#define REQUIRE(test, label) do { if (!(test)) { NSLog(@"AE neutral probe FAIL: %@", (label)); return NO; } } while(0)

static id<MTLTexture> texture(id<MTLDevice> d, MTLTextureType type, MTLPixelFormat format,
                              NSUInteger w, NSUInteger h, NSUInteger depth, NSUInteger layers,
                              NSUInteger levels, NSUInteger samples, MTLTextureUsage usage,
                              MTLStorageMode storage) {
    MTLTextureDescriptor *desc=[MTLTextureDescriptor new];
    desc.textureType=type;desc.pixelFormat=format;
    desc.width=w;desc.height=h;desc.depth=depth;desc.arrayLength=layers;
    desc.mipmapLevelCount=levels;desc.sampleCount=samples;desc.usage=usage;desc.storageMode=storage;
    return [d newTextureWithDescriptor:desc];
}

static id<MTLTexture> field(id<MTLDevice> d, MTLPixelFormat f, NSUInteger w, NSUInteger h) {
    return texture(d,MTLTextureType2D,f,w,h,1,1,1,1,
                   MTLTextureUsageShaderRead|MTLTextureUsageShaderWrite,MTLStorageModePrivate);
}

static id<MTLComputePipelineState> pipeline(id<MTLDevice> d, id<MTLLibrary> lib, NSString *name) {
    NSError *error=nil;
    id<MTLFunction> fn=[lib newFunctionWithName:name];
    if (!fn) { NSLog(@"AE neutral probe missing kernel %@",name); return nil; }
    id<MTLComputePipelineState> p=[d newComputePipelineStateWithFunction:fn error:&error];
    if(!p || p.maxTotalThreadsPerThreadgroup<64) {
        NSLog(@"AE neutral probe kernel %@ unavailable: %@",name,error);return nil;
    }
    return p;
}

static BOOL finish(id<MTLCommandBuffer> cmd, NSString *stage) {
    if(!cmd) return NO;
    [cmd commit];[cmd waitUntilCompleted];
    if(cmd.status!=MTLCommandBufferStatusCompleted) {
        NSLog(@"AE neutral probe GPU error at %@: %@",stage,cmd.error);return NO;
    }
    return YES;
}

static BOOL fill(id<MTLComputeCommandEncoder> enc, id<MTLComputePipelineState> p,
                 id<MTLTexture> t, MTLSize groups, NSUInteger slices) {
    if(!enc||!p||!t)return NO;
    [enc setComputePipelineState:p];
    [enc setTexture:t atIndex:0];
    [enc dispatchThreads:MTLSizeMake(t.width,t.height,slices) threadsPerThreadgroup:groups];
    return YES;
}

// Copy private GPU resources to shared CPU memory using padded rows rather
// than calling getBytes on private textures. For each pixel only active bytes
// are inspected; alignment padding isn't treated as deterministic content.
static NSData *readTexture(id<MTLDevice> d,id<MTLCommandQueue> q,id<MTLTexture> t,NSUInteger bpp) {
    NSUInteger pitch=(t.width*bpp+255)&~(NSUInteger)255;
    NSUInteger len=pitch*t.height;
    id<MTLBuffer> buffer=[d newBufferWithLength:len options:MTLResourceStorageModeShared];
    id<MTLCommandBuffer> cmd=[q commandBuffer];
    id<MTLBlitCommandEncoder> blit=[cmd blitCommandEncoder];
    if(!buffer||!blit)return nil;
    [blit copyFromTexture:t sourceSlice:0 sourceLevel:0 sourceOrigin:MTLOriginMake(0,0,0)
              sourceSize:MTLSizeMake(t.width,t.height,1) toBuffer:buffer destinationOffset:0
        destinationBytesPerRow:pitch destinationBytesPerImage:len];
    [blit endEncoding];
    if(!finish(cmd,@"field readback"))return nil;
    NSMutableData *data=[NSMutableData dataWithLength:t.width*t.height*bpp];
    if(!data)return nil;
    for(NSUInteger y=0;y<t.height;++y)
        memcpy((uint8_t*)data.mutableBytes+y*t.width*bpp,(uint8_t*)buffer.contents+y*pitch,t.width*bpp);
    return data;
}

static BOOL sampleBakes(id<MTLDevice> d,id<MTLCommandQueue> q,id<MTLComputePipelineState> p,
                        NSArray<id<MTLTexture>> *inputs) {
    id<MTLBuffer> data=[d newBufferWithLength:8*4*sizeof(float) options:MTLResourceStorageModeShared];
    id<MTLCommandBuffer> cmd=[q commandBuffer];id<MTLComputeCommandEncoder> enc=[cmd computeCommandEncoder];
    REQUIRE(data && enc,@"sample allocation");
    memset(data.contents,0xff,data.length);
    [enc setComputePipelineState:p];
    for(NSUInteger i=0;i<inputs.count;++i)[enc setTexture:inputs[i] atIndex:i];
    [enc setBuffer:data offset:0 atIndex:0];
    [enc dispatchThreads:MTLSizeMake(1,1,1) threadsPerThreadgroup:MTLSizeMake(1,1,1)];
    [enc endEncoding]; REQUIRE(finish(cmd,@"sample bake mips"),@"sample submit");
    const float *v=data.contents;
    for(unsigned i=0;i<32;++i) REQUIRE(isfinite(v[i]),@"nonfinite sample");
    REQUIRE(v[0]>0.f,@"air table must have positive mass at interior sample");
    for(unsigned i=1;i<=3;++i){
        REQUIRE(v[4*i]>=0.f && v[4*i]<=1.f && v[4*i+1]>=0.f && v[4*i+1]<=1.f,
                @"normalized baked sample out of range");
    }
    REQUIRE(v[16]==0.f && v[17]==1.f,@"3D last mip sample");
    REQUIRE(v[20]==1.f && v[21]==0.f && v[22]==1.f && v[23]==1.f,@"sheet mip sample");
    REQUIRE(v[24]==1.f && v[25]==0.f && v[26]==0.f && v[27]==1.f,@"array page 0 last mip");
    REQUIRE(v[28]==0.f && v[29]==0.f && v[30]==1.f && v[31]==1.f,@"array page 1 last mip");
    NSLog(@"AE neutral probe bake samples PASS: air=%g cloud=%g,%g weather=%g,%g cirrus=%g,%g",
          v[0],v[4],v[5],v[8],v[9],v[12],v[13]);return YES;
}

static BOOL checkSky(id<MTLDevice> d,id<MTLCommandQueue> q,id<MTLComputePipelineState> sky,
                     id<MTLTexture> air,id<MTLTexture> noise,id<MTLTexture> weather,
                     id<MTLTexture> cirrus, NSUInteger dw, NSUInteger dh, BOOL visible) {
    // Reflect the actual native field allocation formula. Logical point
    // coordinates and physical drawable pixels deliberately differ by 2x.
    double scale=fmin(.5,1152./fmax((double)dw,(double)dh));
    NSUInteger w=(NSUInteger)ceil(dw*scale),h=(NSUInteger)ceil(dh*scale);
    id<MTLTexture> view=field(d,MTLPixelFormatRGBA16Float,w,h);
    id<MTLTexture> light=field(d,MTLPixelFormatRGBA8Unorm,w,h);
    id<MTLTexture> cloud=field(d,MTLPixelFormatR8Unorm,w,h);
    REQUIRE(view && light && cloud,@"sky field texture allocation");
    float s[92]={0};
    s[0]=(float)dw/2.f;s[1]=(float)dh/2.f;s[2]=2.f;
    s[5]=s[0];s[6]=s[1];s[16]=s[0]/2.f;s[17]=s[1]/2.f;s[18]=fminf(s[0],s[1])*0.75f;
    s[19]=s[23]=s[27]=1.f;s[29]=70000.f;s[30]=0.f; // clouds Off, neutral static map.
    s[37]=visible?10000000.f:-100000000.f;s[38]=6371008.4f;s[41]=-1.f;s[42]=0.f;
    id<MTLCommandBuffer> cmd=[q commandBuffer];id<MTLComputeCommandEncoder> e=[cmd computeCommandEncoder];
    REQUIRE(e,@"sky encoder");
    [e setComputePipelineState:sky];[e setBytes:s length:sizeof(s) atIndex:0];
    [e setTexture:air atIndex:0];[e setTexture:view atIndex:1];[e setTexture:noise atIndex:2];
    [e setTexture:light atIndex:3];[e setTexture:weather atIndex:4];[e setTexture:cloud atIndex:5];
    [e setTexture:cirrus atIndex:6];[e dispatchThreads:MTLSizeMake(w,h,1) threadsPerThreadgroup:MTLSizeMake(8,8,1)];
    [e endEncoding];REQUIRE(finish(cmd,@"sky dispatch"),@"sky submit");
    NSData *v=readTexture(d,q,view,8),*l=readTexture(d,q,light,4),*c=readTexture(d,q,cloud,1);
    REQUIRE(v && l && c,@"sky field readback");
    const uint16_t *vp=v.bytes;const uint8_t *lp=l.bytes,*cp=c.bytes;
    NSUInteger nondefault=0;
    for(NSUInteger i=0;i<w*h;++i){
        BOOL changed=NO;
        for(unsigned k=0;k<4;++k){
            uint16_t bits=vp[i*4+k];
            REQUIRE((bits&0x7c00)!=0x7c00,@"nonfinite half sky texel");
            changed|=bits!=0;
        }
        changed|=lp[4*i]!=0||lp[4*i+1]!=0||lp[4*i+2]!=0||lp[4*i+3]!=255||cp[i]!=255;
        nondefault+=changed;
    }
    REQUIRE(visible ? nondefault>0 : nondefault==0,@"empty/nonempty neutral sky invariant");
    NSLog(@"AE neutral probe sky PASS: drawable=%lux%lu field=%lux%lu visible=%d nondefault=%lu",
          (unsigned long)dw,(unsigned long)dh,(unsigned long)w,(unsigned long)h,
          visible,(unsigned long)nondefault);return YES;
}

static id<MTLRenderPipelineState> renderPipeline(id<MTLDevice> d,id<MTLLibrary> lib,NSUInteger samples) {
    MTLRenderPipelineDescriptor *r=[MTLRenderPipelineDescriptor new];
    r.vertexFunction=[lib newFunctionWithName:@"ae_probeVertex"];
    r.fragmentFunction=[lib newFunctionWithName:@"ae_probeFragment"];
    r.rasterSampleCount=samples;
    r.colorAttachments[0].pixelFormat=MTLPixelFormatBGRA8Unorm;
    r.depthAttachmentPixelFormat=MTLPixelFormatDepth32Float;
    NSError *error=nil;id<MTLRenderPipelineState> p=[d newRenderPipelineStateWithDescriptor:r error:&error];
    if(!p)NSLog(@"AE neutral probe render pipeline error: %@",error);
    return p;
}

static void draw(id<MTLRenderCommandEncoder> e, uint32_t mode, float depth) {
    [e setVertexBytes:&depth length:sizeof(depth) atIndex:0];
    [e setFragmentBytes:&mode length:sizeof(mode) atIndex:0];
    [e drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
}

static BOOL checkRender(id<MTLDevice> d,id<MTLCommandQueue> q,id<MTLLibrary> lib,NSUInteger samples) {
    const NSUInteger w=64,h=48;
    MTLTextureType type=samples>1?MTLTextureType2DMultisample:MTLTextureType2D;
    id<MTLTexture> resolve=texture(d,MTLTextureType2D,MTLPixelFormatBGRA8Unorm,w,h,1,1,1,1,
                                  MTLTextureUsageRenderTarget,MTLStorageModePrivate);
    id<MTLTexture> color=samples>1?texture(d,type,MTLPixelFormatBGRA8Unorm,w,h,1,1,1,samples,
                                    MTLTextureUsageRenderTarget,MTLStorageModePrivate):resolve;
    id<MTLTexture> depth=texture(d,type,MTLPixelFormatDepth32Float,w,h,1,1,1,samples,
                                MTLTextureUsageRenderTarget,MTLStorageModePrivate);
    id<MTLRenderPipelineState> p=renderPipeline(d,lib,samples);
    MTLDepthStencilDescriptor *dd=[MTLDepthStencilDescriptor new];dd.depthWriteEnabled=YES;
    dd.depthCompareFunction=MTLCompareFunctionGreater;
    id<MTLDepthStencilState> ds=[d newDepthStencilStateWithDescriptor:dd];
    REQUIRE(resolve && color && depth && p && ds,@"render/depth/MSAA resources");
    id<MTLCommandBuffer> cmd=[q commandBuffer];
    for(unsigned pass=0;pass<2;++pass){
        MTLRenderPassDescriptor *r=[MTLRenderPassDescriptor renderPassDescriptor];
        r.colorAttachments[0].texture=color;
        r.colorAttachments[0].loadAction=pass?MTLLoadActionLoad:MTLLoadActionClear;
        r.colorAttachments[0].clearColor=MTLClearColorMake(0,0,0,1);
        if(samples>1){
            r.colorAttachments[0].resolveTexture=resolve;
            r.colorAttachments[0].storeAction=pass?MTLStoreActionMultisampleResolve:MTLStoreActionStoreAndMultisampleResolve;
        }else r.colorAttachments[0].storeAction=MTLStoreActionStore;
        r.depthAttachment.texture=depth;r.depthAttachment.clearDepth=0.;
        r.depthAttachment.loadAction=pass?MTLLoadActionLoad:MTLLoadActionClear;
        r.depthAttachment.storeAction=pass?MTLStoreActionDontCare:MTLStoreActionStore;
        id<MTLRenderCommandEncoder> e=[cmd renderCommandEncoderWithDescriptor:r];REQUIRE(e,@"render encoder");
        [e setRenderPipelineState:p];[e setDepthStencilState:ds];
        if(!pass){draw(e,0,.25f);draw(e,1,.75f);}
        else draw(e,2,.5f); // lower reverse-depth cannot replace red marker.
        [e endEncoding];
    }
    REQUIRE(finish(cmd,@"stored/reloaded render"),@"render submit");
    NSData *data=readTexture(d,q,resolve,4);REQUIRE(data,@"render readback");
    const uint8_t *bytes=data.bytes;const uint8_t red[4]={0,0,255,255},green[4]={0,255,0,255};
    // Check interior, x mirror, y mirror, diagonal mirror and base. Avoid
    // exact fragment border where sample positions may legitimately differ.
    const unsigned xs[]={4,59,4,59,32},ys[]={4,4,43,43,24};
    for(unsigned i=0;i<5;++i)
        REQUIRE(!memcmp(bytes+4*(ys[i]*w+xs[i]),i?green:red,4),@"orientation/color/reverse-depth mismatch");
    NSLog(@"AE neutral probe render PASS: %lux MSAA",(unsigned long)samples);return YES;
}

BOOL AENeutralMetalProbe(id<MTLDevice> d,id<MTLLibrary> lib) {
    @autoreleasepool {
        REQUIRE(d && lib,@"Metal device/library");
        BOOL family=NO;
        if(@available(iOS 13.0,macOS 10.15,*)){
#if TARGET_OS_OSX
            family=[d supportsFamily:MTLGPUFamilyApple4] || [d supportsFamily:MTLGPUFamilyMac2];
#else
            family=[d supportsFamily:MTLGPUFamilyApple4];
#endif
        }
        REQUIRE(family,@"Apple4 or qualified Mac2 required for nonuniform grids and cube writes");
        NSLog(@"AE neutral device %@; OS %@; simulator=%d",d.name,
              NSProcessInfo.processInfo.operatingSystemVersionString,TARGET_OS_SIMULATOR);
        id<MTLCommandQueue> q=[d newCommandQueue];REQUIRE(q,@"command queue");
        id<MTLComputePipelineState> airPipe=pipeline(d,lib,@"bakeAir"),noisePipe=pipeline(d,lib,@"bakeClouds");
        id<MTLComputePipelineState> weatherPipe=pipeline(d,lib,@"bakeWeather"),icePipe=pipeline(d,lib,@"bakeCirrus");
        id<MTLComputePipelineState> sky=pipeline(d,lib,@"skyView"),groundPipe=pipeline(d,lib,@"ae_probeFillVolume");
        id<MTLComputePipelineState> sheetPipe=pipeline(d,lib,@"ae_probeFillSheet"),samplePipe=pipeline(d,lib,@"ae_probeSamples");
        REQUIRE(airPipe && noisePipe && weatherPipe && icePipe && sky && groundPipe && sheetPipe && samplePipe,@"compute pipelines");
        MTLTextureUsage rw=MTLTextureUsageShaderRead|MTLTextureUsageShaderWrite;
        id<MTLTexture> air=field(d,MTLPixelFormatR16Float,256,128);
        id<MTLTexture> noise=texture(d,MTLTextureType3D,MTLPixelFormatRG8Unorm,96,96,96,1,7,1,rw,MTLStorageModePrivate);
        id<MTLTexture> ground=texture(d,MTLTextureType3D,MTLPixelFormatRG8Unorm,96,96,96,1,7,1,rw,MTLStorageModePrivate);
        id<MTLTexture> weather=texture(d,MTLTextureTypeCube,MTLPixelFormatRGBA8Unorm,256,256,1,1,9,1,rw,MTLStorageModePrivate);
        id<MTLTexture> ice=texture(d,MTLTextureTypeCube,MTLPixelFormatRG8Unorm,512,512,1,1,10,1,rw,MTLStorageModePrivate);
        id<MTLTexture> sheet=texture(d,MTLTextureType2D,MTLPixelFormatRGBA8Unorm,512,384,1,1,4,1,rw,MTLStorageModePrivate);
        id<MTLTexture> pages=texture(d,MTLTextureType2DArray,MTLPixelFormatRGBA8Unorm,512,512,1,2,10,1,
                                    MTLTextureUsageShaderRead,MTLStorageModeShared);
        REQUIRE(air && noise && ground && weather && ice && sheet && pages,@"bake texture allocation");
        NSMutableData *pixels=[NSMutableData dataWithLength:512*512*4];REQUIRE(pixels,@"page staging");
        uint8_t *b=pixels.mutableBytes;
        for(unsigned layer=0;layer<2;layer++){
            for(NSUInteger i=0;i<512*512;++i){
                b[i*4]=layer?0:255;b[i*4+1]=0;b[i*4+2]=layer?255:0;b[i*4+3]=255;
            }
            [pages replaceRegion:MTLRegionMake2D(0,0,512,512) mipmapLevel:0 slice:layer
                        withBytes:b bytesPerRow:512*4 bytesPerImage:512*512*4];
        }
        id<MTLCommandBuffer> cmd=[q commandBuffer];id<MTLComputeCommandEncoder> e=[cmd computeCommandEncoder];
        REQUIRE(fill(e,airPipe,air,MTLSizeMake(8,8,1),1),@"bake air");
        REQUIRE(fill(e,noisePipe,noise,MTLSizeMake(4,4,4),96),@"bake cloud volume");
        REQUIRE(fill(e,groundPipe,ground,MTLSizeMake(4,4,4),96),@"fill ground volume");
        REQUIRE(fill(e,weatherPipe,weather,MTLSizeMake(8,8,1),6),@"bake weather cube");
        REQUIRE(fill(e,icePipe,ice,MTLSizeMake(8,8,1),6),@"bake ice cube");
        REQUIRE(fill(e,sheetPipe,sheet,MTLSizeMake(8,8,1),1),@"fill sheet");
        [e endEncoding];
        id<MTLBlitCommandEncoder> blit=[cmd blitCommandEncoder];REQUIRE(blit,@"mipmap encoder");
        for(id<MTLTexture> t in @[noise,ground,weather,ice,sheet,pages])[blit generateMipmapsForTexture:t];
        [blit endEncoding];REQUIRE(finish(cmd,@"bakes/mips"),@"bake submit");
        REQUIRE(sampleBakes(d,q,samplePipe,@[air,noise,weather,ice,ground,sheet,pages]),@"bake sampling");
        const NSUInteger sizes[][2]={{1440,900},{2048,2732},{1440,900}};
        for(unsigned i=0;i<3;++i) @autoreleasepool {
            REQUIRE(checkSky(d,q,sky,air,noise,weather,ice,sizes[i][0],sizes[i][1],NO),@"empty sky");
            // A smaller nonempty control isolates real atmospheric work without
            // claiming mobile GPU throughput from a startup diagnostic.
            REQUIRE(checkSky(d,q,sky,air,noise,weather,ice,130,94,YES),@"visible sky");
        }
        REQUIRE(checkRender(d,q,lib,1),@"1x render");
        if([d supportsTextureSampleCount:4])REQUIRE(checkRender(d,q,lib,4),@"4x render");
        else NSLog(@"AE neutral probe 4x unavailable; 1x only");
        NSLog(@"AE neutral Metal qualification PASS (static diagnostic only)");
        return YES;
    }
}

#ifdef AE_NEUTRAL_METAL_STANDALONE
int main(int argc,char **argv) {
    @autoreleasepool {
        if(argc!=2){NSLog(@"Usage: neutral-metal-probe Probe.metal or Probe.metallib");return 2;}
        id<MTLDevice> d=MTLCreateSystemDefaultDevice();
        if(!d){NSLog(@"No Metal device");return 1;}
        NSString *path=[NSString stringWithUTF8String:argv[1]];
        NSError *error=nil;id<MTLLibrary> lib=nil;
        if([path.pathExtension isEqualToString:@"metallib"])
            lib=[d newLibraryWithURL:[NSURL fileURLWithPath:path] error:&error];
        else {
            NSString *source=[NSString stringWithContentsOfFile:path encoding:NSUTF8StringEncoding error:&error];
            if(source)lib=[d newLibraryWithSource:source options:nil error:&error];
        }
        if(!lib){NSLog(@"Metal library failure: %@",error);return 1;}
        return AENeutralMetalProbe(d,lib)?0:1;
    }
}
#endif
