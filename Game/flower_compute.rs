//! A display-only transformation. Living stems always use the same ribbon,
//! cut and cover tests as their collision surfaces. The head templates live
//! until the next world upload. Each in-flight frame owns its poses.
use crate::error::Res;
use crate::frame_upload::FrameUpload;
use crate::metal::*;
use crate::world::*;
use objc2_foundation::NSString;

#[derive(Clone, Copy)]
#[repr(C)]
struct Point {
    p: [f32; 3],
    tint: u32,
    n: [f32; 3],
    material: u32,
}
#[derive(Clone, Copy)]
#[repr(C)]
struct Run {
    frame: shaping::Frame,
    range: [u32; 4],
}
const _: () = assert!(size_of::<Run>() == 80 && size_of::<Point>() == 32);

pub(crate) struct Flowers {
    kernel: Kernel,
    points: Buffer,
    count: usize,
    runs: Vec<Run>,
}
impl Flowers {
    pub fn new(device: &DeviceRef, w: &World) -> Option<Self> {
        let src = &w.meadow.flowers.points;
        if !crate::scheduler::config().geometry || !device.hasUnifiedMemory() || src.len() < 16384 {
            return None;
        }
        let code = NSString::from_str(include_str!("../Shaders/Blossoms.metal"));
        let lib = device.newLibraryWithSource_options_error(&code, None).ok()?;
        let kernel = kernel(device, &lib, "livingHeads")?;
        let points = Buffer::shared(device, src.len() * size_of::<Point>())?;
        // SAFETY: this buffer is initialized before publication and read-only afterwards.
        for (d, v) in unsafe { points.slice_mut::<Point>(src.len()) }.iter_mut().zip(src) {
            *d = Point { p: [v.p.x, v.p.y, v.p.z], tint: v.tint, n: [v.n.x, v.n.y, v.n.z], material: PETAL };
        }
        Some(Self { kernel, points, count: src.len(), runs: Vec::new() })
    }
    /// Take in the heads of new land. Frames in flight only read what was
    /// there before, or keep the old buffer.
    pub fn follow(&mut self, device: &DeviceRef, w: &World) -> Option<()> {
        let src = &w.meadow.flowers.points;
        if src.len() <= self.count { return Some(()); }
        let mut first = self.count;
        if self.points.size() < src.len() * size_of::<Point>() {
            self.points = Buffer::shared(device, src.len() * 3 / 2 * size_of::<Point>())?;
            first = 0;
        }
        for (k, v) in src.iter().enumerate().skip(first) {
            // SAFETY: no command reads past the old count, and there is room.
            unsafe { self.points.write(k, &[Point { p: [v.p.x, v.p.y, v.p.z], tint: v.tint, n: [v.n.x, v.n.y, v.n.z], material: PETAL }]); }
        }
        self.count = src.len();
        Some(())
    }
    fn encode(
        &mut self,
        device: &DeviceRef,
        cmd: &CommandsRef,
        u: &mut FrameUpload,
        w: &World,
        first: usize,
    ) -> Option<usize> {
        let m = &w.meadow;
        if m.flowers.points.len() != self.count {
            return None;
        }
        let _span = crate::profile::Phase::Flower.begin();
        self.runs.clear();
        let mut dst = first;
        for (i, h) in m.flowers.heads.iter().enumerate() {
            if !Blossoms::visible(m, &w.support_mask, i) {
                continue;
            }
            let count = h.end - h.first;
            let frame = Blossoms::frame(&m.ribbon(&w.bed, h.stem));
            self.runs.push(Run {
                frame,
                range: [h.first.try_into().ok()?, count.try_into().ok()?, dst.try_into().ok()?, 0],
            });
            dst += count;
        }
        let n = self.runs.len();
        if n == 0 || dst > u32::MAX as usize {
            return None;
        }
        let size_bytes = n * size_of::<Run>();
        if u.flowers.as_ref().is_none_or(|buf| buf.size() < size_bytes) {
            u.flowers = Some(Buffer::shared(device, size_bytes)?);
        }
        u.reserve_vertices(device, w.moving.v.len() + w.aim.marks.v.len() + dst - first).ok()?;
        let poses = u.flowers.as_ref()?;
        // SAFETY: acquire has verified that the slot's last submission completed.
        unsafe {
            poses.write(0, &self.runs);
        }
        let e = cmd.computeCommandEncoder()?;
        e.setLabel(Some(ns_string!("Transform living flower heads")));
        e.setComputePipelineState(&self.kernel);
        e.buffer(Some(&self.points), 0, 0);
        e.buffer(Some(poses), 0, 1);
        e.buffer(u.moving.as_ref(), 0, 2);
        e.dispatchThreads_threadsPerThreadgroup(size(32, n, 1), size(32, 1, 1));
        e.endEncoding();
        Some(dst - first)
    }
}
pub(crate) fn upload(
    gpu: &mut Option<Flowers>,
    device: &DeviceRef,
    cmd: &CommandsRef,
    u: &mut FrameUpload,
    w: &World,
) -> Res<usize> {
    let Some(first) = w.deferred_heads else {
        u.geometry_and_marks(device, &w.moving, &w.aim.marks.v)?;
        return Ok(w.moving.v.len());
    };
    let mut cpu = Mesh::default();
    let extra = gpu.as_mut().and_then(|g| g.encode(device, cmd, u, w, first)).unwrap_or_else(|| {
        Blossoms::living(&mut cpu, &w.meadow, &w.bed, &w.support_mask);
        cpu.v.len()
    });
    u.geometry_gap(device, &w.moving, &w.aim.marks.v, first, extra, &cpu.v)?;
    Ok(w.moving.v.len() + extra)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires Apple Silicon Metal"]
    fn live_heads_match_the_material_frames() {
        objc2::rc::autoreleasepool(|_| {
            let device = MTLCreateSystemDefaultDevice().unwrap();
            let queue = device.newCommandQueue().unwrap();
            let mut w = Box::<World>::default();
            w.generate(7);
            w.build(None).unwrap();
            let mut gpu = Flowers::new(&device, &w).expect("use HEWN_BACKEND=metal-geometry");
            let mut u = FrameUpload::default();
            for k in 0..3 {
                if k == 1 {
                    { let id = w.meadow.flowers.heads[0].stem as usize; w.meadow.retained[id] = 0.; }
                }
                w.step(w.camera(0.), 1. / 60.);
                let mut cpu = Mesh::default();
                Blossoms::living(&mut cpu, &w.meadow, &w.bed, &w.support_mask);
                let cmd = queue.commandBuffer().unwrap();
                let n = gpu.encode(&device, &cmd, &mut u, &w, 0).unwrap();
                cmd.commit();
                crate::metal::finish(&cmd).unwrap();
                assert_eq!(n, cpu.v.len());
                // SAFETY: the command completed, and the slot is local to this test.
                let vertices = unsafe { u.moving.as_ref().unwrap().slice::<Vertex>(n) };
                assert!(crate::mesh::vertex_bytes(vertices) == crate::mesh::vertex_bytes(&cpu.v));
            }
        });
    }
}
