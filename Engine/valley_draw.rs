pub use crate::geometry::*;
pub use crate::page_manager::*;
use crate::error::Res;
use crate::metal::{DeviceRef, Draw, EncoderRef};
use crate::visibility::{Bounds, Cluster, Frustum};
use crate::work_ranges::work_each;
use crate::world::World;
use std::collections::BTreeMap;

type P = PageManager;

/// Metal storage is immutable once submitted. Replacing a buffer is safe even
/// if an earlier drawable still references the previous generation.
#[derive(Default)]
pub struct Page { coarse: Geometry, full: Geometry, edits: BTreeMap<usize, Geometry>, bounds: Bounds, revision: i32 }
impl Page {
    /// Keep the existing Voronoi triangles, including their material,
    /// order and normals. Only submit visible runs of complete panels.
    fn detail(&mut self, device: &DeviceRef, mesh: &Mesh) -> Res {
        self.full.set(device, mesh)?;
        self.full.batches.groups = mesh.v.chunks_exact(P::VERTICES).enumerate().map(|(i, panel)| {
            let mut bounds = Bounds::default();
            for v in panel { bounds.include_vertex(v); }
            Cluster { bounds, start: (i * P::VERTICES) as i32, count: P::VERTICES as i32 }
        }).collect();
        Ok(())
    }
}
#[derive(Default)]
pub struct ValleyDraw { manager: PageManager, pub pages: Vec<Page>, pub eye: V2, center: usize }
impl ValleyDraw {
    /// Pages with their full mesh resident.
    pub fn detailed(&self) -> usize { self.pages.iter().filter(|p| p.full.count > 0).count() }
    pub fn reset(&mut self, device: &DeviceRef, w: &World) -> Res {
        self.pages.clear();
        self.manager = PageManager::default();
        let Some(terrain) = &w.base.terrain else { return Ok(()) };
        let g = &**terrain;
        self.manager = PageManager::new(terrain.clone());
        let start = P::index(w.spawn.p.xz());
        // Each page is built and uploaded by one worker.
        let mut work: Vec<(Page, Res)> = (0..P::COUNT).map(|_| (Page::default(), Ok(()))).collect();
        work_each(&mut work, |i, (page, result)| {
            let m = P::distant(g, i, None);
            for v in &m.v { page.bounds.include_vertex(v); }
            page.bounds.lo -= v3(0.08, 1.5, 0.08);
            page.bounds.hi += v3(0.08, 1.5, 0.08);
            *result = page.coarse.set(device, &m);
            if result.is_ok() && P::range(i, start) <= 1 { *result = page.detail(device, &P::fine(g, i)); }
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
        self.center = P::index(eye);
        let ValleyDraw { manager, pages, center, .. } = self;
        manager.prepare(eye, |id, m| pages[id].detail(device, m))?;
        let Some(g) = &b.terrain else { return Ok(()) };
        for (i, page) in pages.iter_mut().enumerate() {
            if page.revision != b.revision {
                if (0..P::PANELS).any(|k| b.stamps[P::patch(i, k)] > page.revision) { page.coarse.set(device, &P::distant(g, i, Some(b)))?; }
                page.revision = b.revision;
            }
            if page.full.count == 0 { continue; }
            if P::distance2(eye, i) > sq(17.) {
                page.full = Geometry::default();
                page.edits.clear();
                manager.queued[i] = false;
                continue;
            }
            if P::range(i, *center) > 1 { continue; }
            for k in 0..P::PANELS {
                let stamp = b.stamps[P::patch(i, k)];
                if stamp == 0 || page.edits.get(&k).is_some_and(|g| g.revision == stamp) { continue; }
                let mut m = Mesh::default();
                P::panel(&mut m, g, i, k, Some(b));
                for v in &m.v { page.bounds.include_vertex(v); }
                let edit = page.edits.entry(k).or_default();
                edit.set(device, &m)?;
                edit.revision = stamp;
            }
        }
        Ok(())
    }
    pub fn draw(&self, encoder: &EncoderRef, view: Option<&Frustum>) {
        for (i, p) in self.pages.iter().enumerate() {
            if view.is_some_and(|v| !v.sees(&p.bounds)) { continue; }
            if p.full.count == 0 || P::distance2(self.eye, i) > sq(7.5) { p.coarse.draw(encoder, None); continue; }
            if p.edits.is_empty() { p.full.draw(encoder, view); continue; }
            // Replace the edited panels between the untouched runs.
            let mut start = 0;
            let send = |start: usize, end: usize| if start < end {
                encoder.vertex_buffer(p.full.vertices.as_ref(), 0, 0);
                encoder.triangles(start * P::VERTICES, (end - start) * P::VERTICES);
            };
            for (&k, edit) in &p.edits {
                send(start, k);
                edit.draw(encoder, None);
                start = k + 1;
            }
            send(start, P::PANELS);
        }
    }
}
