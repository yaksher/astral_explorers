// Input adapter for the UIKit MTKView. View coordinates are already points
// (not native pixels), in the same safe-area-local top-left plane as the UI.
@interface GameView : MTKView <UIKeyInput> {
    TouchState _touchState;
    CGSize _lastBounds;
}
@property(nonatomic,assign) Input *controls;
-(void)resetContacts;
-(void)consumeContacts;
-(void)trackSubmission:(id<MTLCommandBuffer>)command;
@end
@implementation GameView
-(void)layoutSubviews {
    [super layoutSubviews];
    CGSize now=self.bounds.size;
    if(!CGSizeEqualToSize(now,_lastBounds)){
        [self resetContacts];
        _lastBounds=now;
    }
}
-(BOOL)canBecomeFirstResponder{return YES;}
-(BOOL)hasText{return YES;} // allow delete for a field managed by Rust
-(UIKeyboardType)keyboardType{return UIKeyboardTypeDefault;}
-(UITextAutocorrectionType)autocorrectionType{return UITextAutocorrectionTypeNo;}
-(UITextAutocapitalizationType)autocapitalizationType{return UITextAutocapitalizationTypeNone;}
-(UITextSpellCheckingType)spellCheckingType{return UITextSpellCheckingTypeNo;}
-(void)insertText:(NSString*)text {
    if(!_controls)return;
    const char *bytes=text.UTF8String;
    if(!bytes)return;
    size_t cap=sizeof(_controls->textEdits);
    size_t used=strnlen((char*)_controls->textEdits,cap),count=strlen(bytes);
    if(!count || count>cap-used)return; // preserve whole UTF-8 sequences
    if(count==1 && (bytes[0]=='\n' || bytes[0]=='\r')){
        _controls->textEdits[used]=13;
        _controls->hits[13]=1;
    }else{
        // Text is committed through the same bounded editor queue. Reject
        // control bytes in a paste rather than interpreting them as edits.
        for(size_t j=0;j<count;j++)if((uint8_t)bytes[j]<32)return;
        memcpy(_controls->textEdits+used,bytes,count);
    }
}
-(void)deleteBackward {
    if(!_controls)return;
    size_t cap=sizeof(_controls->textEdits);
    size_t used=strnlen((char*)_controls->textEdits,cap);
    if(used<cap)_controls->textEdits[used]=8;
}
-(void)resetContacts {
    if(!_controls)return;
    touch_reset(&_touchState,&_controls->touch);
    _controls->down=_controls->pressed=_controls->released=false;
    _controls->rightDown=_controls->rightPressed=_controls->pressControl=false;
    _controls->x=_controls->y=-1;
}
-(void)consumeContacts {
    if(_controls){
        touch_consumed(&_touchState,&_controls->touch);
    }
}
-(void)trackSubmission:(id<MTLCommandBuffer>)command {
    // UIKit's paced MTKView drives frames; the existing renderer's bounded
    // upload-ring semaphores are sufficient. No extra handler or dispatch.
    (void)command;
}
-(void)collectTouches:(NSSet<UITouch*>*)touches phase:(uint32_t)phase {
    if(!_controls)return;
    for(UITouch *touch in touches){
        CGPoint p=[touch locationInView:self];
        // Rust derives both gestures and the ordinary UI pointer from the
        // ordered contact batch, even for a press and release between draws.
        touch_event(&_touchState,&_controls->touch,
            (uintptr_t)(__bridge void*)touch,(float)p.x,(float)p.y,phase);
    }
}
-(void)touchesBegan:(NSSet<UITouch*>*)touches withEvent:(UIEvent*)event {
    [self collectTouches:touches phase:TouchDown];
}
-(void)touchesMoved:(NSSet<UITouch*>*)touches withEvent:(UIEvent*)event {
    [self collectTouches:touches phase:TouchMove];
}
-(void)touchesEnded:(NSSet<UITouch*>*)touches withEvent:(UIEvent*)event {
    [self collectTouches:touches phase:TouchUp];
}
-(void)touchesCancelled:(NSSet<UITouch*>*)touches withEvent:(UIEvent*)event {
    [self collectTouches:touches phase:TouchCancel];
}
@end
