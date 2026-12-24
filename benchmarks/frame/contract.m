// T08 Metal transport for src/metal_contract.rs. Standard input contains
// the Rust vertex and instance bytes. Standard output carries raw readbacks.
#import <Foundation/Foundation.h>
#import <Metal/Metal.h>

enum { Side=64, Pixels=Side*Side, Count=65537, Width=256, Stride=128, Row=64 };
static const unsigned char Guard=0xa5;

static void require(BOOL ok, const char *what) {
    if(!ok){fprintf(stderr,"Metal contract failed at %s\n",what);exit(1);}
}

static void finish(id<MTLCommandBuffer> cmd) {
    [cmd commit];
    [cmd waitUntilCompleted];
    if(cmd.error)NSLog(@"%@",cmd.error);
    require(cmd.status==MTLCommandBufferStatusCompleted,"GPU completion");
}

static id<MTLTexture> attachment(id<MTLDevice> dev,MTLPixelFormat format) {
    MTLTextureDescriptor *desc=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:format
        width:Side height:Side mipmapped:NO];
    desc.usage=MTLTextureUsageRenderTarget;
    desc.storageMode=MTLStorageModePrivate;
    id<MTLTexture> tex=[dev newTextureWithDescriptor:desc];
    require(tex!=nil,"attachment");
    return tex;
}

static void draw(id<MTLCommandQueue> q,id<MTLLibrary> lib,const void *vertices) {
    id<MTLDevice> dev=q.device;
    id<MTLTexture> color=attachment(dev,MTLPixelFormatRGBA8Unorm);
    id<MTLTexture> depth=attachment(dev,MTLPixelFormatDepth32Float);
    MTLRenderPipelineDescriptor *p=[MTLRenderPipelineDescriptor new];
    p.vertexFunction=[lib newFunctionWithName:@"shapeVertex"];
    p.fragmentFunction=[lib newFunctionWithName:@"shapeFragment"];
    p.colorAttachments[0].pixelFormat=color.pixelFormat;
    p.colorAttachments[0].blendingEnabled=NO;
    p.rasterSampleCount=1;
    p.depthAttachmentPixelFormat=depth.pixelFormat;
    NSError *error=nil;
    id<MTLRenderPipelineState> pipeline=[dev newRenderPipelineStateWithDescriptor:p error:&error];
    if(!pipeline)NSLog(@"%@",error);
    require(pipeline!=nil,"shape pipeline");
    MTLDepthStencilDescriptor *z=[MTLDepthStencilDescriptor new];
    z.depthCompareFunction=MTLCompareFunctionGreater;
    z.depthWriteEnabled=YES;
    id<MTLDepthStencilState> zstate=[dev newDepthStencilStateWithDescriptor:z];
    MTLRenderPassDescriptor *pass=[MTLRenderPassDescriptor renderPassDescriptor];
    pass.colorAttachments[0].texture=color;
    pass.colorAttachments[0].loadAction=MTLLoadActionClear;
    pass.colorAttachments[0].storeAction=MTLStoreActionStore;
    pass.colorAttachments[0].clearColor=MTLClearColorMake(7./255.,17./255.,27./255.,1.);
    pass.depthAttachment.texture=depth;
    pass.depthAttachment.clearDepth=0.;
    pass.depthAttachment.loadAction=MTLLoadActionClear;
    pass.depthAttachment.storeAction=MTLStoreActionStore;
    id<MTLCommandBuffer> cmd=[q commandBuffer];
    id<MTLRenderCommandEncoder> enc=[cmd renderCommandEncoderWithDescriptor:pass];
    require(enc && zstate,"render encoder");
    [enc setRenderPipelineState:pipeline];
    [enc setDepthStencilState:zstate];
    float size[]={Side,Side};
    [enc setVertexBytes:vertices length:6*12 atIndex:0];
    [enc setVertexBytes:size length:sizeof(size) atIndex:1];
    // shapeVertex emits zero clip depth. Use viewport depth to exercise
    // reversed Z, drawing the more distant triangle last.
    [enc setViewport:(MTLViewport){0,0,Side,Side,.75,1}];
    [enc drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
    [enc setViewport:(MTLViewport){0,0,Side,Side,.25,1}];
    [enc drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:3 vertexCount:3];
    [enc endEncoding];
    id<MTLBuffer> bytes=[dev newBufferWithLength:Pixels*8 options:MTLResourceStorageModeShared];
    id<MTLBlitCommandEncoder> read=[cmd blitCommandEncoder];
    require(read && bytes,"draw readback");
    for(int i=0;i<2;i++){
        [read copyFromTexture:i?depth:color sourceSlice:0 sourceLevel:0 sourceOrigin:MTLOriginMake(0,0,0)
            sourceSize:MTLSizeMake(Side,Side,1) toBuffer:bytes destinationOffset:i*Pixels*4
            destinationBytesPerRow:Side*4 destinationBytesPerImage:Pixels*4];
    }
    [read endEncoding];
    finish(cmd);
    require(fwrite(bytes.contents,1,bytes.length,stdout)==bytes.length,"draw output");
}

static void guards(id<MTLBuffer> buf,size_t offset,size_t bytes) {
    const unsigned char *p=buf.contents;
    for(size_t i=0;i<offset;i++)require(p[i]==Guard,"prefix guard");
    for(size_t i=offset+bytes;i<buf.length;i++)require(p[i]==Guard,"suffix guard");
}

static void compute(id<MTLCommandQueue> q,id<MTLLibrary> lib) {
    const uint32_t count=Count;
    const size_t base=256, dst=512;
    id<MTLBuffer> input=[q.device newBufferWithLength:base+(Count+Width)*Stride options:MTLResourceStorageModeShared];
    id<MTLBuffer> output=[q.device newBufferWithLength:dst+(Count+Width)*Row options:MTLResourceStorageModeShared];
    require(input && output,"compute allocation");
    memset(input.contents,Guard,input.length);
    unsigned char *data=(unsigned char*)input.contents+base;
    require(fread(data,Stride,Count,stdin)==Count && fgetc(stdin)==EOF,"input length");
    NSError *error=nil;
    id<MTLFunction> fn=[lib newFunctionWithName:@"contractRead"];
    id<MTLComputePipelineState> pipeline=[q.device newComputePipelineStateWithFunction:fn error:&error];
    if(!pipeline)NSLog(@"%@",error);
    require(pipeline && pipeline.maxTotalThreadsPerThreadgroup>=Width,"compute pipeline");
    for(int swap=0;swap<2;swap++){
        if(swap){
            // Exchange the unsigned color and part fields without changing
            // stride. Leave record zero untouched as a false positive.
            for(int i=1;i<Count;i++){
                uint32_t *v=(uint32_t*)(data+Stride*i);
                uint32_t color=v[6];v[6]=v[7];v[7]=color;
            }
        }
        memset(output.contents,Guard,output.length);
        id<MTLCommandBuffer> cmd=[q commandBuffer];
        id<MTLComputeCommandEncoder> enc=[cmd computeCommandEncoder];
        require(enc!=nil,"compute encoder");
        [enc setComputePipelineState:pipeline];
        [enc setBuffer:input offset:base atIndex:0];
        [enc setBuffer:output offset:dst atIndex:1];
        [enc setBytes:&count length:sizeof(count) atIndex:2];
        [enc dispatchThreadgroups:MTLSizeMake((Count+Width-1)/Width,1,1)
             threadsPerThreadgroup:MTLSizeMake(Width,1,1)];
        [enc endEncoding];
        finish(cmd);
        guards(input,base,Count*Stride);
        guards(output,dst,Count*Row);
        require(fwrite((unsigned char*)output.contents+dst,Row,Count,stdout)==Count,"compute output");
    }
}

int main(int argc,const char **argv) {
    @autoreleasepool {
        require(argc==2,"shader argument");
        NSError *err=nil;
        NSString *src=[NSString stringWithContentsOfFile:[NSString stringWithUTF8String:argv[1]]
            encoding:NSUTF8StringEncoding error:&err];
        require(src!=nil,"shader input");
        id<MTLDevice> dev=MTLCreateSystemDefaultDevice();
        require(dev!=nil,"Metal device");
        id<MTLLibrary> lib=[dev newLibraryWithSource:src options:nil error:&err];
        if(!lib)NSLog(@"%@",err);
        id<MTLCommandQueue> q=[dev newCommandQueue];
        require(q && lib,"shader compilation");
        unsigned char vertices[6*12];
        require(fread(vertices,1,sizeof(vertices),stdin)==sizeof(vertices),"shape inputs");
        // The parent writes all input before reading the first result.
        compute(q,lib);
        draw(q,lib,vertices);
        fprintf(stderr,"%s: %d records, two dispatches, guards intact\n",dev.name.UTF8String,Count);
        return 0;
    }
}
