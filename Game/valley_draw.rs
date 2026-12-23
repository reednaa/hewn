pub use crate::geometry::*;
pub use crate::page_manager::*;
use crate::error::Res;
use crate::metal::{Buffer, DeviceRef, Draw, EncoderRef, MTLIndexType, MTLPrimitiveType, MTLRenderCommandEncoder};
use crate::visibility::{Batches, Bounds, Frustum};
use crate::work_ranges::work_each;
use crate::world::World;
use crate::far_land::{BLOCK, FarLand};
use std::collections::BTreeMap;
use std::sync::mpsc::Receiver;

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
pub struct ValleyDraw {
    manager: PageManager, pub pages: Vec<Page>, pub eye: V2, center: usize, land: Extent, fan: Option<Buffer>,
    /// Pages with ground of their own. All of them, in a small world.
    active: Vec<usize>,
    /// The rest of a wide land, and the blocks of it that pages replace.
    pub far: FarLand,
    ready: Vec<bool>,
    /// Blocks where somebody moved so much earth that it shows from afar.
    /// They keep their pages wherever the eye goes.
    worked: Vec<bool>, surveyed: i32, ticks: u32,
    running: Vec<(usize, Receiver<Res<Vec<(usize, Geometry, Bounds)>>>)>,
}
impl ValleyDraw {
    /// Pages with their full mesh resident.
    pub fn detailed(&self) -> usize { self.pages.iter().filter(|p| p.full.count > 0).count() }
    /// Pages are kept this far from the eye, and built a little nearer.
    const KEEP: f32 = 105.;
    const BUILD: f32 = 80.;
    /// Ground of one page as it was grown.
    fn page(device: &DeviceRef, g: &WorldGenerator, i: usize) -> Res<(Geometry, Bounds)> {
        let m = P::distant(g, i, None);
        let (mut coarse, mut bounds) = (Geometry::default(), Bounds::default());
        for v in &m.v { bounds.include_vertex(v); }
        bounds.lo -= v3(0.08, 1.5, 0.08);
        bounds.hi += v3(0.08, 1.5, 0.08);
        coarse.set(device, &m)?;
        Ok((coarse, bounds))
    }
    fn block_distance(land: Extent, eye: V2, block: usize) -> f32 {
        let side = land.metres / BLOCK;
        let low = v2((block as i32 % side * BLOCK) as f32, (block as i32 / side * BLOCK) as f32) - land.half();
        distance(eye, vclamp(eye, low, low + BLOCK as f32))
    }
    /// Pages on a block of a wide land.
    fn pages_of(land: Extent, block: usize) -> Vec<usize> {
        const N: i32 = BLOCK / WorldSpec::PAGE;
        let (block, side) = (block as i32, land.metres / BLOCK);
        (0..N * N).map(|k| ((block / side * N + k / N) * land.side() + block % side * N + k % N) as usize).collect()
    }
    fn survey(&mut self, b: &Bed) {
        const SHOWS: f32 = 0.12;
        self.ticks += 1;
        if self.surveyed == b.revision || self.surveyed >= 0 && self.ticks < 120 { return; }
        (self.surveyed, self.ticks) = (b.revision, 0);
        self.worked.clear();
        self.worked.resize(self.ready.len(), false);
        let side = self.land.metres / BLOCK;
        for &id in &b.modified {
            let c = &b.cells[b.disturbed(id) as usize];
            if c.offset().abs() < SHOWS { continue; }
            let q = (c.site + self.land.half()) / BLOCK as f32;
            let at = |v: f32| clamp(v.floor() as i32, 0, side - 1);
            self.worked[(at(q.y) * side + at(q.x)) as usize] = true;
        }
    }
    /// Follow the eye through a wide land.
    fn stream(&mut self, device: &DeviceRef, b: &Bed, eye: V2) -> Res {
        self.survey(b);
        let Some(g) = self.manager.generator.clone() else { return Ok(()) };
        let land = self.land;
        for i in (0..self.running.len()).rev() {
            let result = match self.running[i].1.try_recv() { Ok(r) => r, Err(std::sync::mpsc::TryRecvError::Empty) => continue, Err(_) => Err(crate::error::Error::new("Terrain worker stopped")) };
            let (block, _) = self.running.remove(i);
            for (id, coarse, bounds) in result? {
                // The full mesh may have arrived first.
                let page = &mut self.pages[id];
                (page.coarse, page.bounds, page.revision) = (coarse, bounds, 0);
                self.active.push(id);
            }
            self.ready[block] = true;
        }
        for block in 0..self.ready.len() {
            if !self.ready[block] || self.worked[block] || Self::block_distance(land, eye, block) < Self::KEEP { continue; }
            self.ready[block] = false;
            let gone = Self::pages_of(land, block);
            self.active.retain(|i| !gone.contains(i));
            for i in gone { self.pages[i] = Page::default(); self.manager.queued[i] = false; }
        }
        if self.running.len() >= 2 { return Ok(()); }
        let next = (0..self.ready.len()).filter(|&b| !self.ready[b] && !self.running.iter().any(|r| r.0 == b))
            .map(|b| (Self::block_distance(land, eye, b), b)).filter(|d| d.0 < Self::BUILD || self.worked[d.1]).min_by(|a, b| a.0.total_cmp(&b.0));
        let Some((_, block)) = next else { return Ok(()) };
        let device = objc2::Message::retain(device);
        if let Some(work) = crate::scheduler::try_background(move || objc2::rc::autoreleasepool(|_| {
            Self::pages_of(land, block).into_iter().map(|i| Self::page(&device, &g, i).map(|(c, b)| (i, c, b))).collect()
        })) { self.running.push((block, work)); }
        Ok(())
    }
    pub fn reset(&mut self, device: &DeviceRef, w: &World) -> Res {
        self.pages.clear();
        (self.active, self.ready, self.running, self.far) = Default::default();
        (self.worked, self.surveyed, self.ticks) = (Vec::new(), -1, 0);
        self.manager = PageManager::default();
        let Some(terrain) = &w.base.terrain else { return Ok(()) };
        if self.fan.is_none() { self.fan = Buffer::with(device, &FAN); }
        let g = &**terrain;
        self.manager = PageManager::new(terrain.clone());
        let land = g.extent();
        self.land = land;
        let start = P::index(land, w.spawn.p.xz());
        // Each page is built and uploaded by one worker.
        self.active = (0..self.manager.queued.len()).collect();
        if w.plots.used() {
            self.far = FarLand::new(device, g, &w.plots)?;
            self.ready = (0..self.far.blocks.len()).map(|b| Self::block_distance(land, w.spawn.p.xz(), b) < Self::BUILD).collect();
            self.active = (0..self.ready.len()).filter(|&b| self.ready[b]).flat_map(|b| Self::pages_of(land, b)).collect();
        }
        self.pages.resize_with(self.manager.queued.len(), Page::default);
        let active = &self.active;
        let mut work: Vec<(Page, Res)> = active.iter().map(|_| (Page::default(), Ok(()))).collect();
        work_each(&mut work, |k, (page, result)| {
            let i = active[k];
            *result = Self::page(device, g, i).map(|(c, b)| (page.coarse, page.bounds) = (c, b));
            if result.is_ok() && P::range(land, i, start) <= 1 { *result = P::fine(device, g, i).map(|full| page.full = full); }
        });
        for (&i, (page, result)) in self.active.iter().zip(work) {
            result?;
            self.manager.queued[i] = page.full.count > 0;
            self.pages[i] = page;
        }
        Ok(())
    }
    pub fn focus(&mut self, device: &DeviceRef, b: &Bed, eye: V2) -> Res {
        self.eye = eye;
        self.center = P::index(b.extent, eye);
        if self.far.used() { self.stream(device, b, eye)?; }
        let ValleyDraw { manager, pages, center, active, .. } = self;
        manager.prepare(device, eye, |id, full| pages[id].full = full)?;
        let Some(g) = &b.terrain else { return Ok(()) };
        for &i in active.iter() {
            let page = &mut pages[i];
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
        if self.far.used() { self.far.draw_ground(encoder, view, |b| self.ready[b]); }
        for &i in &self.active {
            let p = &self.pages[i];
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
