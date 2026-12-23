pub use crate::geometry::*;
pub use crate::page_manager::*;
use crate::error::Res;
use crate::metal::{Buffer, DeviceRef, Draw, EncoderRef, MTLIndexType, MTLPrimitiveType, MTLRenderCommandEncoder};
use crate::visibility::{Batches, Bounds, Frustum};
use crate::work_ranges::work_each;
use crate::world::World;
use std::collections::BTreeMap;

type P = PageManager;

// A full cell has six triangles, each ordered centre, left, right. Keep the
// centre of each face for its packed normal. Reuse the previous right corner
// as the next left, including the closing edge of the fan.
const FAN: [u16; 18] = [0, 17, 2, 3, 2, 5, 6, 5, 8, 9, 8, 11, 12, 11, 14, 15, 14, 17];
const _: () = assert!(P::VERTICES.is_multiple_of(FAN.len()));

/// Metal storage is immutable once submitted. Replacing a buffer is safe even
/// if an earlier drawable still references the previous generation.
#[derive(Default)]
pub struct Page {
    coarse: Geometry, full: Geometry, edits: BTreeMap<usize, Geometry>, bounds: Bounds,
    // Fine panels can be evicted or arrive after the coarse mesh was updated.
    revision: i32, fine_revision: i32,
}
#[derive(Default)]
pub struct ValleyDraw { manager: PageManager, pub pages: Vec<Page>, pub eye: V2, center: usize, land: Extent, fan: Option<Buffer> }
impl ValleyDraw {
    /// Pages with their full mesh resident.
    pub fn detailed(&self) -> usize { self.pages.iter().filter(|p| p.full.count > 0).count() }
    pub fn reset(&mut self, device: &DeviceRef, w: &World) -> Res {
        self.pages.clear();
        self.manager = PageManager::default();
        let Some(terrain) = &w.base.terrain else { return Ok(()) };
        if self.fan.is_none() { self.fan = Buffer::with(device, &FAN); }
        let g = &**terrain;
        self.manager = PageManager::new(terrain.clone());
        let land = g.extent();
        self.land = land;
        let start = P::index(land, w.spawn.p.xz());
        // Each page is built and uploaded by one worker.
        let mut work: Vec<(Page, Res)> = (0..self.manager.queued.len()).map(|_| (Page::default(), Ok(()))).collect();
        work_each(&mut work, |i, (page, result)| {
            let m = P::distant(g, i, None);
            for v in &m.v { page.bounds.include_vertex(v); }
            page.bounds.lo -= v3(0.08, 1.5, 0.08);
            page.bounds.hi += v3(0.08, 1.5, 0.08);
            *result = page.coarse.set(device, &m);
            if result.is_ok() && P::range(land, i, start) <= 1 { *result = P::fine(device, g, i).map(|full| page.full = full); }
        });
        for (i, (page, result)) in work.into_iter().enumerate() {
            result?;
            self.manager.queued[i] = page.full.count > 0;
            self.pages.push(page);
        }
        Ok(())
    }
    pub fn focus(&mut self, device: &DeviceRef, b: &Bed, eye: V2) -> Res {
        self.eye = eye;
        self.center = P::index(b.extent, eye);
        let ValleyDraw { manager, pages, center, .. } = self;
        manager.prepare(device, eye, |id, full| pages[id].full = full)?;
        let Some(g) = &b.terrain else { return Ok(()) };
        for (i, page) in pages.iter_mut().enumerate() {
            if page.revision != b.revision {
                if (0..P::PANELS).any(|k| b.stamps[P::patch(b.extent, i, k)] > page.revision) { page.coarse.set(device, &P::distant(g, i, Some(b)))?; }
                page.revision = b.revision;
            }
            if page.full.count == 0 { continue; }
            if P::distance2(b.extent, eye, i) > sq(17.) {
                page.full = Geometry::default();
                page.edits.clear();
                page.fine_revision = 0;
                manager.queued[i] = false;
                continue;
            }
            if page.fine_revision == b.revision || P::range(b.extent, i, *center) > 1 { continue; }
            for k in 0..P::PANELS {
                let stamp = b.stamps[P::patch(b.extent, i, k)];
                if stamp <= page.fine_revision { continue; }
                let mut m = Mesh::default();
                let bounds = P::panel(&mut m, g, i, k, Some(b));
                let edit = page.edits.entry(k).or_default();
                edit.set(device, &m)?;
                edit.bounds = bounds;
                page.bounds.include(edit.bounds.lo);
                page.bounds.include(edit.bounds.hi);
            }
            page.fine_revision = b.revision;
        }
        Ok(())
    }
    pub fn draw(&self, encoder: &EncoderRef, view: Option<&Frustum>, flat: bool) {
        let fan = self.fan.as_ref().filter(|_| flat);
        for (i, p) in self.pages.iter().enumerate() {
            if view.is_some_and(|v| !v.sees(&p.bounds)) { continue; }
            if p.full.count == 0 || P::distance2(self.land, self.eye, i) > sq(7.5) { p.coarse.draw(encoder, None); continue; }
            // Test intact runs against their original panel bounds. An edit
            // can extend above or below them, so it has a separate test.
            let send = |start: usize, end: usize| if start < end {
                encoder.vertex_buffer(p.full.vertices.as_ref(), 0, 0);
                let draw = |first: i32, count: i32| {
                    if let Some(indices) = fan {
                        crate::pass_profile::count(count as usize);
                        // SAFETY: every run consists of complete 18-vertex cells.
                        // ground() adds each instance's offset to the base vertex.
                        unsafe {
                            encoder.drawIndexedPrimitives_indexCount_indexType_indexBuffer_indexBufferOffset_instanceCount_baseVertex_baseInstance(
                                MTLPrimitiveType::Triangle, FAN.len(), MTLIndexType::UInt16, indices, 0,
                                count as usize / FAN.len(), first as isize, 0);
                        }
                    } else { encoder.triangles(first as usize, count as usize); }
                };
                if let Some(view) = view { Batches::visit_groups(&p.full.batches.groups[start..end], view, draw); }
                else { draw((start * P::VERTICES) as i32, ((end - start) * P::VERTICES) as i32); }
            };
            let mut start = 0;
            for (&k, edit) in &p.edits {
                send(start, k);
                if view.is_none_or(|v| v.sees(&edit.bounds)) { edit.draw(encoder, None); }
                start = k + 1;
            }
            send(start, P::PANELS);
        }
    }
}
