#import "Style.h"

static NSString *account(NSDictionary *e) {
    if (![e[@"username"] length])
        return @"Ask on connect";
    return [e[@"domain"] length] ? [NSString stringWithFormat:@"%@\\%@", e[@"domain"], e[@"username"]]
                                 : e[@"username"];
}
static NSString *address(NSDictionary *e) {
    NSString *host = e[@"host"];
    if ([e[@"port"] intValue] == 3389)
        return host;
    return [NSString stringWithFormat:[host containsString:@":"] ? @"[%@]:%@" : @"%@:%@", host, e[@"port"]];
}
static NSString *when(NSDictionary *e) {
    NSTimeInterval stamp = [e[@"last_used"] doubleValue];
    if (!stamp)
        return @"Never";
    return [NSDateFormatter localizedStringFromDate:[NSDate dateWithTimeIntervalSince1970:stamp]
                                          dateStyle:NSDateFormatterMediumStyle
                                          timeStyle:NSDateFormatterShortStyle];
}

static const CGFloat Row = 66;
@interface LibraryList : NSView
@property(copy) NSArray<NSDictionary *> *items;
@property NSInteger chosen;
@property(copy) void (^changed)(void);
@property(copy) void (^connect)(void);
@property(copy) void (^context)(NSEvent *);
@end

@implementation LibraryList
- (BOOL)isFlipped {
    return YES;
}
- (BOOL)acceptsFirstResponder {
    return YES;
}
- (void)drawRect:(NSRect)dirty {
    CGFloat w = self.bounds.size.width;
    for (NSInteger i = MAX(0, floor(NSMinY(dirty) / Row));
         i < MIN((NSInteger)self.items.count, ceil(NSMaxY(dirty) / Row)); i++) {
        NSDictionary *item = self.items[i];
        BOOL active = i == self.chosen;
        CGFloat y = i * Row;
        if (active) {
            box(R(0, y + 1, w, Row - 3), 11, C(0x232820));
            strokeBox(R(0, y + 1, w, Row - 3), 11, C(0x424c37));
        } else if (i > 0 && i - 1 != self.chosen)
            box(R(61, y, w - 75, 1), 0, C(0x212321));
        box(R(13, y + 14, 36, 36), 9, active ? C(0x384330) : C(0x202220));
        glyph(@"desktopcomputer", 31, y + 32, 16, active ? Sage : C(0xb1b5ae));
        text(item[@"name"], R(62, y + 11, w - 113, 20), 14, Demi, active ? C(0xe4f0d7) : Ink);
        NSString *subtitle = address(item);
        if ([subtitle caseInsensitiveCompare:item[@"name"]] == NSOrderedSame)
            subtitle = account(item);
        text(subtitle, R(62, y + 33, w - 112, 18), 12.5, Reg, active ? C(0xadb9a1) : Muted);
        if ([item[@"favorite"] boolValue])
            glyph(@"star.fill", w - 25, y + 32, 13, Sage);
        else if (active)
            glyph(@"chevron.right", w - 25, y + 32, 11, Sage);
    }
}
- (void)select:(NSInteger)idx {
    if (idx < 0 || idx >= (NSInteger)self.items.count)
        return;
    self.chosen = idx;
    self.needsDisplay = YES;
    [self scrollRectToVisible:R(0, idx * Row, 1, Row)];
    self.changed();
}
- (void)mouseDown:(NSEvent *)e {
    NSInteger i = floor([self convertPoint:e.locationInWindow fromView:nil].y / Row);
    if (i < 0 || i >= (NSInteger)self.items.count)
        return;
    [self.window makeFirstResponder:self];
    [self select:i];
    if (e.modifierFlags & NSEventModifierFlagControl)
        self.context(e);
    else if (e.clickCount == 2)
        self.connect();
}
- (void)rightMouseDown:(NSEvent *)e {
    NSInteger i = floor([self convertPoint:e.locationInWindow fromView:nil].y / Row);
    if (i >= 0 && i < (NSInteger)self.items.count) {
        [self select:i];
        self.context(e);
    }
}
- (void)keyDown:(NSEvent *)e {
    switch (e.keyCode) {
    case 125:
        [self select:self.chosen + 1];
        break;
    case 126:
        [self select:self.chosen - 1];
        break;
    case 36:
    case 76:
        self.connect();
        break;
    default:
        [super keyDown:e];
    }
}
@end
