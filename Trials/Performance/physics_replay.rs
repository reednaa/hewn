use hewn::archive;
use hewn::exhibit::*;
use hewn::mesh::vertex_bytes;
use hewn::metal::{MTLCreateSystemDefaultDevice, MTLDevice};
use hewn::metal_bed::MetalBed;
use std::hash::{DefaultHasher, Hasher};

fn digest(bytes: &[u8]) {
    let mut hash = DefaultHasher::new();
    hash.write(bytes);
    print!(",{},{:016x}", bytes.len(), hash.finish());
}
/// Two runs must print the same digests. `--every-frame` checks the whole
/// trajectory. `--metal` exercises the asynchronous soil generator.
fn main() {
    let every_frame = std::env::args().any(|a| a == "--every-frame");
    let mut w = Box::new(World::new());
    w.style = BedStyle::Joined;
    if std::env::args().any(|a| a == "--metal") {
        let mut gpu = MetalBed::new(MTLCreateSystemDefaultDevice().unwrap().newCommandQueue().as_deref(), w.style);
        w.build(Some(&mut gpu)).unwrap();
        assert!(gpu.succeeded(), "Metal bed kernel unavailable");
    } else {
        w.build(None).unwrap();
    }
    println!("frame,save_bytes,save_digest,moving_bytes,moving_digest,landed_bytes,landed_digest,marks_bytes,marks_digest");
    let mut exhibit = Exhibit::default();
    for i in 0..430 {
        exhibit.animate(&mut w, "cutaway", i as f32 / 429., 1. / 60.).unwrap();
        if every_frame || [0, 180, 320, 335, 360, 429].contains(&i) {
            print!("{i}");
            digest(&archive::capture(&mut w, Eye::default(), 0.).unwrap());
            digest(vertex_bytes(&w.moving.v));
            digest(vertex_bytes(&w.forest.debris.landed.v));
            digest(vertex_bytes(&w.forest.wounds.v));
            println!();
        }
    }
}
