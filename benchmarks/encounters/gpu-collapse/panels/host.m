// Standalone Metal transport. No CPU contact path or acceptance decisions.
#import <Foundation/Foundation.h>
#import <Metal/Metal.h>

static bool fail(NSString *message, NSError *error) {
    fprintf(stderr, "%s: %s\n", message.UTF8String,
            error ? error.localizedDescription.UTF8String : "unavailable");
    return false;
}

bool metal_panel(const char *source, const void *queries, void *output,
                 size_t count, size_t inputStride, size_t outputStride) {
    @autoreleasepool {
        if (!count || inputStride != 160 || outputStride != 128) return false;
        id<MTLDevice> device = MTLCreateSystemDefaultDevice();
        if (!device) return fail(@"Metal device", nil);
        NSError *error = nil;
        MTLCompileOptions *options = [MTLCompileOptions new];
        options.mathMode = MTLMathModeSafe;
        options.mathFloatingPointFunctions = MTLMathFloatingPointFunctionsPrecise;
        id<MTLLibrary> library = [device newLibraryWithSource:@(source)
                                                   options:options error:&error];
        if (!library) return fail(@"Metal compilation", error);
        id<MTLFunction> function = [library newFunctionWithName:@"panel_contact"];
        if (!function) return fail(@"panel_contact", nil);
        id<MTLComputePipelineState> pipe = [device newComputePipelineStateWithFunction:function
                                                                                 error:&error];
        if (!pipe) return fail(@"Compute pipeline", error);
        id<MTLCommandQueue> queue = [device newCommandQueue];
        id<MTLBuffer> in = [device newBufferWithBytes:queries length:count*inputStride
                                              options:MTLResourceStorageModeShared];
        size_t bytes = count * outputStride;
        id<MTLBuffer> out = [device newBufferWithLength:bytes+64 options:MTLResourceStorageModeShared];
        if (!queue || !in || !out) return fail(@"Queue or buffers", nil);
        NSUInteger width = MIN(64u, pipe.maxTotalThreadsPerThreadgroup);
        for (int run = 0; run < 3; ++run) {
            unsigned char poison = 0xa0 + run;
            memset(out.contents, poison, out.length);
            id<MTLCommandBuffer> cmd = [queue commandBuffer];
            id<MTLComputeCommandEncoder> encoder = [cmd computeCommandEncoder];
            if (!encoder) return fail(@"Compute encoder", nil);
            [encoder setComputePipelineState:pipe];
            [encoder setBuffer:in offset:0 atIndex:0];
            [encoder setBuffer:out offset:0 atIndex:1];
            [encoder dispatchThreads:MTLSizeMake(count,1,1) threadsPerThreadgroup:MTLSizeMake(width,1,1)];
            [encoder endEncoding];
            [cmd commit];
            [cmd waitUntilCompleted];
            if (cmd.status != MTLCommandBufferStatusCompleted) return fail(@"Dispatch", cmd.error);
            for (size_t i = bytes; i < out.length; ++i)
                if (((unsigned char *)out.contents)[i] != poison) return fail(@"Guard changed", nil);
            if (memcmp(in.contents, queries, count*inputStride)) return fail(@"Input changed", nil);
            if (run == 0) memcpy(output, out.contents, bytes);
            else if (memcmp(output, out.contents, bytes)) return fail(@"Repeat differs", nil);
        }
        printf("device=%s queries=%zu stride=%zu/%zu group=%lu repeats=3 identical guards=ok\n",
               device.name.UTF8String, count, inputStride, outputStride, (unsigned long)width);
        fflush(stdout);
        return true;
    }
}
