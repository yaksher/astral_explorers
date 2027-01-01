// Translation unit for the standalone macOS probe. Use the production bakes.
#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
#import <TargetConditionals.h>
#import "terrain_maps.h"

static id<MTLTexture> skyTexture(id<MTLDevice> gpu, MTLPixelFormat fmt, NSUInteger w, NSUInteger h) {
    MTLTextureDescriptor *desc = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:fmt
                                       width:w height:h mipmapped:NO];
    desc.storageMode = MTLStorageModePrivate;
    desc.usage = MTLTextureUsageShaderRead | MTLTextureUsageShaderWrite;
    return [gpu newTextureWithDescriptor:desc];
}

#import "shader_set.h"

int main(int argc, const char **argv) {
    @autoreleasepool {
        if (argc != 2 && argc != 3) {
            fprintf(stderr, "usage: field OUTPUT.f32 [CLOUDS.metal]\n");
            return 1;
        }
        id<MTLDevice> gpu = MTLCreateSystemDefaultDevice();
        if (!gpu) { NSLog(@"No Metal device"); return 1; }
        fprintf(stderr, "%s\n", gpu.name.UTF8String);
        id<MTLCommandQueue> queue = [gpu newCommandQueue];
        NSError *error = nil;
        NSMutableString *code = [NSMutableString string];
        for (NSString *name in @[@"native/atmosphere", @"native/clouds", @"native/sky",
                @"native/scenery", @"native/navball", @"native/pipeline", @"native/terrain",
                @"native/trees", @"native/effects", @"benchmarks/sky/orbit-grid/field"]) {
            NSString *path = argc == 3 && [name isEqual:@"native/clouds"] ? @(argv[2])
                                : [name stringByAppendingString:@".metal"];
            NSString *part = [NSString stringWithContentsOfFile:path
                                            encoding:NSUTF8StringEncoding error:&error];
            if (!part) { NSLog(@"%@", error); return 1; }
            [code appendFormat:@"%@\n", part];
        }
        ShaderSet *set = [ShaderSet new];
        if (![set build:code device:gpu queue:queue samples:4]) return 1;
        id<MTLLibrary> lib = [gpu newLibraryWithSource:code options:nil error:&error];
        if (!lib) { NSLog(@"%@", error); return 1; }
        id<MTLComputePipelineState> pipeline = [set kernel:@"fieldGrid" device:gpu library:lib];
        if (!pipeline) { NSLog(@"%@", error); return 1; }
        enum { directions = 8192, rows = 12, columns = 20 };
        id<MTLBuffer> output = [gpu newBufferWithLength:directions*rows*columns*4*sizeof(float)
                                                options:MTLResourceStorageModeShared];
        if (!output) return 1;
        id<MTLCommandBuffer> cmd = [queue commandBuffer];
        id<MTLComputeCommandEncoder> enc = [cmd computeCommandEncoder];
        [enc setComputePipelineState:pipeline];
        [enc setBuffer:output offset:0 atIndex:0];
        // Stock and trial erosion / formation wavelengths in kilometres.
        const float periods[5] = {124.f/8.f, 124.f, 231.f/8.75f, 231.f/7.5f, 231.f};
        [enc setBytes:periods length:sizeof(periods) atIndex:1];
        [enc setTexture:set->_noise atIndex:0];
        [enc setTexture:set->_weather atIndex:1];
        [enc setTexture:set->_cirrus atIndex:2];
        dispatchGrid(enc, MTLSizeMake(directions,rows,1), MTLSizeMake(32,1,1));
        [enc endEncoding];
        [cmd commit];
        [cmd waitUntilCompleted];
        if (cmd.status != MTLCommandBufferStatusCompleted) { NSLog(@"%@", cmd.error); return 1; }
        NSMutableData *bytes = [NSMutableData dataWithBytes:periods length:sizeof(periods)];
        [bytes appendBytes:output.contents length:output.length];
        if (![bytes writeToFile:@(argv[1]) options:NSDataWritingWithoutOverwriting error:&error]) {
            NSLog(@"%@",error); return 1;
        }
    }
    return 0;
}
