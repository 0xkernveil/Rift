#import "Style.h"

static NSInteger alert(NSString *title, NSString *body, NSArray<NSString *> *buttons) {
    NSAlert *a = [NSAlert new];
    a.messageText = title;
    a.informativeText = body;
    for (NSString *b in buttons)
        [a addButtonWithTitle:b];
    return [a runModal] - NSAlertFirstButtonReturn;
}

// A modal form keeps invalid input intact until validation succeeds.
@interface Form : NSObject <NSWindowDelegate, NSTextFieldDelegate>
@property NSPanel *panel;
@property Canvas *canvas;
@property NSMutableDictionary<NSString *, NSTextField *> *inputs;
@property NSMutableArray<NSDictionary *> *labels;
@property Action *submit, *cancel;
@property(copy) NSString *heading, *subtitle;
@property NSInteger resolutionIndex;
@property NSButton *remember;
@property BOOL saveAfterLogin;
@property NSArray<Action *> *sizes;
@end
@implementation Form
- (instancetype)initWithTitle:(NSString *)title
                         note:(NSString *)note
                       action:(NSString *)action
                       height:(CGFloat)h {
    if ((self = [super init])) {
        _heading = title;
        _subtitle = note;
        _inputs = [NSMutableDictionary new];
        _labels = [NSMutableArray new];
        _panel = [[NSPanel alloc]
            initWithContentRect:R(0, 0, 466, h)
                      styleMask:NSWindowStyleMaskTitled | NSWindowStyleMaskFullSizeContentView |
                                NSWindowStyleMaskClosable
                        backing:NSBackingStoreBuffered
                          defer:NO];
        _panel.releasedWhenClosed = NO;
        _panel.titlebarAppearsTransparent = YES;
        _panel.titleVisibility = NSWindowTitleHidden;
        _panel.delegate = self;
        _panel.backgroundColor = Ground;
        _panel.movableByWindowBackground = YES;
        _canvas = [[Canvas alloc] initWithFrame:R(0, 0, 466, h)];
        _panel.contentView = _canvas;
        __weak Form *form = self;
        _canvas.paint = ^(NSRect b) {
            box(b, 0, Ground);
            text(form.heading, R(28, 38, 410, 30), 22, Demi, Ink);
            text(form.subtitle, R(28, 73, 414, 21), 13, Reg, Muted);
            for (NSDictionary *l in form.labels) {
                NSRect r = [l[@"rect"] rectValue];
                text(l[@"title"], R(r.origin.x, r.origin.y - 24, r.size.width, 18), 12, Med, Muted);
                if (!l[@"popup"]) {
                    box(r, 8, C(0x1b1d1b));
                    NSTextField *f = form.inputs[l[@"name"]];
                    strokeBox(r, 8, f.currentEditor ? Sage : C(0x30332f));
                }
            }
        };
        _cancel = button(_canvas, @"Cancel", nil, Plain, nil, ^{
            [NSApp stopModalWithCode:NSModalResponseCancel];
        });
        _cancel.frame = R(216, h - 65, 82, 37);
        _cancel.keyEquivalent = @"\e";
        _submit = button(_canvas, action, nil, Primary, nil, ^{
            [form.panel makeFirstResponder:nil];
            [NSApp stopModalWithCode:NSModalResponseOK];
        });
        _submit.frame = R(309, h - 65, 129, 37);
        _submit.keyEquivalent = @"\r";
    }
    return self;
}
- (BOOL)windowShouldClose:(NSWindow *)sender {
    [NSApp stopModalWithCode:NSModalResponseCancel];
    return NO;
}
- (void)controlTextDidBeginEditing:(NSNotification *)n {
    _canvas.needsDisplay = YES;
}
- (void)controlTextDidEndEditing:(NSNotification *)n {
    _canvas.needsDisplay = YES;
}
- (void)add:(NSString *)name
      title:(NSString *)title
      value:(NSString *)value
       hint:(NSString *)hint
      frame:(NSRect)rect {
    [_labels addObject:@{@"name" : name, @"title" : title, @"rect" : [NSValue valueWithRect:rect]}];
    NSTextField *f = field(_canvas, value, hint, [name isEqual:@"password"]);
    [f setAccessibilityLabel:title];
    f.frame = NSInsetRect(rect, 10, 9);
    f.delegate = self;
    _inputs[name] = f;
}
- (void)passwordAt:(CGFloat)y saved:(BOOL)saved editing:(BOOL)editing {
    NSString *hint = saved ? (editing ? @"Saved · enter a new password to replace" : @"Use saved password")
                           : (editing ? @"Optional" : @"Enter password");
    [self add:@"password" title:@"Password" value:nil hint:hint frame:R(28, y, 410, 39)];
    _remember = [NSButton checkboxWithTitle:@"Remember password in Keychain" target:nil action:nil];
    _remember.frame = R(26, y + 46, 416, 24);
    _remember.state = editing && saved ? NSControlStateValueOn : NSControlStateValueOff;
    if (saved && !editing)
        _remember.title = @"Update Keychain if I enter a new password";
    _remember.attributedTitle = [[NSAttributedString alloc]
        initWithString:_remember.title
            attributes:@{NSForegroundColorAttributeName : Ink, NSFontAttributeName : font(13, Reg)}];
    _remember.contentTintColor = Sage;
    [_canvas addSubview:_remember];
}
- (void)resolution {
    [_labels addObject:@{
        @"title" : @"Desktop size",
        @"rect" : [NSValue valueWithRect:R(28, 326, 410, 34)],
        @"popup" : @YES
    }];
    __weak Form *form = self;
    _resolutionIndex = 1;
    NSMutableArray *options = [NSMutableArray new];
    for (NSInteger i = 0; i < 4; i++) {
        NSString *title = @[ @"1280 × 800", @"1440 × 900", @"1920 × 1080", @"2560 × 1440" ][i];
        Action *choice = button(_canvas, title, nil, Panel, nil, ^{
            form.resolutionIndex = i;
            for (Action *item in form.sizes) {
                item.active = item == form.sizes[i];
                item.needsDisplay = YES;
            }
        });
        choice.frame = R(28 + i * 104, 326, 98, 36);
        choice.active = i == _resolutionIndex;
        [options addObject:choice];
    }
    _sizes = options;
}
- (BOOL)run:(NSString *)first {
    _panel.initialFirstResponder = _inputs[first];
    [_panel recalculateKeyViewLoop];
    [_panel center];
    NSModalResponse response = [NSApp runModalForWindow:_panel];
    [_panel orderOut:nil];
    return response == NSModalResponseOK;
}
@end
