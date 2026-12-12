#import <AppKit/AppKit.h>

// A full-size content view extends underneath the title bar. Cover the
// empty part of the header, leaving the traffic lights and controls native.
@interface LibraryWindow : NSWindow
@end
@implementation LibraryWindow
- (void)sendEvent:(NSEvent *)event {
    if (event.type == NSEventTypeLeftMouseDown && event.clickCount == 2 &&
        !(self.styleMask & NSWindowStyleMaskFullScreen) && !self.attachedSheet) {
        NSPoint p = [self.contentView convertPoint:event.locationInWindow fromView:nil];
        if (p.y >= 0 && p.y < 40 && p.x >= 85 && p.x < self.contentView.bounds.size.width - 6) {
            [self performZoom:nil];
            return;
        }
    }
    [super sendEvent:event];
}
@end
