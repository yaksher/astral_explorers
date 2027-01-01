// Exercise the production projection on a grid containing all four view edges.
#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
#include <assert.h>
#include <math.h>

int main(void) { @autoreleasepool {
    id<MTLDevice> device = MTLCreateSystemDefaultDevice();
    assert(device);
    NSMutableString *code = [NSMutableString string];
    for (NSString *part in @[@"atmosphere", @"clouds", @"sky"]) {
        NSString *path = [NSString stringWithFormat:@"native/%@.metal", part];
        NSString *src = [NSString stringWithContentsOfFile:path encoding:NSUTF8StringEncoding error:NULL];
        assert(src);
        [code appendFormat:@"%@\n", src];
    }
    [code appendString:
        @"kernel void roundTrip(constant float* s [[buffer(0)]], device float4* out [[buffer(1)]],"
        "                      uint2 gid [[thread_position_in_grid]]){"
        "    float a=skyFocus(s);"
        "    float2 uv=float2(gid)/float2(96,64);"
        "    float2 field=skyUV(uv,s,a);"
        "    float2 back=a>0.f?skyProjection(field,s,a,true):field;"
        "    float2 e=abs(uv-back)*float2(3456,2234);"
        "    out[gid.x+97*gid.y]=float4(field,a,max(e.x,e.y));"
        "}"];
    NSError *error = nil;
    id<MTLLibrary> lib = [device newLibraryWithSource:code options:nil error:&error];
    if (!lib) NSLog(@"%@", error);
    assert(lib);
    id<MTLComputePipelineState> pipeline = [device newComputePipelineStateWithFunction:
        [lib newFunctionWithName:@"roundTrip"] error:&error];
    assert(pipeline);
    id<MTLCommandQueue> queue = [device newCommandQueue];
    id<MTLBuffer> result = [device newBufferWithLength:97*65*4*sizeof(float)
                                             options:MTLResourceStorageModeShared];
    float worst = 0;
    int cases = 0;
    for (int map=0; map<2; map++) for (int quality=0; quality<4; quality++) {
        for (int camera=0; camera<8; camera++) {
            float s[92] = {0};
            const float radius = 6371008.f;
            const float height[] = {0,70000,110000,180000,3.5f*radius,5*radius,180000,180000};
            s[0] = camera%2 ? 1632 : 2560;
            s[1] = 1020;
            s[2] = map ? 2 : 1;
            s[9] = s[38] = radius;
            s[12] = height[camera];
            s[37] = radius + s[12];
            s[map?16:32] = .5f*s[0];
            s[map?17:33] = 422;
            s[map?18:34] = 883;
            s[27] = -.8f;
            s[map?30:18] = quality;
            if (!map) s[30] = .6f;
            if (camera == 6) s[map?42:11] = 1; // Moon
            if (camera == 7) {
                if (map) s[38] = 0; // Empty sky
                else s[10] = 1; // Remote atmosphere
            }
            const float expected[] = {0,0,.5f,1,.5f,0,0,0};
            float focus = quality < 2 ? 0 : expected[camera];
            id<MTLCommandBuffer> cmd = [queue commandBuffer];
            id<MTLComputeCommandEncoder> enc = [cmd computeCommandEncoder];
            [enc setComputePipelineState:pipeline];
            [enc setBytes:s length:sizeof(s) atIndex:0];
            [enc setBuffer:result offset:0 atIndex:1];
            [enc dispatchThreads:MTLSizeMake(97,65,1) threadsPerThreadgroup:MTLSizeMake(8,8,1)];
            [enc endEncoding];
            [cmd commit];
            [cmd waitUntilCompleted];
            assert(cmd.status == MTLCommandBufferStatusCompleted);
            const float *data = result.contents;
            for (int y=0; y<=64; y++) for (int x=0; x<=96; x++) {
                const float *p = data + 4*(x + 97*y);
                assert(fabsf(p[2]-focus)<1e-5f && p[3]<.01f);
                assert(!x || p[0]>p[-4]);
                assert(!y || p[1]>p[1-4*97]);
                if (!focus || x==0 || x==96) assert(fabsf(p[0]-x/96.f)<1e-6f);
                if (!focus || y==0 || y==64) assert(fabsf(p[1]-y/64.f)<1e-6f);
                worst = fmaxf(worst,p[3]);
            }
            cases++;
        }
    }
    printf("%d scenes, %d points, max round-trip error %.6f panel pixels\n",
           cases, cases*97*65, worst);
    return 0;
} }
