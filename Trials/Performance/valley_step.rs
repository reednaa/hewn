//! Repeatable generated-world CPU walk and Metal terrain streaming trials.
use hewn::archive;
use hewn::error::{Error, Res};
use hewn::mesh::vertex_bytes;
use hewn::metal::MTLCreateSystemDefaultDevice;
use hewn::valley_draw::{PageManager, ValleyDraw};
use hewn::walker::*;
use objc2::rc::autoreleasepool;
use std::hash::{DefaultHasher, Hasher};
use std::time::{Duration, Instant};

fn digest(bytes: &[u8]) -> u64 {
    let mut hash = DefaultHasher::new();
    hash.write(bytes);
    hash.finish()
}

fn walk(seed: u64, every_frame: bool) -> Res {
    const STEPS: usize = 480;
    let mut world = Box::<World>::default();
    let start = Instant::now();
    world.generate(seed);
    world.build(None)?;
    let mut eye = world.camera(0.);
    let initial = eye.p;
    world.body.start(eye, false);
    let build = start.elapsed().as_secs_f64() * 1e3;
    let mut scenery = DefaultHasher::new();
    for mesh in [&world.land, &world.props, &world.survival.mesh] { scenery.write(vertex_bytes(&mesh.v)); }
    let mut walker = Walker::default();
    let mut times = [0.; STEPS];
    let mut moving = DefaultHasher::new();
    for (i, elapsed) in times.iter_mut().enumerate() {
        let start = Instant::now();
        walker.advance(&mut world, &mut eye, v2(0., 1.), false, false, 1. / 60.);
        world.step(eye, 1. / 60.);
        *elapsed = start.elapsed().as_secs_f64() * 1e6;
        if every_frame {
            // Keep this comparison separate from timings. Saving and reading
            // both meshes on every step changes the following step's cache.
            let frame = i + 1;
            let save = archive::capture(&mut world, eye, frame as f32 / 60.)?;
            println!("{seed},{frame},{:016x},{:016x},{:016x}", digest(&save),
                digest(vertex_bytes(&world.moving.v)), digest(vertex_bytes(&world.forest.debris.landed.v)));
        } else if (i + 1) % 60 == 0 { moving.write(vertex_bytes(&world.moving.v)); }
    }
    hewn::profile::report();
    assert!(world.water.conserved());
    if every_frame { return Ok(()); }
    let mean = times.iter().sum::<f64>() / STEPS as f64;
    times.sort_unstable_by(f64::total_cmp);
    let p = |q| times[(STEPS * q - 1) / 100];
    let save = archive::capture(&mut world, eye, STEPS as f32 / 60.)?;
    println!("{seed},{},{build:.2},{mean:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{},{:016x},{:016x},{:016x}",
        world.terrain.as_ref().unwrap().region as i32, p(50), p(95), p(99), p(100), distance(eye.p.xz(), initial.xz()),
        world.water.route.len(), digest(&save), moving.finish(), scenery.finish());
    Ok(())
}

/// Jump between disjoint neighborhoods. Count only calls that accept a
/// finished page in the delivery column. The first call also evicts pages.
fn stream() -> Res {
    let device = MTLCreateSystemDefaultDevice().ok_or_else(|| Error::new("No Metal device"))?;
    let mut world = Box::<World>::default();
    world.generate(7);
    world.build(None)?;
    let mut scene = ValleyDraw::default();
    scene.reset(&device, &world)?;
    println!("site,pages,ready_ms,all_focus_ms,slowest_ms,deliveries,slowest_delivery_ms");
    for (k, x) in [-85., 5., 95., -35., 45., -75., 75., -5., -95., 55.].into_iter().enumerate() {
        let p = v2(x, if k % 2 == 0 { 55. } else { -55. });
        let target = (0..world.bed.extent.side().pow(2) as usize).filter(|&i| PageManager::distance2(world.bed.extent, p, i) < 14. * 14.).count();
        let (mut slowest, mut total, mut last, mut deliveries, mut delivery) = (0.0_f64, 0., 0, 0, 0.0_f64);
        let start = Instant::now();
        loop {
            let before = Instant::now();
            scene.focus(&device, &world.bed, p)?;
            let ms = before.elapsed().as_secs_f64() * 1e3;
            slowest = slowest.max(ms);
            total += ms;
            let next = scene.detailed();
            if next > last { deliveries += 1; delivery = delivery.max(ms); }
            if next == target { break; }
            if start.elapsed().as_secs() >= 30 { return Err(Error::new("Terrain streaming timed out")); }
            last = next;
            std::thread::sleep(Duration::from_millis(2));
        }
        let ready = start.elapsed().as_secs_f64() * 1e3;
        println!("{k},{target},{ready:.3},{total:.3},{slowest:.3},{deliveries},{delivery:.3}");
    }
    Ok(())
}

fn main() -> Res {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args == ["--stream"] { return autoreleasepool(|_| stream()); }
    let every_frame = args.first().is_some_and(|s| s == "--every-frame");
    let args = &args[usize::from(every_frame)..];
    if every_frame { println!("seed,frame,save,moving,landed"); }
    else { println!("seed,family,build_ms,mean_us,p50_us,p95_us,p99_us,max_us,metres,route,save,moving,scenery"); }
    if args.is_empty() {
        for seed in [7, 0, 560137, 4, 12, 1, 5] { walk(seed, every_frame)?; }
    } else {
        for arg in args { walk(arg.parse().map_err(|_| Error::new("Expected valley seeds, --every-frame or --stream"))?, every_frame)?; }
    }
    Ok(())
}
