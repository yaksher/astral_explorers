// Single-window UIKit scene. The synchronous Rust kl_run_with_assets borrow lives for the
// entire UIApplicationMain invocation, including disconnect/reconnect.
static void *mobileContext;
static Callback mobileCallback;
static NSString *mobileShader;
static const RenderAssets *mobileAssets;

@interface AstralViewController : UIViewController
@property(nonatomic,strong) GameView *game;
@property(nonatomic,strong) UIButton *keyboardButton;
@end
@implementation AstralViewController
-(void)loadView {
    self.view=[UIView new];
    self.view.backgroundColor=UIColor.blackColor;
}
-(void)attachGame:(GameView*)game {
    self.game=game;
    UIView *root=self.view;
    UILayoutGuide *safe=root.safeAreaLayoutGuide;
    // Explicit, accessible way to enter text without showing a keyboard on
    // every touch. The keyboard occupies its own toolbar, outside the game.
    UIButton *keyboard=[UIButton buttonWithType:UIButtonTypeSystem];
    [keyboard setTitle:@"Keyboard" forState:UIControlStateNormal];
    keyboard.accessibilityLabel=@"Show or hide keyboard";
    keyboard.tintColor=UIColor.whiteColor;
    self.keyboardButton=keyboard;
    [keyboard addTarget:self action:@selector(toggleKeyboard) forControlEvents:UIControlEventTouchUpInside];
    keyboard.translatesAutoresizingMaskIntoConstraints=NO;
    game.translatesAutoresizingMaskIntoConstraints=NO;
    [root addSubview:keyboard];[root addSubview:game];
    NSLayoutConstraint *bottom=[game.bottomAnchor constraintEqualToAnchor:root.keyboardLayoutGuide.topAnchor];
    bottom.priority=UILayoutPriorityDefaultHigh;
    [NSLayoutConstraint activateConstraints:@[
        [keyboard.topAnchor constraintEqualToAnchor:safe.topAnchor],
        [keyboard.trailingAnchor constraintEqualToAnchor:safe.trailingAnchor constant:-12],
        [keyboard.heightAnchor constraintEqualToConstant:44],
        [keyboard.widthAnchor constraintGreaterThanOrEqualToConstant:88],
        [game.topAnchor constraintEqualToAnchor:keyboard.bottomAnchor],
        [game.leadingAnchor constraintEqualToAnchor:safe.leadingAnchor],
        [game.trailingAnchor constraintEqualToAnchor:safe.trailingAnchor],
        // When docked, the software keyboard reduces the actual drawable
        // layout rather than obscuring the game or changing pointer scale.
        [game.heightAnchor constraintGreaterThanOrEqualToConstant:0],
        bottom,
    ]];
}
-(void)toggleKeyboard {
    if(self.game.isFirstResponder)[self.game resignFirstResponder];
    else [self.game becomeFirstResponder];
}
-(void)showFailure:(NSString*)message {
    UILabel *label=[UILabel new];
    label.translatesAutoresizingMaskIntoConstraints=NO;
    label.text=message;label.numberOfLines=0;label.textAlignment=NSTextAlignmentCenter;
    label.textColor=UIColor.whiteColor;
    [self.view addSubview:label];
    UILayoutGuide *safe=self.view.safeAreaLayoutGuide;
    [NSLayoutConstraint activateConstraints:@[
        [label.leadingAnchor constraintEqualToAnchor:safe.leadingAnchor constant:20],
        [label.trailingAnchor constraintEqualToAnchor:safe.trailingAnchor constant:-20],
        [label.centerYAnchor constraintEqualToAnchor:safe.centerYAnchor],
    ]];
}
@end

@interface AstralSceneDelegate : UIResponder <UIWindowSceneDelegate>
@property(nonatomic,strong) UIWindow *window;
@property(nonatomic,strong) Renderer *renderer;
@property(nonatomic,strong) AstralViewController *controller;
@property(nonatomic,assign) BOOL active;
@end
@implementation AstralSceneDelegate
-(void)scene:(UIScene*)scene willConnectToSession:(UISceneSession*)session
    options:(UISceneConnectionOptions*)options {
    if(![scene isKindOfClass:UIWindowScene.class])return;
    // UIApplicationSupportsMultipleScenes is false. No second renderer can
    // ever borrow this one Rust host concurrently.
    UIWindow *window=[[UIWindow alloc]initWithWindowScene:(UIWindowScene*)scene];
    AstralViewController *controller=[AstralViewController new];
    self.window=window;self.controller=controller;
    window.rootViewController=controller;
    [window makeKeyAndVisible];
    id<MTLDevice> device=MTLCreateSystemDefaultDevice();
#if TARGET_OS_SIMULATOR
    // Simulator may expose an older Metal family even on Apple Silicon.
    // Avoid combined multisample store/resolve as well as cube writes.
    if(!device){
        [controller showFailure:@"Metal is unavailable in this simulator."];
        return;
    }
    NSUInteger samples=1;
#else
    if(!device || ![device supportsFamily:MTLGPUFamilyApple4]){
        [controller showFailure:@"This renderer requires a Metal Apple4 or newer GPU."];
        return;
    }
    NSUInteger samples=[device supportsTextureSampleCount:4]?4:1;
#endif
    Renderer *renderer=[Renderer new];
    if(![renderer setup:device shader:mobileShader cb:mobileCallback host:mobileContext samples:samples]
       || ![renderer loadTerrain:mobileAssets]){
        [controller showFailure:@"Could not initialize the Metal renderer. See the device log."];
        return;
    }
    self.renderer=renderer;
    GameView *view=[[GameView alloc]initWithFrame:CGRectZero device:device];
    view.controls=&renderer->input;
    renderer->input.x=renderer->input.y=-1;
    view.multipleTouchEnabled=YES;
    view.paused=YES;view.enableSetNeedsDisplay=NO;
    view.preferredFramesPerSecond=60;
    view.autoResizeDrawable=YES;
    if(samples==1)view.framebufferOnly=NO;
    view.depthStencilStorageMode=MTLStorageModePrivate;
    view.clearDepth=0.;
    view.depthStencilPixelFormat=MTLPixelFormatDepth32Float;
    view.colorPixelFormat=MTLPixelFormatBGRA8Unorm;
    view.sampleCount=samples;view.delegate=renderer;
    [controller attachGame:view];
}
-(void)sceneDidBecomeActive:(UIScene*)scene {
    if(!self.renderer || self.active)return;
    self.active=YES;
    [self.renderer resumeMobile:self.controller.game];
}
-(void)stopScene {
    if(!self.active)return;
    self.active=NO;
    [self.controller.game resignFirstResponder];
    [self.renderer pauseMobile:self.controller.game];
}
-(void)sceneWillResignActive:(UIScene*)scene {[self stopScene];}
-(void)sceneDidEnterBackground:(UIScene*)scene {[self stopScene];}
-(void)sceneDidDisconnect:(UIScene*)scene {
    [self stopScene];
    self.controller.game.paused=YES;
    self.controller.game.delegate=nil;
    self.controller.game.controls=NULL;
    self.controller=nil;self.renderer=nil;self.window=nil;
}
@end

@interface AstralAppDelegate : UIResponder <UIApplicationDelegate>
@end
@implementation AstralAppDelegate
@end

bool kl_run_with_assets(void *ctx,Callback callback,const char *title,Surface *surface,uint32_t mode,const RenderAssets *assets){
    @autoreleasepool {
        // A mobile app is scene-driven; desktop CLI capture/profiling is not
        // exposed through this host. No background execution mode is enabled.
        if(![NSThread isMainThread] || mode!=WindowOutput)return false;
        (void)title;(void)surface;
        mobileContext=ctx;mobileCallback=callback;
        mobileAssets=assets;
        mobileShader=[NSString stringWithUTF8String:assets->shader];
        if(!mobileShader)return false;
        char executable[]="astral-explorers";
        char *argv[]={executable,NULL};
        int status=UIApplicationMain(1,argv,nil,NSStringFromClass(AstralAppDelegate.class));
        // Normally UIKit never returns. If it does, no scene may retain
        // callbacks borrowing the Rust host after this return.
        mobileContext=NULL;mobileCallback=NULL;mobileShader=nil;mobileAssets=NULL;
        return status==0;
    }
}
