//! Struck rocks are drawn on their own. All other scenery lies sorted in one
//! large buffer, and sorting it again for a single bullet mark would cost more
//! than the rest of the frame.
use crate::contact::Swap;
use crate::error::Res;
use crate::geometry::Geometry;
use crate::metal::{DeviceRef, EncoderRef};
use crate::opened::Source;
use crate::visibility::{Bounds, Frustum};
use crate::world::*;

#[derive(Default)]
struct Struck { stamp: i32, anchored: bool, skin: Geometry }
#[derive(Default)]
pub struct StruckStone {
    rocks: Vec<Struck>,
    /// Where each face of the scenery went in the large buffers.
    places: Vec<i32>,
    /// The scenery that was sorted last, and which of it was opened.
    sorted: Option<(i32, i32)>,
}
impl StruckStone {
    /// Sort everything again at the next chance.
    pub fn reset(&mut self) { self.sorted = None; }
    /// `shade(anchored, region)` tells where sunlight changed, or everywhere.
    pub fn sync(&mut self, device: &DeviceRef, w: &World, objects: &mut Geometry, anchored: &mut Geometry,
                mut shade: impl FnMut(bool, Option<Bounds>)) -> Res {
        let (rocks, opened) = (&w.stone_damage.rocks, w.opened.ranges(Source::Props));
        let stamp = (w.stone_damage.scenery, w.opened.stamp(Source::Props, 0));
        let fresh = self.sorted != Some(stamp);
        if fresh {
            let mut out = vec![false; w.props.v.len() / 3];
            for &(a, b) in opened { out[a as usize / 3..b as usize / 3].fill(true); }
            for r in rocks.iter().filter(|r| r.stamp != 0) {
                for f in &r.faces { out[f.face as usize / 3] = true; }
                out[r.extra()].fill(true);
            }
            // Each triangle has one material and one anchor ID.
            let flowers = &w.meadow.flowers;
            objects.group(Some(anchored), device, &w.props, Some(&mut self.places), |i, v| {
                let anchor = v.anchor();
                if out[i] { -1 } else if anchor == 0 { 0 } else if flowers.stem(anchor) >= 0 { -1 } else { 1 }
            })?;
            objects.bent.clear();
            anchored.bent.clear();
            self.rocks.clear();
            self.sorted = Some(stamp);
            shade(false, None);
            shade(true, None);
        }
        self.rocks.resize_with(rocks.len(), Struck::default);
        let mut hidden: Option<Vec<bool>> = None;
        for (own, r) in self.rocks.iter_mut().zip(rocks) {
            if own.stamp == r.stamp { continue; }
            own.anchored = r.anchor != 0;
            if own.stamp == 0 && !fresh {
                let places = r.faces.iter().map(|f| self.places[f.face as usize / 3]).filter(|&k| k >= 0);
                if own.anchored { anchored.bend(places); } else { objects.bend(places); }
            }
            // Leave out what was opened, face by face like the scenery, as
            // damage can part one rock into several solids.
            if hidden.is_none() && !opened.is_empty() {
                let mut out = vec![false; w.props.v.len() / 3];
                for &(a, b) in opened { out[a as usize / 3..b as usize / 3].fill(true); }
                hidden = Some(out);
            }
            let faces = r.faces.iter().map(|f| f.face as usize / 3).chain(r.extra());
            let mut skin = Mesh::default();
            for k in faces.filter(|&k| hidden.as_ref().is_none_or(|out| !out[k])) {
                let t = &w.props.v[3 * k..3 * k + 3];
                if !Swap::empty(t) { skin.v.extend_from_slice(t); }
            }
            own.skin.set(device, &skin)?;
            own.stamp = r.stamp;
            own.skin.bounds = Bounds::default();
            for v in &r.original.v { own.skin.bounds.include(v.pos()); }
            // Soil can carry an anchored rock up, or be dug away below it.
            let shift = if own.anchored { let y = w.anchor_support(r.anchor).x; if y.is_finite() { y } else { 0. } } else { 0. };
            let mut region = own.skin.bounds;
            region.lo.y += shift.min(0.) - 0.02;
            region.hi.y += shift.max(0.) + 0.02;
            if own.anchored { own.skin.bounds.lo.y -= 1.2; own.skin.bounds.hi.y += 1.2; }
            shade(own.anchored, Some(region));
        }
        Ok(())
    }
    pub fn draw(&self, e: &EncoderRef, anchored: bool, view: Option<&Frustum>) {
        for r in self.rocks.iter().filter(|r| r.anchored == anchored && r.skin.count != 0) {
            if view.is_none_or(|v| v.sees(&r.skin.bounds)) { r.skin.draw(e, None); }
        }
    }
    pub fn vertices(&self) -> i32 { self.rocks.iter().map(|r| r.skin.count).sum() }
    pub fn worked(&self) -> bool { self.rocks.iter().any(|r| r.skin.worked) }
}
