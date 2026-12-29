// Run one Metal thread per case, no CPU or timing path.
#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
#include <iomanip>
#include <iostream>
#include <string>
#include <vector>
#include "layout.h"

static NSString *source(NSString *path) {
    NSError *error = nil;
    NSString *text = [NSString stringWithContentsOfFile:path encoding:NSUTF8StringEncoding error:&error];
    if (!text) {
        std::cerr << error.localizedDescription.UTF8String << '\n';
        exit(1);
    }
    return text;
}

int main(int argc, const char **argv) {
    @autoreleasepool {
        if (argc != 3) {
            std::cerr << "Expected layout.h and axial.metal paths\n";
            return 1;
        }
        std::vector<Input> inputs;
        std::vector<std::string> names;
        std::string name;
        while (std::cin >> name) {
            Input p{};
            if (!(std::cin >> p.ma >> p.mb >> p.k >> p.damping >> p.onset >> p.cap
                  >> p.failure >> p.diameter >> p.speed >> p.mode >> p.ticks
                  >> p.subdivisions >> p.exact >> p.reverse >> p.budget)) return 1;
            names.push_back(name);
            inputs.push_back(p);
        }
        if (inputs.empty()) return 1;
        id<MTLDevice> gpu = MTLCreateSystemDefaultDevice();
        if (!gpu) {
            std::cerr << "Metal device unavailable\n";
            return 2;
        }
        NSString *code = [source(@(argv[1])) stringByAppendingString:source(@(argv[2]))];
        MTLCompileOptions *options = [MTLCompileOptions new];
        options.mathMode = MTLMathModeSafe;
        NSError *error = nil;
        id<MTLLibrary> lib = [gpu newLibraryWithSource:code options:options error:&error];
        id<MTLFunction> kernel = [lib newFunctionWithName:@"axial"];
        id<MTLComputePipelineState> pipe =
            kernel ? [gpu newComputePipelineStateWithFunction:kernel error:&error] : nil;
        if (!pipe) {
            std::cerr << (error ? error.localizedDescription.UTF8String : "Missing kernel") << '\n';
            return 3;
        }
        id<MTLBuffer> in = [gpu newBufferWithBytes:inputs.data() length:inputs.size()*sizeof(Input)
                                            options:MTLResourceStorageModeShared];
        id<MTLBuffer> out = [gpu newBufferWithLength:inputs.size()*sizeof(Output)
                                            options:MTLResourceStorageModeShared];
        id<MTLCommandQueue> queue = [gpu newCommandQueue];
        id<MTLCommandBuffer> commands = [queue commandBuffer];
        id<MTLComputeCommandEncoder> encoder = [commands computeCommandEncoder];
        if (!encoder || !in || !out) return 4;
        [encoder setComputePipelineState:pipe];
        [encoder setBuffer:in offset:0 atIndex:0];
        [encoder setBuffer:out offset:0 atIndex:1];
        [encoder dispatchThreads:MTLSizeMake(inputs.size(), 1, 1)
            threadsPerThreadgroup:MTLSizeMake(pipe.threadExecutionWidth, 1, 1)];
        [encoder endEncoding];
        [commands commit];
        [commands waitUntilCompleted];
        if (commands.status != MTLCommandBufferStatusCompleted) {
            std::cerr << commands.error.localizedDescription.UTF8String << '\n';
            return 5;
        }
        const Output *results = static_cast<const Output *>(out.contents);
        std::cout << "device,case,method,n,status,segments,hits,q,v,set,plastic,projection,viscous,"
                     "numerical,fracture,contact,yield_s,cap_s,peak_s,peak,unload_s,break_s,hit_s,"
                     "hit_impulse,elapsed,broken_s\n" << std::setprecision(10);
        for (size_t i = 0; i < inputs.size(); ++i) {
            const auto &p = inputs[i];
            const auto &s = results[i];
            std::cout << gpu.name.UTF8String << ',' << names[i] << ',' << (p.exact ? "split" : "BE")
                      << ',' << p.subdivisions << ',' << s.status << ',' << s.segments << ',' << s.hits;
            for (auto x : {s.q, s.v, s.set, s.plastic, s.projection, s.viscous, s.numerical,
                           s.fracture, s.contact, s.yieldTime, s.capTime, s.peakTime, s.peak,
                           s.unloadTime, s.breakTime, s.hitTime, s.hitImpulse, s.elapsed, s.brokenDuration})
                std::cout << ',' << x;
            std::cout << '\n';
        }
    }
}
