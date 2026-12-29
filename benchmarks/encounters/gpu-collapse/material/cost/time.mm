// Homogeneous dispatch timing for the frozen 31081758 program.
#import <Metal/Metal.h>
#import <Foundation/Foundation.h>
#include <chrono>
#include <cstring>
#include <iomanip>
#include <iostream>
#include <sstream>
#include <vector>
#include "../layout.h"

static NSString *readCode(NSString *path) {
    NSString *s = [NSString stringWithContentsOfFile:path encoding:NSUTF8StringEncoding error:nullptr];
    if (!s) exit(2);
    return s;
}

struct Trial {
    std::string label;
    Input p;
    unsigned lanes;
    id<MTLBuffer> in, out;
    Output reference;
};

struct Timing { double start, end, host; };

static Timing submit(id<MTLCommandQueue> queue, id<MTLComputePipelineState> pipe,
                     const Trial &t, bool timed) {
    @autoreleasepool {
        using Clock = std::chrono::steady_clock;
        auto begin = timed ? Clock::now() : Clock::time_point{};
        id<MTLCommandBuffer> command = [queue commandBuffer];
        id<MTLComputeCommandEncoder> encoder = [command computeCommandEncoder];
        [encoder setComputePipelineState:pipe];
        [encoder setBuffer:t.in offset:0 atIndex:0];
        [encoder setBuffer:t.out offset:0 atIndex:1];
        [encoder dispatchThreads:MTLSizeMake(t.lanes, 1, 1)
            threadsPerThreadgroup:MTLSizeMake(pipe.threadExecutionWidth, 1, 1)];
        [encoder endEncoding];
        [command commit];
        [command waitUntilCompleted];
        auto end = timed ? Clock::now() : Clock::time_point{};
        if (command.status != MTLCommandBufferStatusCompleted) exit(3);
        if (!timed) return {};
        return {command.GPUStartTime, command.GPUEndTime,
                std::chrono::duration<double, std::micro>(end-begin).count()};
    }
}

static void compare(const Trial &t) {
    auto data = static_cast<const Output *>(t.out.contents);
    for (unsigned i = 0; i < t.lanes; ++i) {
        if (std::memcmp(&data[i], &t.reference, sizeof(Output)) || data[i].status) {
            std::cerr << "Output mismatch " << t.label << " lane " << i << "\n";
            exit(4);
        }
    }
}

int main(int argc, char **argv) {
    @autoreleasepool {
        if (argc != 2) return 1;
        bool timed = std::string(argv[1]) == "--time";
        if (!timed && std::string(argv[1]) != "--check") return 1;
        id<MTLDevice> device = MTLCreateSystemDefaultDevice();
        if (!device) { std::cerr << "No Metal device\n"; return 2; }
        NSString *code = [readCode(@"../layout.h") stringByAppendingString:readCode(@"../axial.metal")];
        MTLCompileOptions *options = [MTLCompileOptions new];
        options.mathMode = MTLMathModeSafe;
        NSError *error = nil;
        id<MTLLibrary> library = [device newLibraryWithSource:code options:options error:&error];
        id<MTLFunction> kernel = [library newFunctionWithName:@"axial"];
        id<MTLComputePipelineState> pipe =
            kernel ? [device newComputePipelineStateWithFunction:kernel error:&error] : nil;
        if (!pipe) {
            std::cerr << (error ? error.localizedDescription.UTF8String : "No kernel") << '\n';
            return 2;
        }
        id<MTLCommandQueue> queue = [device newCommandQueue];
        std::cerr << device.name.UTF8String << ", threadExecutionWidth=" << pipe.threadExecutionWidth
                  << ", mode=" << argv[1] << '\n';
        std::vector<Trial> trials;
        std::string name;
        unsigned lanes;
        std::ostringstream parity;
        parity << "arm,width,status,segments,hits,q,v,set,plastic,projection,viscous,numerical,"
                  "fracture,contact,yield_s,cap_s,peak_s,peak,unload_s,break_s,hit_s,hit_impulse,"
                  "elapsed,broken_s\n" << std::setprecision(10);
        while (std::cin >> name >> lanes) {
            Input p{};
            if (!(std::cin >> p.ma >> p.mb >> p.k >> p.damping >> p.onset >> p.cap
                  >> p.failure >> p.diameter >> p.speed >> p.mode >> p.ticks
                  >> p.subdivisions >> p.exact >> p.reverse >> p.budget)) return 1;
            if (lanes != 1 && lanes != 1024) return 1;
            std::vector<Input> data(lanes, p);
            auto in = [device newBufferWithBytes:data.data() length:lanes*sizeof(Input)
                                         options:MTLResourceStorageModeShared];
            auto out = [device newBufferWithLength:lanes*sizeof(Output) options:MTLResourceStorageModeShared];
            if (!in || !out) return 2;
            Trial t{name, p, lanes, in, out, {}};
            submit(queue, pipe, t, false);
            t.reference = *static_cast<const Output *>(out.contents);
            compare(t);
            const auto &s = t.reference;
            parity << name << ',' << lanes << ',' << s.status << ',' << s.segments << ',' << s.hits;
            for (auto x : {s.q, s.v, s.set, s.plastic, s.projection, s.viscous, s.numerical,
                           s.fracture, s.contact, s.yieldTime, s.capTime, s.peakTime, s.peak,
                           s.unloadTime, s.breakTime, s.hitTime, s.hitImpulse, s.elapsed, s.brokenDuration})
                parity << ',' << x;
            parity << '\n';
            trials.push_back(t);
        }
        if (trials.size() != 40) return 1;
        if (!timed) { std::cout << parity.str(); return 0; }
        std::cerr << parity.str();
        // Each adjacent pair uses separate resident input/output buffers.
        // Rotate cases across rounds, counterbalance first position 15/15.
        std::ostringstream raw;
        raw << "pair,round,order,arm,width,gpu_start_s,gpu_end_s,gpu_us,host_us\n"
            << std::setprecision(17);
        size_t count = trials.size()/2;
        for (int round = -6; round < 30; ++round) {
            for (size_t k = 0; k < count; ++k) {
                size_t pair = (k + 7*(round+6)) % count;
                int first = (round+6+pair) % 2;
                Timing times[2];
                for (int slot : {0, 1})
                    times[slot] = submit(queue, pipe, trials[pair*2+(slot^first)], round >= 0);
                for (int slot : {0, 1}) {
                    const Trial &t = trials[pair*2+(slot^first)];
                    compare(t);
                    if (round < 0) continue;
                    auto [a, b, us] = times[slot];
                    if (!(a > 0 && b > a && us > 0)) return 5;
                    raw << pair << ',' << round << ',' << slot << ',' << t.label << ',' << t.lanes
                        << ',' << a << ',' << b << ',' << 1e6*(b-a) << ',' << us << '\n';
                }
            }
        }
        std::cout << raw.str();
    }
}
