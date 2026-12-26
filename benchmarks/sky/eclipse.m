// T08, offscreen. Test the production solar factor separately from the
// terrain and atmosphere composite in the full-panel replay.
#import <Foundation/Foundation.h>
#import <CoreGraphics/CoreGraphics.h>
#import <ImageIO/ImageIO.h>
#import <Metal/Metal.h>
#import <simd/simd.h>

enum { Width=3456, Height=2234, Step=32, Count=(Width/Step+1)*(Height/Step+1) };

static void require(BOOL ok,const char *check){
    if(!ok){fprintf(stderr,"Eclipse check failed: %s\n",check);exit(1);}
}

static uint8_t *image(NSString *file){
    NSURL *url=[NSURL fileURLWithPath:file];
    CGImageSourceRef src=CGImageSourceCreateWithURL((__bridge CFURLRef)url,NULL);
    CGImageRef frame=src?CGImageSourceCreateImageAtIndex(src,0,NULL):NULL;
    require(frame&&CGImageGetWidth(frame)==Width&&CGImageGetHeight(frame)==Height,file.UTF8String);
    CGColorSpaceRef space=CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    uint8_t *pixels=calloc(Width*Height,4);
    CGContextRef ctx=CGBitmapContextCreate(pixels,Width,Height,8,Width*4,space,
                                          kCGImageAlphaPremultipliedLast|kCGBitmapByteOrder32Big);
    require(ctx&&pixels,"image buffer");
    CGContextDrawImage(ctx,CGRectMake(0,0,Width,Height),frame);
    CGContextRelease(ctx);
    CGColorSpaceRelease(space);
    CGImageRelease(frame);
    CFRelease(src);
    return pixels;
}

static simd_double3 vec(const float *p){return (simd_double3){p[0],p[1],p[2]};}

// Cast individual rays through a uniform grid on the projected solar
// disc. For each, find the distance of closest approach to the sphere.
// No angular overlap or inverse trigonometry from the shader.
static double reference(simd_double3 sun,double radius,simd_double3 blocker,double r){
    const int n=256;
    simd_double3 axis=simd_normalize(sun);
    simd_double3 right=simd_normalize(simd_cross(axis,(simd_double3){0,0,1}));
    simd_double3 up=simd_cross(axis,right);
    double extent=radius/sqrt(simd_length_squared(sun)-radius*radius);
    int hits=0,count=0;
    for(int y=0;y<n;y++){
        double v=(2.*y+1.)/n-1.;
        simd_double3 row=axis+v*extent*up;
        for(int x=0;x<n;x++){
            double u=(2.*x+1.)/n-1.;
            if(u*u+v*v>1.)continue;
            simd_double3 ray=row+u*extent*right;
            double t=simd_dot(blocker,ray)/simd_length_squared(ray);
            hits+=t>0.&&t<simd_length(sun)&&simd_length_squared(blocker-t*ray)<r*r;
            count++;
        }
    }
    return 1.-(double)hits/count;
}

static double luminance(const uint8_t *p){
    // The game composites in squared display values.
    return (.2126*p[0]*p[0]+.7152*p[1]*p[1]+.0722*p[2]*p[2])/(255.*255.);
}

static int order(const void *a,const void *b){
    double x=*(const double *)a,y=*(const double *)b;
    return (x>y)-(x<y);
}

static double p95(double *values,size_t n){
    require(n>0,"empty mask");
    qsort(values,n,sizeof(*values),order);
    return values[(n*95+99)/100-1];
}

static void dispatch(id<MTLComputePipelineState> pipeline,id<MTLCommandQueue> queue,
                     const float *s,id<MTLBuffer> points,id<MTLBuffer> output,NSUInteger count){
    id<MTLCommandBuffer> command=[queue commandBuffer];
    id<MTLComputeCommandEncoder> encoder=[command computeCommandEncoder];
    [encoder setComputePipelineState:pipeline];
    [encoder setBytes:s length:92*sizeof(float) atIndex:0];
    [encoder setBuffer:points offset:0 atIndex:1];
    [encoder setBuffer:output offset:0 atIndex:2];
    [encoder dispatchThreads:MTLSizeMake(count,1,1) threadsPerThreadgroup:MTLSizeMake(32,1,1)];
    [encoder endEncoding];
    [command commit];
    [command waitUntilCompleted];
    require(command.status==MTLCommandBufferStatusCompleted,"Metal dispatch");
}

static void boundaries(id<MTLComputePipelineState> pipeline,id<MTLCommandQueue> queue){
    simd_float3 inputs[]={{0,0,0},{-.25f,0,0},{.25f,0,0}};
    id<MTLBuffer> points=[queue.device newBufferWithBytes:inputs length:sizeof(inputs)
                                                 options:MTLResourceStorageModeShared];
    id<MTLBuffer> output=[queue.device newBufferWithLength:3*sizeof(float)
                                                  options:MTLResourceStorageModeShared];
    require(points&&output,"boundary buffers");
    const float *v=output.contents;
    float s[92]={[58]=100,[59]=.5f,[60]=-.25f,[62]=8,[63]=.075f,
                 [64]=.25f,[66]=8,[67]=.075f};
    dispatch(pipeline,queue,s,points,output,3);
    require(v[0]==1.f&&v[1]==0.f&&v[2]==0.f,"two separate moon shadows");
    s[60]=s[67]=0;
    s[63]=.02f;
    dispatch(pipeline,queue,s,points,output,1);
    require(fabs(v[0]-.75)<.0001,"annular eclipse");
    s[63]=.04f;
    dispatch(pipeline,queue,s,points,output,1);
    require(v[0]<.0001,"coincident disc boundaries");
    s[62]=-8;
    s[64]=0;
    s[66]=115;
    s[67]=5;
    dispatch(pipeline,queue,s,points,output,1);
    require(v[0]==1.f,"blockers behind receiver or Sun");
}

static void check(NSString *base,id<MTLComputePipelineState> pipeline,id<MTLCommandQueue> queue){
    // Read only the fixed, little-endian scene block from the local KFR
    // fixture. The regular replay validates the entire record and checksum.
    NSData *frame=[NSData dataWithContentsOfFile:[base stringByAppendingString:@".kfr"]];
    float s[92];
    require(frame.length>=36+sizeof(s)&&!memcmp(frame.bytes,"KFR\x19",4),"KFR v25 scene block");
    [frame getBytes:s range:NSMakeRange(36,sizeof(s))];
    require(s[2]==2&&s[46]>=0&&s[49]>0&&s[59]>0&&s[63]>0&&s[67]==0,"one map eclipse");
    uint8_t *actual=image([base stringByAppendingString:@".png"]);
    uint8_t *clear=image([base stringByAppendingString:@"-clear.png"]);
    uint8_t *dark=image([base stringByAppendingString:@"-dark.png"]);

    simd_double3 right=vec(s+19),up=vec(s+22),forward=vec(s+25);
    simd_double3 center=vec(s+43)/s[49];
    // Reconstruct the blocker from the independent chart reference slots
    // in camera coordinates instead of the GPU's relative shadow data.
    int k=s[46]==0?12:8;
    simd_double3 blocker=(right*s[k]+up*s[k+1]+forward*s[k+2])/s[49]-center;
    double r=(double)s[k+3]/s[49];
    id<MTLBuffer> points=[queue.device newBufferWithLength:Count*sizeof(simd_float3)
                                                  options:MTLResourceStorageModeShared];
    id<MTLBuffer> output=[queue.device newBufferWithLength:Count*sizeof(float)
                                                  options:MTLResourceStorageModeShared];
    require(points&&output,"GPU buffers");
    simd_float3 *positions=points.contents;
    double expected[Count],errors[Count],contrast[Count],color[Count];
    NSUInteger count=0,partial=0,mask=0;
    for(int y=Step/2;y<Height;y+=Step)for(int x=Step/2;x<Width;x+=Step){
        simd_double3 ray=simd_normalize(forward*s[18]+right*((x+.5)*s[0]/Width-s[16])
                                     +up*(s[17]-(y+.5)*s[1]/Height));
        double along=simd_dot(center,ray);
        double h2=1.-simd_length_squared(center-along*ray);
        if(h2<.08)continue;
        simd_double3 p=(along-sqrt(h2))*ray-center;
        double v=reference(vec(s+56)-p,s[59],blocker-p,r);
        positions[count]=__builtin_convertvector(p,simd_float3);
        expected[count++]=v;
        partial+=v>0.001&&v<0.999;

        int index=4*(y*Width+x);
        double low=luminance(dark+index),high=luminance(clear+index);
        if(high-low<.01||high>.96)continue;
        double target=low+v*(high-low);
        double measured=luminance(actual+index);
        contrast[mask]=fabs(log2(fmax(.001,measured)/fmax(.001,target)));
        color[mask]=0.;
        for(int i=index;i<index+3;i++){
            double channel=sqrt((1.-v)*dark[i]*dark[i]+v*clear[i]*clear[i]);
            color[mask]=fmax(color[mask],fabs(actual[i]-channel));
        }
        mask++;
    }
    free(actual);free(clear);free(dark);
    dispatch(pipeline,queue,s,points,output,count);
    const float *values=output.contents;
    for(NSUInteger i=0;i<count;i++){
        require(values[i]>=0&&values[i]<=1,"visible fraction");
        errors[i]=fabs(values[i]-expected[i]);
    }
    double error=p95(errors,count),stops=p95(contrast,mask),rgb=p95(color,mask);
    printf("%s samples=%lu partial=%lu visibility p95=%.7f max=%.7f image=%lu p95=%.5f stops RGB=%.3f\n",
           base.lastPathComponent.UTF8String,count,partial,error,errors[count-1],mask,stops,rgb);
    require(mask>500,"resolved linear-light mask");
    require([base.lastPathComponent isEqualToString:@"total"]?partial==0:partial>50,"partial coverage");
    require(errors[count-1]<.002,"solar fraction");
    require(stops<=.25&&rgb<=5.,"resolved luminance and color");
}

int main(int argc,char **argv){
    @autoreleasepool {
        require(argc==2,"expected the directory from examples/eclipse.rs");
        id<MTLDevice> gpu=MTLCreateSystemDefaultDevice();
        require(gpu!=nil,"Metal device");
        NSMutableString *source=[NSMutableString string];
        for(NSString *name in @[@"atmosphere",@"clouds",@"sky"]){
            NSString *path=[NSString stringWithFormat:@"native/%@.metal",name];
            NSString *part=[NSString stringWithContentsOfFile:path encoding:NSUTF8StringEncoding error:NULL];
            require(part!=nil,path.UTF8String);
            [source appendFormat:@"%@\n",part];
        }
        [source appendString:@"kernel void probe(constant float *s [[buffer(0)]],"
             "device const float3 *pts [[buffer(1)]],device float *v [[buffer(2)]],"
             "uint i [[thread_position_in_grid]]){v[i]=chartDaylight(pts[i],s);}"];
        NSError *error=nil;
        id<MTLLibrary> lib=[gpu newLibraryWithSource:source options:nil error:&error];
        require(lib!=nil,error.localizedDescription.UTF8String);
        id<MTLComputePipelineState> pipeline=[gpu newComputePipelineStateWithFunction:
                                              [lib newFunctionWithName:@"probe"] error:&error];
        require(pipeline!=nil,error.localizedDescription.UTF8String);
        id<MTLCommandQueue> queue=[gpu newCommandQueue];
        boundaries(pipeline,queue);
        for(NSString *name in @[@"solar",@"ingress",@"partial",@"total"]) @autoreleasepool {
            check([@(argv[1]) stringByAppendingPathComponent:name],pipeline,queue);
        }
    }
    return 0;
}
