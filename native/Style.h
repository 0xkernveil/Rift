#import <AppKit/AppKit.h>
#import <QuartzCore/QuartzCore.h>

#define R NSMakeRect
#define C(rgb)                                                                                               \
    [NSColor colorWithSRGBRed:(((rgb) >> 16) & 255) / 255.0                                                  \
                        green:(((rgb) >> 8) & 255) / 255.0                                                   \
                         blue:((rgb) & 255) / 255.0                                                          \
                        alpha:1]
#define Ink C(0xf1f2ef)
#define Muted C(0x9a9d98)
#define Quiet C(0x858982)
#define Sage C(0xc0d4a2)
#define Line C(0x292b29)
#define Ground C(0x101110)
#define Reg NSFontWeightRegular
#define Med NSFontWeightMedium
#define Demi NSFontWeightSemibold

static NSFont *font(CGFloat size, CGFloat weight) { return [NSFont systemFontOfSize:size weight:weight]; }
static void box(NSRect frame, CGFloat radius, NSColor *color) {
    [color setFill];
    [[NSBezierPath bezierPathWithRoundedRect:frame xRadius:radius yRadius:radius] fill];
}
static void strokeBox(NSRect frame, CGFloat radius, NSColor *color) {
    [color setStroke];
    [[NSBezierPath bezierPathWithRoundedRect:NSInsetRect(frame, .5, .5) xRadius:radius
                                     yRadius:radius] stroke];
}
static void label(NSString *text, NSRect r, CGFloat size, CGFloat weight, NSColor *color,
                  NSTextAlignment align) {
    NSMutableParagraphStyle *style = [NSMutableParagraphStyle new];
    style.alignment = align;
    style.lineBreakMode = NSLineBreakByTruncatingTail;
    NSFont *f = font(size, weight);
    CGFloat h = ceil(f.ascender - f.descender + f.leading);
    r.origin.y += floor((r.size.height - h) / 2);
    r.size.height = h + 3;
    [text drawInRect:r
        withAttributes:@{
            NSFontAttributeName : f,
            NSForegroundColorAttributeName : color,
            NSParagraphStyleAttributeName : style
        }];
}
static void text(NSString *s, NSRect r, CGFloat size, CGFloat weight, NSColor *color) {
    label(s, r, size, weight, color, NSTextAlignmentLeft);
}
static void glyph(NSString *name, CGFloat x, CGFloat y, CGFloat size, NSColor *color) {
    NSImage *img = [NSImage imageWithSystemSymbolName:name accessibilityDescription:nil];
    NSImageSymbolConfiguration *config =
        [NSImageSymbolConfiguration configurationWithPointSize:size weight:NSFontWeightRegular];
    config = [config configurationByApplyingConfiguration:[NSImageSymbolConfiguration
                                                              configurationWithPaletteColors:@[ color ]]];
    img = [img imageWithSymbolConfiguration:config];
    [img drawInRect:R(round(x - img.size.width / 2), round(y - img.size.height / 2), img.size.width,
                      img.size.height)
              fromRect:NSZeroRect
             operation:NSCompositingOperationSourceOver
              fraction:1
        respectFlipped:YES
                 hints:nil];
}
// Draw the same split ridge as the application icon, in a top-down coordinate space.
static void logo(CGFloat x, CGFloat y, CGFloat s) {
    for (int i = 0; i < 2; i++) {
        NSBezierPath *path = [NSBezierPath new];
        CGFloat p = i * .43;
        [path moveToPoint:NSMakePoint(x + (p + .31) * s, y + .09 * s)];
        [path lineToPoint:NSMakePoint(x + (p + .60) * s, y + .09 * s)];
        [path lineToPoint:NSMakePoint(x + (p + .29) * s, y + .91 * s)];
        [path lineToPoint:NSMakePoint(x + p * s, y + .91 * s)];
        [path closePath];
        [(i ? Sage : Ink) setFill];
        [path fill];
    }
}
// Keep only the selected photograph decoded. imageNamed: would retain a
// global cache of every photograph visited while browsing the library.
static NSImage *coverImage(NSString *name) {
    static NSImage *art;
    static NSString *loaded;
    if (!name.length)
        name = @"Ridge";
    if (![name isEqual:loaded]) {
        NSString *path = [[NSBundle mainBundle] pathForResource:name ofType:@"jpg"];
        if (!path && ![[NSBundle.mainBundle bundlePath].pathExtension isEqual:@"app"])
            path = [NSString stringWithFormat:@"resources/%@.jpg", name];
        art = path ? [[NSImage alloc] initWithContentsOfFile:path] : nil;
        if (!art && ![name isEqual:@"Ridge"]) {
            loaded = nil;
            return coverImage(@"Ridge");
        }
        art.cacheMode = NSImageCacheNever;
        loaded = [name copy];
    }
    return art;
}

static void landscape(NSRect r, NSString *name) {
    NSImage *art = coverImage(name);
    if (!art)
        return;
    [NSGraphicsContext saveGraphicsState];
    [[NSBezierPath bezierPathWithRoundedRect:r xRadius:14 yRadius:14] addClip];
    CGFloat k = MAX(r.size.width / art.size.width, r.size.height / art.size.height);
    NSRect dest = R(NSMidX(r) - art.size.width * k / 2, NSMidY(r) - art.size.height * k / 2,
                    art.size.width * k, art.size.height * k);
    [art drawInRect:dest
              fromRect:NSZeroRect
             operation:NSCompositingOperationSourceOver
              fraction:1
        respectFlipped:YES
                 hints:nil];
    [NSGraphicsContext restoreGraphicsState];
}
@interface Canvas : NSView
@property(copy) void (^paint)(NSRect);
@property(copy) void (^resize)(NSSize);
@end
@implementation Canvas
- (BOOL)isFlipped {
    return YES;
}
- (void)drawRect:(NSRect)dirty {
    if (self.paint)
        self.paint(self.bounds);
}
- (void)layout {
    [super layout];
    if (self.resize)
        self.resize(self.bounds.size);
}
@end

typedef NS_ENUM(int, Kind) { Plain, Panel, Primary, Nav };
@interface Action : NSButton
@property Kind kind;
@property(copy) NSString *symbol;
@property(copy) NSString *count;
@property(copy) void (^run)(void);
@property BOOL hover, active;
@end
@implementation Action
- (BOOL)isFlipped {
    return YES;
}
- (void)updateTrackingAreas {
    [super updateTrackingAreas];
    for (NSTrackingArea *a in self.trackingAreas)
        if (a.owner == self)
            [self removeTrackingArea:a];
    [self addTrackingArea:[[NSTrackingArea alloc]
                              initWithRect:NSZeroRect
                                   options:NSTrackingActiveInKeyWindow | NSTrackingInVisibleRect |
                                           NSTrackingMouseEnteredAndExited
                                     owner:self
                                  userInfo:nil]];
}
- (void)mouseEntered:(NSEvent *)e {
    self.hover = YES;
    self.needsDisplay = YES;
}
- (void)mouseExited:(NSEvent *)e {
    self.hover = NO;
    self.needsDisplay = YES;
}
- (void)invoke:(id)sender {
    if (self.run)
        self.run();
}
- (void)drawRect:(NSRect)dirty {
    CGFloat w = self.bounds.size.width, h = self.bounds.size.height;
    BOOL hover = self.hover || self.highlighted;
    NSColor *fg = Ink;
    if (self.kind == Primary) {
        box(self.bounds, 9, self.highlighted ? C(0x97ad7a) : hover ? C(0xd0e5b3) : Sage);
        fg = C(0x172010);
    } else if (self.kind == Panel) {
        box(self.bounds, 9, hover ? C(0x30322f) : C(0x1b1d1b));
        strokeBox(self.bounds, 9, self.active ? C(0x74895e) : C(0x30322f));
        fg = self.active ? Sage : Ink;
    } else {
        if (self.kind == Nav && self.active)
            box(self.bounds, 8, C(0x292f24));
        else if (hover)
            box(self.bounds, 8, C(0x222522));
        fg = self.active ? Sage : hover ? Ink : C(0xbabdb7);
    }
    if (self.kind == Nav) {
        glyph(self.symbol, 21, h / 2, 14, fg);
        text(self.title, R(40, 0, w - 76, h), 13, self.active ? Demi : Med, fg);
        if (self.count)
            label(self.count, R(w - 40, 0, 28, h), 12, Med, self.active ? Sage : Quiet, NSTextAlignmentRight);
    } else if (!self.title.length)
        glyph(self.symbol, w / 2, h / 2, 15, fg);
    else {
        CGFloat size = h >= 40 ? 14 : 13;
        CGFloat tw = ceil([self.title sizeWithAttributes:@{NSFontAttributeName : font(size, Demi)}].width);
        CGFloat x = round((w - tw - (self.symbol ? 24 : 0)) / 2);
        if (self.symbol) {
            glyph(self.symbol, x + 8, h / 2, 14, fg);
            x += 24;
        }
        text(self.title, R(x, 0, tw + 3, h), size, Demi, fg);
    }
}
@end

static Action *button(NSView *view, NSString *title, NSString *symbol, Kind kind, NSString *hint,
                      void (^run)(void)) {
    Action *b = [[Action alloc] initWithFrame:NSZeroRect];
    b.title = title ?: @"";
    b.bordered = NO;
    b.kind = kind;
    b.symbol = symbol;
    b.run = run;
    b.target = b;
    b.action = @selector(invoke:);
    b.toolTip = hint;
    [b setAccessibilityLabel:title.length ? title : hint];
    [view addSubview:b];
    return b;
}
static NSTextField *field(NSView *view, NSString *value, NSString *placeholder, BOOL secret) {
    NSTextField *f = secret ? [NSSecureTextField new] : [NSTextField new];
    f.bordered = NO;
    f.drawsBackground = NO;
    f.focusRingType = NSFocusRingTypeNone;
    f.font = font(14, Reg);
    f.textColor = Ink;
    f.placeholderString = placeholder;
    f.stringValue = value ?: @"";
    f.cell.usesSingleLineMode = YES;
    f.cell.scrollable = YES;
    [f setAccessibilityLabel:placeholder];
    [view addSubview:f];
    return f;
}
static NSScrollView *scroll(NSView *parent, NSView *doc) {
    NSScrollView *v = [NSScrollView new];
    v.drawsBackground = NO;
    v.hasVerticalScroller = YES;
    v.autohidesScrollers = YES;
    v.scrollerStyle = NSScrollerStyleOverlay;
    v.documentView = doc;
    v.automaticallyAdjustsContentInsets = NO;
    [parent addSubview:v];
    return v;
}
