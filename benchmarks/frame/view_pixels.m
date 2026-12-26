// Check that a denser retained list changes more of the final image.
#import <Foundation/Foundation.h>
#import <CoreGraphics/CoreGraphics.h>
#import <ImageIO/ImageIO.h>

enum { Width=3456, Height=2234, Pixels=Width*Height };

static uint32_t *readPanel(NSString *directory,NSString *name) {
    NSString *path=[directory stringByAppendingPathComponent:name];
    NSURL *url=[NSURL fileURLWithPath:path];
    CGImageSourceRef source=CGImageSourceCreateWithURL((__bridge CFURLRef)url,NULL);
    CGImageRef image=source?CGImageSourceCreateImageAtIndex(source,0,NULL):NULL;
    if(!image || CGImageGetWidth(image)!=Width || CGImageGetHeight(image)!=Height){
        fprintf(stderr,"Expected a %dx%d image at %s\n",Width,Height,path.fileSystemRepresentation);
        exit(1);
    }
    uint32_t *pixels=calloc(Pixels,sizeof(*pixels));
    CGColorSpaceRef space=CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    if(!pixels || !space)exit(1);
    CGContextRef ctx=CGBitmapContextCreate(pixels,Width,Height,8,Width*4,space,
                                          kCGImageAlphaPremultipliedLast|kCGBitmapByteOrder32Big);
    if(!ctx)exit(1);
    CGContextDrawImage(ctx,CGRectMake(0,0,Width,Height),image);
    CGContextRelease(ctx);
    CGColorSpaceRelease(space);
    CGImageRelease(image);
    CFRelease(source);
    return pixels;
}

int main(int argc,char **argv) {
    @autoreleasepool {
        if(argc!=2){
            fprintf(stderr,"usage: view-pixels IMAGE_DIRECTORY\n");
            return 2;
        }
        NSString *directory=[NSString stringWithUTF8String:argv[1]];
        puts("camera,instances,percent,changed_pixels");
        for(NSString *camera in @[@"launch",@"orbit"]){
            uint32_t *base=readPanel(directory,[camera stringByAppendingPathExtension:@"png"]);
            size_t smaller[3]={0};
            for(NSString *count in @[@"2048",@"65536"]){
                size_t previous=0, i=0;
                for(NSString *rate in @[@"1",@"50",@"95"]){
                    NSString *name=[NSString stringWithFormat:@"%@-%@-%@.png",camera,count,rate];
                    uint32_t *image=readPanel(directory,name);
                    size_t changed=0;
                    for(size_t j=0;j<Pixels;j++)changed+=base[j]!=image[j];
                    free(image);
                    printf("%s,%s,%s,%zu\n",camera.UTF8String,count.UTF8String,rate.UTF8String,changed);
                    if(changed<=previous || changed<=smaller[i]){
                        fprintf(stderr,"No increase in coverage for %s\n",name.UTF8String);
                        return 1;
                    }
                    smaller[i++]=previous=changed;
                }
            }
            free(base);
        }
    }
    return 0;
}
