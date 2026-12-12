// Render a transparent macOS icon at each required scale.
#import <AppKit/AppKit.h>
int main(int argc, char **argv) {
    @autoreleasepool {
        if (argc != 2)
            return 1;
        for (int size = 16; size <= 512; size *= 2)
            for (int scale = 1; scale <= 2; scale++) {
                int side = size * scale;
                NSBitmapImageRep *img =
                    [[NSBitmapImageRep alloc] initWithBitmapDataPlanes:NULL
                                                            pixelsWide:side
                                                            pixelsHigh:side
                                                         bitsPerSample:8
                                                       samplesPerPixel:4
                                                              hasAlpha:YES
                                                              isPlanar:NO
                                                        colorSpaceName:NSCalibratedRGBColorSpace
                                                           bytesPerRow:0
                                                          bitsPerPixel:0];
                [NSGraphicsContext saveGraphicsState];
                NSGraphicsContext.currentContext = [NSGraphicsContext graphicsContextWithBitmapImageRep:img];
                NSAffineTransform *t = [NSAffineTransform transform];
                [t scaleBy:side / 1024.];
                [t concat];
                NSBezierPath *base = [NSBezierPath bezierPathWithRoundedRect:NSMakeRect(100, 100, 824, 824)
                                                                     xRadius:185
                                                                     yRadius:185];
                NSGradient *g =
                    [[NSGradient alloc] initWithStartingColor:[NSColor colorWithWhite:.075 alpha:1]
                                                  endingColor:[NSColor colorWithWhite:.19 alpha:1]];
                [g drawInBezierPath:base angle:90];
                [[NSColor colorWithWhite:.32 alpha:1] setStroke];
                base.lineWidth = 4;
                [base stroke];
                for (int j = 0; j < 2; j++) {
                    CGFloat x = 238 + j * 232;
                    NSBezierPath *p = [NSBezierPath new];
                    [p moveToPoint:NSMakePoint(x, 294)];
                    [p lineToPoint:NSMakePoint(x + 158, 294)];
                    [p lineToPoint:NSMakePoint(x + 316, 730)];
                    [p lineToPoint:NSMakePoint(x + 158, 730)];
                    [p closePath];
                    [(j ? [NSColor colorWithSRGBRed:.75 green:.84 blue:.62 alpha:1]
                        : [NSColor colorWithWhite:.96 alpha:1]) setFill];
                    [p fill];
                }
                [NSGraphicsContext restoreGraphicsState];
                NSString *file = [NSString
                    stringWithFormat:@"%s/icon_%dx%d%@.png", argv[1], size, size, scale == 2 ? @"@2x" : @""];
                if (![[img representationUsingType:NSBitmapImageFileTypePNG properties:@{}] writeToFile:file
                                                                                             atomically:YES])
                    return 1;
            }
    }
    return 0;
}
