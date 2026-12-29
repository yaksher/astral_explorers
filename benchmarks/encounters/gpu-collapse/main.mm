// A headless Metal host. The CPU control is opt-in, never recovery for a device error.
#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
#include <algorithm>
#include <memory>
#include <chrono>
#include <filesystem>
#include <fstream>
#include <iomanip>
#include <iostream>
#include <set>
#include <sstream>
#include <stdexcept>
#include <vector>
#include "advance.h"

namespace fs = std::filesystem;
using namespace std;
using Clock = chrono::steady_clock;

static void require(bool ok, string msg) {
    if (!ok)
        throw runtime_error(msg);
}
static uint number(string arg, uint lo, uint hi) {
    size_t used = 0;
    auto v = stoul(arg, &used);
    require(used == arg.size() && v >= lo && v <= hi, "argument out of range: " + arg);
    return uint(v);
}
struct Options {
    fs::path scene, out;
    uint ticks = 3, steps = 32, iterations = 24, mode = 2, batch = 1, capacity = 65536;
    bool trace = false, cpu = false, timing = false;
    Options(int argc, char **argv) {
        for (int i = 1; i < argc; i++) {
            string k = argv[i];
            if (k == "--trace")
                trace = true;
            else if (k == "--cpu")
                cpu = true;
            else if (k == "--timing")
                timing = true;
            else {
                require(i + 1 < argc, "missing argument for " + k);
                string v = argv[++i];
                if (k == "--scene")
                    scene = v;
                else if (k == "--out")
                    out = v;
                else if (k == "--ticks")
                    ticks = number(v, 1, 10000);
                else if (k == "--substeps")
                    steps = number(v, 1, 1024);
                else if (k == "--iterations")
                    iterations = number(v, 1, 128);
                else if (k == "--batch")
                    batch = number(v, 1, 256);
                else if (k == "--capacity")
                    capacity = number(v, 1, 1048576);
                else if (k == "--mode") {
                    require(v == "crush" || v == "brittle" || v == "elastic", "invalid material mode");
                    mode = v == "elastic" ? 0 : v == "brittle" ? 1 : 2;
                } else
                    throw runtime_error("unknown option: " + k);
            }
        }
        require(!scene.empty() && !out.empty(),
                "usage: solver --scene FILE --out NEW_DIR [--mode elastic|brittle|crush] "
                "[--ticks N] [--substeps N] [--iterations N] [--trace] [--capacity N] [--batch N] [--cpu] "
                "[--timing]");
        require(!trace || batch == 1, "journals require one scene");
    }
};

struct Scene {
    Config c{};
    vector<Node> nodes;
    vector<Bond> edges;
    vector<Scratch> scratch;
    vector<Pair> table;
    explicit Scene(const Options &o) {
        ifstream in(o.scene);
        require(bool(in), "scene unavailable");
        string line;
        bool header = false;
        set<pair<uint, uint>> ids;
        size_t ln = 0;
        while (getline(in, line)) {
            ln++;
            istringstream rd(line.substr(0, line.find('#')));
            string k;
            if (!(rd >> k))
                continue;
            auto check = [&](bool valid) {
                string extra;
                require(valid && rd && !(rd >> extra), "bad scene at line " + to_string(ln));
            };
            uint id = 0;
            rd >> id;
            if (!header) {
                rd >> c.floorOn >> c.gravity;
                check(k == "scene" && id == 1 && c.floorOn <= 1 && c.gravity >= 0 && isfinite(c.gravity));
                header = true;
            } else if (k == "node") {
                Node a{};
                float x = 0, y = 0, z = 0, u = 0, v = 0, w = 0;
                rd >> a.craft >> a.part >> x >> y >> z >> u >> v >> w >> a.mass >> a.radius;
                a.x = simd_make_float3(x, y, z);
                a.v = simd_make_float3(u, v, w);
                check(edges.empty() && id == nodes.size() && id < 512 && a.mass >= 1e-9f &&
                      a.mass < 1e12f && a.radius >= 1e-6f && a.radius < 10000 && norm(a.x) < 1e5f &&
                      norm(a.v) < 1e6f);
                nodes.push_back(a);
            } else {
                Bond b{};
                rd >> b.a >> b.b >> b.k >> b.damping >> b.yieldAt >> b.crush >> b.failAt;
                check(k == "bond" && id == edges.size() && id < 4096 && b.a != b.b && b.a < nodes.size() &&
                      b.b < nodes.size() && ids.insert(minmax(b.a, b.b)).second && b.yieldAt >= 0 &&
                      b.yieldAt < b.failAt && b.failAt <= 10 && b.crush >= 0 && b.crush < 1 &&
                      b.damping >= 0 && b.damping < 1e3f && b.k > 0 && b.k < 1e20f);
                Node a = nodes[b.a], d = nodes[b.b];
                b.original = b.rest = norm(a.x - d.x);
                require(b.original > 0, "coincident bond");
                b.damping *= 2 * sqrt(b.k / (1 / a.mass + 1 / d.mass));
                edges.push_back(b);
            }
        }
        require(!nodes.empty(), "empty scene");
        c.n = uint(nodes.size());
        c.m = uint(edges.size());
        c.mode = o.mode;
        c.iterations = o.iterations;
        c.h = 1.0f / (60 * o.steps);
        c.capacity = o.trace ? o.capacity : 0;
        table.resize(c.n * (c.n + 1));
        scratch.resize(c.n);
        for (uint e = 0; e < c.m; e++) {
            auto &b = edges[e];
            table[key(min(b.a, b.b), max(b.a, b.b), c.n)].bondPlusOne = e + 1;
            for (uint i : {b.a, b.b}) {
                auto &s = scratch[i];
                require(s.degree < MaxDegree, "bond degree capacity 48 exceeded");
                s.edge[s.degree++] = e;
            }
        }
    }
};
struct Runner {
    const Options &opt;
    const Scene &initial;
    id<MTLDevice> device = nil;
    id<MTLCommandQueue> queue = nil;
    id<MTLComputePipelineState> pipe = nil;
    id<MTLBuffer> buffers[6] = {};
    shared_ptr<void> heap[6];
    Node *nodes;
    Bond *bonds;
    Scratch *scratch;
    Pair *pairs;
    Event *history;
    Status *status;
    string name = "single-lane";
    uint width = 1;
    size_t bytes = 0;
    double gpuMs = 0, allocationMs = 0, uploadMs = 0;

    static string error(NSError *e) { return e ? e.localizedDescription.UTF8String : "Metal returned nil"; }
    template <class T> T *buffer(uint index, size_t count) {
        size_t sz = max(count, size_t(1)) * sizeof(T);
        bytes += sz;
        require(bytes <= 512 * 1024 * 1024, "working set >512 MiB");
        if (opt.cpu) {
            T *result = new T[max(count, size_t(1))]{};
            heap[index].reset(result, default_delete<T[]>());
            return result;
        }
        id<MTLBuffer> buf = [device newBufferWithLength:sz options:MTLResourceStorageModeShared];
        require(buf && buf.contents, "Metal buffer allocation failed");
        buffers[index] = buf;
        return static_cast<T *>(buf.contents);
    }
    Runner(const Options &o, const Scene &scene, const fs::path &source) : opt(o), initial(scene) {
        if (!o.cpu) {
            device = MTLCreateSystemDefaultDevice();
            require(device != nil, "no Metal device accessible, no CPU fallback");
            name = device.name.UTF8String;
            NSError *err = nil;
            NSString *code = [NSString stringWithContentsOfFile:@(source.c_str())
                                                       encoding:NSUTF8StringEncoding
                                                          error:&err];
            require(code != nil, error(err));
            MTLCompileOptions *options = [MTLCompileOptions new];
            if (@available(macOS 15.0, *)) {
                options.mathMode = MTLMathModeSafe;
                options.mathFloatingPointFunctions = MTLMathFloatingPointFunctionsPrecise;
            } else
                throw runtime_error("Metal precise math requires macOS 15+ for this pilot");
            auto lib = [device newLibraryWithSource:code options:options error:&err];
            require(lib != nil, error(err));
            auto fn = [lib newFunctionWithName:@"advance"];
            require(fn != nil, "missing kernel advance");
            pipe = [device newComputePipelineStateWithFunction:fn error:&err];
            require(pipe != nil, error(err));
            queue = [device newCommandQueue];
            require(queue != nil, "Metal command queue unavailable");
            width = min(256u, uint(pipe.maxTotalThreadsPerThreadgroup));
            require(width > 0, "zero threads available");
        }
        auto c = scene.c;
        auto allocate = Clock::now();
        nodes = buffer<Node>(0, c.n * o.batch);
        bonds = buffer<Bond>(1, c.m * o.batch);
        scratch = buffer<Scratch>(2, c.n * o.batch);
        pairs = buffer<Pair>(3, scene.table.size() * o.batch);
        history = buffer<Event>(4, c.capacity * o.batch);
        status = buffer<Status>(5, o.batch);
        auto upload = Clock::now();
        fill_n(status, opt.batch, Status{});
        allocationMs = chrono::duration<double, milli>(upload - allocate).count();
        for (uint i = 0; i < o.batch; i++) {
            copy(scene.nodes.begin(), scene.nodes.end(), nodes + c.n * i);
            copy(scene.edges.begin(), scene.edges.end(), bonds + c.m * i);
            copy(scene.scratch.begin(), scene.scratch.end(), scratch + c.n * i);
            copy(scene.table.begin(), scene.table.end(), pairs + scene.table.size() * i);
        }
        uploadMs = chrono::duration<double, milli>(Clock::now() - upload).count();
    }
    void run(uint tick) {
        auto c = initial.c;
        fill_n(status, opt.batch, Status{});
        for (uint i = 0; i < c.n * opt.batch; i++) {
            auto &s = scratch[i];
            s.checks = s.narrow = s.contacts = s.floors = 0;
            s.depth = s.closing = s.loss = s.kick = s.path = 0;
            s.external = simd_make_float3(0, 0, 0);
        }
        if (opt.cpu) {
            for (c.substep = 0; c.substep < opt.steps; c.substep++)
                for (uint g = 0; g < opt.batch; g++) {
                    c.sequence = (tick - 1) * opt.steps + c.substep;
                    advance(c, nodes, bonds, scratch, pairs, history, status, g);
                }
        } else
            @autoreleasepool {
                auto cmd = [queue commandBuffer];
                auto enc = [cmd computeCommandEncoder];
                require(cmd && enc, "failed to encode Metal");
                for (uint i = 0; i < 6; i++)
                    [enc setBuffer:buffers[i] offset:0 atIndex:i + 1];
                [enc setComputePipelineState:pipe];
                for (c.substep = 0; c.substep < opt.steps; c.substep++) {
                    c.sequence = (tick - 1) * opt.steps + c.substep;
                    [enc setBytes:&c length:sizeof(c) atIndex:0];
                    [enc dispatchThreadgroups:MTLSizeMake(opt.batch, 1, 1)
                        threadsPerThreadgroup:MTLSizeMake(width, 1, 1)];
                }
                [enc endEncoding];
                [cmd commit];
                [cmd waitUntilCompleted];
                require(cmd.status == MTLCommandBufferStatusCompleted, error(cmd.error));
                if (opt.timing) {
                    gpuMs = (cmd.GPUEndTime - cmd.GPUStartTime) * 1e3;
                }
            }
        for (uint i = 0; i < opt.batch; i++) {
            auto &s = status[i];
            if (s.error || s.completed != opt.steps)
                throw runtime_error(
                    "stopped before publishing tick " + to_string(tick) + ", scene " + to_string(i) +
                    ", completed substeps " + to_string(s.completed) + ", device fault mask " +
                    to_string(s.error) + ", last query " + to_string(s.culprit / (c.n + 1)) + "/" +
                    to_string(s.culprit % (c.n + 1)) + ", consecutive queries " + to_string(s.repeats) +
                    ", remaining ns " + to_string(double(s.remaining) * 1e9) + ", proposed ns " +
                    to_string(double(s.earliest) * 1e9));
        }
    }
};
static double ms(Clock::time_point start) {
    return chrono::duration<double, milli>(Clock::now() - start).count();
}
struct Output {
    ofstream nodes, bonds, events, stats, wall;
    uint oldYield = 0, oldBreak = 0;
    double start = 0, contact = 0, kick = 0, startPotential = 0;
    static ofstream file(const fs::path &path, string header) {
        ofstream out(path);
        out.exceptions(ios::badbit | ios::failbit);
        out << setprecision(12) << header << '\n';
        return out;
    }
    explicit Output(const Options &o) {
        require(fs::create_directories(o.out), "output must be a new directory");
        nodes = file(o.out / "nodes.csv", "tick,id,craft,part,x,y,z,vx,vy,vz,mass,radius");
        bonds = file(o.out / "bonds.csv", "tick,id,a,b,rest0,rest,broken,plastic_j,fracture_j");
        stats = file(o.out / "stats.csv",
                     "tick,time,backend,device,checks,narrow,epochs,contacts,floor,yields,breaks,kinetic_j,"
                     "elastic_j,potential_j,plastic_j,fracture_j,contact_j,residual_j,max_depth,max_"
                     "closing,kick_error_j,dashpot_j,integration_j,path_depth,end_depth,rebuilds,bounds,"
                     "plateau_j,overshoot_j,external_y,angular_x,angular_z");
        if (o.trace)
            events =
                file(o.out / "events.csv", "tick,step,time,kind,a,b,bond,gap,vn,impulse,nx,ny,nz,work");
        if (o.timing)
            wall =
                file(o.out / "wall.csv", "tick,batch,bytes,compute_wait_ms,gpu_ms,read_ms,total_ms,csv_ms");
    }
    void write(Runner &r, uint tick, const Node *frame, const Bond *links) {
        auto &o = r.opt;
        auto c = r.initial.c;
        double kinetic = 0, potential = 0, stored = 0, paid = 0, release = 0, damped = 0, plateau = 0,
               overshoot = 0;
        uint checks = 0, narrow = 0, hits = 0, floor = 0, yields = 0, breaks = 0;
        float depth = 0, closing = 0, path = 0, end = 0;
        double ext = 0, mx = 0, mz = 0;
        for (uint i = 0; i < c.n; i++) {
            auto &p = frame[i];
            auto &s = r.scratch[i];
            checks += s.checks;
            narrow += s.narrow;
            hits += s.contacts;
            floor += s.floors;
            depth = max(depth, s.depth);
            closing = max(closing, s.closing);
            ext += s.external.x;
            mx += s.external.y;
            mz += s.external.z;
            contact += s.loss;
            kick += s.kick;
            path = max(path, s.path);
            end = max(end, s.end);
            kinetic +=
                0.5 * p.mass * (double(p.v.x) * p.v.x + double(p.v.y) * p.v.y + double(p.v.z) * p.v.z);
            potential += double(p.mass) * c.gravity * p.x.y;
            nodes << tick << ',' << i << ',' << p.craft << ',' << p.part << ',' << p.x.x << ',' << p.x.y
                  << ',' << p.x.z << ',' << p.v.x << ',' << p.v.y << ',' << p.v.z << ',' << p.mass << ','
                  << p.radius << '\n';
        }
        for (uint i = 0; i < c.m; i++) {
            auto &b = links[i];
            plateau += double(b.k) * b.original * b.yieldAt * (b.original - b.rest);
            if (b.broken)
                overshoot += max(0.0, b.fracture - 0.5 * b.k * sq(b.original * b.failAt));
            damped += b.damped;
            paid += b.plastic;
            release += b.fracture;
            yields += b.yields;
            breaks += b.broken;
            if (!b.broken)
                stored += 0.5 * b.k * sq(norm(frame[b.a].x - frame[b.b].x) - b.rest);
            bonds << tick << ',' << i << ',' << b.a << ',' << b.b << ',' << b.original << ',' << b.rest
                  << ',' << b.broken << ',' << b.plastic << ',' << b.fracture << '\n';
        }
        double total = kinetic + stored + potential + paid + release + contact;
        require(isfinite(total), "nonfinite energy");
        if (!tick) {
            start = total;
            startPotential = potential;
        }
        double error = kick + (potential - startPotential);
        stats << tick << ',' << tick / 60.0 << ',' << (o.cpu ? "cpu" : "metal") << ',' << r.name << ','
              << checks << ',' << narrow << ',' << r.status->epochs << ',' << hits << ',' << floor << ','
              << yields - oldYield << ',' << breaks - oldBreak << ',' << kinetic << ',' << stored << ','
              << potential << ',' << paid << ',' << release << ',' << contact << ','
              << start - total + error << ',' << depth << ',' << closing << ',' << error << ',' << damped
              << ',' << start - total + error - damped << ',' << path << ',' << end << ','
              << r.status->builds << ',' << uint64_t(r.status->builds) * c.n * (c.n - 1) << ',' << plateau
              << ',' << overshoot << ',' << ext << ',' << mx << ',' << mz << '\n';
        oldYield = yields;
        oldBreak = breaks;
        if (o.trace && tick) {
            auto a = r.history, z = a + r.status->used;
            sort(a, z, [](const Event &u, const Event &v) {
                return tie(u.step, u.order, u.kind, u.a, u.b, u.bond) <
                       tie(v.step, v.order, v.kind, v.a, v.b, v.bond);
            });
            const char *kind[] = {"contact", "floor", "yield", "break"};
            for (; a != z; a++) {
                auto &e = *a;
                double time = (tick - 1 + (e.step + double(e.elapsed) / c.h) / o.steps) / 60.0;
                events << tick << ',' << e.step << ',' << time << ',' << kind[e.kind] << ',' << e.a << ','
                       << e.b << ',' << e.bond << ',' << e.gap << ',' << e.vn << ',' << e.impulse << ','
                       << e.normal.x << ',' << e.normal.y << ',' << e.normal.z << ',' << e.work << '\n';
            }
        }
    }
};

static int run(int argc, char **argv) {
    auto t0 = Clock::now();
    Options o(argc, argv);
    Scene scene(o);
    double parse = ms(t0);
    auto setup = Clock::now();
    Runner r(o, scene, fs::canonical(argv[0]).parent_path() / "advance.h");
    // Explicit readback to ordinary per-tick host storage for every scene,
    // even on unified memory. Publish CSV for replica zero only.
    vector<Node> copyNodes(scene.c.n * o.batch);
    vector<Bond> copyBonds(scene.c.m * o.batch);
    double init = ms(setup);
    Output out(o);
    cout << "backend=" << (o.cpu ? "cpu" : "metal") << " device=" << r.name << " width=" << r.width
         << " nodes=" << scene.c.n << " bonds=" << scene.c.m << " bytes=" << r.bytes << " batch=" << o.batch
         << endl;
    if (o.timing)
        cout << "input_ms=" << parse << " setup_ms=" << init << " allocation_ms=" << r.allocationMs
             << " upload_ms=" << r.uploadMs << endl;
    out.write(r, 0, r.nodes, r.bonds);
    for (uint t = 1; t <= o.ticks; t++) {
        auto start = Clock::now();
        r.run(t);
        double execute = ms(start);
        auto read = Clock::now();
        copy_n(r.nodes, copyNodes.size(), copyNodes.begin());
        copy_n(r.bonds, copyBonds.size(), copyBonds.begin());
        for (uint g = 1; g < o.batch; g++) {
            if (memcmp(copyNodes.data(), copyNodes.data() + g * scene.c.n, scene.c.n * sizeof(Node)) ||
                (scene.c.m &&
                 memcmp(copyBonds.data(), copyBonds.data() + g * scene.c.m, scene.c.m * sizeof(Bond))))
                throw runtime_error("batch replicas differ");
        }
        double consume = ms(read), total = ms(start);
        auto io = Clock::now();
        out.write(r, t, copyNodes.data(), copyBonds.data());
        if (o.timing)
            out.wall << t << ',' << o.batch << ',' << r.bytes << ',' << execute << ',' << r.gpuMs << ','
                     << consume << ',' << total << ',' << ms(io) << '\n';
    }
    out.nodes.close();
    out.bonds.close();
    out.stats.close();
    if (o.trace)
        out.events.close();
    if (o.timing) {
        out.wall.close();
        cout << "elapsed_including_csv_ms=" << ms(t0) << endl;
    }
    return 0;
}

int main(int argc, char **argv) {
    @autoreleasepool {
        try {
            return run(argc, argv);
        } catch (const exception &e) {
            cerr << "solver: " << e.what() << endl;
            return 1;
        }
    }
}
