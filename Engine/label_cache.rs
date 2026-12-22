use crate::error::{Error, FastHasher, Res};
use crate::metal::{Buffer, Device, MTLResource};
use objc2_core_foundation::*;
use objc2_core_graphics::*;
use objc2_core_text::*;
use objc2_foundation::NSString;
use std::collections::HashMap;
use std::hash::BuildHasherDefault;
use std::ptr::{null, null_mut};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Run {
    pub start: u32, pub pitch: u32, pub height: u32,
    pub left: f32, pub up: f32, pub advance: f32,
    pub shortened: bool,
}
#[derive(Clone, Copy, PartialEq)]
struct Style { face: i32, size: f32, track: f32, limit: f32 }

/// Shape and rasterize each line once at its final device size. A cached run
/// is grayscale coverage, independent of its colour and screen position.
/// Appending fresh bytes is safe while previous commands read the prefix.
/// On a reset we allocate a new buffer and let Metal retain the old one.
#[derive(Default)]
pub struct LabelCache {
    /// Runs grouped by text, so that a lookup never allocates a key.
    lines: HashMap<String, Vec<(Style, Run)>, BuildHasherDefault<FastHasher>>,
    count: usize,
    /// Fonts at the sizes in use. Looking one up by name is slow.
    fonts: Vec<(i32, f32, CFRetained<CTFont>)>,
    pub device: Option<Device>,
    pub bytes: Option<Buffer>,
    pub used: usize,
    pub scale: f32,
}

fn shape(text: &str, font: &CTFont, tracking: f32) -> CFRetained<CTLine> {
    // SAFETY: plain Core Text calls. The attribute values have the types documented for their keys.
    unsafe {
        let yes = CFBoolean::new(true);
        let kern = CFNumber::new_f32(tracking);
        let mut keys: Vec<&CFString> = vec![kCTFontAttributeName, kCTForegroundColorFromContextAttributeName];
        let mut values: Vec<&CFType> = vec![font, yes];
        if tracking != 0. { keys.push(kCTKernAttributeName); values.push(&kern); }
        let attributes = CFDictionary::<CFString, CFType>::from_slices(&keys, &values);
        let string = CFAttributedString::new(None, Some(&CFString::from_str(text)), Some(attributes.as_opaque()))
            .expect("attributed string");
        CTLine::with_attributed_string(&string)
    }
}
fn width(line: &CTLine) -> f64 { unsafe { line.typographic_bounds(null_mut(), null_mut(), null_mut()) } }

impl LabelCache {
    fn font(&mut self, face: i32, pixels: f32) -> CFRetained<CTFont> {
        if let Some((_, _, font)) = self.fonts.iter().find(|f| f.0 == face && f.1 == pixels) { return font.clone(); }
        let name = CFString::from_static_str(["AvenirNext-DemiBold", "Georgia-Bold", "Menlo-Bold"][face as usize]);
        let font = unsafe { CTFont::with_name(&name, pixels as CGFloat, null()) };
        if self.fonts.len() >= 64 { self.fonts.clear(); }
        self.fonts.push((face, pixels, font.clone()));
        font
    }
    /// Number of cached lines.
    pub fn len(&self) -> usize { self.count }
    pub fn is_empty(&self) -> bool { self.count == 0 }
    pub fn begin(&mut self, pixel_scale: f32) {
        if self.scale != pixel_scale || self.used > 16 * 1024 * 1024 || self.count > 2048 {
            self.scale = pixel_scale;
            self.used = 0;
            self.lines.clear();
            self.fonts.clear();
            self.count = 0;
            self.bytes = None;
        }
    }
    pub fn reserve(&mut self, count: usize) -> Res {
        if self.bytes.as_ref().is_some_and(|b| self.used + count <= b.size()) { return Ok(()); }
        let mut capacity = 1024 * 1024;
        while capacity < self.used + count { capacity *= 2; }
        let next = self.device.as_ref()
            .and_then(|d| Buffer::shared(d, capacity))
            .ok_or_else(|| Error::new("Could not allocate interface text"))?;
        if let Some(old) = self.bytes.as_ref().filter(|_| self.used > 0) {
            // SAFETY: both are shared buffers of at least `used` bytes.
            unsafe { std::ptr::copy_nonoverlapping(old.ptr::<u8>(), next.ptr::<u8>(), self.used); }
        }
        next.setLabel(Some(&NSString::from_str("Interface lettering")));
        self.bytes = Some(next);
        Ok(())
    }
    pub fn get(&mut self, s: &str, face: i32, size: f32, track: f32, limit: f32) -> Res<Run> {
        let style = Style { face, size, track, limit };
        if let Some(runs) = self.lines.get(s) {
            if let Some((_, run)) = runs.iter().find(|(key, _)| *key == style) { return Ok(*run); }
            if limit > 0. {
                // Reuse text measured for a panel or prompt that fits unchanged.
                let whole = Style { limit: 0., ..style };
                if let Some((_, run)) = runs.iter().find(|(key, _)| *key == whole)
                    && run.advance <= limit * self.scale { return Ok(*run); }
            }
        }
        let run = self.rasterize(s, face, size, track, limit)?;
        self.lines.entry(s.to_owned()).or_default().push((style, run));
        self.count += 1;
        Ok(run)
    }
    fn rasterize(&mut self, s: &str, face: i32, size: f32, track: f32, limit: f32) -> Res<Run> {
        let mut px = size * self.scale;
        let spacing = track * self.scale;
        let bound = if limit > 0. { limit } else { 1200. } * self.scale;
        let mut font = self.font(face, px);
        let mut line = shape(s, &font, spacing);
        let mut length = width(&line) as f32;
        // A long user name or recipe must not shrink to a hairline. Keep
        // the type readable and use a real, glyph-aware ellipsis if needed.
        if length > bound {
            px *= (0.93f32).max(bound / length);
            font = self.font(face, px);
            line = shape(s, &font, spacing);
        }
        let shortened = width(&line) > bound as f64 + 0.01;
        if shortened {
            let token = shape("…", &font, spacing);
            line = unsafe { line.truncated_line(bound as f64, CTLineTruncationType::End, Some(&token)) }
                .unwrap_or_else(|| shape("", &font, 0.));
        }
        let (mut ascent, mut descent) = (0f64, 0f64);
        length = unsafe { line.typographic_bounds(&mut ascent, &mut descent, null_mut()) } as f32;
        let pad = (0.14 * px).ceil() + 1.;
        let up = (ascent as f32).ceil() + pad;
        let rows = (up + (descent as f32).ceil() + pad) as u32;
        let pitch = ((length.ceil() + pad * 2.) as u32 + 15) & !15;
        let count = rows as usize * pitch as usize;
        self.reserve(count)?;
        let bytes = self.bytes.as_ref().expect("reserved");
        // SAFETY: `reserve` left room for `count` bytes after `used`, and no
        // command reads beyond the runs that are already published.
        unsafe {
            let address = bytes.ptr::<u8>().add(self.used);
            address.write_bytes(0, count);
            let space = CGColorSpace::new_device_gray();
            let ctx = CGBitmapContextCreate(address.cast(), pitch as usize, rows as usize, 8, pitch as usize,
                space.as_deref(), CGImageAlphaInfo::None.0).ok_or_else(|| Error::new("Could not draw interface text"))?;
            let ctx = Some(&*ctx);
            CGContext::set_should_smooth_fonts(ctx, false);
            CGContext::set_should_antialias(ctx, true);
            CGContext::set_should_subpixel_position_fonts(ctx, true);
            CGContext::set_gray_fill_color(ctx, 1., 1.);
            CGContext::set_text_position(ctx, pad as CGFloat, (rows as f32 - up) as CGFloat);
            line.draw(ctx.unwrap());
        }
        let run = Run { start: self.used as u32, pitch, height: rows, left: pad, up, advance: length, shortened };
        self.used += count;
        Ok(run)
    }
}
