// T08. Use the production Metal queue, shaders, upload ring and draw code.
// The fixture owns its pass attachments so it can check two frames after
// both have been submitted, even on a machine with the display asleep.
#import "../../native/host.m"

static void require(BOOL ok,const char *where){
    if(!ok){fprintf(stderr,"Metal turnover failed at %s\n",where);exit(1);}
}

typedef struct {
    float view[3],normal[3],material;
    int16_t biome;
    uint16_t cover;
} Ground;
typedef struct {float x,y;uint32_t color;} HudVertex;
_Static_assert(sizeof(Ground)==32 && sizeof(HudVertex)==12,"fixture layout");
enum { Four=256+4*81*sizeof(Ground), Five=256+5*81*sizeof(Ground) };
typedef struct {
    Packet data;
    Ground tiles[5][81];
    HudVertex hud[3];
    HullVertex hull[6];
    uint32_t indices[3];
} Fixture;

static bool readFrame(void *ctx,const Input *input,Packet *out,const float *adv){
    (void)input;(void)adv;
    *out=((Fixture*)ctx)->data;
    return true;
}

// Six disjoint 16-pixel squares, each at a distinct power-of-two depth.
// Show the first five or just the last. The HUD overlaps the hull.
static void prepare(Renderer *r,NSUInteger width,BOOL five,uint64_t revision){
    Fixture *frame=r->_context;
    r->input.w=width;r->input.h=96;
    memset(frame,0,sizeof(*frame));
    Packet *p=&frame->data;
    float *s=p->scene;
    s[0]=width;s[1]=96;s[2]=1;s[8]=s[12]=s[13]=12000;s[9]=600000;
    s[25]=s[26]=s[30]=s[40]=s[43]=s[47]=s[51]=s[53]=s[55]=1;
    s[59]=s[63]=s[67]=1;s[34]=128;s[35]=12000000;
    p->terrain=frame->tiles;p->patchCount=five?5:1;
    for(size_t i=0;i<p->patchCount;i++){
        int slot=five?(int)i:5;
        float z=1<<slot;
        for(int j=0;j<81;j++){
            float x=8+32*slot+2*(j%9),y=12+2*(j/9);
            frame->tiles[i][j]=(Ground){{x*z/128,-y*z/128,z},{0,0,-1},.4f,-32767,0};
        }
    }
    p->revision=revision;p->model=frame->hull;p->indices=frame->indices;
    p->modelCount=6;p->activeCount=p->indexCount=3;
    p->shapes=frame->hud;p->shapeCount=3;
    for(int j=0;j<3;j++){
        int index=(five?0:3)+j;
        float z=five?2:4;
        float x=(five?8:88)+(j==1?40:0),y=48+(j==2?40:0);
        frame->hull[index]=(HullVertex){{x*z/128,-y*z/128,z},{0,0,-1},0xf78b23ff,0,0,0};
        frame->indices[j]=index;
        frame->hud[j]=(HudVertex){x,y,five?0x214395ff:0x749b23ff};
    }
}

#import "targets.h"

static void check(MTLRenderPassDescriptor *pass,BOOL five){
    id<MTLTexture> depth=pass.depthAttachment.resolveTexture?:pass.depthAttachment.texture;
    id<MTLTexture> color=pass.colorAttachments[0].resolveTexture?:pass.colorAttachments[0].texture;
    int width=(int)depth.width;
    float *z=malloc(width*96*sizeof(float));
    require(z!=NULL,"readback allocation");
    [depth getBytes:z bytesPerRow:width*sizeof(float) fromRegion:MTLRegionMake2D(0,0,width,96) mipmapLevel:0];
    int left=five?8:88;
    for(int y=0;y<96;y++)for(int x=0;x<width;x++){
        float expected=0;
        if(y>=12 && y<28 && x>=8 && (x-8)%32<16){
            int slot=(x-8)/32;
            if(five?slot<5:slot==5)expected=.1f/(1<<slot);
        }
        if(x>=left && y>=48){
            int edge=x-left+y-48;
            if(edge==39)continue; // triangle edge crosses pixel
            if(edge<39)expected=five?.05f:.025f;
        }
        if(z[y*width+x]!=expected){
            fprintf(stderr,"depth (%d,%d) got %g expected %g\n",x,y,z[y*width+x],expected);
            exit(1);
        }
    }
    free(z);
    unsigned char bgra[4];
    [color getBytes:bgra bytesPerRow:4 fromRegion:MTLRegionMake2D(left+5,53,1,1) mipmapLevel:0];
    require(!memcmp(bgra,five?"\x95\x43\x21\xff":"\x23\x9b\x74\xff",4),"overlay color");
}

// Substitute only the renderer's allocator. All command encoding and
// submission still use the original queue on the real device.
@interface AllocationFailure : NSObject {
@public id<MTLDevice> device;
    int failBuffer,failTexture;
}
@end
@implementation AllocationFailure
-(id<MTLBuffer>)newBufferWithBytes:(const void*)bytes length:(NSUInteger)length options:(MTLResourceOptions)opts{
    return --failBuffer==0?nil:[device newBufferWithBytes:bytes length:length options:opts];
}
-(id<MTLBuffer>)newBufferWithLength:(NSUInteger)length options:(MTLResourceOptions)opts{
    return --failBuffer==0?nil:[device newBufferWithLength:length options:opts];
}
-(id<MTLTexture>)newTextureWithDescriptor:(MTLTextureDescriptor*)desc{
    return --failTexture==0?nil:[device newTextureWithDescriptor:desc];
}
@end

static void faults(Renderer *r,Fixture *frame,MTLRenderPassDescriptor *pass){
    AllocationFailure *bad=[AllocationFailure new];
    bad->device=r->_device;
    r->_device=(id<MTLDevice>)bad;
    id<MTLBuffer> model=r->_model,indices=r->_indices;
    id<MTLTexture> view=r->_skyView,light=r->_surfaceLight,cloud=r->_skyCloud;
    uint64_t revision=r->_revision;
    prepare(r,224,NO,revision+1);
    for(int i=1;i<=2;i++){
        bad->failBuffer=i;
        require(![r render:pass drawable:nil queued:NULL],"model allocation rejection");
        require(r->_revision==revision && r->_model==model && r->_indices==indices,"model pair");
    }
    // Use the third slot while the first two still have readers.
    int slot=r->_next;
    id<MTLBuffer> small=r->_buffers[slot];
    prepare(r,224,NO,revision);
    frame->data.patchCount=5;
    bad->failBuffer=1;
    require(![r render:pass drawable:nil queued:NULL],"upload allocation rejection");
    require(r->_buffers[slot]==small,"original upload capacity");
    require(dispatch_semaphore_wait(r->_slots[slot],DISPATCH_TIME_NOW)==0,"upload slot returned");
    dispatch_semaphore_signal(r->_slots[slot]);
    // Only test the texture reservation. No command should be submitted.
    for(int i=1;i<=3;i++){
        bad->failTexture=i;
        id<MTLCommandBuffer> cmd=[r->_queue commandBuffer];
        require(![r encodeSky:cmd target:pass.colorAttachments[0].texture packet:&frame->data],"resize rejection");
        require(r->_skyView==view && r->_surfaceLight==light && r->_skyCloud==cloud,"old sky set");
    }
    r->_device=bad->device;
}

static NSData *readColor(MTLRenderPassDescriptor *pass){
    id<MTLTexture> out=pass.colorAttachments[0].resolveTexture?:pass.colorAttachments[0].texture;
    NSMutableData *bytes=[NSMutableData dataWithLength:out.width*out.height*4];
    [out getBytes:bytes.mutableBytes bytesPerRow:4*out.width
       fromRegion:MTLRegionMake2D(0,0,out.width,out.height) mipmapLevel:0];
    return bytes;
}

static void bursts(Renderer *r,Packet *p,MTLRenderPassDescriptor *pass){
    NSData *before=readColor(pass);
    // Project at (18,22) behind the nearest terrain square. The fireball
    // extends into clear sky and must never cover the center of the tile.
    Effect burst={{1.125f,-1.375f,8.f},.09f,{0,1,0},.74f,{1,0,0},1.f,0,237};
    p->effects=&burst;p->effectCount=1;
    require([r render:pass drawable:nil queued:NULL],"explosion");
    check(pass,YES); // no shared depth writes and HUD stays in front
    NSData *flame=readColor(pass);
    size_t offset=4*(pass.colorAttachments[0].texture.width*20+16);
    require(![before isEqual:flame] &&
            !memcmp((const char*)before.bytes+offset,(const char*)flame.bytes+offset,4),"effect depth");
    burst.center[0]=5;burst.center[1]=-3;
    burst.kind=1;burst.air=0;
    require([r render:pass drawable:nil queued:NULL],"dry fragments");
    NSData *dry=readColor(pass);
    require(![before isEqual:dry],"chips in vacuum");
    burst.kind=2;
    require([r render:pass drawable:nil queued:NULL],"sparks");
    NSData *sparks=readColor(pass);
    require(![before isEqual:sparks] && ![dry isEqual:sparks],"distinct scrape");
    burst.age=.33f;
    require([r render:pass drawable:nil queued:NULL] && [before isEqual:readColor(pass)],"spark expiry");
    burst.kind=3;burst.age=.12f;
    require([r render:pass drawable:nil queued:NULL],"tank fire");
    NSData *fire=readColor(pass);
    require(![before isEqual:fire],"flame in vacuum");
    burst.kind=4;
    require([r render:pass drawable:nil queued:NULL],"leak");
    NSData *mist=readColor(pass);
    require(![before isEqual:mist] && ![fire isEqual:mist],"cold vent in vacuum");
    burst.age=.46f;
    require([r render:pass drawable:nil queued:NULL] && [before isEqual:readColor(pass)],"vent expiry");
    burst.kind=3;
    require([r render:pass drawable:nil queued:NULL] && [before isEqual:readColor(pass)],"no vacuum smoke");
    burst.air=1;
    require([r render:pass drawable:nil queued:NULL] && ![before isEqual:readColor(pass)],"trailing smoke");
    burst.age=.61f;
    require([r render:pass drawable:nil queued:NULL] && [before isEqual:readColor(pass)],"smoke expiry");
    p->effects=NULL;p->effectCount=0;
}

static void skyChanges(Renderer *r,Packet *p,MTLRenderPassDescriptor *a){
    id<MTLTexture> target=a.colorAttachments[0].texture;
    NSData *day=readColor(a);
    // A nil command buffer cannot encode a compute pass. This succeeds
    // only when the previously submitted field is already usable.
    for(size_t i=0;i<sizeof(p->scene)/sizeof(float);i++){
        float old=p->scene[i];
        p->scene[i]=old==0?1:0;
        BOOL hit=[r encodeSky:nil target:target packet:p];
        require(hit==(i==7),"sky uniform dependency");
        p->scene[i]=old;
    }
    p->scene[40]=-1;
    id<MTLCommandBuffer> abandoned=[r->_queue commandBuffer];
    require([r encodeSky:abandoned target:target packet:p],"encode without submitting");
    require(![r encodeSky:nil target:target packet:p],"reject unsubmitted sky");

    MTLRenderPassDescriptor *b=passFor(r,target.width,96);
    id<MTLSharedEvent> start=[r->_device newSharedEvent];
    id<MTLCommandBuffer> gate=[r->_queue commandBuffer];
    [gate encodeWaitForEvent:start value:1];
    [gate commit];
    id<MTLCommandBuffer> first=nil,second=nil;
    require([r render:a drawable:nil queued:&first],"night sky");
    p->scene[7]+=1;
    require([r render:b drawable:nil queued:&second],"reuse queued sky");
    require(r->_skyWriter==first,"single sky producer for two submissions");
    start.signaledValue=1;
    [second waitUntilCompleted];
    require(first.status==MTLCommandBufferStatusCompleted && second.status==MTLCommandBufferStatusCompleted,
            "queued sky completion");
    NSData *night=readColor(a);
    require(![day isEqual:night] && [night isEqual:readColor(b)],"lighting change and queued readback");
    require([r render:b drawable:nil queued:NULL],"reuse after completion");
    require(!r->_skyWriter && [night isEqual:readColor(b)],"completed sky readback");
    r->_forceSky=YES;
    require(![r encodeSky:nil target:target packet:p],"full replay pass");
    require([r render:b drawable:nil queued:NULL],"forced recompute");
    require([night isEqual:readColor(b)],"cached and fresh sky agree");
}

// Use the last physical transform of a pose table larger than the
// immediate-data limit. A truncated slot or count moves the entire triangle.
static void largePoseTable(Renderer *r,Fixture *frame,MTLRenderPassDescriptor *pass){
    prepare(r,224,YES,r->_revision+1);
    enum { Members=513 };
    float poses[Members+1][8]={0};
    poses[0][7]=Members;
    poses[Members][3]=1;
    poses[Members][4]=1;
    frame->data.flex=poses;
    frame->data.flexCount=Members+1;
    for(int i=0;i<3;i++){
        frame->hull[i].slot=Members-1;
        frame->hull[i].position[0]-=1;
    }
    require([r render:pass drawable:nil queued:NULL],"large pose table");
    check(pass,YES);
}

// Two flat-colour maps. Only the second is green in the lower left.
// A tiled UV of (-.75,.75) must resolve that quadrant on both MSAA paths.
static void diffuseLayers(Renderer *r,Fixture *frame,MTLRenderPassDescriptor *pass){
    NSMutableData *pages=[NSMutableData dataWithLength:2*512*512*4];
    uint8_t *rgba=pages.mutableBytes;
    for(int i=0;i<2*512*512;i++){
        bool green=i>=512*512 && i%512<256 && (i/512)%512>=256;
        rgba[4*i+green]=255;
    }
    prepare(r,224,YES,r->_revision+1);
    Packet *p=&frame->data;
    p->albedo=rgba;p->albedoCount=2;p->albedoRevision=1;
    p->shapeCount=0;
    for(int page=2;page>0;page--){
        for(int i=0;i<3;i++){
            frame->hull[i].part=(1u<<24)|(page<<8);
            frame->hull[i].color=(768u<<16)|(uint16_t)-768;
        }
        p->revision++;
        require([r render:pass drawable:nil queued:NULL],"hull diffuse draw");
        NSData *out=readColor(pass);
        const uint8_t *bgra=(const uint8_t *)out.bytes+4*(224*53+13);
        require(page==2 ? bgra[1]>bgra[2]+32 : bgra[2]>bgra[1]+32,"hull layer, repeat and UV");
    }
}

// Paint one thumbnail below the HUD triangle and one above. Change the
// visible set without touching the craft or the geometry of the UI.
static void thumbnailLayers(Renderer *r,Fixture *frame,MTLRenderPassDescriptor *pass){
    prepare(r,224,YES,r->_revision+1);
    Packet *p=&frame->data;
    Thumbnail tiles[]={{8,48,32,0,0},{8,48,16,3,1}};
    enum { Page=128*128*4 };
    NSMutableData *pixels=[NSMutableData dataWithLength:2*Page];
    uint8_t *rgba=pixels.mutableBytes;
    p->thumbnails=tiles;p->thumbnailCount=2;
    p->thumbnailPixels=rgba;p->thumbnailPages=2;
    for(int i=0;i<Page;i+=4){
        rgba[i+1]=rgba[i+3]=255;
        if(i<Page/2)rgba[Page+i]=rgba[Page+i+3]=128;
    }
    for(int draw=0;draw<2;draw++){
        p->thumbnailRevision++;
        require([r render:pass drawable:nil queued:NULL],"thumbnail draw");
        NSData *out=readColor(pass);
        const uint8_t *bgra=out.bytes;
        const uint8_t *top=bgra+4*(224*53+13);
        require(!memcmp(bgra+4*(224*76+36),"\x00\xff\x00\xff",4),"thumbnail below HUD");
        require(!memcmp(bgra+4*(224*60+13),"\x95\x43\x21\xff",4),"thumbnail transparency and orientation");
        int red=draw?16:144;
        require(abs(top[2]-red)<=1 && abs(top[1]-33)<=1 && abs(top[0]-74)<=1,
                "premultiplied thumbnail above HUD and page replacement");
        for(int i=Page;i<Page*2;i+=4)rgba[i]=0;
    }
}

static unsigned fills;
static SlopeLayout testSlopes(uint32_t body,uint8_t *out,size_t size){
    if(body>2)return (SlopeLayout){0};
    unsigned channels=body==2?4:2;
    if(out){
        require(size==(16*8+8*4)*channels,"slope pyramid capacity");
        memset(out,body+1,16*8*channels);
        memset(out+16*8*channels,body+8,8*4*channels);
        fills++;
    }
    return (SlopeLayout){16,channels};
}

static id<MTLTexture> selectSlopes(Renderer *r,unsigned body){
    require([r useTerrain:body],"select terrain pair");
    return r->_slopes[r->_terrain.current];
}

static void terrainTextures(Renderer *r){
    uint8_t rgba[160*4],gray[160],rg[160*2];
    memset(rgba,45,sizeof(rgba));memset(gray,15,sizeof(gray));memset(gray+128,28,32);
    for(unsigned i=0;i<160;i++){
        rg[2*i]=i<128?24:39;
        rg[2*i+1]=i<128?80:120;
    }
    TerrainImage images[]={{rgba,0,16,4,sizeof(rgba)},{gray,1,16,1,sizeof(gray)},{rg,2,16,2,sizeof(rg)}};
    RenderAssets assets={.images=images,.count=3,.slopes=testSlopes};
    fills=0;
    images[2].body=0;
    require(![r loadTerrain:&assets],"reject duplicate terrain before drawing");
    images[2].body=TerrainSlots;
    require(![r loadTerrain:&assets],"reject invalid terrain ID");
    images[2].body=2;images[2].bytes--;
    require(![r loadTerrain:&assets],"reject a truncated pyramid");
    images[2].bytes++;
    images[2].channels=3;images[2].bytes=160*3;
    require(![r loadTerrain:&assets],"reject RGB surface");
    images[2].channels=2;images[2].bytes=sizeof(rg);
    require([r loadTerrain:&assets],"terrain source table");
    for(unsigned i=0;i<TerrainResident;i++)
        require(!r->_terrainMaps[i] && !r->_slopes[i] && !fills,"no eager globe textures");
    id<MTLTexture> primary=selectSlopes(r,0),land=r->_terrainMaps[r->_terrain.current];
    id<MTLTexture> target=selectSlopes(r,1),grayMap=r->_terrainMaps[r->_terrain.current];
    unsigned older=r->_terrain.current;
    require(primary && target && primary!=target && fills==2,"first two slope uploads");
    require(land.pixelFormat==MTLPixelFormatRGBA8Unorm && grayMap.pixelFormat==MTLPixelFormatR8Unorm,
            "independent surface formats");
    require(selectSlopes(r,0)==primary && selectSlopes(r,0)==primary && fills==2 &&
            r->_terrainMaps[r->_terrain.current]==land,
            "return to flight without upload");
    AllocationFailure *bad=[AllocationFailure new];
    bad->device=r->_device;r->_device=(id<MTLDevice>)bad;
    for(int i=1;i<=2;i++){
        bad->failTexture=i;
        require(![r useTerrain:2],"terrain allocation rejection");
        require(r->_terrain.current!=older && r->_terrain.tag[older]==2 &&
                r->_terrainMaps[older]==grayMap && r->_slopes[older]==target,"preserve older pair on failure");
    }
    r->_device=bad->device;
    require(selectSlopes(r,1)==target && selectSlopes(r,0)==primary && fills==3,"failed miss retains both");
    id<MTLTexture> survey=selectSlopes(r,2),rgMap=r->_terrainMaps[r->_terrain.current];
    require(rgMap.pixelFormat==MTLPixelFormatRG8Unorm && rgMap.mipmapLevelCount==2,"RG surface levels");
    require(survey && selectSlopes(r,0)==primary && fills==4,"replace map only");
    require(survey.pixelFormat==MTLPixelFormatRGBA8Unorm,"global and local slope pairs");
    uint8_t local[8*4*4];
    [survey getBytes:local bytesPerRow:8*4 fromRegion:MTLRegionMake2D(0,0,8,4) mipmapLevel:1];
    for(unsigned i=0;i<sizeof(local);i++)require(local[i]==10,"second survey level");
    require(selectSlopes(r,1)!=target && r->_terrainMaps[r->_terrain.current]!=grayMap &&
            fills==5,"evicted pair uploads again");
    require(selectSlopes(r,3)==r->_unmapped && r->_terrainMaps[r->_terrain.current]==r->_unmapped &&
            fills==5,"unmapped body clears both textures");
    // Still-held command resources remain readable after eviction.
    uint8_t pixels[16*8*2];
    require(target.pixelFormat==MTLPixelFormatRG8Unorm && target.mipmapLevelCount==2,"RG slope levels");
    for(unsigned level=0;level<2;level++){
        unsigned w=16>>level;
        [grayMap getBytes:pixels bytesPerRow:w fromRegion:MTLRegionMake2D(0,0,w,w/2) mipmapLevel:level];
        require(!memcmp(pixels,gray+(level?128:0),w*w/2),"retained albedo pixels");
        [rgMap getBytes:pixels bytesPerRow:w*2 fromRegion:MTLRegionMake2D(0,0,w,w/2) mipmapLevel:level];
        require(!memcmp(pixels,rg+(level?256:0),w*w),"retained tone and coverage pixels");
        [target getBytes:pixels bytesPerRow:w*2 fromRegion:MTLRegionMake2D(0,0,w,w/2)
             mipmapLevel:level];
        for(unsigned i=0;i<w*w;i++)require(pixels[i]==(level?9:2),"retained slope pixels");
    }
    assets.count=0;
    require([r loadTerrain:&assets] && selectSlopes(r,0)!=r->_unmapped &&
            r->_terrainMaps[r->_terrain.current]==r->_unmapped,"slopes alone");
    assets.count=1;assets.slopes=NULL;
    require([r loadTerrain:&assets] && selectSlopes(r,0)==r->_unmapped &&
            r->_terrainMaps[r->_terrain.current].width==16,"image alone");
    require([r loadTerrain:NULL],"release borrowed fixture data");
}

static void exercise(id<MTLDevice> dev,NSString *code,NSUInteger samples){
    Fixture frame;
    Renderer *r=[Renderer new];
    require([r setup:dev shader:code cb:readFrame host:&frame samples:samples],"renderer setup");
    for(int i=0;i<3;i++){
        r->_buffers[i]=[dev newBufferWithLength:Four options:MTLResourceStorageModeShared];
        require(r->_buffers[i].length==Four,"initial four-slot capacity");
    }
    MTLRenderPassDescriptor *a=passFor(r,192,96),*b=passFor(r,208,96),*c=passFor(r,224,96);
    // An explicit GPU wait prevents a lucky early completion from hiding
    // a premature buffer reuse. Never depend on dispatch timing or sleeps.
    id<MTLSharedEvent> start=[dev newSharedEvent];
    id<MTLCommandBuffer> gate=[r->_queue commandBuffer];
    require(start && gate,"GPU gate");
    [gate encodeWaitForEvent:start value:1];
    [gate commit];
    id<MTLCommandBuffer> first=nil,second=nil;
    prepare(r,192,YES,1);
    require([r render:a drawable:nil queued:&first],"five visible");
    require(r->_buffers[0].length>=Five,"capacity growth");
    prepare(r,208,NO,2);
    require([r render:b drawable:nil queued:&second],"one visible");
    require(r->_buffers[1].length==Four,"no growth on shrink");
    require(r->_skyView.width==104 && r->_surfaceLight.width==104 && r->_skyCloud.width==104,"resize");
    faults(r,&frame,c);
    memset(&frame,0xa5,sizeof(frame));
    for(int i=0;i<2;i++)
        require(dispatch_semaphore_wait(r->_slots[i],DISPATCH_TIME_NOW)!=0,"slot still in use");
    start.signaledValue=1;
    [first waitUntilCompleted];[second waitUntilCompleted];
    require(first.status==MTLCommandBufferStatusCompleted && second.status==MTLCommandBufferStatusCompleted,
            "in-flight completion");
    check(a,YES);check(b,NO);
    // Wrap the ring. Reuse the grown slot with just one patch, retry
    // the resize and draw the previous model after the failed allocation.
    for(int i=0;i<6;i++) @autoreleasepool {
        BOOL five=i%2;
        prepare(r,224,five,2+i);
        require([r render:c drawable:nil queued:NULL],"retry after failed reservation");
        require(r->_skyView.width==112 && r->_surfaceLight.width==112 && r->_skyCloud.width==112,"new sky set");
        check(c,five);
    }
    skyChanges(r,&frame.data,c);
    bursts(r,&frame.data,c);
    largePoseTable(r,&frame,c);
    diffuseLayers(r,&frame,c);
    thumbnailLayers(r,&frame,c);
    terrainTextures(r);
    fprintf(stderr,"%lux MSAA: 5 then 1 in flight, 6 allocation failures, 6 ring reuses, sky, effect and texture checks passed\n",samples);
}

int main(int argc,char **argv){
    @autoreleasepool {
        alarm(30); // Bound deadlocks in the intentionally blocked queue.
        require(argc==2,"shader argument");
        NSString *shader=[NSString stringWithContentsOfFile:@(argv[1]) encoding:NSUTF8StringEncoding error:NULL];
        id<MTLDevice> dev=MTLCreateSystemDefaultDevice();
        require(shader && dev,"shader and device");
        exercise(dev,shader,1);
        if([dev supportsTextureSampleCount:4])exercise(dev,shader,4);
    }
    return 0;
}
