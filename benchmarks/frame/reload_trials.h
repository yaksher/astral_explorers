// T09. Recreate each generation from a separate process. The source
// files and fixed scene are the only inputs shared with that process.
#import "reload_memory.h"

static NSData *output(Renderer *r){
    NSMutableData *image=[draw(r) mutableCopy];
    [image appendData:table(r)];
    return image;
}

static NSData *restart(NSString *root){
    NSTask *child=[NSTask new];
    NSArray *args=NSProcessInfo.processInfo.arguments;
    child.executableURL=[NSURL fileURLWithPath:args[0]];
    child.arguments=@[args[1],root,@"reference"];
    NSPipe *pipe=[NSPipe pipe];
    child.standardOutput=pipe;
    require([child launchAndReturnError:NULL],"launch reference process");
    NSData *bytes=[pipe.fileHandleForReading readDataToEndOfFile];
    [child waitUntilExit];
    require(child.terminationStatus==0,"reference process exit");
    return bytes;
}

static void edits(Renderer *r,NSString *root,NSUInteger samples,FILE *log){
    NSString *file=[root stringByAppendingPathComponent:@"atmosphere.metal"];
    NSString *src=readText(file);
    id<MTLDevice> dev=r->_device;
    r->_shaderDirectory=root;
    // Alternate the same two revisions as a control for compiling a
    // different library every time. Still restart the reference each time.
    BOOL reuse=getenv("ASTRAL_EXPLORERS_REUSE_SHADERS")!=NULL;
    NSData *previous;
    @autoreleasepool {
        previous=output(r);
        require([previous isEqual:restart(root)],"initial reference");
    }
    memorySample(log,"initial",0,dev);
    fprintf(stderr,"%s, %lux MSAA, %s\n",dev.name.UTF8String,samples,
            NSProcessInfo.processInfo.operatingSystemVersionString.UTF8String);
    printf("change,live_first,live_ms,restart_ms,publish_ms,resident_bytes,metal_bytes\n");
    for(NSUInteger i=1;i<=100;i++){
        double elapsed[2],pause;
        __weak ShaderSet *last=r->_shaders;
        @autoreleasepool {
            NSUInteger edit=reuse?1+(i-1)%2:i;
            writeText(file,opticalEdit(src,edit));
            NSData *result[2];
            // Alternate which renderer first encounters the new source.
            for(int j=0;j<2;j++){
                int fresh=(i+j)&1;
                double start=CACurrentMediaTime();
                if(fresh){
                    result[1]=restart(root);
                }else{
                    [r reloadShaders:nil];finish(r);
                    require(r->_pending && r->_generation==i-1,"next edit ready");
                    double begin=CACurrentMediaTime();
                    [r publishShaders];
                    pause=1000.*(CACurrentMediaTime()-begin);
                    require(r->_generation==i,"accepted edit");
                    result[0]=output(r);
                }
                elapsed[fresh]=1000.*(CACurrentMediaTime()-start);
            }
            require([result[0] isEqual:result[1]],"same frame and optical table as fresh process");
            require(![previous isEqual:result[0]],"new generation has distinct bytes");
            previous=result[0];
        }
        require(!last,"previous generation retired");
        memorySample(log,"edit",i,dev);
        printf("%lu,%lu,%.6f,%.6f,%.6f,%llu,%lu\n",i,1-(i&1),elapsed[0],elapsed[1],pause,
               kl_resident_bytes(),dev.currentAllocatedSize);
        fflush(stdout);
    }
    writeText(file,src);
}

static void repeat(id<MTLDevice> dev,NSString *root,NSUInteger samples){
    FILE *log=openMemoryLog(NULL);
    __weak Renderer *owner;
    __weak ShaderSet *generation;
    memorySample(log,"device",0,dev);
    @autoreleasepool {
        Renderer *r=renderer(dev,readShaders(root),samples);
        edits(r,root,samples,log);
        owner=r;
        generation=r->_shaders;
    }
    if(!log)return;
    require(!owner && !generation,"edited renderer and last generation retired");
    memorySample(log,"released",100,dev);
    @autoreleasepool {
        Renderer *r=renderer(dev,readShaders(root),samples);
        @autoreleasepool {
            require([output(r) isEqual:restart(root)],"rebuilt renderer matches fresh process");
        }
        memorySample(log,"rebuilt",0,dev);
        owner=r;
        generation=r->_shaders;
    }
    require(!owner && !generation,"rebuilt renderer and generation retired");
    memorySample(log,"final",0,dev);
    finishMemoryLog(log,dev);
}
