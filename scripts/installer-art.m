// Finder supplies the two draggable icons and their labels.
#import "../native/Style.h"

static void drawInstaller(void) {
    box(R(0, 0, 660, 390), 0, C(0xe4e7de));
    NSRect banner = R(0, 0, 660, 150);
    [NSGraphicsContext saveGraphicsState];
    NSRectClip(banner);
    landscape(R(-18, -70, 696, 290), @"Ridge");
    NSGradient *shade = [[NSGradient alloc] initWithStartingColor:Ground
                                                      endingColor:[Ground colorWithAlphaComponent:.05]];
    [shade drawInRect:banner angle:0];
    logo(35, 38, 29);
    text(@"Rift", R(74, 30, 200, 46), 32, Demi, Ink);
    text(@"Drag Rift to Applications", R(35, 83, 350, 28), 18, Med, Ink);
    [NSGraphicsContext restoreGraphicsState];

    NSBezierPath *arrow = [NSBezierPath new];
    arrow.lineCapStyle = NSLineCapStyleRound;
    arrow.lineJoinStyle = NSLineJoinStyleRound;
    arrow.lineWidth = 3;
    [arrow moveToPoint:NSMakePoint(295, 251)];
    [arrow lineToPoint:NSMakePoint(365, 251)];
    [arrow moveToPoint:NSMakePoint(352, 238)];
    [arrow lineToPoint:NSMakePoint(365, 251)];
    [arrow lineToPoint:NSMakePoint(352, 264)];
    [C(0x69765b) setStroke];
    [arrow stroke];
}

int main(void) {
    @autoreleasepool {
        NSSize size = NSMakeSize(660, 390);
        NSImage *art = [NSImage imageWithSize:size
                                      flipped:YES
                               drawingHandler:^BOOL(NSRect dst) {
                                   drawInstaller();
                                   return YES;
                               }];
        for (int scale = 1; scale <= 2; scale++) {
            NSBitmapImageRep *pixels =
                [[NSBitmapImageRep alloc] initWithBitmapDataPlanes:NULL
                                                        pixelsWide:size.width * scale
                                                        pixelsHigh:size.height * scale
                                                     bitsPerSample:8
                                                   samplesPerPixel:4
                                                          hasAlpha:YES
                                                          isPlanar:NO
                                                    colorSpaceName:NSDeviceRGBColorSpace
                                                       bytesPerRow:0
                                                      bitsPerPixel:0];
            pixels.size = size;
            [NSGraphicsContext saveGraphicsState];
            NSGraphicsContext.currentContext = [NSGraphicsContext graphicsContextWithBitmapImageRep:pixels];
            [art drawAtPoint:NSZeroPoint fromRect:NSZeroRect operation:NSCompositingOperationCopy fraction:1];
            [NSGraphicsContext restoreGraphicsState];
            NSString *file = scale == 1 ? @"dist/installer.png" : @"dist/installer@2x.png";
            if (![[pixels representationUsingType:NSBitmapImageFileTypePNG properties:@{}] writeToFile:file
                                                                                            atomically:YES])
                return 1;
        }
    }
    return 0;
}
