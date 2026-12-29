// Apple UI and Metal lifetime boundary. GPU buffers are owned by the renderer
// and recycled only after their command buffer's completion handler fires.
#import <TargetConditionals.h>
#if TARGET_OS_IOS
#import <UIKit/UIKit.h>
#import "ios_touch.h"
#else
#import <Cocoa/Cocoa.h>
#endif
#import <MetalKit/MetalKit.h>
#import <CoreText/CoreText.h>
#import <ImageIO/ImageIO.h>
#include <stdbool.h>
#include <stdint.h>
#include <time.h>
#include <string.h>
#include <mach/mach.h>
#include <pthread/qos.h>
#include <ifaddrs.h>
#include <net/if.h>
#include <arpa/inet.h>
#include "portrait.h"
#include "terrain_maps.h"
#include "sky_cache.h"

// Decode into the caller's checked, tightly packed top-to-bottom RGBA page.
bool kl_flag_png(const uint8_t *bytes, size_t length, uint8_t *out, uint32_t width, uint32_t height) {
    CFDataRef data=CFDataCreateWithBytesNoCopy(NULL,bytes,length,kCFAllocatorNull);
    if(!data)return false;
    CGImageSourceRef source=CGImageSourceCreateWithData(data,NULL);
    CFRelease(data);
    if(!source)return false;
    CGImageRef image=CGImageSourceCreateImageAtIndex(source,0,NULL);
    CFRelease(source);
    if(!image)return false;
    bool ok=false;
    if(CGImageGetWidth(image)==width && CGImageGetHeight(image)==height) {
        CGColorSpaceRef rgb=CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
        CGContextRef ctx=CGBitmapContextCreate(out,width,height,8,width*4,rgb,
            kCGImageAlphaPremultipliedLast | kCGBitmapByteOrder32Big);
        CGColorSpaceRelease(rgb);
        if(ctx) {
            CGContextDrawImage(ctx,CGRectMake(0,0,width,height),image);
            CGContextRelease(ctx);
            ok=true;
        }
    }
    CGImageRelease(image);
    return ok;
}

#if TARGET_OS_IOS
// The application-support URL belongs to this app's writable sandbox.
// It is returned as a NUL-terminated filesystem byte path.
bool kl_ios_data_path(char *out,size_t cap){
    @autoreleasepool {
        NSURL *base=[[NSFileManager defaultManager] URLsForDirectory:NSApplicationSupportDirectory
            inDomains:NSUserDomainMask].firstObject;
        NSURL *dir=[base URLByAppendingPathComponent:@"Astral Explorers" isDirectory:YES];
        return dir && [dir getFileSystemRepresentation:out maxLength:cap];
    }
}
#endif

// Best effort. A failed QoS request leaves the thread at its default.
void kl_frame_worker(void){
    (void)pthread_set_qos_class_self_np(QOS_CLASS_USER_INTERACTIVE,0);
}

// Suggest an active Ethernet or Wi-Fi interface without contacting any
// remote service. The pilot can replace this address before binding.
uint32_t kl_lan_address(void){
    struct ifaddrs *list=NULL;
    if(getifaddrs(&list)!=0)return 0;
    uint32_t address=0;
    for(struct ifaddrs *i=list;i;i=i->ifa_next){
        if(!i->ifa_addr||i->ifa_addr->sa_family!=AF_INET||!(i->ifa_flags&IFF_UP))continue;
        if(strncmp(i->ifa_name,"en",2)!=0)continue;
        address=ntohl(((struct sockaddr_in*)i->ifa_addr)->sin_addr.s_addr);
        break;
    }
    freeifaddrs(list);
    return address;
}

// Sample this process only. GPU allocations are not a separate addend.
uint64_t kl_resident_bytes(void){
    mach_task_basic_info_data_t info;
    mach_msg_type_number_t count=MACH_TASK_BASIC_INFO_COUNT;
    kern_return_t status=task_info(mach_task_self(),MACH_TASK_BASIC_INFO,(task_info_t)&info,&count);
    return status==KERN_SUCCESS ? info.resident_size : 0;
}

// Target dimensions are physical pixels. UI vertices use points.
typedef struct { uint32_t width,height; float pointsWide,pointsHigh; } Surface;
_Static_assert(sizeof(Surface)==16 && offsetof(Surface,pointsWide)==8,"Surface layout mismatch");
enum { WindowOutput=0, CaptureOutput=1, ReplayOutput=2 };

typedef struct {
    float w,h,dt,x,y,scroll;
    bool down,pressed,released,rightDown,rightPressed,pressControl;
    uint8_t keys[256],hits[256];
    bool focusLost;
    bool pilotChanged;
    char pilotPath[1024];
    uint8_t addressEdits[16];
    uint8_t textEdits[256];
    float mouseDx,mouseDy;
    bool mouseCaptured;
#if TARGET_OS_IOS
    TouchBatch touch;
#endif
} Input;
typedef struct {
    uint32_t first,count;
    float pose[12];
    uint32_t flexStart, flexCount;
} DebrisDraw;
typedef struct {
    float position[3],normal[3];
    uint32_t color,part,logical,slot;
} HullVertex;
_Static_assert(sizeof(HullVertex)==40 && offsetof(HullVertex,part)==28 && offsetof(HullVertex,logical)==32 && offsetof(HullVertex,slot)==36,"Hull layout mismatch");
typedef struct {
    float center[3],age,normal[3],scale,direction[3],air;
    uint32_t kind,seed;
} Effect;
_Static_assert(sizeof(Effect)==56 && offsetof(Effect,kind)==48,"Effect layout mismatch");
typedef struct {
    float x,y,size;
    uint32_t before,page;
} Thumbnail;
_Static_assert(sizeof(Thumbnail)==20 && offsetof(Thumbnail,before)==12,"Thumbnail layout mismatch");
typedef struct {
    const void *shapes; size_t shapeCount;
    const void *letters; size_t letterCount;
    float scene[92];
    const HullVertex *model;
    const uint32_t *indices;
    size_t modelCount,indexCount,activeCount;
    uint64_t revision;
    const DebrisDraw *debris;
    size_t debrisCount;
    const void *terrain; size_t patchCount;
    const float (*flex)[8]; size_t flexCount;
    const void *trees, *sprites;
    size_t treeCount, spriteCount;
    const Effect *effects;
    size_t effectCount;
    const uint8_t *albedo;
    size_t albedoCount;
    uint64_t albedoRevision;
    const Thumbnail *thumbnails;
    size_t thumbnailCount;
    const uint8_t *thumbnailPixels;
    size_t thumbnailPages;
    uint64_t thumbnailRevision;
    uint64_t sceneryRevision; // exact output generation; Metal retains its usual upload path
    const Portrait *portrait;
    const DebrisDraw *portraitDraws;
    size_t portraitCount;
    float lights[100];
    bool captureMouse;
} Packet;
_Static_assert(sizeof(Packet)==1048 && offsetof(Packet,captureMouse)==1040 && offsetof(Packet,lights)==640 && offsetof(Packet,thumbnails)==568 && offsetof(Packet,sceneryRevision)==608 && offsetof(Packet,portrait)==616,"HUD packet mismatch");
_Static_assert(offsetof(Input,mouseDx)==1840 && offsetof(Input,mouseDy)==1844 && offsetof(Input,mouseCaptured)==1848,"Mouse capture ABI");
#if TARGET_OS_IOS
_Static_assert(sizeof(Input)==2640 && offsetof(Input,touch)==1856,"iOS touch ABI");
#else
_Static_assert(sizeof(Input)==1852,"Desktop input ABI");
#endif
_Static_assert( offsetof(Input,textEdits)==1584 && offsetof(Input,addressEdits)==1568 && offsetof(Input,keys)==30 && offsetof(Input,focusLost)==542 && offsetof(Input,pilotPath)==544 && offsetof(Packet,albedo)==544 && offsetof(Packet,effects)==528 && offsetof(Packet,trees)==496 && offsetof(Packet,flex)==480 && offsetof(Packet,terrain)==464 && offsetof(Packet,model)==400, "Rust bridge layout mismatch");
_Static_assert(offsetof(Packet,debris)==448 && sizeof(DebrisDraw)==64 && offsetof(DebrisDraw,pose)==8 && offsetof(DebrisDraw,flexStart)==56, "Debris layout mismatch");
typedef bool (*Callback)(void*,Input const*,Packet*,const float*);

// Optional capture benchmark. Each asynchronous writer owns distinct fields
// in one stable row. Keep even cancelled runs alive through the last handler.
enum { PanelWidth=3456, PanelHeight=2234, Warmup=30 };
typedef struct {
    double begin,callback,encoded,commit,submitted,gpuStart,gpuEnd,finished,presented;
    double target,drawable,slotWait,completion;
    uint64_t callbackCPU,encodedCPU,submittedCPU;
    size_t patches;
    BOOL visible;
} FrameSample;

@interface FrameProfile : NSObject {
@public
    FrameSample *rows;
    NSUInteger count,next;
    dispatch_group_t pending;
    BOOL present, uncapped, mapSweep, flightSweep, threadCPU;
}
-(BOOL)report;
@end
@implementation FrameProfile
-(instancetype)init {
    if(!(self=[super init]))return nil;
    const char *arg=getenv("ASTRAL_EXPLORERS_PROFILE");
    char *tail;
    long frames=strtol(arg,&tail,10);
    if(*tail||frames<1||frames>36000){
        NSLog(@"ASTRAL_EXPLORERS_PROFILE expects 1 to 36000 measured frames");
        return nil;
    }
    NSProcessInfo *info=NSProcessInfo.processInfo;
    NSLog(@"%@, %llu GiB, thermal state %ld, low power %d",
        info.operatingSystemVersionString,info.physicalMemory>>30,(long)info.thermalState,info.lowPowerModeEnabled);
    count=frames+Warmup;
    rows=calloc(count,sizeof(*rows));
    if(!rows)return nil;
    pending=dispatch_group_create();
    const char *mode=getenv("ASTRAL_EXPLORERS_PRESENT");
    const char *sweep=getenv("ASTRAL_EXPLORERS_MAP_SWEEP");
    const char *flight=getenv("ASTRAL_EXPLORERS_FLIGHT_SWEEP");
    const char *cpu=getenv("ASTRAL_EXPLORERS_PROFILE_CPU");
    threadCPU=cpu && !strcmp(cpu,"1");
    flightSweep=flight && !strcmp(flight,"1");
    mapSweep=sweep && !strcmp(sweep,"1");
    uncapped=mode && !strcmp(mode,"uncapped");
    present=uncapped || (mode && !strcmp(mode,"1"));
    return self;
}
-(void)dealloc {free(rows);}
-(BOOL)report {
    if(next!=count || dispatch_group_wait(pending,DISPATCH_TIME_NOW)){
        NSLog(@"Incomplete frame profile (%lu of %lu submitted)",next,count);
        return NO;
    }
    // Reconstruct queue depth at commit from the GPU's timestamps, independent
    // of callback delivery order. The single command queue executes in order.
    NSUInteger retired=0,missed=0;
    double last=0.;
    printf("frame,callback_ms,submit_ms,gpu_ms,ready_ms,end_to_end_ms,in_flight,gpu_end_ms,presented_ms,interval_ms,hitch,patches%s\n",
           threadCPU?",callback_cpu_ms,submit_cpu_ms,frame_ms,acquire_ms,idle_ms,queue_ms,"
                      "target_ms,visible,drawable_ms,slot_wait_ms,completion_ms":"");
    for(NSUInteger i=0;i<count;i++){
        FrameSample f=rows[i];
        if(f.gpuStart<=0.||f.gpuEnd<f.gpuStart)return NO;
        if(threadCPU && (!f.callbackCPU || f.encodedCPU<f.callbackCPU || f.submittedCPU<f.encodedCPU))return NO;
        double period=f.presented && last ? 1000.*(f.presented-last) : 0.;
        if(f.presented)last=f.presented;
        if(i<Warmup)continue;
        while(retired<i && rows[retired].gpuEnd<=f.commit)retired++;
        if(present && !f.presented)missed++;
        double end=present?f.presented:f.finished;
        double elapsed=end?1000.*(end-f.begin):0.;
        printf("%lu,%.6f,%.6f,%.6f,%.6f,%.6f,%lu,%.6f,%.6f,%.6f,%d,%zu",
               i-Warmup,1000.*(f.encoded-f.callback),1000.*(f.submitted-f.encoded),
               1000.*(f.gpuEnd-f.gpuStart),1000.*(f.gpuEnd-f.begin),elapsed,i-retired+1,
               1000.*(f.gpuEnd-rows[Warmup].begin),f.presented?1000.*(f.presented-rows[Warmup].begin):0.,
               period,(present?period:elapsed)>33.33,f.patches);
        if(threadCPU){
            FrameSample prior=rows[i-1];
            printf(",%.6f,%.6f,%.6f,%.6f,%.6f,%.6f,%.6f,%d,%.6f,%.6f,%.6f",
                   (f.encodedCPU-f.callbackCPU)*1.e-6,(f.submittedCPU-f.encodedCPU)*1.e-6,
                   1000.*(f.callback-prior.callback),1000.*(f.callback-f.begin),
                   1000.*(f.begin-prior.submitted),1000.*(f.gpuStart-f.commit),
                   f.target?1000.*(f.target-f.begin):0.,f.visible,
                   1000.*f.drawable,1000.*f.slotWait,1000.*(f.completion-f.gpuEnd));
        }
        putchar('\n');
    }
    if(missed)NSLog(@"%lu frames not displayed",missed);
    return YES;
}
@end

#if TARGET_OS_IOS
#import "ios_view.h"
#else
@interface GameView: MTKView {
    BOOL _scheduled;
    BOOL _acceptedMouseMoves;
    unsigned _inFlight;
}
@property(nonatomic,assign) Input *controls;
@property(nonatomic,assign) BOOL continuous;
-(void)requestFrame;
-(void)captureMouse:(BOOL)requested;
-(void)trackSubmission:(id<MTLCommandBuffer>)command;
@end
// Input.hits indices shared with platform.rs.
enum { OptionPeriod = 134, OptionClick = 135, ShiftTab = 136, DoubleClick = 137,
       Alt = 138, Middle = 139, MiddleDoubleClick = 140, AltA = 141, AltR = 142, ControlDelete = 149 };
static unsigned keyIndex(NSEvent *e){
    switch(e.keyCode){
        case 123:return 128; case 124:return 129; case 126:return 130; case 125:return 131;
        case 48:return '\t'; // Shift+Tab can otherwise produce a backtab.
        // Keep the same key index if Shift is released before the zoom key.
        case 24:return '='; case 27:return '-';
        case 50:return '`';
        case 51:return 8; case 117:return 127;case 36:case 76:return 13;case 53:return 27;
    }
    NSString *s=e.charactersIgnoringModifiers;
    if(!s.length)return 0;
    unsigned ch=[s characterAtIndex:0];
    if(ch>='a' && ch<='z')ch-=32;
    return ch<128?ch:0;
}
// Keep edits in event order, including auto-repeat. Key indices alone
// lose printable case, keyboard layout and repeated characters.
static void textEdit(Input *input,NSEvent *e,unsigned k){
    uint8_t edit=0;
    if(e.modifierFlags&NSEventModifierFlagCommand){
        if(k!='A')return;
        edit=1;
    }else if(e.modifierFlags&NSEventModifierFlagControl){
        return;
    }else switch(k){
        case 128:edit=2;break;
        case 129:edit=6;break;
        case 8:case 13:case 27:case 127:edit=(uint8_t)k;break;
    }
    size_t cap=sizeof(input->textEdits);
    char *dst=(char*)input->textEdits;
    size_t used=strnlen(dst,cap);
    if(used==cap)return;
    if(edit){
        dst[used]=edit;
        return;
    }
    NSString *s=e.characters;
    for(NSUInteger i=0;i<s.length;i++){
        unichar c=[s characterAtIndex:i];
        // AppKit encodes function keys in the Unicode private-use area.
        if(c<32 || (c>=127 && c<=159) || (c>=0xf700 && c<=0xf8ff))return;
    }
    const char *bytes=s.UTF8String;
    if(!bytes)return;
    size_t n=strlen(bytes);
    if(n<=cap-used)memcpy(dst+used,bytes,n);
}
@implementation GameView
// Run MTKView manually. Maintain at most two submissions, so the CPU can
// prepare the next frame while the GPU is busy without building up latency.
// All counters, drawing and input stay on AppKit's main thread.
-(BOOL)canSubmitFrame {
    return _continuous && _inFlight<2 && self.delegate &&
        (!self.controls || (self.window.occlusionState & NSWindowOcclusionStateVisible)) &&
        self.bounds.size.width>0 && self.bounds.size.height>0;
}
-(void)requestFrame {
    if(_scheduled || ![self canSubmitFrame])return;
    _scheduled=YES;
    dispatch_async(dispatch_get_main_queue(),^{
        self->_scheduled=NO;
        if(![self canSubmitFrame])return;
        unsigned before=self->_inFlight;
        [self draw];
        if(before!=self->_inFlight){
            [self requestFrame];
        }else if(self.continuous && !self->_scheduled){
            // No drawable during display or window changes. Back off until
            // one is available, without a busy loop on the UI thread.
            self->_scheduled=YES;
            dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 50*NSEC_PER_MSEC),
                           dispatch_get_main_queue(),^{
                self->_scheduled=NO;
                [self requestFrame];
            });
        }
    });
}
-(void)trackSubmission:(id<MTLCommandBuffer>)command {
    _inFlight++;
    [command addCompletedHandler:^(id<MTLCommandBuffer> done){
        dispatch_async(dispatch_get_main_queue(),^{
            self->_inFlight--;
            [self requestFrame];
        });
    }];
}
-(BOOL)acceptsFirstResponder{return YES;}
// Leave the cursor at its original position. While disconnected, AppKit
// keeps delivering relative movement without any recentering events.
-(void)captureMouse:(BOOL)requested {
    if(!_controls)return;
    NSWindow *window=self.window;
    BOOL capture=requested && NSApp.active && window.keyWindow;
    if(capture==_controls->mouseCaptured)return;
    _controls->mouseDx=_controls->mouseDy=0;
    if(capture){
        // After switching applications the pointer may be outside our view.
        // Wait until this window can receive the disconnected motion events.
        NSPoint p=[self convertPoint:window.mouseLocationOutsideOfEventStream fromView:nil];
        if(!NSPointInRect(p,self.bounds))return;
        if(CGAssociateMouseAndMouseCursorPosition(false)!=kCGErrorSuccess)return;
        if(CGDisplayHideCursor(CGMainDisplayID())!=kCGErrorSuccess){
            CGAssociateMouseAndMouseCursorPosition(true);
            return;
        }
        _acceptedMouseMoves=window.acceptsMouseMovedEvents;
        window.acceptsMouseMovedEvents=YES;
    }else{
        CGAssociateMouseAndMouseCursorPosition(true);
        CGDisplayShowCursor(CGMainDisplayID());
        window.acceptsMouseMovedEvents=_acceptedMouseMoves;
    }
    _controls->mouseCaptured=capture;
}
-(void)mouseMoved:(NSEvent*)e {
    if(!_controls || !_controls->mouseCaptured)return;
    // Movement deltas already use positive Y down, unlike locationInWindow.
    _controls->mouseDx+=e.deltaX;
    _controls->mouseDy+=e.deltaY;
}
-(void)mouseDragged:(NSEvent*)e{[self mouseMoved:e];}
-(void)rightMouseDragged:(NSEvent*)e{[self mouseMoved:e];}
-(void)otherMouseDragged:(NSEvent*)e{[self mouseMoved:e];}
// Selecting a file never executes it. Retain the path in the host-owned
// input record so an atomic editor save can be picked up by the next run.
-(NSURL*)pilotURL:(id<NSDraggingInfo>)sender {
    NSArray *urls=[sender.draggingPasteboard readObjectsForClasses:@[NSURL.class]
        options:@{NSPasteboardURLReadingFileURLsOnlyKey:@YES}];
    NSURL *url=urls.count==1?urls.firstObject:nil;
    return [url.pathExtension.lowercaseString isEqualToString:@"pilot"]?url:nil;
}
-(NSDragOperation)draggingEntered:(id<NSDraggingInfo>)sender {
    return _controls && [self pilotURL:sender] ?
        sender.draggingSourceOperationMask & NSDragOperationCopy : NSDragOperationNone;
}
-(BOOL)performDragOperation:(id<NSDraggingInfo>)sender {
    NSURL *url=[self pilotURL:sender];
    char path[sizeof(_controls->pilotPath)]={0};
    if(!_controls || ![url getFileSystemRepresentation:path maxLength:sizeof(path)])return NO;
    memcpy(_controls->pilotPath,path,sizeof(path));
    _controls->pilotChanged=true;
    [self requestFrame];
    return YES;
}
-(void)keyDown:(NSEvent*)e{
    if(!_controls)return;
    unsigned k=keyIndex(e);
    textEdit(_controls,e,k);
    if(!k)return;
    if(!_controls->keys[k]){
        _controls->hits[k]=1;
        // A key bitset loses repeated digits and their order if two
        // arrive before the next drawable.
        if((k>='0'&&k<='9')||k=='.'||k==8||k==127){
            uint8_t *edits=_controls->addressEdits;
            for(size_t i=0;i<sizeof(_controls->addressEdits);i++){
                if(!edits[i]){ edits[i]=(uint8_t)k; break; }
            }
        }
        // The modifier can be released before the next render callback.
        if(k==8||k==127)_controls->hits[ControlDelete]=(e.modifierFlags&NSEventModifierFlagControl)!=0;
        if(k=='A'||k=='R')_controls->hits[k=='A'?AltA:AltR]=(e.modifierFlags&NSEventModifierFlagOption)!=0;
        if(k=='.')_controls->hits[OptionPeriod]=(e.modifierFlags&NSEventModifierFlagOption)!=0;
        if(k=='\t')_controls->hits[ShiftTab]=(e.modifierFlags&NSEventModifierFlagShift)!=0;
    }
    _controls->keys[k]=1;}
-(void)keyUp:(NSEvent*)e{if(_controls)_controls->keys[keyIndex(e)]=0;}
-(void)flagsChanged:(NSEvent*)e{
    if(!_controls)return;
    BOOL shift=(e.modifierFlags&NSEventModifierFlagShift)!=0;
    if(shift && !_controls->keys[132])_controls->hits[132]=1;
    _controls->keys[132]=shift;
    BOOL control=(e.modifierFlags&NSEventModifierFlagControl)!=0;
    if(control && !_controls->keys[133])_controls->hits[133]=1;
    _controls->keys[133]=control;
    _controls->keys[Alt]=(e.modifierFlags&NSEventModifierFlagOption)!=0;
}
-(void)mouseDown:(NSEvent*)e{
    if(!_controls)return;
    NSPoint mouse=[self convertPoint:e.locationInWindow fromView:nil];
    _controls->x=mouse.x;_controls->y=self.bounds.size.height-mouse.y;
    _controls->down=true;_controls->pressed=true;
    _controls->hits[DoubleClick]=e.clickCount==2;
    // flagsChanged: may run again before the next render callback.
    _controls->hits[OptionClick]=(e.modifierFlags&NSEventModifierFlagOption)!=0;
    _controls->pressControl=(e.modifierFlags&NSEventModifierFlagControl)!=0;
}
-(void)mouseUp:(NSEvent*)e{
    if(!_controls)return;
    _controls->down=false;
    _controls->released=true;
}
-(void)rightMouseDown:(NSEvent*)e{
    if(!_controls)return;
    NSPoint mouse=[self convertPoint:e.locationInWindow fromView:nil];
    _controls->x=mouse.x;_controls->y=self.bounds.size.height-mouse.y;
    _controls->rightDown=true;_controls->rightPressed=true;
}
-(void)rightMouseUp:(NSEvent*)e{if(_controls)_controls->rightDown=false;}
-(void)otherMouseDown:(NSEvent*)e{
    if(!_controls || e.buttonNumber!=2)return;
    NSPoint mouse=[self convertPoint:e.locationInWindow fromView:nil];
    _controls->x=mouse.x;_controls->y=self.bounds.size.height-mouse.y;
    _controls->keys[Middle]=_controls->hits[Middle]=1;
    _controls->hits[MiddleDoubleClick]=e.clickCount==2;
}
-(void)otherMouseUp:(NSEvent*)e{if(_controls && e.buttonNumber==2)_controls->keys[Middle]=0;}
-(void)scrollWheel:(NSEvent*)e{if(_controls)_controls->scroll+=e.scrollingDeltaY*(e.hasPreciseScrollingDeltas?0.12:1.);}
@end

#endif

static id<MTLTexture> buildFont(id<MTLDevice> device,float *advances){
    const size_t w=1024,h=1728;
    CGColorSpaceRef space=CGColorSpaceCreateDeviceGray();
    CGContextRef ctx=CGBitmapContextCreate(NULL,w,h,8,w,space,(CGBitmapInfo)kCGImageAlphaNone);
    CGColorSpaceRelease(space);
    if(!ctx)return nil;
    CGContextSetGrayFillColor(ctx,1,1);
    CGContextSetShouldAntialias(ctx,true);
    CGContextSetShouldSmoothFonts(ctx,false);
#if TARGET_OS_IOS
    NSArray<UIFont*> *fonts=@[[UIFont systemFontOfSize:48 weight:UIFontWeightMedium],
                     [UIFont systemFontOfSize:48 weight:UIFontWeightBold],
                     [UIFont monospacedSystemFontOfSize:48 weight:UIFontWeightSemibold]];
#else
    NSArray *fonts=@[[NSFont systemFontOfSize:48 weight:NSFontWeightMedium],
                     [NSFont systemFontOfSize:48 weight:NSFontWeightBold],
                     [NSFont monospacedSystemFontOfSize:48 weight:NSFontWeightSemibold]];
#endif
    for(int f=0;f<3;f++){
        CTFontRef font=(__bridge CTFontRef)fonts[f];
        for(UniChar c=32;c<127;c++){
            unsigned i=f*128+c;
            CGGlyph glyph;
            if(!CTFontGetGlyphsForCharacters(font,&c,&glyph,1))continue;
            advances[i]=(float)CTFontGetAdvancesForGlyphs(font,kCTFontOrientationHorizontal,&glyph,NULL,1);
            CGPoint origin=CGPointMake((i%16)*64+6,h-((i/16)*72+6+CTFontGetAscent(font)));
            CTFontDrawGlyphs(font,&glyph,&origin,1,ctx);
        }
    }
    MTLTextureDescriptor *d=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatR8Unorm width:w height:h mipmapped:NO];
    d.storageMode=MTLStorageModeShared;
    d.usage=MTLTextureUsageShaderRead;
    id<MTLTexture> tex=[device newTextureWithDescriptor:d];
    [tex replaceRegion:MTLRegionMake2D(0,0,w,h) mipmapLevel:0 withBytes:CGBitmapContextGetData(ctx) bytesPerRow:w];
    CGContextRelease(ctx);
    return tex;
}

static id<MTLTexture> skyTexture(id<MTLDevice> device,MTLPixelFormat format,NSUInteger w,NSUInteger h){
    MTLTextureDescriptor *d=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:format width:w height:h mipmapped:NO];
    d.storageMode=MTLStorageModePrivate;
    d.usage=MTLTextureUsageShaderRead|MTLTextureUsageShaderWrite;
    return [device newTextureWithDescriptor:d];
}

// Keep a valid 1x1 binding on craft with no local materials and in the reload probe.
static id<MTLTexture> texturePages(id<MTLDevice> device,id<MTLCommandQueue> queue,
                                   const uint8_t *pixels,size_t count,NSUInteger side
#if TARGET_OS_IOS
                                   ,id<MTLCommandBuffer> *last
#endif
                                   ){
    if(!count)side=1;
    MTLTextureDescriptor *d=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatRGBA8Unorm
                                                      width:side height:side mipmapped:count>0];
    d.textureType=MTLTextureType2DArray;
    d.arrayLength=MAX(1,count);
    d.storageMode=MTLStorageModeShared;
    d.usage=MTLTextureUsageShaderRead;
    id<MTLTexture> texture=[device newTextureWithDescriptor:d];
    if(!texture || !count)return texture;
    NSUInteger bytes=side*side*4;
    for(size_t i=0;i<count;i++){
        [texture replaceRegion:MTLRegionMake2D(0,0,side,side) mipmapLevel:0 slice:i
                     withBytes:pixels+i*bytes bytesPerRow:side*4 bytesPerImage:bytes];
    }
    id<MTLCommandBuffer> cmd=[queue commandBuffer];
    id<MTLBlitCommandEncoder> blit=[cmd blitCommandEncoder];
    if(!blit)return nil;
    [blit generateMipmapsForTexture:texture];
    [blit endEncoding];
    [cmd commit];
#if TARGET_OS_IOS
    if(last)*last=cmd;
#endif
    return texture;
}

#import "shader_set.h"

#if TARGET_OS_IOS
@interface Renderer : NSObject <MTKViewDelegate> {
#else
@interface Renderer : NSObject <MTKViewDelegate, NSWindowDelegate, NSApplicationDelegate> {
#endif
@public Input input;
    FrameProfile *_profile;
    float _adv[384];
    id<MTLDevice> _device;
    id<MTLCommandQueue> _queue;
    ShaderSet *_shaders;
    id<MTLBuffer> _grid;
    id<MTLTexture> _skyView, _surfaceLight, _skyCloud, _shipShadow, _opaqueColor;
    id<MTLCommandBuffer> _skyWriter;
#if TARGET_OS_IOS
    id<MTLCommandBuffer> _mobileLastCommand;
#endif
    float _skyScene[92];
    BOOL _hasSky, _forceSky;
    id<MTLDepthStencilState> _depth, _translucent, _background, _overlay;
    id<MTLBuffer> _model, _indices;
    uint64_t _revision;
    id<MTLTexture> _albedo;
    TerrainCache _terrain;
    id<MTLTexture> _terrainMaps[TerrainResident], _slopes[TerrainResident], _unmapped;
    uint64_t _albedoRevision;
    id<MTLTexture> _thumbnails;
    uint64_t _thumbnailRevision;
    size_t _courseFirst, _courseEnd;
    unsigned _stageHover;
    NSRange _stageSpan;
    id<MTLTexture> _atlas;
    id<MTLBuffer> _buffers[3];
    dispatch_semaphore_t _slots[3];
    int _next;
    NSUInteger _samples;
    CFTimeInterval _last, _presentAt;
    __weak GameView *_continuousView;
    Callback _callback;
    void *_context;
    BOOL _drawing;
#ifdef ASTRAL_EXPLORERS_DEV_SHADERS
    NSString *_shaderDirectory;
    ShaderSet *_pending;
    NSUInteger _request, _generation;
    BOOL _building;
#endif
}
@property(nonatomic,assign) BOOL failed;
-(BOOL)setup:(id<MTLDevice>)device shader:(NSString*)code cb:(Callback)cb host:(void*)host samples:(NSUInteger)samples;
-(BOOL)loadTerrain:(const RenderAssets*)assets;
-(BOOL)capture:(NSString*)path surface:(Surface)surface repetitions:(NSUInteger)repetitions;
#if TARGET_OS_IOS
-(void)pauseMobile:(GameView*)view;
-(void)resumeMobile:(GameView*)view;
#endif
@end
#ifdef ASTRAL_EXPLORERS_DEV_SHADERS
#import "reload.h"
#endif

@implementation Renderer
// These levels include spherical weights and pole filtering. Preserve
// their bytes rather than generating rectangular mips on the GPU.
-(id<MTLTexture>)globe:(const uint8_t*)pixels width:(unsigned)w channels:(unsigned)channels{
    MTLPixelFormat format=channels==4?MTLPixelFormatRGBA8Unorm:
                          channels==2?MTLPixelFormatRG8Unorm:MTLPixelFormatR8Unorm;
    MTLTextureDescriptor *d=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:format
                                                   width:w height:w/2 mipmapped:NO];
    unsigned levels=terrain_mips(w);
    d.mipmapLevelCount=levels;
    d.storageMode=MTLStorageModeShared;
    d.usage=MTLTextureUsageShaderRead;
    id<MTLTexture> map=[_device newTextureWithDescriptor:d];
    if(!map)return nil;
    for(unsigned k=0;k<levels;k++,w>>=1){
        unsigned pitch=w*channels;
        [map replaceRegion:MTLRegionMake2D(0,0,w,w/2) mipmapLevel:k withBytes:pixels bytesPerRow:pitch];
        pixels+=pitch*(w/2);
    }
    return map;
}

-(BOOL)loadTerrain:(const RenderAssets*)assets{
    if(!terrain_index(&_terrain,assets))return NO;
    for(unsigned i=0;i<TerrainResident;i++)_terrainMaps[i]=_slopes[i]=nil;
    return YES;
}

-(BOOL)useTerrain:(unsigned)body{
    unsigned slot=terrain_candidate(&_terrain,body);
    if(_terrain.tag[slot]!=body+1){
        const TerrainImage *image=_terrain.images[body];
        id<MTLTexture> map=_unmapped, slopes=_unmapped;
        if(image){
            map=[self globe:image->pixels width:image->width channels:image->channels];
            if(!map)return NO;
        }
        SlopeLayout grid=_terrain.write?_terrain.write(body,NULL,0):(SlopeLayout){0};
        if(grid.width){
            unsigned bytes=terrain_slope_bytes(grid);
            if(!bytes)return NO;
            uint8_t *src=malloc(bytes);
            if(!src)return NO;
            SlopeLayout actual=_terrain.write(body,src,bytes);
            slopes=actual.width==grid.width && actual.channels==grid.channels ?
                [self globe:src width:grid.width channels:grid.channels]:nil;
            free(src);
            if(!slopes)return NO;
        }
        // Older command buffers retain their immutable textures.
        _terrainMaps[slot]=map;
        _slopes[slot]=slopes;
        _terrain.tag[slot]=body+1;
    }
    _terrain.current=slot;
    return YES;
}

-(BOOL)setup:(id<MTLDevice>)device shader:(NSString*)code cb:(Callback)cb host:(void*)host samples:(NSUInteger)samples{
    _context=host;_callback=cb;_device=device;_samples=samples;
    _queue=[device newCommandQueue];
    _shaders=[ShaderSet new];
    if(!_queue || ![_shaders build:code device:device queue:_queue samples:samples])return NO;
    MTLTextureDescriptor *shadow=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatRG16Float
        width:1024 height:1024 mipmapped:NO];
    shadow.storageMode=MTLStorageModePrivate;
    shadow.usage=MTLTextureUsageRenderTarget|MTLTextureUsageShaderRead;
    _shipShadow=[device newTextureWithDescriptor:shadow];
    for(int j=0;j<3;j++)_slots[j]=dispatch_semaphore_create(1);
    // One 9 x 9 vertex grid per instance, shared by both bodies and every LOD.
    uint16_t grid[8*8*6];
    for(int y=0;y<8;y++)for(int x=0;x<8;x++){
        int i=(y*8+x)*6, a=y*9+x;
        grid[i]=a;grid[i+1]=a+1;grid[i+2]=a+10;
        grid[i+3]=a;grid[i+4]=a+10;grid[i+5]=a+9;
    }
    _grid=[device newBufferWithBytes:grid length:sizeof(grid) options:MTLResourceStorageModeShared];
    if(!_grid)return NO;
    MTLDepthStencilDescriptor *depth=[MTLDepthStencilDescriptor new];
    depth.depthCompareFunction=MTLCompareFunctionGreater;
    depth.depthWriteEnabled=YES;
    _depth=[device newDepthStencilStateWithDescriptor:depth];
    depth.depthWriteEnabled=NO;
    _translucent=[device newDepthStencilStateWithDescriptor:depth];
    depth.depthCompareFunction=MTLCompareFunctionEqual;
    _background=[device newDepthStencilStateWithDescriptor:depth];
    depth.depthCompareFunction=MTLCompareFunctionAlways;
    _overlay=[device newDepthStencilStateWithDescriptor:depth];
    _atlas=buildFont(device,_adv);
    _unmapped=skyTexture(device,MTLPixelFormatR8Unorm,1,1);
    return _atlas && _queue && _depth && _translucent && _background && _overlay && _shipShadow && _unmapped;
}
// Only the smooth atmospheric field is filtered. Planet silhouettes, surface
// detail, stars, the vehicle and the UI still use the full drawable.
-(BOOL)encodeSky:(id<MTLCommandBuffer>)cmd target:(id<MTLTexture>)target packet:(const Packet*)p {
    double scale=MIN(.5,1152./MAX(target.width,target.height));
    NSUInteger w=ceil(target.width*scale),h=ceil(target.height*scale);
    if(_skyView.width!=w||_skyView.height!=h){
        // The dimensions of the first texture identify the whole set.
        id<MTLTexture> view=skyTexture(_device,MTLPixelFormatRGBA16Float,w,h);
        id<MTLTexture> light=skyTexture(_device,MTLPixelFormatRGBA8Unorm,w,h);
        id<MTLTexture> cloud=skyTexture(_device,MTLPixelFormatR8Unorm,w,h);
        if(!view||!light||!cloud)return NO;
        _skyView=view;_surfaceLight=light;_skyCloud=cloud;
        _hasSky=NO;
    }
    // Active Earth clouds keep the simulation weather phase in the key.
    if(!_forceSky && _hasSky && sky_scene_equal(_skyScene,p->scene)){
        if(!_skyWriter)return YES;
        switch(_skyWriter.status){
            case MTLCommandBufferStatusCompleted:
                _skyWriter=nil;
                return YES;
            case MTLCommandBufferStatusCommitted:
            case MTLCommandBufferStatusScheduled:
                // Tracked textures on the same queue have a read-after-write
                // dependency. Do not stall the CPU for an in-flight producer.
                return YES;
            default:break; // Failed or never committed. Write the field again.
        }
    }
    id<MTLComputeCommandEncoder> enc=[cmd computeCommandEncoder];
    if(!enc)return NO;
    [enc setComputePipelineState:_shaders->_sky];
    [enc setBytes:p->scene length:sizeof(p->scene) atIndex:0];
    [enc setTexture:_shaders->_air atIndex:0];
    [enc setTexture:_skyView atIndex:1];
    [enc setTexture:_shaders->_noise atIndex:2];
    [enc setTexture:_surfaceLight atIndex:3];
    [enc setTexture:_shaders->_weather atIndex:4];
    [enc setTexture:_skyCloud atIndex:5];
    [enc setTexture:_shaders->_cirrus atIndex:6];
    dispatchGrid(enc,MTLSizeMake(w,h,1),MTLSizeMake(8,8,1));
    [enc endEncoding];
    _hasSky=!_forceSky;
    if(_hasSky)memcpy(_skyScene,p->scene,sizeof(p->scene));
    _skyWriter=_hasSky?cmd:nil;
    return YES;
}
// Secondary hulls use exactly the same poses in the sun and camera views.
-(void)drawSubmeshes:(id<MTLRenderCommandEncoder>)enc packet:(const Packet*)p
              buffer:(id<MTLBuffer>)buf flexOffset:(size_t)flexOffset casting:(BOOL)casting {
    if(!p->debrisCount)return;
    static const float straight[8]={0};
    // Keep the scene and up to 77 additional poses under Metal's
    // 4 KiB inline limit. Instances 1 through 13 belong to stage hover.
    enum { MaxRigid=77, FirstRigid=14 };
    float scene[92+MaxRigid*12];
    _Static_assert(sizeof(scene)<4096,"Inline hull poses exceed the vertex byte limit");
    memcpy(scene,p->scene,sizeof(p->scene));
    if(casting)scene[2]=-1.f;
    scene[70]=-1.f; // Only the active vessel owns the part selection.
    bool bent=p->flexCount!=0;
    for(size_t j=0;j<p->debrisCount;){
        const DebrisDraw *d=&p->debris[j];
        if(d->flexCount)[enc setVertexBuffer:buf offset:flexOffset+d->flexStart*sizeof(*p->flex) atIndex:3];
        else if(bent)[enc setVertexBytes:straight length:sizeof(straight) atIndex:3];
        bent=d->flexCount!=0;
        // Preserve draw order. A different mesh or a private pose
        // block ends the run, even if the next hull is rigid again.
        size_t run=1, bytes=sizeof(p->scene);
        if(!bent){
            while(run<MaxRigid && j+run<p->debrisCount && !d[run].flexCount
                  && d[run].first==d->first && d[run].count==d->count)run++;
        }
        if(run==1){
            memcpy(scene+56,d->pose,sizeof(d->pose));
        }else{
            for(size_t i=0;i<run;i++)memcpy(scene+92+i*12,d[i].pose,sizeof(d->pose));
            bytes+=run*sizeof(d->pose);
        }
        [enc setVertexBytes:scene length:bytes atIndex:2];
        [enc drawIndexedPrimitives:MTLPrimitiveTypeTriangle indexCount:d->count indexType:MTLIndexTypeUInt32
                       indexBuffer:_indices indexBufferOffset:sizeof(uint32_t)*d->first
                     instanceCount:run baseVertex:0 baseInstance:run==1?0:FirstRigid];
        j+=run;
    }
}

-(BOOL)encodeShipShadow:(id<MTLCommandBuffer>)cmd packet:(const Packet*)p
                 buffer:(id<MTLBuffer>)buf flexOffset:(size_t)flexOffset {
    MTLRenderPassDescriptor *pass=[MTLRenderPassDescriptor renderPassDescriptor];
    pass.colorAttachments[0].texture=_shipShadow;
    pass.colorAttachments[0].loadAction=MTLLoadActionClear;
    pass.colorAttachments[0].storeAction=MTLStoreActionStore;
    pass.colorAttachments[0].clearColor=MTLClearColorMake(0,0,0,0);
    id<MTLRenderCommandEncoder> enc=[cmd renderCommandEncoderWithDescriptor:pass];
    if(!enc)return NO;
    [enc setRenderPipelineState:_shaders->_pipelines[11]];
    [enc setVertexBuffer:_model offset:0 atIndex:0];
    static const float straight[8]={0};
    if(p->flexCount)[enc setVertexBuffer:buf offset:flexOffset atIndex:3];
    else [enc setVertexBytes:straight length:sizeof(straight) atIndex:3];
    float scene[92];
    memcpy(scene,p->scene,sizeof(scene));
    scene[2]=-1.f;
    scene[70]=-1.f;
    [enc setVertexBytes:scene length:sizeof(scene) atIndex:2];
    if(p->activeCount){
        [enc drawIndexedPrimitives:MTLPrimitiveTypeTriangle indexCount:p->activeCount
                         indexType:MTLIndexTypeUInt32 indexBuffer:_indices indexBufferOffset:0];
    }
    [self drawSubmeshes:enc packet:p buffer:buf flexOffset:flexOffset casting:YES];
    [enc endEncoding];
    return YES;
}

// A caller submitting several offscreen frames can collect their completion
// handles. Ordinary capture and recording always wait before reading pixels.
-(BOOL)render:(MTLRenderPassDescriptor*)pass drawable:(id<CAMetalDrawable>)drawable
       queued:(id<MTLCommandBuffer>*)queued {
#ifdef ASTRAL_EXPLORERS_DEV_SHADERS
    [self publishShaders];
#endif
    Packet p={0};
    FrameProfile *profile=_profile;
    FrameSample *sample=NULL;
    if(profile){
        MTLRenderPassColorAttachmentDescriptor *color=pass.colorAttachments[0];
        id<MTLTexture> scene=color.texture,depth=pass.depthAttachment.texture;
        id<MTLTexture> output=drawable?drawable.texture:(color.resolveTexture?:scene);
        if(!profile->next)NSLog(@"%@ %@ output %lux%lu, scene %lux%lu, depth %lux%lu, %lux MSAA",
            _device.name,drawable?@"drawable":@"offscreen",output.width,output.height,scene.width,
            scene.height,depth.width,depth.height,scene.sampleCount);
        if(scene.width!=PanelWidth || scene.height!=PanelHeight ||
           depth.width!=PanelWidth || depth.height!=PanelHeight ||
           output.width!=PanelWidth || output.height!=PanelHeight){
            NSLog(@"Expected 3456 x 2234 output, color and depth");
            return NO;
        }
        float dt=profile->uncapped?input.dt:1.f/60.f;
        input=(Input){.w=PanelWidth/2.,.h=PanelHeight/2.,.dt=dt,.x=-1,.y=-1};
        if((profile->mapSweep || profile->flightSweep) && profile->next>=Warmup){
            // Repeated wheel gestures include the cost of crossing mesh levels.
            input.x=864; input.y=518;
            NSUInteger step=profile->next-Warmup;
            // Flight pulls back from the rocket to a planetary view and
            // returns to its starting distance over 80 render callbacks.
            input.scroll=profile->flightSweep ? (step%80<40?-3:3) : (step%30<15?3:-3);
        }
        sample=&profile->rows[profile->next++];
        sample->callback=CACurrentMediaTime();
        if(profile->threadCPU)sample->callbackCPU=clock_gettime_nsec_np(CLOCK_THREAD_CPUTIME_ID);
        if(!drawable)sample->begin=sample->callback;
    }
    if(!_callback(_context,&input,&p,_adv))return NO;
#if TARGET_OS_IOS
    [_continuousView consumeContacts];
#else
    input.mouseDx=input.mouseDy=0;
    [_continuousView captureMouse:p.captureMouse];
#endif
    if(sample){
        if(profile->threadCPU)sample->encodedCPU=clock_gettime_nsec_np(CLOCK_THREAD_CPUTIME_ID);
        sample->encoded=CACurrentMediaTime();
        sample->patches=p.patchCount;
    }
    memset(input.hits,0,sizeof(input.hits));
    memset(input.addressEdits,0,sizeof(input.addressEdits));
    memset(input.textEdits,0,sizeof(input.textEdits));
    input.pilotChanged=false;
    input.pressed=false; input.released=false; input.rightPressed=false;input.scroll=0;
    // Commands retain these immutable buffers, so a new craft can replace both
    // without waiting for previous frames to leave the GPU.
    BOOL showModel=p.scene[34]>0 && (p.activeCount || p.debrisCount);
    if(p.patchCount && ![self useTerrain:terrain_slot(p.scene)])return NO;
    BOOL showMesh=showModel || p.portrait;
    if(showMesh && (!_albedo || p.albedoRevision!=_albedoRevision)){
#if TARGET_OS_IOS
        id<MTLCommandBuffer> last=nil;
        _albedo=texturePages(_device,_queue,p.albedo,p.albedoCount,512,&last);
        if(last)_mobileLastCommand=last;
#else
        _albedo=texturePages(_device,_queue,p.albedo,p.albedoCount,512);
#endif
        if(!_albedo)return NO;
        _albedoRevision=p.albedoRevision;
    }
    if(!p.thumbnailCount){
        _thumbnails=nil;
    }else if(!_thumbnails || p.thumbnailRevision!=_thumbnailRevision){
#if TARGET_OS_IOS
        id<MTLCommandBuffer> last=nil;
        _thumbnails=texturePages(_device,_queue,p.thumbnailPixels,p.thumbnailPages,128,&last);
        if(last)_mobileLastCommand=last;
#else
        _thumbnails=texturePages(_device,_queue,p.thumbnailPixels,p.thumbnailPages,128);
#endif
        if(!_thumbnails)return NO;
        _thumbnailRevision=p.thumbnailRevision;
    }
    if(showMesh && p.revision!=_revision){
        id<MTLBuffer> model=[_device newBufferWithBytes:p.model length:sizeof(HullVertex)*p.modelCount options:MTLResourceStorageModeShared];
        id<MTLBuffer> indices=[_device newBufferWithBytes:p.indices length:sizeof(uint32_t)*p.indexCount options:MTLResourceStorageModeShared];
        if(!model||!indices)return NO;
        _model=model;_indices=indices;
        _stageHover=0;
        // The static pavement is last in the first draw on the track.
        // Keep it opaque so early depth testing can reject covered samples.
        _courseEnd=_courseFirst=p.activeCount;
        while(_courseFirst>=3){
            const uint32_t *tri=p.indices+_courseFirst-3;
            if(p.model[tri[0]].part!=0x40000001u ||
               p.model[tri[1]].part!=0x40000001u ||
               p.model[tri[2]].part!=0x40000001u)break;
            _courseFirst-=3;
        }
        _revision=p.revision;
    }
    size_t bytes=p.shapeCount*12, split=(bytes+255)&~(size_t)255, total=split+20*p.letterCount;
    size_t terrainOffset=(total+255)&~(size_t)255, terrainBytes=p.patchCount*81*32;
    size_t treeOffset=terrainOffset+terrainBytes, spriteOffset=treeOffset+p.treeCount*32;
    // The shared pose table can outgrow Metal's 4 KiB immediate data limit.
    // Keep it in the same retired frame buffer as the terrain and UI.
    size_t flexOffset=spriteOffset+p.spriteCount*32, flexCount=p.flexCount;
    for(size_t j=0;j<p.debrisCount;j++){
        const DebrisDraw *d=&p.debris[j];
        if(d->flexCount)flexCount=MAX(flexCount,(size_t)d->flexStart+d->flexCount);
    }
    size_t effectOffset=(flexOffset+flexCount*sizeof(*p.flex)+255)&~(size_t)255;
    total=effectOffset+p.effectCount*sizeof(*p.effects);
    int idx=_next;_next=(idx+1)%3;
    dispatch_semaphore_t available=_slots[idx];
    // The CPU may replace or write only a buffer whose prior reader has retired.
    double waiting=sample && profile->threadCPU ? CACurrentMediaTime() : 0.;
    dispatch_semaphore_wait(available,DISPATCH_TIME_FOREVER);
    if(waiting)sample->slotWait=CACurrentMediaTime()-waiting;
    id<MTLBuffer> buf=_buffers[idx];
    if(!buf||buf.length<total){
        buf=[_device newBufferWithLength:MAX(262144,total+total/2) options:MTLResourceStorageModeShared];
        if(buf)_buffers[idx]=buf;
    }
    id<MTLCommandBuffer> cmd=[_queue commandBuffer];
    if(!buf||!cmd){dispatch_semaphore_signal(available);return NO;}
    if(bytes)memcpy(buf.contents,p.shapes,bytes);
    if(p.letterCount)memcpy((char*)buf.contents+split,p.letters,p.letterCount*20);
    if(terrainBytes)memcpy((char*)buf.contents+terrainOffset,p.terrain,terrainBytes);
    if(p.treeCount)memcpy((char*)buf.contents+treeOffset,p.trees,p.treeCount*32);
    if(p.spriteCount)memcpy((char*)buf.contents+spriteOffset,p.sprites,p.spriteCount*32);
    if(flexCount)memcpy((char*)buf.contents+flexOffset,p.flex,flexCount*sizeof(*p.flex));
    if(p.effectCount)memcpy((char*)buf.contents+effectOffset,p.effects,p.effectCount*sizeof(*p.effects));
    BOOL outside=p.scene[2]!=0;
    if(outside&&![self encodeSky:cmd target:pass.colorAttachments[0].texture packet:&p]){
        dispatch_semaphore_signal(available);return NO;
    }
    BOOL shadowActive=showModel && p.scene[2]==1.f && p.scene[42]>0.f;
    if(shadowActive && ![self encodeShipShadow:cmd packet:&p buffer:buf flexOffset:flexOffset]){
        dispatch_semaphore_signal(available);return NO;
    }
    if(!outside && _skyWriter){_skyWriter=nil;_hasSky=NO;}
    // Resolve the opaque scene only when a hot, visible jet needs it.
    // Preserve multisample color and reverse depth for the effects pass.
    BOOL heat=p.lights[1]>0.f;
    MTLRenderPassDescriptor *world=heat?[pass copy]:pass;
    if(heat){
        MTLRenderPassColorAttachmentDescriptor *color=world.colorAttachments[0];
        id<MTLTexture> target=color.texture;
        if(_opaqueColor.width!=target.width||_opaqueColor.height!=target.height){
            MTLTextureDescriptor *d=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:target.pixelFormat
                         width:target.width height:target.height mipmapped:NO];
            d.usage=MTLTextureUsageRenderTarget|MTLTextureUsageShaderRead;
            d.storageMode=MTLStorageModePrivate;
            _opaqueColor=[_device newTextureWithDescriptor:d];
            if(!_opaqueColor){dispatch_semaphore_signal(available);return NO;}
        }
        world.depthAttachment.storeAction=MTLStoreActionStore;
        if(_samples>1){
            color.resolveTexture=_opaqueColor;
            color.storeAction=MTLStoreActionStoreAndMultisampleResolve;
        }else{
            color.texture=_opaqueColor;
            color.storeAction=MTLStoreActionStore;
        }
    }else if(p.scene[83]==0.f)_opaqueColor=nil;
    id<MTLRenderCommandEncoder> enc=[cmd renderCommandEncoderWithDescriptor:world];
    if(!enc){dispatch_semaphore_signal(available);return NO;}
    const double width=pass.colorAttachments[0].texture.width;
    const double height=pass.colorAttachments[0].texture.height;
    MTLViewport viewport={0,0,width,height,0,1};
    if(p.portrait){
        // Reversed depth places the portrait in front of any world sample.
        viewport.zfar=.5;
        [enc setViewport:viewport];
    }
    [enc setFragmentBytes:p.scene length:sizeof(p.scene) atIndex:0];
    [enc setFragmentBytes:p.lights length:sizeof(p.lights) atIndex:1];
    [enc setFragmentTexture:outside?_skyView:_shaders->_air atIndex:0];
    [enc setFragmentTexture:outside?_surfaceLight:_shaders->_air atIndex:1];
    [enc setFragmentTexture:outside?_skyCloud:_shaders->_air atIndex:4];
    [enc setFragmentTexture:shadowActive?_shipShadow:_shaders->_air atIndex:6];
    if(p.patchCount){
        enum TerrainFamily family=terrain_family(p.terrain,p.patchCount);
        [enc setRenderPipelineState:_shaders->_pipelines[groundPipeline(family)]];
        [enc setFragmentTexture:_shaders->_noise atIndex:2];
        [enc setFragmentTexture:_shaders->_ground atIndex:3];
        [enc setFragmentTexture:_shaders->_weather atIndex:7];
        [enc setFragmentTexture:_terrainMaps[_terrain.current] atIndex:5];
        [enc setFragmentTexture:_slopes[_terrain.current] atIndex:8];
        [enc setDepthStencilState:_depth];
        [enc setVertexBuffer:buf offset:terrainOffset atIndex:0];
        float groundScene[92];
        terrain_vertex_scene(groundScene,p.scene);
        [enc setVertexBytes:groundScene length:sizeof(groundScene) atIndex:2];
        [enc drawIndexedPrimitives:MTLPrimitiveTypeTriangle indexCount:8*8*6 indexType:MTLIndexTypeUInt16
                       indexBuffer:_grid indexBufferOffset:0 instanceCount:p.patchCount];
        if(p.treeCount || p.spriteCount)[enc setVertexBytes:p.scene length:sizeof(p.scene) atIndex:2];
        if(p.treeCount){
            [enc setRenderPipelineState:_shaders->_pipelines[6]];
            [enc setVertexBuffer:buf offset:treeOffset atIndex:0];
            [enc drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:144 instanceCount:p.treeCount];
        }
        if(p.spriteCount){
            [enc setRenderPipelineState:_shaders->_pipelines[7]];
            [enc setFragmentTexture:_shaders->_trees atIndex:3];
            [enc setVertexBuffer:buf offset:spriteOffset atIndex:0];
            [enc drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:6 instanceCount:p.spriteCount];
        }
    }
    // Reversed depth leaves zero only where the sky is still visible.
    [enc setDepthStencilState:_background];
    [enc setRenderPipelineState:_shaders->_pipelines[0]];
    [enc drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
    if(showModel){
        [enc setRenderPipelineState:_shaders->_pipelines[3]];
        [enc setDepthStencilState:_depth];
        [enc setFragmentTexture:_albedo atIndex:5];
        [enc setVertexBuffer:_model offset:0 atIndex:0];
        static const float straight[8]={0};
        if(p.flexCount){
            [enc setVertexBuffer:buf offset:flexOffset atIndex:3];
        }else{
            [enc setVertexBytes:straight length:sizeof(straight) atIndex:3];
        }
        [enc setVertexBytes:p.scene length:sizeof(p.scene) atIndex:2];
        size_t hull=p.activeCount==_courseEnd?_courseFirst:p.activeCount;
        if(hull){
            [enc drawIndexedPrimitives:MTLPrimitiveTypeTriangle indexCount:hull indexType:MTLIndexTypeUInt32
                           indexBuffer:_indices indexBufferOffset:0];
        }
        // Slot 74 is the VAB staging icon's one-based logical part ID.
        // Limit the extra draw to the span of its symmetry copies. The
        // shader skips other members between them in a linked side stack.
        if(p.scene[2]==0.f && p.scene[74]>0.f){
            unsigned hover=(unsigned)p.scene[74];
            if(hover!=_stageHover){
                _stageHover=hover;
                size_t first=hull,end=0;
                for(size_t i=0;i+2<hull;i+=3){
                    const HullVertex *v=&p.model[p.indices[i]];
                    if((v->part&0xf0000000u)||v->logical!=hover-1)continue;
                    if(first==hull)first=i;
                    end=i+3;
                }
                _stageSpan=end ? NSMakeRange(first,end-first) : NSMakeRange(0,0);
            }
            if(_stageSpan.length){
                [enc drawIndexedPrimitives:MTLPrimitiveTypeTriangle indexCount:_stageSpan.length
                                 indexType:MTLIndexTypeUInt32 indexBuffer:_indices
                         indexBufferOffset:_stageSpan.location*sizeof(uint32_t)
                             instanceCount:13 baseVertex:0 baseInstance:1];
            }
        }
        if(hull<p.activeCount){
            [enc setRenderPipelineState:_shaders->_pipelines[8]];
            [enc drawIndexedPrimitives:MTLPrimitiveTypeTriangle indexCount:p.activeCount-hull indexType:MTLIndexTypeUInt32
                           indexBuffer:_indices indexBufferOffset:sizeof(uint32_t)*hull];
            [enc setRenderPipelineState:_shaders->_pipelines[3]];
        }
        [self drawSubmeshes:enc packet:&p buffer:buf flexOffset:flexOffset casting:NO];
    }
    if(heat){
        [enc endEncoding];
        if(_samples==1){
            id<MTLBlitCommandEncoder> blit=[cmd blitCommandEncoder];
            [blit copyFromTexture:_opaqueColor toTexture:pass.colorAttachments[0].texture];
            [blit endEncoding];
        }
        MTLRenderPassDescriptor *resume=[pass copy];
        resume.colorAttachments[0].loadAction=MTLLoadActionLoad;
        resume.depthAttachment.loadAction=MTLLoadActionLoad;
        enc=[cmd renderCommandEncoderWithDescriptor:resume];
        if(!enc){dispatch_semaphore_signal(available);return NO;}
        [enc setViewport:viewport];
        [enc setFragmentBytes:p.scene length:sizeof(p.scene) atIndex:0];
        [enc setFragmentBytes:p.lights length:sizeof(p.lights) atIndex:1];
    }
    if(p.effectCount){
        // Windward samples follow ordinary bursts in the shared frame buffer.
        size_t trails=0;
        while(trails<p.effectCount && p.effects[trails].kind==15)trails++;
        size_t ordinary=trails;
        while(ordinary<p.effectCount && p.effects[ordinary].kind!=6 && p.effects[ordinary].kind!=7)ordinary++;
        [enc setDepthStencilState:_translucent];
        [enc setRenderPipelineState:_shaders->_pipelines[9]];
        [enc setVertexBuffer:buf offset:effectOffset atIndex:0];
        [enc setVertexBytes:p.scene length:sizeof(p.scene) atIndex:2];
        [enc setFragmentTexture:_shaders->_noise atIndex:2];
        [enc setFragmentTexture:heat?_opaqueColor:_shaders->_air atIndex:7];
        if(heat&&ordinary>trails)[enc drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:32*6 vertexCount:6*6 instanceCount:ordinary-trails baseInstance:trails];
        if(trails)[enc drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:6 instanceCount:trails];
        if(ordinary>trails)[enc drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:32*6 instanceCount:ordinary-trails baseInstance:trails];
        if(ordinary<p.effectCount)[enc drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:12
                                               instanceCount:p.effectCount-ordinary baseInstance:ordinary];
    }
    // Draw the navball and HUD over the world without changing its depth.
    [enc setDepthStencilState:_overlay];
    if(p.scene[82]>0){
        [enc setRenderPipelineState:_shaders->_pipelines[4]];
        [enc setVertexBytes:p.scene length:sizeof(p.scene) atIndex:2];
        [enc drawPrimitives:MTLPrimitiveTypeTriangleStrip vertexStart:0 vertexCount:4];
    }
    float size[2]={input.w,input.h};
    [enc setVertexBytes:size length:sizeof(size) atIndex:1];
    // Keep icons behind later shapes such as hover cards and modal windows.
    if(p.thumbnailCount)[enc setFragmentTexture:_thumbnails atIndex:0];
    size_t first=0;
    const Portrait *portrait=p.portrait;
    for(size_t i=0;;){
        size_t end=i==p.thumbnailCount?p.shapeCount:p.thumbnails[i].before;
        bool pilot=portrait && portrait->before<=end;
        if(pilot)end=portrait->before;
        if(end>first){
            [enc setRenderPipelineState:_shaders->_pipelines[1]];
            [enc setVertexBuffer:buf offset:0 atIndex:0];
            [enc drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:first vertexCount:end-first];
        }
        if(pilot){
            const float *b=portrait->bounds;
            const double sx=width/input.w,sy=height/input.h;
            [enc setViewport:(MTLViewport){b[0]*sx,b[1]*sy,b[2]*sx,b[3]*sy,.5,1}];
            [enc setDepthStencilState:_depth];
            [enc setRenderPipelineState:_shaders->_pipelines[3]];
            [enc setFragmentTexture:_albedo atIndex:5];
            [enc setFragmentTexture:_shaders->_air atIndex:6];
            [enc setVertexBuffer:_model offset:0 atIndex:0];
            static const float straight[8]={0};
            [enc setVertexBytes:straight length:sizeof(straight) atIndex:3];
            float scene[92];
            portrait_scene(portrait,scene);
            [enc setFragmentBytes:scene length:sizeof(scene) atIndex:0];
            for(size_t j=0;j<p.portraitCount;j++){
                const DebrisDraw *d=p.portraitDraws+j;
                memcpy(scene+56,d->pose,sizeof(d->pose));
                [enc setVertexBytes:scene length:sizeof(scene) atIndex:2];
                [enc drawIndexedPrimitives:MTLPrimitiveTypeTriangle indexCount:d->count
                    indexType:MTLIndexTypeUInt32 indexBuffer:_indices indexBufferOffset:sizeof(uint32_t)*d->first];
            }
            [enc setViewport:viewport];
            [enc setDepthStencilState:_overlay];
            portrait=NULL;
        }else{
            if(i==p.thumbnailCount)break;
            [enc setRenderPipelineState:_shaders->_pipelines[10]];
            [enc setVertexBytes:p.thumbnails+i length:sizeof(Thumbnail) atIndex:0];
            [enc drawPrimitives:MTLPrimitiveTypeTriangleStrip vertexStart:0 vertexCount:4];
            i++;
        }
        first=end;
    }
    if(p.letterCount){
        [enc setRenderPipelineState:_shaders->_pipelines[2]];
        [enc setVertexBuffer:buf offset:split atIndex:0];
        [enc setFragmentTexture:_atlas atIndex:0];
        [enc drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:p.letterCount];
    }
    [enc endEncoding];
    if(sample){
        dispatch_group_enter(profile->pending);
        [cmd addCompletedHandler:^(id<MTLCommandBuffer> done){
            if(profile->threadCPU)sample->completion=CACurrentMediaTime();
            sample->gpuStart=done.GPUStartTime;
            sample->gpuEnd=done.error ? 0. : done.GPUEndTime;
            dispatch_group_leave(profile->pending);
        }];
#if !TARGET_OS_IOS
        // Presentation profiling is desktop-only. Simulator MTLDrawable
        // does not expose addPresentedHandler: or presentedTime.
        if(drawable){
            dispatch_group_enter(profile->pending);
            [drawable addPresentedHandler:^(id<MTLDrawable> shown){
                sample->presented=shown.presentedTime;
                dispatch_group_leave(profile->pending);
            }];
        }
#endif
    }
    if(drawable){
        [_continuousView trackSubmission:cmd];
        if(_presentAt)[cmd presentDrawable:drawable atTime:_presentAt];
        else [cmd presentDrawable:drawable];
    }
    // No context, input or Rust memory escapes this callback.
#ifdef ASTRAL_EXPLORERS_DEV_SHADERS
    ShaderSet *submitted=_shaders;
#endif
    [cmd addCompletedHandler:^(id<MTLCommandBuffer> done){
#ifdef ASTRAL_EXPLORERS_DEV_SHADERS
        // Keep the entire generation alive through its last use, even
        // if a replacement is published while this draw is queued.
        (void)submitted;
#endif
        dispatch_semaphore_signal(available);
        if(done.error)NSLog(@"Metal submission error: %@",done.error);
    }];
    if(sample)sample->commit=CACurrentMediaTime();
    [cmd commit];
#if TARGET_OS_IOS
    _mobileLastCommand=cmd;
#endif
    if(sample){
        if(profile->threadCPU)sample->submittedCPU=clock_gettime_nsec_np(CLOCK_THREAD_CPUTIME_ID);
        sample->submitted=CACurrentMediaTime();
    }
    if(queued){
        *queued=cmd;
    }else if(!drawable){
        [cmd waitUntilCompleted];
        if(sample)sample->finished=CACurrentMediaTime();
        return cmd.status==MTLCommandBufferStatusCompleted;
    }
    return YES;
}
-(void)mtkView:(MTKView*)view drawableSizeWillChange:(CGSize)sz{}
-(void)drawInMTKView:(MTKView*)view {
    if(_drawing||_failed||![NSThread isMainThread])return;
    if(_profile){
        if(_profile->next==_profile->count)return;
        _profile->rows[_profile->next].begin=CACurrentMediaTime();
    }
    _drawing=YES;
    @autoreleasepool{
        // On a 120 Hz panel immediate presentation can alternate between
        // one and three refreshes even when every frame is ready on time.
        // Allow one frame for work and one extra refresh for composition.
        // Advance from the prior target to keep callback jitter out of the
        // schedule. Re-anchor after a stall or a change of display.
#if TARGET_OS_IOS
        _presentAt=0.;
#else
        NSInteger rate=view.preferredFramesPerSecond;
        if(!_continuousView && rate>0 && view.window.screen.maximumFramesPerSecond==2*rate){
            double period=1./rate;
            double target=CACurrentMediaTime()+1.5*period;
            _presentAt+=period;
            if(fabs(_presentAt-target)>.5*period)_presentAt=target;
        }else _presentAt=0.;
#endif
        FrameSample *sample=_profile && _profile->threadCPU ? &_profile->rows[_profile->next] : NULL;
#if !TARGET_OS_IOS
        if(sample){
            sample->target=_presentAt;
            sample->visible=(view.window.occlusionState & NSWindowOcclusionStateVisible)!=0;
        }
#endif
        double acquiring=sample ? CACurrentMediaTime() : 0.;
        MTLRenderPassDescriptor *pass=view.currentRenderPassDescriptor;
        id<CAMetalDrawable> drawable=view.currentDrawable;
        CFTimeInterval now=CACurrentMediaTime();
        if(sample)sample->drawable=now-acquiring;
        input.dt=_last?MIN(now-_last,0.1):0.;
        _last=now;
        if(pass && drawable && view.bounds.size.width>0 && view.bounds.size.height>0){
            input.w=view.bounds.size.width; input.h=view.bounds.size.height;
#if !TARGET_OS_IOS
            // A press belongs to its event location, even if the cursor
            // moves before the next frame. Keep polling for hover and drag.
            if(input.mouseCaptured){
                input.x=input.y=-1;
            }else if(!input.pressed && !input.rightPressed && !input.hits[Middle]){
                NSPoint mouse=[view convertPoint:view.window.mouseLocationOutsideOfEventStream fromView:nil];
                input.x=mouse.x;input.y=input.h-mouse.y;
            }
#endif
            if(![self render:pass drawable:drawable queued:NULL]){
                _failed=YES;
#if TARGET_OS_IOS
                view.paused=YES;
                NSLog(@"Metal frame failed; rendering paused");
#else
                [_continuousView captureMouse:NO];
                [NSApp stop:nil];
#endif
            }
        }
    }
    _drawing=NO;
#if !TARGET_OS_IOS
    if(_failed || (_profile && _profile->next==_profile->count))_continuousView.continuous=NO;
#endif
}
#if TARGET_OS_IOS
-(void)pauseMobile:(GameView*)view {
    view.paused=YES;
    // The single queue's last committed buffer must be scheduled before
    // yielding to the background. Never submit new GPU work while inactive.
    [_mobileLastCommand waitUntilScheduled];
    _mobileLastCommand=nil;
    [view resetContacts];
    memset(input.keys,0,sizeof(input.keys));memset(input.hits,0,sizeof(input.hits));
    memset(input.textEdits,0,sizeof(input.textEdits));memset(input.addressEdits,0,sizeof(input.addressEdits));
    input.scroll=0.;_last=0.;
    // Cancel captured UI input even if the view will never get another drawable.
    if(!_drawing && !_failed){
        _drawing=YES;
        Input release={.focusLost=true,.touch={.cancelled=1}};
        Packet unused={0};
        if(!_callback(_context,&release,&unused,_adv))_failed=YES;
        _drawing=NO;
    }
}
-(void)resumeMobile:(GameView*)view {
    _continuousView=view;
    _last=0.;
    input.x=input.y=-1;
    if(!_failed)view.paused=NO;
}
#else
-(void)windowDidChangeOcclusionState:(NSNotification*)n {[_continuousView requestFrame];}
-(void)windowDidResize:(NSNotification*)n {[_continuousView requestFrame];}
-(void)applicationWillResignActive:(NSNotification*)n {[_continuousView captureMouse:NO];}
-(void)windowDidResignKey:(NSNotification*)n {
    [_continuousView captureMouse:NO];
    memset(input.textEdits,0,sizeof(input.textEdits));
    memset(input.keys,0,sizeof(input.keys));input.down=false;input.rightDown=false;input.released=true;input.pressControl=false;
    // A minimized window may not draw again for minutes. Release held
    // controls on the independent writer even without another drawable.
    if(!_profile && !_drawing && !_failed && _continuousView){
        _drawing=YES;
        Input release={.focusLost=true};
        Packet unused={0};
        if(!_callback(_context,&release,&unused,_adv)){_failed=YES;[NSApp stop:nil];}
        _drawing=NO;
    }
}
-(void)windowWillClose:(NSNotification*)n{[_continuousView captureMouse:NO];[NSApp stop:nil];}
-(NSApplicationTerminateReply)applicationShouldTerminate:(NSApplication*)sender{
    [_continuousView captureMouse:NO];
    [sender stop:nil];
    return NSTerminateCancel;
}
#endif
// Offscreen replay only. Check each resolved image against the first
// before PNG encoding. Reuse the pass and cycle the normal upload slots.
-(BOOL)verify:(MTLRenderPassDescriptor*)pass output:(id<MTLTexture>)out
      against:(const uint8_t*)reference repetitions:(NSUInteger)count {
    NSUInteger w=out.width,h=out.height,bytes=w*h*4;
    __attribute__((objc_precise_lifetime)) NSMutableData *readback=[NSMutableData dataWithLength:bytes];
    if(!readback)return NO;
    uint8_t *pixels=readback.mutableBytes;
    for(NSUInteger frame=1;frame<count;frame++) @autoreleasepool {
        if(![self render:pass drawable:nil queued:NULL])return NO;
        [out getBytes:pixels bytesPerRow:w*4 fromRegion:MTLRegionMake2D(0,0,w,h) mipmapLevel:0];
        if(!memcmp(reference,pixels,bytes))continue;
        NSUInteger first=0,changed=0;
        int worst=0;
        for(NSUInteger i=0;i<bytes;i++){
            if(reference[i]==pixels[i])continue;
            if(!changed)first=i;
            changed++;
            worst=MAX(worst,abs((int)reference[i]-pixels[i]));
        }
        NSLog(@"Replay frame %lu differs from frame 0 in %lu channels, max %d, first at (%lu,%lu) BGRA[%lu]",
              frame,changed,worst,first/4%w,first/4/w,first%4);
        return NO;
    }
    NSLog(@"%lu identical %lux%lu replay frames at %lux MSAA",count,w,h,_samples);
    return YES;
}
-(BOOL)capture:(NSString*)path surface:(Surface)surface repetitions:(NSUInteger)repetitions{
    NSUInteger w=surface.width,h=surface.height;
    input.w=surface.pointsWide;input.h=surface.pointsHigh;input.x=-1;input.y=-1;
    MTLTextureDescriptor *d=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatBGRA8Unorm width:w height:h mipmapped:NO];
    d.storageMode=MTLStorageModeShared;
    d.usage=MTLTextureUsageRenderTarget;
    id<MTLTexture> dest=[_device newTextureWithDescriptor:d];
    MTLRenderPassDescriptor *pass=[MTLRenderPassDescriptor renderPassDescriptor];
    MTLRenderPassColorAttachmentDescriptor *c=pass.colorAttachments[0];
    c.loadAction=MTLLoadActionDontCare;
    if(_samples>1){
        d.textureType=MTLTextureType2DMultisample;d.sampleCount=_samples;d.storageMode=MTLStorageModePrivate;
        c.texture=[_device newTextureWithDescriptor:d];c.resolveTexture=dest;
        c.storeAction=MTLStoreActionMultisampleResolve;
    }else{c.texture=dest;c.storeAction=MTLStoreActionStore;}
    d.pixelFormat=MTLPixelFormatDepth32Float;
    d.storageMode=MTLStorageModePrivate;
    pass.depthAttachment.texture=[_device newTextureWithDescriptor:d];
    pass.depthAttachment.clearDepth=0.;
    pass.depthAttachment.loadAction=MTLLoadActionClear;
    pass.depthAttachment.storeAction=MTLStoreActionDontCare;
    if(!c.texture||!dest||!pass.depthAttachment.texture)return NO;
    do {
        @autoreleasepool {if(![self render:pass drawable:nil queued:NULL])return NO;}
    } while(_profile && _profile->next<_profile->count);
    const char *report=_profile ? NULL : getenv("ASTRAL_EXPLORERS_FIRST_FRAME");
    if(report){
        // The offscreen render waits for successful GPU completion.
        // Report before PNG readback, color conversion and encoding.
        fprintf(stderr,"ASTRAL_EXPLORERS_FIRST_FRAME %llu\n",(unsigned long long)kl_resident_bytes());
        fflush(stderr);
    }
    if(_profile && ![_profile report])return NO;
    CGColorSpaceRef colors=CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGContextRef ctx=CGBitmapContextCreate(NULL,w,h,8,w*4,colors,kCGBitmapByteOrder32Little|kCGImageAlphaPremultipliedFirst);
    CGColorSpaceRelease(colors);
    if(!ctx)return NO;
    [dest getBytes:CGBitmapContextGetData(ctx) bytesPerRow:w*4 fromRegion:MTLRegionMake2D(0,0,w,h) mipmapLevel:0];
    if(repetitions>1 && ![self verify:pass output:dest against:CGBitmapContextGetData(ctx) repetitions:repetitions]){
        CGContextRelease(ctx);
        return NO;
    }
    if(report && !strcmp(report,"bgra")){
        // Optional raw readback for the restart supervisor. Only the
        // supervisor requests this binary stream on standard output.
        size_t bytes=w*h*4;
        if(fwrite(CGBitmapContextGetData(ctx),1,bytes,stdout)!=bytes || fflush(stdout)){
            CGContextRelease(ctx);
            return NO;
        }
    }
    CGImageRef image=CGBitmapContextCreateImage(ctx);
    CGImageDestinationRef file=CGImageDestinationCreateWithURL((__bridge CFURLRef)[NSURL fileURLWithPath:path],CFSTR("public.png"),1,NULL);
    BOOL ok=NO;
    if(image && file){CGImageDestinationAddImage(file,image,NULL);ok=CGImageDestinationFinalize(file);}
    if(file)CFRelease(file);if(image)CGImageRelease(image);CGContextRelease(ctx);
    return ok;
}
@end

#if TARGET_OS_IOS
#import "ios_app.h"
#else
// Optional control for paced profiles. Leave drawing and the presentation
// schedule unchanged while a second window covers the benchmark.
static void profileOcclusion(NSWindow *window) {
    const char *arg=getenv("ASTRAL_EXPLORERS_PROFILE_COVER");
    if(!arg || strcmp(arg,"1"))return;
    NSRect rect=window.frame;
    NSWindow *cover=[[NSWindow alloc]initWithContentRect:rect styleMask:NSWindowStyleMaskBorderless
        backing:NSBackingStoreBuffered defer:NO];
    cover.releasedWhenClosed=NO;
    cover.backgroundColor=NSColor.darkGrayColor;
    NSTextField *label=[NSTextField labelWithString:@"Astral Explorers   ·   Testing window occlusion"];
    label.font=[NSFont systemFontOfSize:24. weight:NSFontWeightMedium];
    label.textColor=NSColor.whiteColor;
    [label sizeToFit];
    label.frameOrigin=NSMakePoint((rect.size.width-label.frame.size.width)*.5,rect.size.height*.5);
    [cover.contentView addSubview:label];
    [NSTimer scheduledTimerWithTimeInterval:1.5 repeats:NO block:^(NSTimer *timer){
        if(!window.visible)return;
        [cover orderFront:nil];
        [NSTimer scheduledTimerWithTimeInterval:2.0 repeats:NO block:^(NSTimer *timer){
            [cover orderOut:nil];
        }];
    }];
}

bool kl_run_with_assets(void *ctx,Callback callback,const char *title,Surface *surface,uint32_t mode,const RenderAssets *assets){
    @autoreleasepool {
        if(![NSThread isMainThread])return false;
        NSUInteger repetitions=1;
        const char *repeat=getenv("ASTRAL_EXPLORERS_VERIFY_REPLAY");
        if(repeat){
            char *tail;
            long n=strtol(repeat,&tail,10);
            if(mode!=ReplayOutput || getenv("ASTRAL_EXPLORERS_PROFILE") || *tail || n<2 || n>36000){
                NSLog(@"ASTRAL_EXPLORERS_VERIFY_REPLAY needs --replay-frame, 2 to 36000 frames and no ASTRAL_EXPLORERS_PROFILE");
                return false;
            }
            repetitions=(NSUInteger)n;
        }
        id<MTLDevice> device=MTLCreateSystemDefaultDevice();
        if(!device){NSLog(@"No Metal device available");return false;}
        NSUInteger samples=[device supportsTextureSampleCount:4]?4:1;
        Renderer *renderer=[Renderer new];
        if(![renderer setup:device shader:[NSString stringWithUTF8String:assets->shader] cb:callback host:ctx samples:samples]
           || ![renderer loadTerrain:assets])return false;
        // Fixed-frame comparisons measure a full render on every iteration.
        renderer->_forceSky=mode==ReplayOutput;
        NSString *name=[NSString stringWithUTF8String:title];
        FrameProfile *profile=nil;
        if(mode!=WindowOutput){
            const char *panel=getenv("ASTRAL_EXPLORERS_PANEL");
            if(getenv("ASTRAL_EXPLORERS_PROFILE")){
                profile=[FrameProfile new];
                if(!profile)return false;
                renderer->_profile=profile;
            }
            if(profile || (mode==CaptureOutput && panel && !strcmp(panel,"1"))){
                if(mode==ReplayOutput && (surface->width!=PanelWidth || surface->height!=PanelHeight ||
                     surface->pointsWide!=PanelWidth/2.f || surface->pointsHigh!=PanelHeight/2.f)){
                    NSLog(@"Full-panel profiling requires a full-panel recording");
                    return false;
                }
                *surface=(Surface){PanelWidth,PanelHeight,PanelWidth/2.f,PanelHeight/2.f};
            }
            if(!profile || !profile->present)return [renderer capture:name surface:*surface repetitions:repetitions];
        }
        NSApplication *app=[NSApplication sharedApplication];
        [app setActivationPolicy:NSApplicationActivationPolicyRegular];
        app.delegate=renderer;
        NSMenu *menu=[NSMenu new];
        NSMenuItem *appItem=[NSMenuItem new];[menu addItem:appItem];
        NSMenu *submenu=[NSMenu new];
#ifdef ASTRAL_EXPLORERS_DEV_SHADERS
        NSString *root=NSProcessInfo.processInfo.environment[@"ASTRAL_EXPLORERS_SHADER_DIR"];
        if(!profile && root.length){
            renderer->_shaderDirectory=root;
            NSMenuItem *reload=[submenu addItemWithTitle:@"Reload Shaders"
                    action:@selector(reloadShaders:) keyEquivalent:@"r"];
            reload.target=renderer;
            reload.keyEquivalentModifierMask=NSEventModifierFlagCommand|NSEventModifierFlagOption;
            [submenu addItem:NSMenuItem.separatorItem];
        }
#endif
        [submenu addItemWithTitle:@"Quit Astral Explorers" action:@selector(terminate:) keyEquivalent:@"q"];
        appItem.submenu=submenu;app.mainMenu=menu;
        NSRect bounds=NSScreen.mainScreen.visibleFrame;
        NSRect rect=NSMakeRect(0,0,MIN(surface->width,bounds.size.width-24),MIN(surface->height,bounds.size.height-48));
        NSWindowStyleMask style=NSWindowStyleMaskTitled|NSWindowStyleMaskClosable|NSWindowStyleMaskMiniaturizable|NSWindowStyleMaskResizable;
        if(profile){
            NSScreen *screen=NSScreen.mainScreen;
            for(NSScreen *candidate in NSScreen.screens){
                if(CGDisplayIsBuiltin([candidate.deviceDescription[@"NSScreenNumber"] unsignedIntValue])){
                    screen=candidate;
                    break;
                }
            }
            if(!screen)return false;
            rect=screen.frame;
            style=NSWindowStyleMaskBorderless;
            CGDirectDisplayID display=[screen.deviceDescription[@"NSScreenNumber"] unsignedIntValue];
            NSLog(@"%@ %.0f x %.0f points @ %.2fx, up to %ld fps, display %@, %@",
                  screen.localizedName,rect.size.width,rect.size.height,screen.backingScaleFactor,
                  (long)screen.maximumFramesPerSecond,CGDisplayIsAsleep(display)?@"asleep":@"awake",
                  profile->uncapped?@"uncapped":@"paced");
        }
        NSWindow *window=[[NSWindow alloc]initWithContentRect:rect styleMask:style backing:NSBackingStoreBuffered defer:NO];
        window.releasedWhenClosed=NO;
        window.title=name;
        window.contentMinSize=NSMakeSize(1050,680);
        GameView *view=[[GameView alloc]initWithFrame:rect device:device];
        if(!profile){
            view.controls=&renderer->input;
            [view registerForDraggedTypes:@[NSPasteboardTypeFileURL]];
        }
        if(samples==1)view.framebufferOnly=NO; // 1x distortion copies to the drawable.
        if(@available(macOS 13.0,*))view.depthStencilStorageMode=MTLStorageModePrivate;
        view.clearDepth=0.;
        view.depthStencilPixelFormat=MTLPixelFormatDepth32Float;
        view.colorPixelFormat=MTLPixelFormatBGRA8Unorm;view.sampleCount=samples;
        if(!profile || profile->uncapped){
            view.paused=YES;
            view.enableSetNeedsDisplay=NO;
            ((CAMetalLayer *)view.layer).displaySyncEnabled=NO;
            renderer->_continuousView=view;
        }else{
            // Preserve the reproducible, half-refresh benchmark.
            view.preferredFramesPerSecond=60;
        }
        view.delegate=renderer; window.delegate=renderer;
        window.contentView=view;
        NSTimer *watchdog=nil;
        if(profile){
            view.autoResizeDrawable=NO;
            view.drawableSize=CGSizeMake(PanelWidth,PanelHeight);
            // Drain both GPU completion and drawable presentation while the
            // main loop is still live. A missing drawable must not hang a run.
            __block NSUInteger previous=0;
            __block double progress=CACurrentMediaTime();
            watchdog=[NSTimer scheduledTimerWithTimeInterval:.1 repeats:YES block:^(NSTimer *timer){
                if(previous!=profile->next){
                    previous=profile->next;
                    progress=CACurrentMediaTime();
                }
                if((previous==profile->count && !dispatch_group_wait(profile->pending,DISPATCH_TIME_NOW))
                   || CACurrentMediaTime()-progress>5.){
                    [app stop:nil];
                    [app postEvent:[NSEvent otherEventWithType:NSEventTypeApplicationDefined location:NSZeroPoint
                        modifierFlags:0 timestamp:0 windowNumber:0 context:nil subtype:0 data1:0 data2:0] atStart:NO];
                }
            }];
        }else [window center];
        [window makeKeyAndOrderFront:nil];[window makeFirstResponder:view];
        [app activateIgnoringOtherApps:YES];
        if(profile && !profile->uncapped)profileOcclusion(window);
        if(renderer->_continuousView){
            view.continuous=YES;
            [view requestFrame];
        }
        @try {[app run];}
        @finally {[view captureMouse:NO];}
        [watchdog invalidate];
        view.continuous=NO;
        renderer->_continuousView=nil;
        view.paused=YES;view.delegate=nil;view.controls=NULL;window.delegate=nil;app.delegate=nil;
#ifdef ASTRAL_EXPLORERS_DEV_SHADERS
        renderer->_shaderDirectory=nil;
        renderer->_pending=nil;
#endif
        [window orderOut:nil];
        return !renderer.failed && (!profile || [profile report]);
    }
}

#endif // TARGET_OS_IOS
