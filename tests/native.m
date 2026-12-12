// Run from a logged-in macOS desktop. Keychain access is opt-in and
// limited to a fresh synthetic item owned by this test process.
#import "../native/Keychain.h"
#import "../native/LibraryWindow.h"

@interface ZoomDelegate : NSObject <NSWindowDelegate>
@end
@implementation ZoomDelegate
- (NSRect)windowWillUseStandardFrame:(NSWindow *)window defaultFrame:(NSRect)frame {
    return window.screen ? window.screen.visibleFrame : frame;
}
@end

static void doubleClick(LibraryWindow *window) {
    NSEvent *event = [NSEvent mouseEventWithType:NSEventTypeLeftMouseDown
                                        location:NSMakePoint(350, NSHeight(window.frame) - 18)
                                   modifierFlags:0
                                       timestamp:0
                                    windowNumber:window.windowNumber
                                         context:nil
                                     eventNumber:0
                                      clickCount:2
                                        pressure:1];
    [window sendEvent:event];
}

static void testCovers(void) {
    NSImage *first = coverImage(@"Ridge");
    NSCAssert(first.isValid && first == coverImage(@"Ridge"), @"The active image must be reused");
    NSImage *second = coverImage(@"Oculus");
    NSCAssert(second.isValid && second != first, @"Selecting a different cover must update the image");
    NSCAssert(coverImage(@"Missing") == coverImage(@"Ridge"), @"A missing cover must fall back to Ridge");
    puts("Cover loading, switching and fallback passed");
}

static void testZoom(void) {
    LibraryWindow *window = [[LibraryWindow alloc]
        initWithContentRect:NSMakeRect(0, 0, 600, 400)
                  styleMask:NSWindowStyleMaskTitled | NSWindowStyleMaskFullSizeContentView |
                            NSWindowStyleMaskResizable
                    backing:NSBackingStoreBuffered
                      defer:NO];
    ZoomDelegate *delegate = [ZoomDelegate new];
    window.delegate = delegate;
    window.contentView = [Canvas new];
    window.releasedWhenClosed = NO;
    [window center];
    [window orderFront:nil];
    NSRect original = window.frame;
    doubleClick(window);
    NSCAssert(NSEqualRects(window.frame, window.screen.visibleFrame), @"Header must fill the visible screen");
    doubleClick(window);
    NSCAssert(NSEqualRects(window.frame, original), @"Second double click must restore the frame");
    [window close];
    puts("Window zoom and restoration passed");
}

static void testKeychain(void) {
    NSMutableDictionary *profile = [@{
        @"name" : @"Rift test",
        @"host" : @"test.example",
        @"port" : @3389,
        @"username" : @"test",
        @"domain" : @""
    } mutableCopy];
    NSString *value = NSUUID.UUID.UUIDString;
    NSString *key = createPassword(profile, value);
    NSCAssert(key.length == 32, @"Creation failed");
    profile[@"credential_id"] = key;
    @try {
        NSCAssert([readPassword(profile) isEqual:value], @"Round trip failed");
        for (NSString *field in @[ @"host", @"port", @"username", @"domain" ]) {
            NSMutableDictionary *different = profile.mutableCopy;
            different[field] = [field isEqual:@"port"] ? @3390 : @"other";
            NSCAssert(![keychainQuery(profile, key) isEqual:keychainQuery(different, key)],
                      @"Account scope failed");
        }
    } @finally {
        removePassword(profile, key);
    }
    NSCAssert(SecItemCopyMatching((__bridge CFDictionaryRef)keychainQuery(profile, key), NULL) ==
                  errSecItemNotFound,
              @"Cleanup failed");
    puts("Keychain save, read, scoping and removal passed");
}
int main(int argc, char **argv) {
    @autoreleasepool {
        [NSApplication sharedApplication];
        [NSApp setActivationPolicy:NSApplicationActivationPolicyAccessory];
        [NSApp finishLaunching];
        testCovers();
        testZoom();
        if (argc == 2 && !strcmp(argv[1], "--keychain"))
            testKeychain();
    }
    return 0;
}
