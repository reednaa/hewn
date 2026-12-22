use hewn::bed::*;
use hewn::landscape::Landscape;
use hewn::metal::{MTLCreateSystemDefaultDevice, MTLDevice};
use hewn::metal_bed::*;
use objc2::rc::autoreleasepool;
use std::time::Instant;

fn main() {
    let device = MTLCreateSystemDefaultDevice().expect("Metal device unavailable");
    let queue = device.newCommandQueue().unwrap();
    let mut layout = Layout::default();
    layout.style = BedStyle::Joined;
    assert!(MetalBed::new(Some(&queue), BedStyle::Steps).finish().is_none());
    assert!(MetalBed::new(None, layout.style).finish().is_none());
    {
        let mut gpu = MetalBed::new(Some(&queue), layout.style);
        let caps = gpu.finish().expect("GPU topology unavailable");
        let mut overflow = 0;
        for id in 0..Layout::COUNT {
            let actual = &caps[id as usize];
            if actual.count == 0 { overflow += 1; continue; }
            let expected = layout.make(id % Layout::COLS, id / Layout::COLS, None);
            assert!(actual.count as usize == expected.count);
            for k in 0..actual.count as usize {
                assert!(actual.other[k] == expected.points[k].other && actual.p[k] == expected.points[k].p);
            }
        }
        assert!(overflow < Layout::COUNT / 100);
        println!("{}, {} soil caps matched, {overflow} CPU fallbacks", device.name(), Layout::COUNT - overflow);
    }
    // Include command encoding, source compilation, memory allocation,
    // cap evaluation, junction construction and all patch meshes.
    for _ in 0..3 {
        for metal in [false, true] {
            autoreleasepool(|_| {
                let start = Instant::now();
                let mut bed = Bed::default();
                if metal {
                    let mut gpu = MetalBed::new(Some(&queue), layout.style);
                    bed.create(&Landscape::default(), layout.style, Some(&mut gpu));
                    assert!(gpu.succeeded() && gpu.centres().is_none() && gpu.finish().is_none());
                } else { bed.create(&Landscape::default(), layout.style, None); }
                println!("{} bed {:.2} ms, {} corners, {} junctions", if metal { "Metal" } else { "CPU" }, start.elapsed().as_secs_f64() * 1000., bed.rims.len(), bed.joints.len());
            });
        }
    }
}
