# iOS/iPadOS neutral Metal qualification

**Status: prepared source and host-independent checks only; Apple SDK, compiler,
physical hardware and UIKit presentation are untested in the Linux checkout.**
Baseline reviewed: b557e6e387e850e6e4d33ca3e562e1ef1697439e. This is a
separate diagnostic, not a new game entry point or an iOS port claim.
The primary host/build work is separate. No game or simulation is linked;
the diagnostic uses a fixed celestial display, texture resources and
an asymmetric colored marker.

## Port boundaries and blockers at the reviewed baseline

| Area | Exact blocker or dependency | Qualification/mitigation |
| --- | --- | --- |
| Rust/native SDK | build.rs accepts desktop macOS, Linux, Windows only; bare clang builds Objective-C sources for its host by default. | Use distinct iOS device and simulator Rust/SDK targets in build integration; never use macOS SDK just because both CPU architectures are ARM64. Build a signed device app and separately build the simulator. |
| Desktop host | native/host.m imports Cocoa and relies on AppKit NSApplication, NSWindow, NSEvent, drag/drop and NSFont; Cocoa in the linker list is not an iOS framework. | Native UIKit/MetalKit lifecycle and CoreText/UIFont atlas adapter are host tasks. Foundation, CoreGraphics, Metal and ImageIO are shared APIs; compile against iOS SDK to verify availability. No AppKit headers/symbols or desktop event loop on iOS. |
| SDL alternative | native/vulkan/host.c creates the named "vulkan" device, requests SPIR-V only and uses that shader-format binding layout; not a mobile Metal backend. | SDL3 supports iOS Metal (not this Vulkan configuration); MSL/metallib needs SDL's resource-slot convention, not the direct Metal host's indices. The direct shared Metal path avoids replacing this adapter. See [SDL iOS setup](https://wiki.libsdl.org/SDL3/README-ios), [GPU device](https://wiki.libsdl.org/SDL3/SDL_CreateGPUDevice), [graphics bindings](https://wiki.libsdl.org/SDL3/SDL_CreateGPUShader) and [compute bindings](https://wiki.libsdl.org/SDL3/SDL_CreateGPUComputePipeline). |
| Shader source | src/platform.rs concatenates ordered MSL strings; native/shader_set.h calls newLibraryWithSource. Kernel source files share types/functions; compiling each in isolation doesn't reproduce that source unit. | Keep exact order and compile for target SDK/OS; do not translate all shaders just to accommodate UIKit. For startup evaluation compare runtime MSL with an SDK-targeted precompiled library using same source/device, not a previous macOS metallib. [Apple Metal libraries](https://developer.apple.com/documentation/metal/metal-libraries), [precompiling libraries](https://developer.apple.com/documentation/metal/building-a-shader-library-by-precompiling-source-files). |
| GPU feature floor | Production uses nonuniform dispatchThreads even for odd-sized sky targets and writes cube textures for visual weather/ice. Apple's feature table puts both at Apple4; combined MSAA store/resolve is Apple3. API availability or an iOS version alone isn't GPU capability. | Conservatively require Apple4+ on actual iOS device before allocating renderer; do not infer support only from OS version or simulator. This probe accepts Mac2 on macOS; other hardware not covered. See [Apple feature-set table (Oct 2026)](https://developer.apple.com/metal/Metal-Feature-Set-Tables.pdf) and [nonuniform dispatch guidance](https://developer.apple.com/documentation/metal/calculating-threadgroup-and-grid-sizes). |
| Asset files | Makefile packages desktop Contents/Resources/parts.toml plus art files, and src/craft/catalog/load.rs recognizes the macOS layout. iOS uses a flat app bundle and sandboxed writable locations instead. | Preserve exact relative references and read-only resource identity in iOS bundle, keep mutable files outside it. Use actual Bundle resource location supplied by host. Verify all resource files before signing and after installing; no source-checkout fallback in distributed app. |
| Layout/orientation | Desktop points and drawable pixels are separately represented by Surface; existing desktop minimum layout isn't a phone guarantee. UIKit window sizes and safe areas can change independently. | Use actual MTKView.drawableSize and logical view bounds, update insets after attachment and rotation/resizing; check consistent hit regions in safe area without forcing full-screen size. [MetalKit drawable size](https://developer.apple.com/documentation/MetalKit/MTKView/drawableSize), [UIView safe area](https://developer.apple.com/documentation/uikit/uiview/safeareainsets). Apple's [TN3192](https://developer.apple.com/documentation/technotes/tn3192-migrating-your-app-from-the-deprecated-uirequiresfullscreen-key) notes newer iPadOS removes the old full-screen compatibility assumption. |
| UIKit lifecycle | AppKit's blocking loop/window ownership isn't iOS scene lifecycle. Offscreen replay success alone can't establish presentation or app recovery. | Create scenes and adapt layout; suspend rendering when a drawable is unavailable/backgrounded and retire in-flight resources before destruction; foreground/resizing must revalidate field sizes and atlas lifetime. [UIKit scene lifecycle](https://developer.apple.com/documentation/technotes/tn3187-migrating-to-the-uikit-scene-based-life-cycle), [iPad multitasking](https://developer.apple.com/documentation/uikit/multitasking-on-ipad-mac-and-apple-vision-pro). |

Selected Metal texture formats are covered by Apple-family tables, but actual
allocations, sampling, texture writes and command completion must still be
checked. The source-level floor is not a guaranteed list of compatible
iPhones/iPads. Require a declared OS minimum and actual device capabilities.

### Source-reviewed memory bounds, not measured on iOS

The native neutral sky field uses three textures (RGBA16Float, RGBA8Unorm,
R8Unorm: 13 bytes/texel) and the current min(0.5,1152/max(drawableWidth,
drawableHeight)) scale, rounded up per axis. 1440×900 therefore allocates
720×450 fields, 4,212,000 active bytes; 2048×2732 allocates 864×1152,
12,939,264 active bytes. Real private GPU allocations include driver padding,
residency/retirement and other textures. The full-resolution 4× BGRA8 and
D32 attachments alone at 2048×2732 each contain 89,522,176 active sample
bytes, plus resolve and other resources. This is not a device RSS estimate.
On lower-memory mobile hardware measure actual warm and resize peaks; a
1×/render scale fallback should be an explicit quality decision, never a
silent claim of desktop parity.

The source git tree contains 88 numbered RGBA files totaling 92,274,688 B,
4,392,980 B model.aem files, 16,317 B seam metadata and 6,895 B mapping
manifest. These are on-disk packaging counts, not proof that all pages
would be resident. Mipmaps add about one-third of raw texture bytes.
Keep asset loading bounded to required visible resources. Verify byte
identity and relative paths; don't package author previews or regenerate art.

## Diagnostic source and exact planned checks

make_source.py combines the first three existing Metal scene-source files
(atmosphere.metal, clouds.metal, sky.metal) in production order and adds an
independent test-only suffix with generic fill/sample/marker shaders.
It neither copies nor modifies any other application shader or host path.

probe.m uses Foundation and Metal only and contains callable
AENeutralMetalProbe(device, library). The caller must build only the neutral
library above. On actual Apple hardware it checks:

1. Runtime family and each compute pipeline, including actual bakeAir,
   bakeClouds, bakeWeather, bakeCirrus, skyView. Require 64-thread groups
   and successful command completion. Exact sizes/formats: table R16Float
   256×128; two RG8Unorm 96³ volumes, seven mips; RGBA8Unorm cube 256²,
   nine mips; RG8Unorm cube 512², ten mips; RGBA8Unorm 512×384 sheet with
   four mips; two synthetic shared 512² RGBA texture array slices with
   ten mips. Ground/sheet/array content is simple synthetic color, not
   a test of actual tree/model art or a stock asset. Sample bounded
   normalized actual bake values and exact flat synthetic last-mip colors
   after generating mipmaps. Not quality validation of all atmospheric rays.
2. Fixed 92-word neutral chart scenes. Run a deliberately empty field
   (atmosphere far behind camera) and require **every** output texel to be
   byte-exact zero sky, black-alpha-one ground light, cloud transmission one
   in production Metal field formats. A visible Earth control at odd 65×47
   field size must instead produce a finite, nondefault result.
   Alternate landscape 1440×900 and portrait 2048×2732 physical dimensions
   and return to first size. The test allocates disposable new texture
   sets, not production sky cache; no cache-residency claim.
3. Generic 64×48 offscreen BGRA8/D32 render at 1× and supported 4×. One
   asymmetric red marker on green background, reverse-depth greater,
   followed by a second pass loading color/depth and attempting a lower
   depth blue mark. Marker remains red; three mirrored locations and base
   stay green. Exercise combined store/resolve at 4× and exact shared-buffer
   readback via padded-row blit. Device that lacks 4× explicitly 1× only.

All GPU command-buffer statuses are checked. A missing resource/entry
point, failed submit, nonfinite/incorrect field or wrong BGRA sentinel
must return failure. No performance/FPS assertion and no physical display
claim from these offscreen metric checks.

## Portable checks actually executed

    python3 -B benchmarks/sky/qualification/ios-neutral-metal/test_source.py -v
    python3 -B benchmarks/sky/qualification/ios-neutral-metal/make_source.py /tmp/Probe.metal

Four Python tests passed on Linux x86_64: deterministic exact source assembly
and expected kernel entry uniqueness, missing-source error, field dimensions
and analytic empty-camera margin, asymmetrical interior marker coordinates.
Generated neutral source 38,431 bytes, SHA256
1305366c16414d28268d9f8b50df583398826aae0024478169cff0da8ef6ac8a.
Neither Apple compiler nor Apple GPU is installed. No actual Metal
compilation or shader dispatch is claimed from Python checks.

## Apple SDK and hardware steps not yet executed

Use Xcode with selected Apple SDKs and Metal toolchain; recent releases may
require a separate Metal component ([official setup](https://developer.apple.com/documentation/xcode/downloading-and-installing-additional-xcode-components)).
On macOS the standalone diagnostic (no UIKit window) can be tried first:

    dir=benchmarks/sky/qualification/ios-neutral-metal
    python3 -B "$dir/make_source.py" /tmp/Probe.metal
    xcrun --sdk macosx clang -fobjc-arc -O2 -Wall -Wextra \
      -DAE_NEUTRAL_METAL_STANDALONE -framework Foundation -framework Metal \
      "$dir/probe.m" -o /tmp/ae-neutral-metal
    MTL_DEBUG_LAYER=1 /tmp/ae-neutral-metal /tmp/Probe.metal

A clean macOS run is a development check, **not** iOS certification. For
the iOS target, add probe.m and probe.h to a disposable Apple developer
test app (no standalone macro), and put generated Probe.metal in that
app's bundle resources as source, or in its Metal compilation build phase
with the app's **iOS deployment target** and target SDK to produce the
diagnostic library. If compiling manually, use xcrun for iphoneos or
iphonesimulator SDK as appropriate and corresponding deployment target;
see the [Apple compiler commands](https://developer.apple.com/documentation/metal/building-a-shader-library-by-precompiling-source-files).
Do not reuse macOS or simulator library outputs for device packaging.

Run the following in a dedicated developer test view or XCTest host after
foreground entry (never normal game startup), with Metal API Validation
enabled in Xcode scheme. Runtime-source control:

    id<MTLDevice> device=MTLCreateSystemDefaultDevice();
    NSError *error=nil;
    NSURL *url=[[NSBundle mainBundle] URLForResource:@"Probe" withExtension:@"metal"];
    NSString *source=url?[NSString stringWithContentsOfURL:url
                          encoding:NSUTF8StringEncoding error:&error]:nil;
    id<MTLLibrary> library=source?[device newLibraryWithSource:source
                                             options:nil error:&error]:nil;
    BOOL ok=AENeutralMetalProbe(device,library);
    NSLog(@"neutral diagnostic finished: %d, %@",ok,error);

For the separate offline compilation check, put generated source into
the disposable target's Metal compile build phase (only diagnostic
shader content), then replace library loading with
[device newDefaultLibrary] in that temporary app. Test physical iPhone
and physical iPad, including older supported Apple GPU if declared;
separately test simulator and macOS, and record failures rather than
generalize. Save device model, OS build, Xcode build, SDK, compilation
mode, command-buffer statuses and console output. Test 1× and 4× where
advertised. The test blocks synchronously, not part of interactive loop.

### Actual host presentation and asset follow-up

After host integration independently compiles/signs on an authorized Mac:

- Verify a neutral static map scene or neutral UI display only, with no
  simulation advancing. Record logical bounds, drawable dimensions,
  scale, actual MSAA count and safe-area insets. Check same physical
  orientation and same-packet readback before and after background/foreground,
  camera cut, viewport resize and orientation change. Stable readbacks
  should be identical per same backend/device; don't assume cross-device
  exact floats or matching macOS PNG encoding.
- iPhone in both landscape orientations if supported; iPad landscape,
  portrait, narrow split window and dynamic resize, on-device notch/home
  indicator and external display if supported. Confirm labels and menu
  content remain inside effective safe area, taps match logical draw
  positions and no hidden interactive elements beneath system UI. Do not
  equate native pixels and UIKit points. Use a neutral marker/control
  fixture. Test cancellation on interruption.
- Rotate/rescale during two or more submitted frames; background and
  foreground without input; nil drawable and resize to zero gracefully;
  memory pressure and resource release during repeated neutral views.
  Verify no old texture dimensions, stale frame or retained GPU resource
  leak. Record peak memory and GPU command errors if available, not FPS
  from this synchronous probe.
- Check installed app's read-only resource paths and byte hashes of stock
  package files against staged source manifest, including every relative
  texture/model/art metadata path. If packaged resource is missing,
  report specific missing item rather than fall through to developer
  checkout path. Verify mutable scratch/data uses writable app container,
  not signed bundle. Do not claim asset qualification from synthetic array.
- Existing Linux/Metal neutral capture evidence can be reused as reference
  material, but iOS test must have observed result and lifecycle behavior.
  No claim of full T08 completion from this neutral diagnostic.
