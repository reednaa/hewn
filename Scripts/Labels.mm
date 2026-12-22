// Lower thirds for the slow motion contact study. No changes to scene pixels elsewhere.
#import <Cocoa/Cocoa.h>
int main() {
    @autoreleasepool {
        NSArray *lines = @[
                @[@"Fresh edge", @"Two flakes, lashed to a gathered stick."],
                @[@"Four swings", @"Each blow meets the surface left by the last one."],
                @[@"First contact, slowed down", @"Chips fly from both the boulder and the cutting edge."],
                @[@"The cavity", @"17.62 g came away from the boulder."],
                @[@"The same edge", @"The cutting edge lost 4.52 g of flint."],
                @[@"Pick against wood", @"The pick point breaks wood bonds where it strikes."],
                @[@"The corner post", @"The cut crosses a load-bearing timber."],
                @[@"Loss of support", @"Poles lose support and carry their branches down with them."],
                @[@"The final strokes", @"The surviving fibres carry the weight of the crown."],
                @[@"On the boulder", @"The impact broke wood bonds and chipped 40 g from the rock."]
        ];
        NSDictionary *big = @{NSFontAttributeName:[NSFont systemFontOfSize:21 weight:NSFontWeightSemibold],NSForegroundColorAttributeName:[NSColor whiteColor]};
        NSDictionary *small = @{NSFontAttributeName:[NSFont systemFontOfSize:17 weight:NSFontWeightMedium],NSForegroundColorAttributeName:[NSColor colorWithCalibratedRed:.88 green:.92 blue:.85 alpha:1]};
        int i=0;
        for (NSArray<NSString*> *line in lines) {
            NSBitmapImageRep *b = [[NSBitmapImageRep alloc] initWithBitmapDataPlanes:nullptr pixelsWide:1280 pixelsHigh:122 bitsPerSample:8 samplesPerPixel:4 hasAlpha:YES isPlanar:NO colorSpaceName:NSDeviceRGBColorSpace bytesPerRow:0 bitsPerPixel:0];
            [NSGraphicsContext saveGraphicsState];
            [NSGraphicsContext setCurrentContext:[NSGraphicsContext graphicsContextWithBitmapImageRep:b]];
            const CGFloat w=ceil([line[1] sizeWithAttributes:small].width)+42;
            [[NSColor colorWithCalibratedRed:.04 green:.10 blue:.11 alpha:.87] setFill];
            [[NSBezierPath bezierPathWithRoundedRect:NSMakeRect(32,27,w,74) xRadius:9 yRadius:9] fill];
            [line[0] drawAtPoint:NSMakePoint(52,63) withAttributes:big];
            [line[1] drawAtPoint:NSMakePoint(52,40) withAttributes:small];
            [NSGraphicsContext restoreGraphicsState];
            if(![[b representationUsingType:NSBitmapImageFileTypePNG properties:@{}] writeToFile:[NSString stringWithFormat:@"build/%@%d.png",@"matter",i++] atomically:YES])return 1;
        }
    }
}
