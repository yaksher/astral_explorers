// T08 and T09. Exercise the development path against copies of the actual
// shader files. A new renderer always starts from the exact same frame.
#define ASTRAL_EXPLORERS_DEV_SHADERS 1
#import "../../native/host.m"

static void require(BOOL ok,const char *where){
    if(!ok){fprintf(stderr,"Metal reload failed at %s\n",where);exit(1);}
}
#import "targets.h"

enum { Width=192, Height=96 };

static bool fixedScene(void *ctx,const Input *input,Packet *out,const float *adv){
    float *s=out->scene;
    s[0]=Width;s[1]=Height;s[2]=1;s[8]=s[12]=s[13]=12000;s[9]=600000;
    s[25]=s[26]=s[30]=s[40]=s[43]=s[47]=s[51]=s[53]=s[55]=1;
    s[32]=Width/2;s[33]=Height/2;s[34]=128;s[35]=12000000;
    return true;
}

static Renderer *renderer(id<MTLDevice> dev,NSString *source,NSUInteger samples){
    Renderer *r=[Renderer new];
    require(source && [r setup:dev shader:source cb:fixedScene host:NULL samples:samples],"renderer setup");
    r->input.w=Width;r->input.h=Height;
    return r;
}

static NSData *pixels(MTLRenderPassDescriptor *pass){
    id<MTLTexture> t=pass.colorAttachments[0].resolveTexture?:pass.colorAttachments[0].texture;
    NSMutableData *bytes=[NSMutableData dataWithLength:Width*Height*4];
    [t getBytes:bytes.mutableBytes bytesPerRow:Width*4 fromRegion:MTLRegionMake2D(0,0,Width,Height) mipmapLevel:0];
    return bytes;
}

static NSData *draw(Renderer *r){
    MTLRenderPassDescriptor *pass=passFor(r,Width,Height);
    require([r render:pass drawable:nil queued:NULL],"draw");
    return pixels(pass);
}

// Check all 32,768 samples of the optical depth table, even the texels
// outside the view. This texture normally never leaves private storage.
static NSData *table(Renderer *r){
    id<MTLTexture> air=r->_shaders->_air;
    require(air.width==256 && air.height==128 && air.pixelFormat==MTLPixelFormatR16Float,"air format");
    id<MTLBuffer> copy=[r->_device newBufferWithLength:65536 options:MTLResourceStorageModeShared];
    id<MTLCommandBuffer> cmd=[r->_queue commandBuffer];
    id<MTLBlitCommandEncoder> blit=[cmd blitCommandEncoder];
    require(copy && blit,"air readback setup");
    [blit copyFromTexture:air sourceSlice:0 sourceLevel:0 sourceOrigin:MTLOriginMake(0,0,0)
               sourceSize:MTLSizeMake(256,128,1) toBuffer:copy destinationOffset:0
      destinationBytesPerRow:512 destinationBytesPerImage:65536];
    [blit endEncoding];[cmd commit];[cmd waitUntilCompleted];
    require(cmd.status==MTLCommandBufferStatusCompleted,"air readback");
    return [NSData dataWithBytes:copy.contents length:copy.length];
}

static void finish(Renderer *r){
    while(r->_building) @autoreleasepool {
        [NSRunLoop.mainRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:.001]];
    }
}

static NSString *readText(NSString *file){
    NSString *s=[NSString stringWithContentsOfFile:file encoding:NSUTF8StringEncoding error:NULL];
    require(s.length>0,"read shader");
    return s;
}

static void writeText(NSString *file,NSString *s){
    require([s writeToFile:file atomically:YES encoding:NSUTF8StringEncoding error:NULL],"save shader");
}

static NSString *change(NSString *text,NSString *from,NSString *to){
    NSString *s=[text stringByReplacingOccurrencesOfString:from withString:to];
    require(![s isEqual:text],"edit exists in source");
    return s;
}

// Keep every upload slot busy. Publish at the boundary before the next
// frame, then release the GPU. No queue timing assumptions or sleeps.
static void queued(Renderer *r,NSData *before){
    id<MTLSharedEvent> event=[r->_device newSharedEvent];
    id<MTLCommandBuffer> gate=[r->_queue commandBuffer];
    require(event && gate && r->_building && !r->_pending,"queued replacement");
    [gate encodeWaitForEvent:event value:1];[gate commit];
    MTLRenderPassDescriptor *passes[3];
    id<MTLCommandBuffer> frames[3];
    // The compiler may finish at any time. Its completion cannot change
    // the render state until we service the main queue below.
    for(int i=0;i<3;i++){
        passes[i]=passFor(r,Width,Height);
        id<MTLCommandBuffer> cmd=nil;
        require([r render:passes[i] drawable:nil queued:&cmd],"submit old frame");
        frames[i]=cmd;
    }
    for(int i=0;i<3;i++)
        require(dispatch_semaphore_wait(r->_slots[i],DISPATCH_TIME_NOW)!=0,"three outstanding frames");
    finish(r);
    require(r->_pending && !r->_generation,"wait for the frame boundary");
    ShaderSet *next=r->_pending;
    __weak ShaderSet *old=r->_shaders;
    [r publishShaders];
    require(old && r->_shaders==next && !r->_pending && r->_forceSky && !r->_hasSky,"old generation alive");
    event.signaledValue=1;
    for(int i=0;i<3;i++){
        [frames[i] waitUntilCompleted];
        require(frames[i].status==MTLCommandBufferStatusCompleted && [before isEqual:pixels(passes[i])],
                "old frame integrity");
    }
}

static void reject(Renderer *r,NSString *file,NSString *edit,NSData *before){
    ShaderSet *current=r->_shaders;
    NSUInteger serial=r->_generation;
    NSString *saved=readText(file);
    writeText(file,edit);
    [r reloadShaders:nil];finish(r);
    require(!r->_pending && r->_shaders==current && r->_generation==serial,"fault rejected");
    require([before isEqual:draw(r)],"unchanged image after rejected edit");
    writeText(file,saved);
}

static void faults(id<MTLDevice> dev,NSString *root,NSUInteger samples){
    NSString *path=[root stringByAppendingPathComponent:@"pipeline.metal"];
    NSString *airPath=[root stringByAppendingPathComponent:@"atmosphere.metal"];
    NSString *src=readText(path),*air=readText(airPath);
    Renderer *r=renderer(dev,readShaders(root),samples);
    [r reloadShaders:nil];
    require(!r->_building && !r->_request,"disabled without a directory");
    r->_shaderDirectory=root;
    NSData *original=draw(r),*firstTable=table(r);
    reject(r,path,[src stringByAppendingString:@"\n#error deliberate compile error"],original);
    reject(r,path,change(src,@"vehicleVertex(",@"missingVertex("),original);
    reject(r,path,change(src,@"uint color, part;",@"uint part, color;"),original);
    reject(r,path,change(src,@"uint color, part;",@"uint color, part, padding;"),original);
    reject(r,path,change(src,@"members [[buffer(3)]]",@"members [[buffer(6)]]"),original);
    reject(r,airPath,change(air,@"table [[texture(0)]]",@"table [[texture(7)]]"),original);
    reject(r,path,change(src,@"float3 p=v.pos,",@"float3 p=1000.f*float3(v.pos),"),original);
    reject(r,path,change(src,@"{return in.color;}",@"{return in.color.bgra;}"),original);

    // A second and third edit arrive before the first build returns to
    // the main thread. Only the newest request may become visible.
    [r reloadShaders:nil];
    NSString *edit=change(src,@"return float4(scenery(",@"return float4(.5f*scenery(");
    writeText(path,edit);
    [r reloadShaders:nil];[r reloadShaders:nil];
    require(r->_building && [original isEqual:draw(r)],"draw during compilation");
    __weak ShaderSet *old=r->_shaders;
    @autoreleasepool {queued(r,original);}
    require(!old && r->_generation==r->_request,"retire only after the last submission");
    NSData *edited=draw(r);
    require(![original isEqual:edited] && [firstTable isEqual:table(r)],"pipeline changed alone");
    @autoreleasepool {
        Renderer *fresh=renderer(dev,readShaders(root),samples);
        require([edited isEqual:draw(fresh)],"clean renderer after shader edit");
    }
    writeText(airPath,change(air,@"float4(mass*step)",@"float4(mass*step*4.f)"));
    [r reloadShaders:nil];finish(r);
    require(r->_pending && r->_generation!=r->_request,"texture pending");
    NSData *rebaked=draw(r),*nextTable=table(r);
    require(!r->_pending && r->_generation==r->_request,"published on next draw");
    require(![rebaked isEqual:edited] && ![firstTable isEqual:nextTable],"visible texture change");
    @autoreleasepool {
        Renderer *fresh=renderer(dev,readShaders(root),samples);
        require([rebaked isEqual:draw(fresh)] && [nextTable isEqual:table(fresh)],"clean renderer after bake");
    }
    // A newer failure must also invalidate an unpublished, valid edit.
    writeText(path,src);
    [r reloadShaders:nil];finish(r);
    require(r->_pending!=nil,"pending before invalid edit");
    reject(r,path,change(src,@"vehicleVertex(",@"missingVertex("),rebaked);
    require([nextTable isEqual:table(r)],"last good texture retained");
    writeText(airPath,air);
    [r reloadShaders:nil];finish(r);
    require([original isEqual:draw(r)] && [firstTable isEqual:table(r)],"restored initial sources");
    fprintf(stderr,"%lux MSAA: 9 rejected edits, coalescing, 3 queued draws, texture and shader replacement passed\n",samples);
}

#import "reload_trials.h"

int main(int argc,char **argv){
    @autoreleasepool {
        require(argc==4,"shader, directory and mode");
        NSString *root=@(argv[2]);
        id<MTLDevice> dev=MTLCreateSystemDefaultDevice();
        require(dev!=nil,"device");
        NSUInteger samples=[dev supportsTextureSampleCount:4]?4:1;
        alarm(90);
        if(!strcmp(argv[3],"reference")){
            NSData *bytes=output(renderer(dev,readShaders(root),samples));
            require(fwrite(bytes.bytes,1,bytes.length,stdout)==bytes.length,"reference bytes");
            return 0;
        }
        require([[readShaders(root) stringByAppendingString:@"\n"] isEqual:readText(@(argv[1]))],"embedded source");
        if(!strcmp(argv[3],"repeat")){
            alarm(600);
            repeat(dev,root,samples);
        }else if(!strcmp(argv[3],"libraries")){
            alarm(600);
            libraries(dev,root);
        }else{
            require(!strcmp(argv[3],"faults"),"mode");
            @autoreleasepool {faults(dev,root,1);}
            if(samples==4) @autoreleasepool {faults(dev,root,4);}
        }
    }
    return 0;
}
