// Compiled only for local development. No filesystem polling, and no
// submitted packet, Rust callback or active command queue on the compiler
// thread. The current set remains usable throughout a failed edit.
static NSString *readShaders(NSString *directory){
    NSMutableArray *sources=[NSMutableArray array];
    for(NSString *file in @[@"atmosphere",@"clouds",@"sky",@"scenery",@"navball",@"pipeline",@"terrain",@"trees",@"effects"]){
        NSString *path=[directory stringByAppendingPathComponent:[file stringByAppendingPathExtension:@"metal"]];
        NSError *error=nil;
        NSString *part=[NSString stringWithContentsOfFile:path encoding:NSUTF8StringEncoding error:&error];
        if(!part.length){
            NSLog(@"Cannot read %@: %@",path,error);
            return nil;
        }
        [sources addObject:part];
    }
    return [sources componentsJoinedByString:@"\n"];
}

// Check the actual shape transform and packed color, with the production
// attachment formats, blending and sample count. Also project one known
// triangle in metres and check its depth, independent of lighting edits.
static BOOL probeDraw(ShaderSet *set,id<MTLDevice> device,id<MTLCommandQueue> queue,NSUInteger samples){
    MTLTextureDescriptor *d=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatBGRA8Unorm
                                                                        width:32 height:32 mipmapped:NO];
    d.usage=MTLTextureUsageRenderTarget;
    d.storageMode=MTLStorageModeShared;
    id<MTLTexture> out=[device newTextureWithDescriptor:d];
    d.pixelFormat=MTLPixelFormatDepth32Float;
    id<MTLTexture> depth=[device newTextureWithDescriptor:d];
    d.pixelFormat=MTLPixelFormatBGRA8Unorm;
    if(!out || !depth)return NO;
    MTLRenderPassDescriptor *pass=[MTLRenderPassDescriptor renderPassDescriptor];
    MTLRenderPassColorAttachmentDescriptor *color=pass.colorAttachments[0];
    color.loadAction=MTLLoadActionClear;
    color.clearColor=MTLClearColorMake(0,0,0,1);
    d.storageMode=MTLStorageModePrivate;
    if(samples>1){
        d.textureType=MTLTextureType2DMultisample;
        d.sampleCount=samples;
        color.texture=[device newTextureWithDescriptor:d];
        color.resolveTexture=out;
        color.storeAction=MTLStoreActionMultisampleResolve;
    }else{
        color.texture=out;
        color.storeAction=MTLStoreActionStore;
    }
    d.pixelFormat=MTLPixelFormatDepth32Float;
    pass.depthAttachment.texture=samples>1?[device newTextureWithDescriptor:d]:depth;
    if(samples>1){
        pass.depthAttachment.resolveTexture=depth;
        pass.depthAttachment.depthResolveFilter=MTLMultisampleDepthResolveFilterSample0;
    }
    pass.depthAttachment.loadAction=MTLLoadActionClear;
    pass.depthAttachment.clearDepth=0;
    pass.depthAttachment.storeAction=color.storeAction;
    MTLDepthStencilDescriptor *desc=[MTLDepthStencilDescriptor new];
    desc.depthCompareFunction=MTLCompareFunctionGreater;
    desc.depthWriteEnabled=YES;
    id<MTLDepthStencilState> state=[device newDepthStencilStateWithDescriptor:desc];
    if(!state || !color.texture || !pass.depthAttachment.texture)return NO;
    id<MTLCommandBuffer> command=[queue commandBuffer];
    id<MTLRenderCommandEncoder> enc=[command renderCommandEncoderWithDescriptor:pass];
    if(!enc)return NO;
    const struct {float x,y;uint32_t color;} triangle[]={
        {2,2,0x113377ff},{29,2,0x113377ff},{2,20,0x113377ff}
    };
    const float size[]={32,32};
    [enc setRenderPipelineState:set->_pipelines[1]];
    [enc setVertexBytes:triangle length:sizeof(triangle) atIndex:0];
    [enc setVertexBytes:size length:sizeof(size) atIndex:1];
    [enc drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
    // One metre ahead of a model origin one metre from the camera.
    // 16 px focal length projects these points to (18,18),(30,18),(18,30).
    float s[92]={[0]=32,[1]=32,[2]=1,[25]=1,[26]=1,[30]=1,[32]=16,[33]=16,[34]=16,
                 [40]=1,[58]=1,[59]=1,[63]=1,[67]=1};
    const HullVertex hull[]={
        {{.25,-.25,1},{0,0,-1},0x227799ff,0,0,0},{{1.75,-.25,1},{0,0,-1},0x227799ff,0,0,0},
        {{.25,-1.75,1},{0,0,-1},0x227799ff,0,0,0}
    };
    const float straight[8]={0};
    [enc setRenderPipelineState:set->_pipelines[3]];
    [enc setFragmentTexture:texturePages(device,queue,NULL,0,1) atIndex:5];
    [enc setFragmentTexture:set->_air atIndex:6];
    [enc setDepthStencilState:state];
    [enc setVertexBytes:hull length:sizeof(hull) atIndex:0];
    [enc setVertexBytes:s length:sizeof(s) atIndex:2];
    [enc setVertexBytes:straight length:sizeof(straight) atIndex:3];
    [enc setFragmentBytes:s length:sizeof(s) atIndex:0];
    const float lights[100]={0};
    [enc setFragmentBytes:lights length:sizeof(lights) atIndex:1];
    [enc drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
    [enc endEncoding];[command commit];[command waitUntilCompleted];
    if(command.status!=MTLCommandBufferStatusCompleted)return NO;
    uint8_t bgra[32][32][4];
    [out getBytes:bgra bytesPerRow:sizeof(bgra[0]) fromRegion:MTLRegionMake2D(0,0,32,32) mipmapLevel:0];
    float z[32][32];
    [depth getBytes:z bytesPerRow:sizeof(z[0]) fromRegion:MTLRegionMake2D(0,0,32,32) mipmapLevel:0];
    return fabsf(z[20][20]-.05f)<1.e-6f && z[26][26]==0.f &&
           !memcmp(bgra[5][15],(uint8_t[]){119,51,17,255},4) &&
           !memcmp(bgra[26][15],(uint8_t[]){0,0,0,255},4);
}

static ShaderSet *candidateSet(NSString *directory,NSDictionary *layout,id<MTLDevice> device,
                               NSUInteger samples){
    NSString *source=readShaders(directory);
    if(!source)return nil;
    ShaderSet *candidate=[ShaderSet new];
    candidate->_expected=layout;
    id<MTLCommandQueue> queue=[device newCommandQueue];
    if(!queue || ![candidate build:source device:device queue:queue samples:samples])return nil;
    if(!probeDraw(candidate,device,queue,samples)){
        NSLog(@"Replacement shader failed the HUD or vehicle readback");
        return nil;
    }
    if(![source isEqualToString:readShaders(directory)]){
        NSLog(@"Shader files changed while compiling");
        return nil;
    }
    return candidate;
}

@implementation Renderer (ShaderReload)
// One build at most. Coalesce edits received during that build into one
// new request. Publication and the generation check both run on AppKit.
-(void)buildRequestedShaders {
    NSUInteger request=_request;
    _building=YES;
    NSString *root=_shaderDirectory;
    NSDictionary *layout=_shaders->_layout;
    id<MTLDevice> device=_device;
    NSUInteger samples=_samples;
    __weak Renderer *owner=self;
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED,0),^{
        @autoreleasepool {
            ShaderSet *result=candidateSet(root,layout,device,samples);
            dispatch_async(dispatch_get_main_queue(),^{
                Renderer *r=owner;
                if(!r || !r->_shaderDirectory)return;
                r->_building=NO;
                if(request!=r->_request){
                    [r buildRequestedShaders];
                    return;
                }
                r->_pending=result;
                if(!result){
                    r->_continuousView.window.subtitle=@"Shader reload failed · previous graphics retained";
                    NSLog(@"Shader request %lu rejected. Keeping generation %lu.",request,r->_generation);
                }else [r->_continuousView requestFrame];
            });
        }
    });
}
-(void)reloadShaders:(id)sender {
    if(!_shaderDirectory)return;
    _request++;
    _pending=nil;
    _continuousView.window.subtitle=@"Compiling shaders…";
    if(!_building)[self buildRequestedShaders];
}
-(void)publishShaders {
    if(!_pending)return;
    _shaders=_pending;
    _pending=nil;
    _generation=_request;
    // An edit may introduce new sky dependencies. Always run that pass
    // for an edited library, even when the original library could reuse it.
    _skyWriter=nil;
    _hasSky=NO;
    _forceSky=YES;
    _continuousView.window.subtitle=[NSString stringWithFormat:@"Shader generation %lu",_generation];
}
@end
