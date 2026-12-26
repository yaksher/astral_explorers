#ifdef ASTRAL_EXPLORERS_DEV_SHADERS
#import "bindings.h"
#endif

static void dispatchGrid(id<MTLComputeCommandEncoder> enc,MTLSize grid,MTLSize group){
#if TARGET_OS_SIMULATOR
    // All startup bakes exactly fill their groups. The variable-size sky
    // kernel skips the excess lanes on Simulator's uniform dispatch path.
    MTLSize groups=MTLSizeMake((grid.width+group.width-1)/group.width,
        (grid.height+group.height-1)/group.height,(grid.depth+group.depth-1)/group.depth);
    [enc dispatchThreadgroups:groups threadsPerThreadgroup:group];
#else
    [enc dispatchThreads:grid threadsPerThreadgroup:group];
#endif
}

static id<MTLTexture> bakeFaces(id<MTLTexture> cube){
#if TARGET_OS_SIMULATOR
    // Simulator Metal cannot write directly to a cube. Write through
    // the six faces of level zero, then generate mips on the cube.
    return [cube newTextureViewWithPixelFormat:cube.pixelFormat textureType:MTLTextureType2DArray
                                       levels:NSMakeRange(0,1) slices:NSMakeRange(0,6)];
#else
    return cube;
#endif
}

enum { GroundPipeline=5, BasePipelines=12 };
static inline NSUInteger groundPipeline(enum TerrainFamily family){
    return family==TerrainMixed?GroundPipeline:BasePipelines+family-1;
}

// One generation of the Metal pipelines and all the textures produced
// from their code. The upload ring, model, font and draw targets have
// independent lifetimes and stay with the renderer.
@interface ShaderSet : NSObject {
@public
    id<MTLRenderPipelineState> _pipelines[BasePipelines+TerrainFamilyCount-1];
    id<MTLComputePipelineState> _sky;
#ifdef ASTRAL_EXPLORERS_DEV_SHADERS
    NSMutableDictionary *_layout;
    NSDictionary *_expected;
#endif
    id<MTLTexture> _trees, _ground, _air, _noise, _weather, _cirrus;
}
-(BOOL)build:(NSString*)code device:(id<MTLDevice>)device queue:(id<MTLCommandQueue>)queue
    samples:(NSUInteger)samples;
@end

@implementation ShaderSet
#ifdef ASTRAL_EXPLORERS_DEV_SHADERS
-(BOOL)bindings:(NSArray<id<MTLBinding>>*)bindings forFunction:(NSString*)name {
    NSDictionary *layout=bindingLayout(bindings);
    if(!layout || (_expected && ![layout isEqual:_expected[name]])){
        NSLog(@"Incompatible bindings in %@",name);
        return NO;
    }
    _layout[name]=layout;
    return YES;
}
#endif

-(id<MTLComputePipelineState>)kernel:(NSString*)name device:(id<MTLDevice>)device library:(id<MTLLibrary>)library {
    id<MTLFunction> fn=[library newFunctionWithName:name];
    if(!fn || fn.functionType!=MTLFunctionTypeKernel){
        NSLog(@"Missing kernel %@",name);
        return nil;
    }
    NSError *err=nil;
#ifdef ASTRAL_EXPLORERS_DEV_SHADERS
    MTLComputePipelineReflection *reflection=nil;
    id<MTLComputePipelineState> state=[device newComputePipelineStateWithFunction:fn options:Reflection
                                                      reflection:&reflection error:&err];
    if(state && ![self bindings:reflection.bindings forFunction:name])return nil;
#else
    id<MTLComputePipelineState> state=[device newComputePipelineStateWithFunction:fn error:&err];
#endif
    if(!state || state.maxTotalThreadsPerThreadgroup<64){
        NSLog(@"Metal kernel %@ failed: %@",name,err);
        return nil;
    }
    return state;
}

-(BOOL)build:(NSString*)code device:(id<MTLDevice>)device queue:(id<MTLCommandQueue>)queue
    samples:(NSUInteger)samples {
    NSError *err=nil;
#ifdef ASTRAL_EXPLORERS_DEV_SHADERS
    _layout=[NSMutableDictionary dictionary];
#endif
    MTLCompileOptions *options=nil;
#if TARGET_OS_SIMULATOR
    options=[MTLCompileOptions new];
    options.preprocessorMacros=@{@"ASTRAL_IOS_SIMULATOR":@1};
#endif
    id<MTLLibrary> library=[device newLibraryWithSource:code options:options error:&err];
    if(!library){NSLog(@"Metal shader error: %@",err);return NO;}
    id<MTLComputePipelineState> bake=[self kernel:@"bakeAir" device:device library:library];
    id<MTLComputePipelineState> clouds=[self kernel:@"bakeClouds" device:device library:library];
    id<MTLComputePipelineState> ground=[self kernel:@"bakeGround" device:device library:library];
    id<MTLComputePipelineState> weather=[self kernel:@"bakeWeather" device:device library:library];
    id<MTLComputePipelineState> cirrus=[self kernel:@"bakeCirrus" device:device library:library];
    _sky=[self kernel:@"skyView" device:device library:library];
    _air=skyTexture(device,MTLPixelFormatR16Float,256,128);
    MTLTextureDescriptor *volume=[MTLTextureDescriptor new];
    volume.textureType=MTLTextureType3D;
    volume.pixelFormat=MTLPixelFormatRG8Unorm;
    volume.width=volume.height=volume.depth=96;
    volume.mipmapLevelCount=7;
    volume.storageMode=MTLStorageModePrivate;
    volume.usage=MTLTextureUsageShaderRead|MTLTextureUsageShaderWrite;
    _noise=[device newTextureWithDescriptor:volume];
    _ground=[device newTextureWithDescriptor:volume];
    MTLTextureDescriptor *globe=[MTLTextureDescriptor textureCubeDescriptorWithPixelFormat:MTLPixelFormatRGBA8Unorm size:512 mipmapped:YES];
    globe.storageMode=MTLStorageModePrivate;
    globe.usage=MTLTextureUsageShaderRead|MTLTextureUsageShaderWrite;
    _weather=[device newTextureWithDescriptor:globe];
    globe=[MTLTextureDescriptor textureCubeDescriptorWithPixelFormat:MTLPixelFormatRG8Unorm size:512 mipmapped:YES];
    globe.storageMode=MTLStorageModePrivate;
    globe.usage=MTLTextureUsageShaderRead|MTLTextureUsageShaderWrite;
    _cirrus=[device newTextureWithDescriptor:globe];
    if(!bake||!clouds||!weather||!cirrus||!_sky||!_air||!_noise||!_weather||!_cirrus)return NO;
    // Four tree silhouettes, each rendered from eight azimuths.
    id<MTLComputePipelineState> trees=[self kernel:@"bakeTrees" device:device library:library];
    MTLTextureDescriptor *sheet=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatRGBA8Unorm
                                              width:512 height:384 mipmapped:YES];
    sheet.mipmapLevelCount=4;
    sheet.storageMode=MTLStorageModePrivate;
    sheet.usage=MTLTextureUsageShaderRead|MTLTextureUsageShaderWrite;
    _trees=[device newTextureWithDescriptor:sheet];
    id<MTLTexture> weatherFaces=bakeFaces(_weather),cirrusFaces=bakeFaces(_cirrus);
    if(!trees||!_trees||!ground||!_ground||!weatherFaces||!cirrusFaces)return NO;
    // At startup the draw queue also runs the bake. Replacements use a
    // private queue that finishes the bake before returning the set.
    id<MTLCommandBuffer> init=[queue commandBuffer];
    id<MTLComputeCommandEncoder> enc=[init computeCommandEncoder];
    if(!enc)return NO;
    [enc setComputePipelineState:trees];
    [enc setTexture:_trees atIndex:0];
    dispatchGrid(enc,MTLSizeMake(_trees.width,_trees.height,1),MTLSizeMake(8,8,1));
    [enc setComputePipelineState:bake];
    [enc setTexture:_air atIndex:0];
    dispatchGrid(enc,MTLSizeMake(_air.width,_air.height,1),MTLSizeMake(8,8,1));
    [enc setComputePipelineState:clouds];
    [enc setTexture:_noise atIndex:0];
    dispatchGrid(enc,MTLSizeMake(_noise.width,_noise.height,_noise.depth),MTLSizeMake(4,4,4));
    [enc setComputePipelineState:ground];
    [enc setTexture:_ground atIndex:0];
    dispatchGrid(enc,MTLSizeMake(_ground.width,_ground.height,_ground.depth),MTLSizeMake(4,4,4));
    [enc setComputePipelineState:weather];
    [enc setTexture:weatherFaces atIndex:0];
    dispatchGrid(enc,MTLSizeMake(_weather.width,_weather.height,6),MTLSizeMake(8,8,1));
    [enc setComputePipelineState:cirrus];
    [enc setTexture:cirrusFaces atIndex:0];
    dispatchGrid(enc,MTLSizeMake(_cirrus.width,_cirrus.height,6),MTLSizeMake(8,8,1));
    [enc endEncoding];
    id<MTLBlitCommandEncoder> mips=[init blitCommandEncoder];
    if(!mips)return NO;
    [mips generateMipmapsForTexture:_trees];
    [mips generateMipmapsForTexture:_noise];
    [mips generateMipmapsForTexture:_ground];
    [mips generateMipmapsForTexture:_weather];
    [mips generateMipmapsForTexture:_cirrus];
    [mips endEncoding];
    [init commit];
#if TARGET_OS_IOS
    // Mobile scene setup can be interrupted after launch. Complete the
    // initial resource bake before returning; no unscheduled startup work.
    [init waitUntilCompleted];
    if(init.status!=MTLCommandBufferStatusCompleted)return NO;
#endif
    NSArray *prefix=@[@"bg",@"shape",@"font",@"vehicle",@"nav",@"terrain",@"tree",@"billboard",@"course",@"effect",@"thumbnail",@"shadow"];
    if(prefix.count!=BasePipelines)return NO;
    for(NSUInteger j=0;j<BasePipelines+TerrainFamilyCount-1;j++){
        MTLRenderPipelineDescriptor *pd=[MTLRenderPipelineDescriptor new];
        BOOL terrain=j==GroundPipeline || j>=BasePipelines;
        NSString *name=terrain?@"terrain":prefix[j];
        NSString *vertex=(j==8 || j==11)?@"vehicle":name;
        pd.vertexFunction=[library newFunctionWithName:[vertex stringByAppendingString:@"Vertex"]];
        NSString *fragment=[name stringByAppendingString:@"Fragment"];
        if(terrain){
            int family=j==GroundPipeline?TerrainMixed:(int)j-BasePipelines+1;
            MTLFunctionConstantValues *values=[MTLFunctionConstantValues new];
            [values setConstantValue:&family type:MTLDataTypeInt atIndex:0];
            pd.fragmentFunction=[library newFunctionWithName:fragment constantValues:values error:&err];
            // Each specialization can optimize out a different binding.
            fragment=[fragment stringByAppendingFormat:@"-%d",family];
        }else pd.fragmentFunction=[library newFunctionWithName:fragment];
        if(pd.vertexFunction.functionType!=MTLFunctionTypeVertex ||
           pd.fragmentFunction.functionType!=MTLFunctionTypeFragment){
            NSLog(@"Missing Metal pipeline function for %@: %@",fragment,err);
            return NO;
        }
        pd.rasterSampleCount=j==11?1:samples;
        pd.depthAttachmentPixelFormat=j==11?MTLPixelFormatInvalid:MTLPixelFormatDepth32Float;
        MTLRenderPipelineColorAttachmentDescriptor *color=pd.colorAttachments[0];
        color.pixelFormat=j==11?MTLPixelFormatRG16Float:MTLPixelFormatBGRA8Unorm;
        color.blendingEnabled=(j>0 && j<5) || (j==7 && samples==1) || j==9 || j==10;
        // Tree opacity controls sample coverage. Covered samples belong
        // to the opaque scene, including when resolving to a PNG.
        pd.alphaToCoverageEnabled=j==7 && samples>1;
        pd.alphaToOneEnabled=pd.alphaToCoverageEnabled;
        // Premultiplied smoke and metal can share a draw with additive light.
        color.sourceRGBBlendFactor=(j==9 || j==10)?MTLBlendFactorOne:MTLBlendFactorSourceAlpha;
        color.destinationRGBBlendFactor=MTLBlendFactorOneMinusSourceAlpha;
        color.sourceAlphaBlendFactor=MTLBlendFactorOne;
        color.destinationAlphaBlendFactor=MTLBlendFactorOneMinusSourceAlpha;
        if(j==11){
            color.blendingEnabled=YES;
            color.rgbBlendOperation=MTLBlendOperationMax;
            color.alphaBlendOperation=MTLBlendOperationMax;
            color.sourceRGBBlendFactor=color.destinationRGBBlendFactor=MTLBlendFactorOne;
            color.sourceAlphaBlendFactor=color.destinationAlphaBlendFactor=MTLBlendFactorOne;
        }
#ifdef ASTRAL_EXPLORERS_DEV_SHADERS
        MTLRenderPipelineReflection *reflection=nil;
        _pipelines[j]=[device newRenderPipelineStateWithDescriptor:pd options:Reflection
                                               reflection:&reflection error:&err];
        if(_pipelines[j] && (![self bindings:reflection.vertexBindings forFunction:pd.vertexFunction.name] ||
           ![self bindings:reflection.fragmentBindings forFunction:fragment]))return NO;
#else
        _pipelines[j]=[device newRenderPipelineStateWithDescriptor:pd error:&err];
#endif
        if(!_pipelines[j]){NSLog(@"Metal pipeline error: %@",err);return NO;}
    }
#ifdef ASTRAL_EXPLORERS_DEV_SHADERS
    if(_expected){
        // A replacement bakes on its own queue. Only the compiler thread
        // waits, and no partially written textures can become resident.
        [init waitUntilCompleted];
        if(init.status!=MTLCommandBufferStatusCompleted || ![_layout isEqual:_expected])return NO;
        _expected=nil;
    }
#endif
    return YES;
}
@end
