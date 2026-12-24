pub use crate::world::*;
use crate::error::{Error, Res};
use crate::metal::{Buffer, Commands, DeviceRef, done};

const PATCHES: usize = (Bed::ACROSS * Bed::DOWN) as usize;

/// A frame owns its shared buffers until Metal has finished reading them.
/// Each slot also remembers exactly which CPU state is already resident.
/// Serial captures use one slot. Interactive play can overlap three frames.
pub struct FrameUpload {
    pub submitted: Option<Commands>,
    pub people: Option<Buffer>,
    pub wearers: Option<Buffer>,
    pub moving: Option<Buffer>,
    pub(crate) flowers: Option<Buffer>,
    pub poses: Option<Buffer>,
    pub supports: Option<Buffer>,
    pub anchors: Option<Buffer>,
    pub clouds: Option<Buffer>, pub parts: Option<Buffer>,
    pub grass_revision: i32,
    pub cuts: i32, pub grown: i32,
    pub bed_revision: i32,
    pub support_count: usize,
    anchor_count: usize,
    pub structure_revision: i32,
    pub patches: [i32; PATCHES],
    pub fractions: Vec<f32>,
    pub bent: Vec<i32>,
}
impl Default for FrameUpload {
    fn default() -> FrameUpload {
        FrameUpload {
            submitted: None, people: None, wearers: None, moving: None, flowers: None, poses: None, supports: None, anchors: None, clouds: None, parts: None,
            grass_revision: -1, cuts: -1, grown: -1, bed_revision: -1, support_count: 0, anchor_count: 0, structure_revision: -1,
            patches: [0; PATCHES], fractions: Vec::new(), bent: Vec::new(),
        }
    }
}

// SAFETY of every write below: `FrameUploads::acquire` hands out a slot only
// once its last command has completed, and nothing else writes the buffers.
impl FrameUpload {
    pub fn buffer(device: &DeviceRef, bytes: usize) -> Res<Buffer> {
        Buffer::shared(device, bytes).ok_or_else(|| Error::new("Frame upload allocation failed"))
    }
    pub fn geometry(&mut self, device: &DeviceRef, mesh: &Mesh) -> Res {
        self.geometry_and_marks(device, mesh, &[])
    }
    /// The marker shares this upload but stays out of shadows, reflections
    /// and the opaque culling stream. Only the main view draws the suffix.
    pub fn geometry_and_marks(&mut self, device: &DeviceRef, mesh: &Mesh, marks: &[Vertex]) -> Res {
        self.geometry_gap(device,mesh,marks,mesh.v.len(),0,&[])
    }
    pub(crate) fn reserve_vertices(&mut self,device:&DeviceRef,count:usize)->Res {
        let bytes=count*size_of::<Vertex>();
        if bytes == 0 { return Ok(()); }
        let fits = self.moving.as_ref().is_some_and(|b| {
            let size = b.size();
            size >= bytes && !(size > 4 * 1024 * 1024 && size > 4 * bytes)
        });
        if !fits { self.moving = Some(Self::buffer(device, bytes + bytes / 4)?); }
        Ok(())
    }
    pub(crate) fn geometry_gap(&mut self, device:&DeviceRef,mesh:&Mesh,marks:&[Vertex],first:usize,extra:usize,cpu:&[Vertex])->Res {
        let n=mesh.v.len()+extra;
        if n+marks.len()==0 { return Ok(()); }
        self.reserve_vertices(device,n+marks.len())?;
        // SAFETY: the slot is idle. Deferred compute starts only after commit.
        let dst=unsafe { self.moving.as_ref().unwrap().slice_mut(n+marks.len()) };
        let (world,ink)=dst.split_at_mut(n);
        crate::geometry::copy_vertices(&mut world[..first],&mesh.v[..first]);
        if !cpu.is_empty() { world[first..first+extra].copy_from_slice(cpu); }
        crate::geometry::copy_vertices(&mut world[first+extra..], &mesh.v[first..]);
        ink.copy_from_slice(marks);
        Ok(())
    }

    /// Slot indices follow the original material IDs. The GPU buffer stays
    /// in spatial draw order. Revisit previous bends as well as current ones
    /// so a recovering stem cannot retain a stale joint after leaving flex.
    pub fn meadow(&mut self, device: &DeviceRef, m: &Meadow, slot: &[i32]) -> Res {
        if slot.is_empty() || self.grass_revision == m.revision { return Ok(()); }
        // More land brings more blades. Leave room for some of them.
        let first = self.poses.is_none() || self.fractions.len() != slot.len();
        let bytes = slot.len() * size_of::<GrassPose>();
        if self.poses.as_ref().is_none_or(|b| b.size() < bytes) {
            let spare = if self.fractions.is_empty() { 0 } else { bytes / 2 };
            self.poses = Some(Self::buffer(device, bytes + spare)?);
        }
        let dst = unsafe { self.poses.as_ref().unwrap().slice_mut::<GrassPose>(slot.len()) };
        let still = |retained: f32| GrassPose { retained, joints: [0; 3] };
        if first {
            self.fractions.clone_from(&m.retained);
            for (&at, &f) in slot.iter().zip(&self.fractions) { dst[at as usize] = still(f); }
        }
        // Only sever() shortens a blade and it increments cuts. Regrowth
        // counts in grown. Footfalls and recovery can skip this scan entirely.
        if !first && (self.cuts, self.grown) != (m.cuts, m.grown) {
            for (i, (old, new)) in self.fractions.chunks_mut(64).zip(m.retained.chunks(64)).enumerate() {
                if old == new { continue; }
                for (j, (a, &b)) in old.iter_mut().zip(new).enumerate() {
                    if *a != b {
                        *a = b;
                        dst[slot[64 * i + j] as usize].retained = b;
                    }
                }
            }
        }
        (self.cuts, self.grown) = (m.cuts, m.grown);
        for &id in &self.bent {
            let id = id as usize;
            if m.flex.slot[id] < 0 { dst[slot[id] as usize] = still(m.retained[id]); }
        }
        self.bent.clear();
        for record in &m.flex.records {
            let id = record.id as usize;
            dst[slot[id] as usize] = GrassPose { retained: m.retained[id], ..record.pose };
            self.bent.push(record.id);
        }
        self.grass_revision = m.revision;
        Ok(())
    }

    pub fn ground(&mut self, device: &DeviceRef, w: &World) -> Res {
        let held = |b: &Option<Buffer>, n: usize| n == 0 || b.as_ref().is_some_and(|b| b.size() >= n * size_of::<V2>());
        // Land that grows adds columns and anchors without disturbing any.
        let grown = self.support_count != w.bed.supports.len() || self.anchor_count != w.anchor_cells.len()
            || !held(&self.supports, w.bed.supports.len()) || !held(&self.anchors, w.anchor_cells.len());
        if !grown && self.bed_revision == w.bed.revision && self.structure_revision == w.structure_revision { return Ok(()); }
        let (mask, bed) = (&w.support_mask, &w.bed.supports);
        let count = if mask.is_empty() { bed.len() } else { mask.len() };
        let bytes = count * size_of::<V2>();
        let mut all = self.structure_revision != w.structure_revision;
        if self.supports.as_ref().is_none_or(|b| b.size() < bytes) {
            self.supports = Some(Self::buffer(device, 16.max(bytes + 4096))?);
            all = true;
        }
        // SAFETY: no unfinished command reads this slot.
        let out = unsafe { self.supports.as_ref().unwrap().slice_mut::<V2>(count) };
        if w.bed.terrain.is_some() && mask.is_empty() {
            if !all && self.support_count < count { out[self.support_count..].fill(V2::ZERO); }
            w.bed.sync_supports(out, if all { -1 } else { self.bed_revision });
        } else if all || w.bed.terrain.is_some() {
            if mask.is_empty() { for (d, s) in out.iter_mut().zip(bed.iter()) { *d = *s; } } else { out.copy_from_slice(mask); }
        }
        for (k, (seen, patch)) in self.patches.iter_mut().zip(&w.bed.patches).enumerate() {
            if std::mem::replace(seen, patch.revision) == patch.revision || all { continue; }
            // The physical bed and the support buffer share row-major IDs.
            let (across, cols, tile) = (Bed::ACROSS as usize, Bed::COLS as usize, Bed::TILE as usize);
            let start = (k % across + k / across * cols) * tile;
            for row in 0..tile {
                for i in start + row * cols..start + row * cols + tile { out[i] = if mask.is_empty() { bed[i] } else { mask[i] }; }
            }
        }
        if !w.anchor_cells.is_empty() {
            let count = w.anchor_cells.len();
            let size = count * size_of::<V2>();
            if self.anchors.as_ref().is_none_or(|b| b.size() < size) { self.anchors = Some(Self::buffer(device, size)?); }
            let out = unsafe { self.anchors.as_ref().unwrap().slice_mut::<V2>(count) };
            for (k, p) in out.iter_mut().enumerate() { *p = w.anchor_support(k as u32 + 1); }
        } else { self.anchors = None; }
        self.structure_revision = w.structure_revision;
        self.support_count = count;
        self.anchor_count = w.anchor_cells.len();
        self.bed_revision = w.bed.revision;
        Ok(())
    }
}

#[derive(Default)]
pub struct FrameUploads { pub slots: [FrameUpload; 3] }
impl FrameUploads {
    /// The index of a slot that no unfinished command reads.
    pub fn acquire(&mut self, cmd: Option<&Commands>) -> usize {
        let free = self.slots.iter().position(|s| s.submitted.as_ref().is_none_or(|c| done(c)));
        let i = free.unwrap_or_else(|| {
            // The queue may be deeper than the cache. Commands retain the old
            // resources, so replacing one slot never waits or overwrites data.
            self.slots[0] = FrameUpload::default();
            0
        });
        self.slots[i].submitted = cmd.cloned();
        i
    }
}
