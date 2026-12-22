use hewn::display::*;

fn same(a: V2, b: V2) { assert!(length(a - b) < 0.002); }

fn main() {
    // Presentation is always the drawable. Only world rendering can scale.
    let native = FrameSize::for_display(2560, 1440, 100, false);
    assert!(native.native());
    let old_ultra = FrameSize::for_display(1280, 720, 100, true);
    assert!(!old_ultra.native() && old_ultra.world_width == native.width && old_ultra.world_height == native.height);
    for pixels in [v2(2560., 1440.), v2(3024., 1964.), v2(1010., 600.), v2(1511., 981.),
                   v2(3840., 2160.), v2(3001., 1247.), v2(1101., 1920.), v2(640., 480.)] {
        for scale in [50, 70, 85, 99, 100] {
            let size = FrameSize::for_display(pixels.x as i32, pixels.y as i32, scale, false);
            assert!(size.width as f32 == pixels.x && size.height as f32 == pixels.y);
            assert!((size.world_width as f32 - size.width as f32 * scale as f32 * 0.01).abs() <= 0.501);
            assert!((size.world_height as f32 - size.height as f32 * scale as f32 * 0.01).abs() <= 0.501);
            let large = FrameSize::for_display(size.width, size.height, scale, true);
            assert!(large.world_width == 2 * size.world_width && large.world_height == 2 * size.world_height);
        }
        for zoom in DisplaySettings::MIN_ZOOM..=DisplaySettings::MAX_ZOOM {
            let ui = Viewport::new(pixels, zoom);
            same(ui.pixel(Viewport::CENTER), pixels * 0.5);
            same(ui.pixel(ui.top_left()), V2::ZERO);
            same(ui.pixel(ui.bottom_right()), pixels);
            same((ui.top_left() - Viewport::CENTER) * ui.ndc_scale(), v2(-1., 1.));
            same((ui.bottom_right() - Viewport::CENTER) * ui.ndc_scale(), v2(1., -1.));
            // Exercise backing scale changes and a rounded window size during live resize.
            for bounds in [pixels, pixels * 0.5, v2((pixels.x * 0.5).ceil(), (pixels.y * 0.5).ceil()), v2(1123., 685.)] {
                for y in (0..=720).step_by(45) { for x in (0..=1280).step_by(64) {
                    let p = v2(x as f32, y as f32);
                    same(ui.from_view(ui.pixel(p) / pixels * bounds, bounds), p);
                } }
            }
        }
    }
    println!("Display sizing, UI alignment and mouse mapping passed");
}
