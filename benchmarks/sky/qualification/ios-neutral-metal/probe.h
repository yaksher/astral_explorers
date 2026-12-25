#pragma once
#import <Foundation/Foundation.h>
#import <Metal/Metal.h>

// Call from a temporary developer/test app in foreground, with Metal API
// validation enabled. Diagnostic only; it waits synchronously for GPU work.
BOOL AENeutralMetalProbe(id<MTLDevice> device, id<MTLLibrary> library);
