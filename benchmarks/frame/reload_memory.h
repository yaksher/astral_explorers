// Opt-in measurements for the T09 helper only. Sample the current
// process, outside the intervals used for compile and publication.
#import <malloc/malloc.h>

static FILE *openMemoryLog(FILE *fallback){
    const char *path=getenv("ASTRAL_EXPLORERS_RELOAD_MEMORY");
    FILE *log=path?fopen(path,"wx"):fallback;
    if(!path && !log)return NULL;
    require(log!=NULL,"new memory CSV");
    fprintf(log,"phase,change,resident,footprint,internal,external,reusable,compressed,"
                "graphics,malloc_used,malloc_allocated,metal\n");
    return log;
}

static void memorySample(FILE *log,const char *phase,NSUInteger edit,id<MTLDevice> dev){
    if(!log)return;
    task_vm_info_data_t vm={0};
    mach_msg_type_number_t count=TASK_VM_INFO_COUNT;
    kern_return_t status=task_info(mach_task_self(),TASK_VM_INFO,(task_info_t)&vm,&count);
    require(status==KERN_SUCCESS && count>=TASK_VM_INFO_REV3_COUNT,"task memory counters");
    malloc_statistics_t heap={0};
    malloc_zone_statistics(NULL,&heap);
    int bytes=fprintf(log,"%s,%lu,%llu,%llu,%llu,%llu,%llu,%llu,%lld,%zu,%zu,%lu\n",
                      phase,edit,vm.resident_size,vm.phys_footprint,vm.internal,vm.external,
                      vm.reusable,vm.compressed,vm.ledger_tag_graphics_footprint,
                      heap.size_in_use,heap.size_allocated,dev.currentAllocatedSize);
    require(bytes>0 && fflush(log)==0,"write memory sample");
}

static void finishMemoryLog(FILE *log,id<MTLDevice> dev){
    // Give queued driver and allocator housekeeping a fixed idle interval.
    @autoreleasepool {
        [NSRunLoop.currentRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:5.]];
    }
    memorySample(log,"idle",0,dev);
    if(log!=stdout)require(!fclose(log),"close memory log");
}

static NSString *opticalEdit(NSString *src,NSUInteger edit){
    NSString *factor=[NSString stringWithFormat:@"float4(mass*step*%.3ff)",1.+edit*.05];
    return change(src,@"float4(mass*step)",factor);
}

// Isolate source compilation in a fresh process. No draw, pipeline,
// command queue, texture, renderer or reference subprocess is involved.
static void libraries(id<MTLDevice> dev,NSString *root){
    FILE *log=openMemoryLog(stdout);
    NSString *src=readShaders(root);
    memorySample(log,"device",0,dev);
    for(int pass=0;pass<2;pass++){
        for(NSUInteger i=1;i<=100;i++){
            __weak id<MTLLibrary> last;
            @autoreleasepool {
                NSError *error=nil;
                id<MTLLibrary> library=[dev newLibraryWithSource:opticalEdit(src,i)
                                                         options:nil error:&error];
                if(!library)NSLog(@"Library failed: %@",error);
                require(library!=nil,"compile source");
                last=library;
            }
            require(!last,"release library");
            memorySample(log,pass?"revisit":"library",i,dev);
        }
    }
    finishMemoryLog(log,dev);
}
