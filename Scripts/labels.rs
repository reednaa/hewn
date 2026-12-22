//! Lower thirds for the slow motion contact study. No changes to scene pixels elsewhere.
use objc2::AnyThread;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::*;
use objc2_foundation::*;

const LINES: [[&str; 2]; 10] = [
    ["Fresh edge", "Two flakes, lashed to a gathered stick."],
    ["Four swings", "Each blow meets the surface left by the last one."],
    ["First contact, slowed down", "Chips fly from both the boulder and the cutting edge."],
    ["The cavity", "17.62 g came away from the boulder."],
    ["The same edge", "The cutting edge lost 4.52 g of flint."],
    ["Pick against wood", "The pick point breaks wood bonds where it strikes."],
    ["The corner post", "The cut crosses a load-bearing timber."],
    ["Loss of support", "Poles lose support and carry their branches down with them."],
    ["The final strokes", "The surviving fibres carry the weight of the crown."],
    ["On the boulder", "The impact broke wood bonds and chipped 40 g from the rock."],
];
fn style(size: f64, weight: f64, color: &NSColor) -> Retained<NSDictionary<NSString, AnyObject>> {
    let font = NSFont::systemFontOfSize_weight(size, weight);
    unsafe { NSDictionary::from_slices(&[NSFontAttributeName, NSForegroundColorAttributeName], &[&**font as &AnyObject, &**color as &AnyObject]) }
}
fn main() {
    let (semibold, medium) = unsafe { (NSFontWeightSemibold, NSFontWeightMedium) };
    let big = style(21., semibold, &NSColor::whiteColor());
    let small = style(17., medium, &NSColor::colorWithCalibratedRed_green_blue_alpha(0.88, 0.92, 0.85, 1.));
    for (i, [title, text]) in LINES.into_iter().enumerate() {
        let (title, text) = (NSString::from_str(title), NSString::from_str(text));
        // SAFETY: AppKit owns the pixels, and the attributes are a font and a colour.
        unsafe {
            let b = NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
                NSBitmapImageRep::alloc(), std::ptr::null_mut(), 1280, 122, 8, 4, true, false, NSDeviceRGBColorSpace, 0, 0).unwrap();
            NSGraphicsContext::saveGraphicsState_class();
            NSGraphicsContext::setCurrentContext(NSGraphicsContext::graphicsContextWithBitmapImageRep(&b).as_deref());
            let width = text.sizeWithAttributes(Some(&small)).width.ceil() + 42.;
            NSColor::colorWithCalibratedRed_green_blue_alpha(0.04, 0.10, 0.11, 0.87).setFill();
            NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(NSRect::new(NSPoint::new(32., 27.), NSSize::new(width, 74.)), 9., 9.).fill();
            title.drawAtPoint_withAttributes(NSPoint::new(52., 63.), Some(&big));
            text.drawAtPoint_withAttributes(NSPoint::new(52., 40.), Some(&small));
            NSGraphicsContext::restoreGraphicsState_class();
            let png = b.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new()).unwrap();
            assert!(png.writeToFile_atomically(&NSString::from_str(&format!("build/matter{i}.png")), true));
        }
    }
}
