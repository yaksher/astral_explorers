// Exercise the AppKit view used by the app, including its ordered text buffer.
#import "../../../native/host.m"
#include <assert.h>

static NSEvent *event(NSEventType type, NSString *base, NSString *text,
                      unsigned short code, NSEventModifierFlags flags) {
    return [NSEvent keyEventWithType:type location:NSZeroPoint modifierFlags:flags
        timestamp:0 windowNumber:0 context:nil characters:text
        charactersIgnoringModifiers:base isARepeat:NO keyCode:code];
}

int main(void) {
    @autoreleasepool {
        Input input = {0};
        GameView *view = [[GameView alloc] initWithFrame:NSZeroRect device:nil];
        view.controls = &input;
        assert(AltA == 141 && AltR == 142 && ControlDelete == 149);
        for (unsigned i = 0; i < 2; ++i) {
            unsigned short code = i ? 117 : 51;
            for (unsigned ctrl = 0; ctrl < 2; ++ctrl) {
                [view keyDown:event(NSEventTypeKeyDown, @"\177", @"\177", code,
                                    ctrl ? NSEventModifierFlagControl : 0)];
                [view keyUp:event(NSEventTypeKeyUp, @"\177", @"\177", code, 0)];
                assert(input.hits[i ? 127 : 8] && input.hits[ControlDelete] == ctrl);
                memset(&input, 0, sizeof(input));
            }
        }
        for (unsigned alt = 0; alt < 2; ++alt) {
            NSEvent *click = [NSEvent mouseEventWithType:NSEventTypeLeftMouseDown
                location:NSZeroPoint modifierFlags:alt ? NSEventModifierFlagOption : NSEventModifierFlagControl
                timestamp:0 windowNumber:0 context:nil eventNumber:0 clickCount:1 pressure:1];
            [view mouseDown:click];
            [view flagsChanged:event(NSEventTypeFlagsChanged, @"", @"", 58, 0)];
            assert(input.pressed && input.hits[OptionClick] == alt && input.pressControl == !alt);
            memset(&input, 0, sizeof(input));
        }
        for (NSString *base in @[@"a", @"r"]) {
            BOOL axial = [base isEqualToString:@"a"];
            unsigned short code = axial ? 0 : 15;
            unsigned edge = axial ? AltA : AltR;
            NSString *text = axial ? @"å" : @"®";
            [view keyDown:event(NSEventTypeKeyDown, base, text, code, NSEventModifierFlagOption)];
            [view keyUp:event(NSEventTypeKeyUp, base, base, code, 0)];
            assert(input.hits[edge] && input.hits[axial ? 'A' : 'R']);
            assert(strcmp((const char *)input.textEdits, text.UTF8String) == 0);
            memset(&input, 0, sizeof(input));
            [view keyDown:event(NSEventTypeKeyDown, base, base, code, 0)];
            assert(input.hits[axial ? 'A' : 'R'] && !input.hits[edge]);
            assert(strcmp((const char *)input.textEdits, base.UTF8String) == 0);
            memset(&input, 0, sizeof(input));
        }
    }
    return 0;
}
