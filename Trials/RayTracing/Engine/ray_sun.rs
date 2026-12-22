//! The test supplements the cove's primary direct-light lookup. Reflection,
//! water, fog, moving tools and particles retain their existing raster passes.
use crate::Res;
use crate::renderer::*;
use crate::world::*;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_foundation::{NSArray, ns_string};
use objc2_metal::*;

type Structure = Retained<ProtocolObject<dyn MTLAccelerationStructure>>;

#[derive(Default)]
struct Group {
    bvh: Option<Structure>,
    input_indices: Option<Buffer>, packed: Option<Buffer>, scratch: Option<Buffer>,
    roots: Vec<u32>, stems: Vec<u32>,
    patches: Vec<usize>,
    counts: Vec<usize>,
    fixed: bool, dirty: bool,
}
impl Group { fn vertices(&self) -> usize { self.roots.len() + 18 * self.stems.len() } }

/// What the hierarchies read from the renderer.
pub struct Casters<'a> {
    pub queue: &'a ProtocolObject<dyn MTLCommandQueue>,
    pub terrain: &'a Geometry, pub objects: &'a Geometry,
    pub edits: &'a [Geometry],
    pub supports: Option<&'a BufferRef>, pub retained: Option<&'a BufferRef>, pub stems: Option<&'a BufferRef>,
}
pub struct RaySun {
    mode: i32,
    last_bed: i32, last_grass: i32,
    pub builds: i32, pub refits: i32,
    pub startup_cpu: f64,
    revisions: [i32; TILES],
    groups: Vec<Group>,
    old_cut: Vec<f32>,
    device: Device,
    tlas: Option<Structure>,
    instances: Option<Buffer>, immutable: Option<Buffer>, tlas_scratch: Option<Buffer>,
    gather: Option<Kernel>,
    update: Option<Commands>,
    fixed_count: usize,
    pub triangles: usize,
}
fn grow<'a>(device: &DeviceRef, buffer: &'a mut Option<Buffer>, bytes: usize) -> Res<&'a BufferRef> {
    if buffer.as_ref().is_none_or(|b| b.length() < bytes) {
        *buffer = device.newBufferWithLength_options(max(bytes, 16), MTLResourceOptions::StorageModePrivate);
    }
    Ok(buffer.as_deref().ok_or("No BVH scratch memory")?)
}
fn upload<T: Copy>(device: &DeviceRef, input: &[T]) -> Res<Option<Buffer>> {
    if input.is_empty() { return Ok(None); }
    Ok(Some(buffer_with(device, input).ok_or("Cannot allocate ray input buffer")?))
}
impl RaySun {
    pub fn new(device: Device, lib: &ProtocolObject<dyn MTLLibrary>, mode: i32) -> Res<RaySun> {
        if mode != 0 && !(device.supportsRaytracing() && device.supportsRaytracingFromRender()) {
            return Err("Ray query from fragment shaders is unavailable on this GPU".into());
        }
        let gather = if mode != 0 { Some(kernel(&device, lib, "gatherPositions")?) } else { None };
        Ok(RaySun { mode, last_bed: -1, last_grass: -1, builds: 0, refits: 0, startup_cpu: 0., revisions: [0; TILES], groups: vec![],
            old_cut: vec![], device, tlas: None, instances: None, immutable: None, tlas_scratch: None, gather, update: None,
            fixed_count: 0, triangles: 0 })
    }
    fn tiled(&self) -> bool { self.mode >= 2 }
    /// Mode 4 uses only small local occluders. The global light map still
    /// handles trees, cliffs and the terrain outside the editable bed.
    fn tile_group(&self, tile: usize) -> usize {
        match self.mode { 1 => 0, 4 => tile, _ => tile + 1 }
    }
    fn which(&self, cell: i32) -> usize {
        self.tile_group(Layout::block(cell % Layout::COLS, cell / Layout::COLS) as usize)
    }
    pub fn partition(&mut self, w: &World) -> Res<()> {
        if self.mode == 0 { return Ok(()); }
        let start = seconds();
        let mut groups: Vec<Group> = Vec::new();
        groups.resize_with(self.tile_group(TILES - 1) + 1, || Group { dirty: true, ..Default::default() });
        let has_fixed = self.mode != 4;
        groups[0].fixed = has_fixed;
        let mut fixed: Vec<[f32; 3]> = Vec::new();
        for (k, tri) in w.props.v.chunks_exact(3).enumerate() {
            let cell = tri[0].attrs >> 16;
            if tri.iter().any(|p| p.attrs >> 16 != cell) { return Err("A triangle is split across two support anchors".into()); }
            if cell > 0 { groups[self.which(cell as i32 - 1)].roots.extend((0..3).map(|j| (3 * k + j) as u32)); }
            else if has_fixed { fixed.extend(tri.iter().map(|p| [p.x, p.y, p.z])); }
        }
        self.immutable = upload(&self.device, &fixed)?;
        self.fixed_count = fixed.len();
        for (i, stem) in w.meadow.stems.iter().enumerate() { groups[self.which(stem.cell)].stems.push(i as u32); }
        for i in 0..TILES { groups[self.tile_group(i)].patches.push(i); }
        let mut top = Vec::with_capacity(groups.len());
        for (i, g) in groups.iter_mut().enumerate() {
            g.input_indices = upload(&self.device, &[&g.roots[..], &g.stems[..]].concat())?;
            if g.vertices() > 0 {
                g.packed = self.device.newBufferWithLength_options(12 * g.vertices(), MTLResourceOptions::StorageModePrivate);
            }
            let column = |x, y, z| MTLPackedFloat3 { x, y, z };
            top.push(MTLAccelerationStructureInstanceDescriptor {
                transformationMatrix: MTLPackedFloat4x3 { columns: [column(1., 0., 0.), column(0., 1., 0.), column(0., 0., 1.), column(0., 0., 0.)] },
                options: MTLAccelerationStructureInstanceOptions::Opaque,
                mask: 0xff,
                intersectionFunctionTableOffset: 0,
                accelerationStructureIndex: i as u32,
            });
        }
        self.triangles = (if has_fixed { w.land.v.len() + fixed.len() } else { 0 }
            + groups.iter().map(Group::vertices).sum::<usize>()
            + w.bed.patches.iter().map(|p| p.mesh.v.len()).sum::<usize>()) / 3;
        self.groups = groups;
        self.old_cut.clone_from(&w.meadow.retained);
        self.instances = upload(&self.device, &top)?;
        self.startup_cpu = (seconds() - start) * 1000.;
        Ok(())
    }
    fn mark(&mut self, w: &World) {
        if self.last_bed != w.bed.revision {
            self.last_bed = w.bed.revision;
            for (j, patch) in w.bed.patches.iter().enumerate() {
                if self.revisions[j] == patch.revision { continue; }
                self.revisions[j] = patch.revision;
                let g = self.tile_group(j);
                self.groups[g].dirty = true;
            }
        }
        if self.last_grass != w.meadow.revision {
            self.last_grass = w.meadow.revision;
            for i in 0..self.old_cut.len() {
                if w.meadow.retained[i] == self.old_cut[i] { continue; }
                let g = self.which(w.meadow.stems[i].cell);
                self.groups[g].dirty = true;
                self.old_cut[i] = w.meadow.retained[i];
            }
        }
    }
    fn write_vertices(&self, r: &Casters, u: &Uniforms, cmd: &ProtocolObject<dyn MTLCommandBuffer>) -> Res<()> {
        let e = cmd.computeCommandEncoder().ok_or("No compute encoder")?;
        e.setLabel(Some(ns_string!("Ray caster positions")));
        e.setComputePipelineState(self.gather.as_ref().ok_or("No gather pipeline")?);
        // SAFETY: the bindings match gatherPositions in RaySun.metal, and each
        // dispatch covers exactly the vertices its packed buffer was sized for.
        unsafe {
            e.setBytes_length_atIndex(bytes_of(u), size_of::<Uniforms>(), 1);
            for (buffer, slot) in [(r.objects.vertices.as_deref(), 0), (r.supports, 2), (r.retained, 3), (r.stems, 4)] {
                e.setBuffer_offset_atIndex(buffer, 0, slot);
            }
            for g in self.groups.iter().filter(|g| g.dirty && g.input_indices.is_some()) {
                let n = g.roots.len() as u32;
                e.setBuffer_offset_atIndex(g.input_indices.as_deref(), 0, 5);
                e.setBuffer_offset_atIndex(g.packed.as_deref(), 0, 6);
                e.setBytes_length_atIndex(bytes_of(&n), size_of::<u32>(), 7);
                e.dispatchThreads_threadsPerThreadgroup(size(g.vertices(), 1), size(128, 1));
            }
        }
        e.endEncoding();
        Ok(())
    }
    fn build(&mut self, r: &Casters, which: usize, e: &ProtocolObject<dyn MTLAccelerationStructureCommandEncoder>) -> Res<()> {
        let tiled = self.tiled();
        let g = &mut self.groups[which];
        let desc = MTLPrimitiveAccelerationStructureDescriptor::descriptor();
        if !g.fixed || !tiled { desc.setUsage(MTLAccelerationStructureUsage::Refit); }
        let mut list = Vec::new();
        let mut counts = Vec::new();
        let mut add = |buffer: Option<&BufferRef>, vertices: usize, stride: usize| {
            if vertices == 0 { return; }
            let geom = MTLAccelerationStructureTriangleGeometryDescriptor::descriptor();
            geom.setVertexBuffer(buffer);
            geom.setVertexFormat(MTLAttributeFormat::Float3);
            geom.setVertexStride(stride);
            geom.setTriangleCount(vertices / 3);
            geom.setOpaque(true);
            list.push(Retained::into_super(geom));
            counts.push(vertices);
        };
        if g.fixed {
            add(r.terrain.vertices.as_deref(), r.terrain.count, size_of::<Vertex>());
            add(self.immutable.as_deref(), self.fixed_count, 12);
        }
        add(g.packed.as_deref(), g.vertices(), 12);
        for &i in &g.patches { add(r.edits[i].vertices.as_deref(), r.edits[i].count, size_of::<Vertex>()); }
        desc.setGeometryDescriptors(Some(&NSArray::from_retained_slice(&list)));
        let sizes = self.device.accelerationStructureSizesWithDescriptor(&desc);
        let fits = g.bvh.as_ref().is_some_and(|b| b.size() >= sizes.accelerationStructureSize);
        if !fits { g.bvh = self.device.newAccelerationStructureWithSize(sizes.accelerationStructureSize); }
        let bvh = g.bvh.as_ref().ok_or("Cannot allocate triangle acceleration structure")?;
        if fits && g.counts == counts {
            let scratch = grow(&self.device, &mut g.scratch, sizes.refitScratchBufferSize)?;
            // SAFETY: an in-place refit of unchanged topology with scratch of the size Metal asked for.
            unsafe { e.refitAccelerationStructure_descriptor_destination_scratchBuffer_scratchBufferOffset(bvh, &desc, None, Some(scratch), 0); }
            self.refits += 1;
        } else {
            let scratch = grow(&self.device, &mut g.scratch, sizes.buildScratchBufferSize)?;
            e.buildAccelerationStructure_descriptor_scratchBuffer_scratchBufferOffset(bvh, &desc, scratch, 0);
            self.builds += 1;
        }
        g.counts = counts;
        g.dirty = false;
        // A fixed partition is never rebuilt in this frozen scene.
        // The command buffer retains all of its inputs until completion.
        if g.fixed && tiled {
            g.scratch = None;
            self.immutable = None;
        }
        Ok(())
    }
    pub fn prepare(&mut self, r: &Casters, w: &World, u: &Uniforms) -> Res<()> {
        self.builds = 0;
        self.refits = 0;
        self.update = None;
        if self.mode == 0 { return Ok(()); }
        self.mark(w);
        if !self.groups.iter().any(|g| g.dirty) { return Ok(()); }
        let update = r.queue.commandBuffer().ok_or("No command buffer")?;
        update.setLabel(Some(ns_string!("Caster BVHs")));
        self.write_vertices(r, u, &update)?;
        let e = update.accelerationStructureCommandEncoder().ok_or("No acceleration structure encoder")?;
        for i in 0..self.groups.len() { if self.groups[i].dirty { self.build(r, i, &e)?; } }
        e.endEncoding();
        let e = update.accelerationStructureCommandEncoder().ok_or("No acceleration structure encoder")?;
        let top = MTLInstanceAccelerationStructureDescriptor::descriptor();
        let children: Vec<&ProtocolObject<dyn MTLAccelerationStructure>> = self.groups.iter().filter_map(|g| g.bvh.as_deref()).collect();
        top.setInstancedAccelerationStructures(Some(&NSArray::from_slice(&children)));
        top.setInstanceCount(self.groups.len());
        top.setInstanceDescriptorBuffer(self.instances.as_deref());
        let sizes = self.device.accelerationStructureSizesWithDescriptor(&top);
        if self.tlas.as_ref().is_none_or(|t| t.size() < sizes.accelerationStructureSize) {
            self.tlas = self.device.newAccelerationStructureWithSize(sizes.accelerationStructureSize);
        }
        let tlas = self.tlas.as_ref().ok_or("Cannot allocate instance acceleration structure")?;
        let scratch = grow(&self.device, &mut self.tlas_scratch, sizes.buildScratchBufferSize)?;
        e.buildAccelerationStructure_descriptor_scratchBuffer_scratchBufferOffset(tlas, &top, scratch, 0);
        e.endEncoding();
        update.commit();
        self.update = Some(update);
        Ok(())
    }
    pub fn bind(&self, e: &Encoder) {
        if self.mode == 0 { return; }
        // SAFETY: slot 6 is the scene hierarchy in World.metal. Its children are made resident below.
        unsafe { e.setFragmentAccelerationStructure_atBufferIndex(self.tlas.as_deref(), 6); }
        for bvh in self.groups.iter().filter_map(|g| g.bvh.as_deref()) {
            e.useResource_usage_stages(bvh.as_ref(), MTLResourceUsage::Read, MTLRenderStages::Fragment);
        }
    }
    /// Successive command buffers can have overlapping GPU timestamps.
    /// The difference spans both without double charging the overlap.
    pub fn gpu_span(&self, cmd: &ProtocolObject<dyn MTLCommandBuffer>) -> f64 {
        let first = self.update.as_ref().map_or(f64::INFINITY, |u| u.GPUStartTime()).min(cmd.GPUStartTime());
        (cmd.GPUEndTime() - first) * 1000.
    }
    pub fn gpu_millis(&self) -> Res<f64> {
        let Some(update) = &self.update else { return Ok(0.) };
        if let Some(e) = update.error() { return Err(describe(e).into()); }
        Ok((update.GPUEndTime() - update.GPUStartTime()) * 1000.)
    }
}
