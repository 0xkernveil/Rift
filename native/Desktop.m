#import "Desktop.h"
#import <Carbon/Carbon.h>
#import <IOKit/hidsystem/IOLLEvent.h>
#import <QuartzCore/QuartzCore.h>

// Physical Apple key codes -> PC Set 1. Bit 8 represents the E0 prefix.
// Send physical positions so the keyboard layout selected on Windows applies.
enum { Extended = 0x100 };
static const uint16_t Scan[128] = {
    [kVK_Escape] = 0x01,
    [kVK_ANSI_1] = 0x02,
    [kVK_ANSI_2] = 0x03,
    [kVK_ANSI_3] = 0x04,
    [kVK_ANSI_4] = 0x05,
    [kVK_ANSI_5] = 0x06,
    [kVK_ANSI_6] = 0x07,
    [kVK_ANSI_7] = 0x08,
    [kVK_ANSI_8] = 0x09,
    [kVK_ANSI_9] = 0x0a,
    [kVK_ANSI_0] = 0x0b,
    [kVK_ANSI_Minus] = 0x0c,
    [kVK_ANSI_Equal] = 0x0d,
    [kVK_Delete] = 0x0e,
    [kVK_Tab] = 0x0f,
    [kVK_ANSI_Q] = 0x10,
    [kVK_ANSI_W] = 0x11,
    [kVK_ANSI_E] = 0x12,
    [kVK_ANSI_R] = 0x13,
    [kVK_ANSI_T] = 0x14,
    [kVK_ANSI_Y] = 0x15,
    [kVK_ANSI_U] = 0x16,
    [kVK_ANSI_I] = 0x17,
    [kVK_ANSI_O] = 0x18,
    [kVK_ANSI_P] = 0x19,
    [kVK_ANSI_LeftBracket] = 0x1a,
    [kVK_ANSI_RightBracket] = 0x1b,
    [kVK_Return] = 0x1c,
    [kVK_Control] = 0x1d,
    [kVK_ANSI_A] = 0x1e,
    [kVK_ANSI_S] = 0x1f,
    [kVK_ANSI_D] = 0x20,
    [kVK_ANSI_F] = 0x21,
    [kVK_ANSI_G] = 0x22,
    [kVK_ANSI_H] = 0x23,
    [kVK_ANSI_J] = 0x24,
    [kVK_ANSI_K] = 0x25,
    [kVK_ANSI_L] = 0x26,
    [kVK_ANSI_Semicolon] = 0x27,
    [kVK_ANSI_Quote] = 0x28,
    [kVK_ANSI_Grave] = 0x29,
    [kVK_Shift] = 0x2a,
    [kVK_ANSI_Backslash] = 0x2b,
    [kVK_ANSI_Z] = 0x2c,
    [kVK_ANSI_X] = 0x2d,
    [kVK_ANSI_C] = 0x2e,
    [kVK_ANSI_V] = 0x2f,
    [kVK_ANSI_B] = 0x30,
    [kVK_ANSI_N] = 0x31,
    [kVK_ANSI_M] = 0x32,
    [kVK_ANSI_Comma] = 0x33,
    [kVK_ANSI_Period] = 0x34,
    [kVK_ANSI_Slash] = 0x35,
    [kVK_RightShift] = 0x36,
    [kVK_ANSI_KeypadMultiply] = 0x37,
    [kVK_Option] = 0x38,
    [kVK_Space] = 0x39,
    [kVK_CapsLock] = 0x3a,
    [kVK_F1] = 0x3b,
    [kVK_F2] = 0x3c,
    [kVK_F3] = 0x3d,
    [kVK_F4] = 0x3e,
    [kVK_F5] = 0x3f,
    [kVK_F6] = 0x40,
    [kVK_F7] = 0x41,
    [kVK_F8] = 0x42,
    [kVK_F9] = 0x43,
    [kVK_F10] = 0x44,
    [kVK_ANSI_KeypadClear] = 0x45,
    [kVK_ANSI_Keypad7] = 0x47,
    [kVK_ANSI_Keypad8] = 0x48,
    [kVK_ANSI_Keypad9] = 0x49,
    [kVK_ANSI_KeypadMinus] = 0x4a,
    [kVK_ANSI_Keypad4] = 0x4b,
    [kVK_ANSI_Keypad5] = 0x4c,
    [kVK_ANSI_Keypad6] = 0x4d,
    [kVK_ANSI_KeypadPlus] = 0x4e,
    [kVK_ANSI_Keypad1] = 0x4f,
    [kVK_ANSI_Keypad2] = 0x50,
    [kVK_ANSI_Keypad3] = 0x51,
    [kVK_ANSI_Keypad0] = 0x52,
    [kVK_ANSI_KeypadDecimal] = 0x53,
    [kVK_ISO_Section] = 0x56,
    [kVK_F11] = 0x57,
    [kVK_F12] = 0x58,
    [kVK_ANSI_KeypadEquals] = 0x59,
    [kVK_F13] = 0x64,
    [kVK_F14] = 0x65,
    [kVK_F15] = 0x66,
    [kVK_F16] = 0x67,
    [kVK_F17] = 0x68,
    [kVK_F18] = 0x69,
    [kVK_F19] = 0x6a,
    [kVK_F20] = 0x6b,
    [kVK_ANSI_KeypadEnter] = Extended | 0x1c,
    [kVK_RightControl] = Extended | 0x1d,
    [kVK_ANSI_KeypadDivide] = Extended | 0x35,
    [kVK_RightOption] = Extended | 0x38,
    [kVK_Home] = Extended | 0x47,
    [kVK_UpArrow] = Extended | 0x48,
    [kVK_PageUp] = Extended | 0x49,
    [kVK_LeftArrow] = Extended | 0x4b,
    [kVK_RightArrow] = Extended | 0x4d,
    [kVK_End] = Extended | 0x4f,
    [kVK_DownArrow] = Extended | 0x50,
    [kVK_PageDown] = Extended | 0x51,
    [kVK_Help] = Extended | 0x52,
    [kVK_ForwardDelete] = Extended | 0x53,
    [kVK_Command] = Extended | 0x5b,
    [kVK_RightCommand] = Extended | 0x5c,
    [kVK_ContextualMenu] = Extended | 0x5d,
};

static const NSUInteger Modifier[128] = {
    [kVK_Shift] = NX_DEVICELSHIFTKEYMASK, [kVK_RightShift] = NX_DEVICERSHIFTKEYMASK,
    [kVK_Control] = NX_DEVICELCTLKEYMASK, [kVK_RightControl] = NX_DEVICERCTLKEYMASK,
    [kVK_Option] = NX_DEVICELALTKEYMASK,  [kVK_RightOption] = NX_DEVICERALTKEYMASK,
    [kVK_Command] = NX_DEVICELCMDKEYMASK, [kVK_RightCommand] = NX_DEVICERCMDKEYMASK,
};

@interface RiftScreen : NSView
@property(nonatomic) uint64_t session;
- (BOOL)displayFrame:(NSData *)rgba width:(uint16_t)width height:(uint16_t)height;
- (void)releaseInput;
- (void)sendAttention;
@end

@implementation RiftScreen {
    CALayer *_image;
    NSSize _pixels;
    BOOL _held[128], _buttons[3];
    uint16_t _x, _y;
    CGFloat _wheel;
}

- (instancetype)initWithFrame:(NSRect)frame {
    if ((self = [super initWithFrame:frame])) {
        self.wantsLayer = YES;
        _image = [CALayer layer];
        _image.contentsGravity = kCAGravityResizeAspect;
        _image.autoresizingMask = kCALayerWidthSizable | kCALayerHeightSizable;
        _image.frame = self.bounds;
        [self.layer addSublayer:_image];
        [self addTrackingArea:[[NSTrackingArea alloc]
                                  initWithRect:NSZeroRect
                                       options:NSTrackingInVisibleRect | NSTrackingMouseMoved |
                                               NSTrackingActiveInKeyWindow
                                         owner:self
                                      userInfo:nil]];
    }
    return self;
}

- (BOOL)displayFrame:(NSData *)rgba width:(uint16_t)width height:(uint16_t)height {
    const size_t stride = (size_t)width * 4;
    if (!width || !height || rgba.length != stride * height)
        return NO;
    // The provider retains the immutable NSData for as long as Core Animation
    // needs it. Never reuse a mutable buffer that is still being displayed.
    CGDataProviderRef data = CGDataProviderCreateWithCFData((__bridge CFDataRef)rgba);
    CGColorSpaceRef rgb = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGImageRef frame =
        CGImageCreate(width, height, 8, 32, stride, rgb, kCGBitmapByteOrder32Big | kCGImageAlphaNoneSkipLast,
                      data, NULL, true, kCGRenderingIntentDefault);
    CGColorSpaceRelease(rgb);
    CGDataProviderRelease(data);
    if (!frame)
        return NO;
    _pixels = NSMakeSize(width, height);
    [CATransaction begin];
    [CATransaction setDisableActions:YES];
    _image.contents = (__bridge id)frame;
    [CATransaction commit];
    CGImageRelease(frame);
    return YES;
}

- (BOOL)acceptsFirstResponder {
    return YES;
}
- (BOOL)resignFirstResponder {
    [self releaseInput];
    return YES;
}

- (void)key:(unsigned short)code down:(BOOL)down {
    if (!_pixels.width || code >= 128 || !Scan[code] || (!down && !_held[code]))
        return;
    _held[code] = down;
    rift_key(_session, Scan[code] & 0xff, (Scan[code] & Extended) != 0, down);
}

- (void)keyDown:(NSEvent *)event {
    [self key:event.keyCode down:YES];
}
- (void)keyUp:(NSEvent *)event {
    [self key:event.keyCode down:NO];
}

- (void)flagsChanged:(NSEvent *)event {
    unsigned short code = event.keyCode;
    if (code == kVK_CapsLock) {
        // AppKit reports the new lock state, not the physical press/release.
        [self key:code down:YES];
        [self key:code down:NO];
    } else if (code < 128 && Modifier[code]) {
        BOOL down = (event.modifierFlags & Modifier[code]) != 0;
        if (_held[code] != down)
            [self key:code down:down];
    }
}

- (void)sendAttention {
    BOOL ctrl = _held[kVK_Control], alt = _held[kVK_Option];
    if (!ctrl)
        [self key:kVK_Control down:YES];
    if (!alt)
        [self key:kVK_Option down:YES];
    [self key:kVK_ForwardDelete down:YES];
    [self key:kVK_ForwardDelete down:NO];
    if (!alt)
        [self key:kVK_Option down:NO];
    if (!ctrl)
        [self key:kVK_Control down:NO];
}

- (void)releaseInput {
    for (unsigned short i = 0; i < 128; i++) {
        if (_held[i])
            [self key:i down:NO];
    }
    for (uint8_t i = 0; i < 3; i++) {
        if (_buttons[i])
            rift_button(_session, i, false, _x, _y);
        _buttons[i] = NO;
    }
    _wheel = 0;
}

// Reverse the layer's aspect fit. Cocoa's origin is at the bottom left,
// while the desktop origin is at the top left. Clamp only ongoing drags.
- (BOOL)locate:(NSEvent *)event {
    if (!_pixels.width)
        return NO;
    NSPoint p = [self convertPoint:event.locationInWindow fromView:nil];
    CGFloat scale = MIN(NSWidth(self.bounds) / _pixels.width, NSHeight(self.bounds) / _pixels.height);
    if (scale <= 0)
        return NO;
    CGFloat x = (p.x - NSMidX(self.bounds)) / scale + _pixels.width / 2;
    CGFloat y = (NSMidY(self.bounds) - p.y) / scale + _pixels.height / 2;
    if (!_buttons[0] && !_buttons[1] && !_buttons[2] &&
        (x < 0 || y < 0 || x >= _pixels.width || y >= _pixels.height))
        return NO;
    _x = MAX(0, MIN(_pixels.width - 1, x));
    _y = MAX(0, MIN(_pixels.height - 1, y));
    return YES;
}

- (void)button:(NSEvent *)event down:(BOOL)down {
    NSInteger button = event.buttonNumber;
    if (button < 0 || button > 2 || _buttons[button] == down || ![self locate:event])
        return;
    if (down)
        [self.window makeFirstResponder:self];
    _buttons[button] = down;
    rift_button(_session, (uint8_t)button, down, _x, _y);
}

- (void)mouseDown:(NSEvent *)event {
    [self button:event down:YES];
}
- (void)mouseUp:(NSEvent *)event {
    [self button:event down:NO];
}
- (void)rightMouseDown:(NSEvent *)event {
    [self button:event down:YES];
}
- (void)rightMouseUp:(NSEvent *)event {
    [self button:event down:NO];
}
- (void)otherMouseDown:(NSEvent *)event {
    [self button:event down:YES];
}
- (void)otherMouseUp:(NSEvent *)event {
    [self button:event down:NO];
}
- (void)mouseDragged:(NSEvent *)event {
    [self mouseMoved:event];
}
- (void)rightMouseDragged:(NSEvent *)event {
    [self mouseMoved:event];
}
- (void)otherMouseDragged:(NSEvent *)event {
    [self mouseMoved:event];
}
- (void)mouseMoved:(NSEvent *)event {
    if ([self locate:event])
        rift_move(_session, _x, _y);
}

- (void)scrollWheel:(NSEvent *)event {
    if (![self locate:event])
        return;
    // Accumulate small trackpad deltas instead of rounding every event up.
    _wheel += event.scrollingDeltaY / (event.hasPreciseScrollingDeltas ? 32.0 : 1.0);
    NSInteger steps = trunc(_wheel);
    _wheel -= steps;
    for (NSInteger i = 0; i < MIN(ABS(steps), 16); i++) {
        rift_wheel(_session, steps > 0 ? 120 : -120, _x, _y);
    }
}
@end

@interface RiftSessionWindow : NSWindow
@end

@implementation RiftSessionWindow
- (BOOL)performKeyEquivalent:(NSEvent *)event {
    // Keep application and window management local. Other Command shortcuts
    // belong to the desktop, where Command acts as the Windows key.
    if (self.firstResponder == self.contentView && (event.modifierFlags & NSEventModifierFlagCommand)) {
        switch (event.keyCode) {
        case kVK_ANSI_Q:
        case kVK_ANSI_W:
        case kVK_ANSI_H:
        case kVK_ANSI_M:
        case kVK_ANSI_Grave:
        case kVK_Tab:
            break;
        case kVK_ANSI_F:
            if (event.modifierFlags & NSEventModifierFlagControl)
                break;
            // fall through
        default:
            [self.firstResponder keyDown:event];
            return YES;
        }
    }
    return [super performKeyEquivalent:event];
}

- (void)sendEvent:(NSEvent *)event {
    // AppKit can otherwise drop key-up events while Command is held.
    if (event.type == NSEventTypeKeyUp && self.firstResponder == self.contentView) {
        [self.firstResponder keyUp:event];
    } else {
        [super sendEvent:event];
    }
}
@end

@interface RiftDesktop () <NSWindowDelegate, NSToolbarDelegate>
@end

@implementation RiftDesktop {
    RiftSessionWindow *_window;
    RiftScreen *_screen;
    NSStackView *_waiting;
    NSTextField *_message;
    NSButton *_attention;
    BOOL _closed;
}

- (instancetype)initWithTitle:(NSString *)title session:(uint64_t)ident {
    if (!(self = [super init]))
        return nil;
    NSRect available = (NSScreen.mainScreen ?: NSScreen.screens.firstObject).visibleFrame;
    CGFloat width = MIN(1280, MIN(available.size.width * 0.9, (available.size.height - 100) * 16 / 9));
    NSRect rect = NSMakeRect(0, 0, MAX(640, width), MAX(360, round(width * 9 / 16)));
    _window = [[RiftSessionWindow alloc]
        initWithContentRect:rect
                  styleMask:NSWindowStyleMaskTitled | NSWindowStyleMaskClosable |
                            NSWindowStyleMaskMiniaturizable | NSWindowStyleMaskResizable
                    backing:NSBackingStoreBuffered
                      defer:NO];
    _window.releasedWhenClosed = NO;
    _window.delegate = self;
    _window.title = title;
    _window.contentMinSize = NSMakeSize(520, 300);
    _window.tabbingMode = NSWindowTabbingModeDisallowed;
    _window.collectionBehavior = NSWindowCollectionBehaviorFullScreenPrimary;
    _window.appearance = [NSAppearance appearanceNamed:NSAppearanceNameDarkAqua];
    _window.backgroundColor = [NSColor colorWithSRGBRed:16 / 255.0 green:17 / 255.0 blue:16 / 255.0 alpha:1];
    _window.titlebarAppearsTransparent = YES;
    _window.toolbarStyle = NSWindowToolbarStyleUnified;
    NSToolbar *toolbar = [[NSToolbar alloc] initWithIdentifier:@"RiftSessionToolbar"];
    toolbar.delegate = self;
    toolbar.displayMode = NSToolbarDisplayModeIconOnly;
    _window.toolbar = toolbar;

    _screen = [[RiftScreen alloc] initWithFrame:rect];
    _screen.session = ident;
    _window.contentView = _screen;
    _window.initialFirstResponder = _screen;

    NSImageView *icon = [NSImageView imageViewWithImage:[NSImage imageWithSystemSymbolName:@"desktopcomputer"
                                                                  accessibilityDescription:nil]];
    icon.symbolConfiguration = [NSImageSymbolConfiguration configurationWithPointSize:34
                                                                               weight:NSFontWeightLight];
    icon.contentTintColor = [NSColor colorWithSRGBRed:191 / 255.0 green:211 / 255.0 blue:159 / 255.0 alpha:1];
    _message = [NSTextField labelWithString:@"Connecting…"];
    _message.textColor = NSColor.secondaryLabelColor;
    _waiting = [NSStackView stackViewWithViews:@[ icon, _message ]];
    _waiting.orientation = NSUserInterfaceLayoutOrientationVertical;
    _waiting.alignment = NSLayoutAttributeCenterX;
    _waiting.spacing = 14;
    _waiting.translatesAutoresizingMaskIntoConstraints = NO;
    [_screen addSubview:_waiting];
    [NSLayoutConstraint activateConstraints:@[
        [_waiting.centerXAnchor constraintEqualToAnchor:_screen.centerXAnchor],
        [_waiting.centerYAnchor constraintEqualToAnchor:_screen.centerYAnchor],
        [_waiting.widthAnchor constraintLessThanOrEqualToAnchor:_screen.widthAnchor constant:-40],
    ]];
    [_window center];
    return self;
}

- (NSArray *)toolbarDefaultItemIdentifiers:(NSToolbar *)toolbar {
    return @[ NSToolbarFlexibleSpaceItemIdentifier, @"Attention", @"FullScreen", @"Disconnect" ];
}

- (NSArray *)toolbarAllowedItemIdentifiers:(NSToolbar *)toolbar {
    return [self toolbarDefaultItemIdentifiers:toolbar];
}

- (NSToolbarItem *)toolbar:(NSToolbar *)toolbar
        itemForItemIdentifier:(NSString *)identifier
    willBeInsertedIntoToolbar:(BOOL)inserting {
    NSString *symbol, *title;
    SEL action;
    if ([identifier isEqualToString:@"Attention"]) {
        symbol = @"keyboard";
        title = @"Ctrl + Alt + Delete";
        action = @selector(sendAttention:);
    } else if ([identifier isEqualToString:@"FullScreen"]) {
        symbol = @"arrow.up.left.and.arrow.down.right";
        title = @"Toggle Full Screen";
        action = @selector(toggleScreen:);
    } else if ([identifier isEqualToString:@"Disconnect"]) {
        symbol = @"power";
        title = @"Disconnect";
        action = @selector(disconnect:);
    } else {
        return nil;
    }
    NSToolbarItem *item = [[NSToolbarItem alloc] initWithItemIdentifier:identifier];
    item.label = item.toolTip = title;
    NSImage *image = [NSImage imageWithSystemSymbolName:symbol accessibilityDescription:title];
    NSButton *button = [NSButton buttonWithImage:image target:self action:action];
    button.bezelStyle = NSBezelStyleToolbar;
    button.toolTip = title;
    button.refusesFirstResponder = YES;
    if (action == @selector(sendAttention:)) {
        button.title = title;
        button.imagePosition = NSImageLeading;
        button.enabled = _waiting.hidden;
        _attention = button;
    }
    [button sizeToFit];
    item.autovalidates = NO;
    item.view = button;
    return item;
}

- (void)sendAttention:(id)sender {
    [_screen sendAttention];
}
- (void)toggleScreen:(id)sender {
    [_window toggleFullScreen:sender];
}
- (void)disconnect:(id)sender {
    [self close];
}

- (void)show {
    [_window makeKeyAndOrderFront:nil];
    [_window makeFirstResponder:_screen];
}

- (void)setStatus:(NSString *)status {
    if (!_closed)
        _message.stringValue = _window.subtitle = status;
}

- (void)frame:(NSData *)rgba width:(uint16_t)width height:(uint16_t)height {
    if (_closed || ![_screen displayFrame:rgba width:width height:height])
        return;
    if (!_waiting.hidden) {
        _waiting.hidden = YES;
        _attention.enabled = YES;
        _window.subtitle = @"Connected";
    }
}

- (void)windowDidResignKey:(NSNotification *)notification {
    [_screen releaseInput];
}

- (void)windowWillClose:(NSNotification *)notification {
    if (_closed)
        return;
    _closed = YES;
    [_screen releaseInput];
    rift_disconnect(_screen.session);
}

- (void)close {
    if (!_closed)
        [_window close];
}

- (void)finish:(NSString *)error {
    if (_closed)
        return;
    _closed = YES;
    [_window close];
    if (error.length) {
        NSAlert *alert = [[NSAlert alloc] init];
        alert.messageText = @"Remote desktop disconnected";
        alert.informativeText = error;
        [alert runModal];
    }
}
@end
