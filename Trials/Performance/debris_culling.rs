//! Compare actual GPU indirect arguments and every live index with a CPU
//! walk. This catches ordering errors even when overlapping fragments happen
//! to have the same color. Run from the repository root on Apple Silicon.
use hewn::debris_culling::*;
use hewn::mesh::*;
use hewn::metal::*;
use hewn::visibility::*;
use objc2::rc::autoreleasepool;
use objc2_foundation::NSString;

fn main() {
    let device = MTLCreateSystemDefaultDevice().unwrap();
    let queue = device.newCommandQueue().unwrap();
    let source = |name: &str| std::fs::read_to_string(format!("Shaders/{name}")).unwrap();
    let world = source("World.metal");
    let code = world[..world.find("constant float nearZ").unwrap()].to_string() + &source("Debris.metal");
    let library = device.newLibraryWithSource_options_error(&NSString::from_str(&code), None).unwrap();
    let make = || { let mut d = DebrisCulling::default(); d.init(&device, &library); assert!(d.compact.is_some()); d };
    let (mut fixed, mut moving) = (make(), make());
    const SPAN: usize = DebrisCulling::SPAN as usize;
    const BLOCK: usize = DebrisCulling::BLOCK as usize;
    let mut random = RNG::new(157);
    let mut mesh = Mesh::default();
    let (mut previous, mut stamp) = (0, 1);
    for n in [4 * SPAN, 4 * SPAN + 3, 4 * SPAN + BLOCK - 3, 5 * SPAN, 9 * SPAN - 3, 4 * SPAN + 6, 4 * SPAN + 6, 5 * SPAN + 15] {
        if n <= previous { mesh.v.clear(); stamp += 1; }
        previous = n;
        while mesh.v.len() < n {
            let (x, z) = (random.range(-9., 9.), random.range(-9., 9.));
            let p = v3(x, random.range(-1., 4.), z);
            let end = n.min(mesh.v.len() + BLOCK);
            while mesh.v.len() < end { mesh.tri(p, p + X * 0.02, p + Y * 0.02, 0x605433, TIMBER); }
        }
        let vertices = Buffer::with(&device, &mesh.v[..n]).unwrap();
        for step in 0..6 {
            autoreleasepool(|_| {
                let dynamic = step >= 3;
                let pass = if dynamic { &mut moving } else { &mut fixed };
                // SAFETY: the commands of the last step have completed.
                let data = unsafe { vertices.slice_mut::<Vertex>(n) };
                let y = [1., 32., -32.][step % 3];
                if dynamic {
                    for (d, v) in data.iter_mut().zip(&mesh.v) { d.y = v.y + y; }
                    data[0].attrs = WHEEL;
                    data[BLOCK].attrs = 1 << 16;
                }
                let views = [Frustum::new(Y * y, -Z, X, Y), Frustum::new(Y * y, Y, X, Z), Frustum::sunlight(Y * y, X, Z)];
                let cmd = queue.commandBuffer().unwrap();
                pass.prepare(&cmd, &vertices, n as u32, stamp, &views[0], &views[1], dynamic.then_some(&views[2]));
                let groups = n.div_ceil(SPAN);
                assert!(pass.groups as usize == groups);
                let blit = cmd.blitCommandEncoder().unwrap();
                let read = |src: &Buffer| {
                    let dst = Buffer::shared(&device, src.length()).unwrap();
                    unsafe { blit.copyFromBuffer_sourceOffset_toBuffer_destinationOffset_size(src, 0, &dst, 0, src.length()); }
                    dst
                };
                let (args, positions) = (read(pass.draws.as_ref().unwrap()), read(pass.indices.as_ref().unwrap()));
                blit.endEncoding();
                cmd.commit();
                finish(&cmd).unwrap();
                assert!(pass.views as usize == if dynamic { 3 } else { 2 });
                // SAFETY: both copies are complete. An indexed indirect draw is five words.
                let args = unsafe { args.slice::<[u32; 5]>(pass.views as usize * groups) };
                let positions = unsafe { positions.slice::<u16>(positions.length() / 2) };
                for (view, args) in views.iter().zip(args.chunks(groups)) {
                    for (k, &[count, instances, start, base, first]) in args.iter().enumerate() {
                        assert!(instances == 1 && first == 0 && base as usize == k * SPAN);
                        let stream = &positions[start as usize..(start + count) as usize];
                        let expected = (k * SPAN..n.min((k + 1) * SPAN)).step_by(BLOCK).filter(|&i| {
                            let mut bounds = Bounds::default();
                            for v in &data[i..n.min(i + BLOCK)] { bounds.include_vertex(v); }
                            (dynamic && i < 2 * BLOCK) || view.sees(&bounds)
                        }).flat_map(|i| i..n.min(i + BLOCK));
                        assert!(stream.iter().map(|&s| base as usize + s as usize).eq(expected));
                    }
                }
            });
        }
    }
    println!("120 camera and shadow passes matched every ordered CPU index, including partial, empty and rebuilt ranges.");
}
