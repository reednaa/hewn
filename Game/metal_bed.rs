pub use crate::math::*;
pub use crate::tessellation::*;
use crate::metal::*;
use objc2::rc::Retained;
use objc2::runtime::NSObjectProtocol;
use objc2::sel;
use objc2_foundation::NSString;

/// Start the independent column diagrams while the CPU builds the landscape
/// apron. The only synchronization is before reading back the cap topology
/// during world creation. Gameplay and save restoration use ordinary Bed data.
#[derive(Default)]
pub struct MetalBed {
    command: Option<Commands>,
    input: Option<Buffer>,
    result: Option<Buffer>,
    completed: bool,
}
const COUNT: usize = Layout::COUNT as usize;

impl MetalBed {
    pub fn succeeded(&self) -> bool { self.completed }
    pub fn new(queue: Option<&QueueRef>, style: BedStyle) -> MetalBed {
        queue.and_then(|q| Self::start(q, style)).unwrap_or_default()
    }
    fn start(queue: &QueueRef, style: BedStyle) -> Option<MetalBed> {
        let device = queue.device();
        if style < BedStyle::Voronoi || !device.hasUnifiedMemory() { return None; }
        let code = shader_source("Bed.metal").ok()?;
        let options = MTLCompileOptions::new();
        // Exact site coordinates and clip order must match the CPU.
        if options.respondsToSelector(sel!(setMathMode:)) {
            options.setMathMode(MTLMathMode::Safe);
        } else {
            #[allow(deprecated)]
            options.setFastMathEnabled(false);
        }
        let library = device.newLibraryWithSource_options_error(&NSString::from_str(&code), Some(&options)).ok()?;
        let pipeline = kernel(&device, &library, "bedCaps")?;
        let layout = Layout { style };
        let input = Buffer::shared(&device, COUNT * size_of::<V2>())?;
        let result = Buffer::shared(&device, COUNT * size_of::<TerrainCap>())?;
        // SAFETY: the new buffer is not referenced by any command yet.
        for (k, site) in unsafe { input.slice_mut::<V2>(COUNT) }.iter_mut().enumerate() {
            *site = layout.centre(k as i32 % Layout::COLS, k as i32 / Layout::COLS);
        }
        let cmd: Retained<CommandsRef> = queue.commandBuffer()?;
        let e = cmd.computeCommandEncoder()?;
        e.setLabel(Some(ns_string!("Voronoi soil contacts")));
        e.setComputePipelineState(&pipeline);
        e.buffer(Some(&input), 0, 0);
        e.buffer(Some(&result), 0, 1);
        e.bytes(&v4(Layout::X0, Layout::Z0, Layout::X1, Layout::Z1), 2);
        e.bytes(&[Layout::COLS, Layout::ROWS], 3);
        e.bytes(&(2. * Layout::PITCH), 4);
        let group = 128.min(pipeline.maxTotalThreadsPerThreadgroup());
        e.dispatchThreads_threadsPerThreadgroup(size(COUNT, 1, 1), size(group, 1, 1));
        e.endEncoding();
        cmd.commit();
        Some(MetalBed { command: Some(cmd), input: Some(input), result: Some(result), completed: false })
    }
}
impl TerrainCaps for MetalBed {
    fn centres(&self) -> Option<&[V2]> {
        self.command.as_ref()?;
        // SAFETY: written once before submission, afterwards only read.
        Some(unsafe { self.input.as_ref()?.slice(COUNT) })
    }
    fn finish(&mut self) -> Option<&[TerrainCap]> {
        let cmd = self.command.as_ref()?;
        cmd.waitUntilCompleted();
        if cmd.status() != MTLCommandBufferStatus::Completed { return None; }
        self.completed = true;
        // SAFETY: the only writer has completed.
        Some(unsafe { self.result.as_ref()?.slice(COUNT) })
    }
    fn discard(&mut self) {
        // The large staging buffers need not survive the rest of world
        // generation, particularly the creation of the patch meshes.
        self.command = None;
        self.input = None;
        self.result = None;
    }
}
