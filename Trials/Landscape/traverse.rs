//! Walk through a wide land at a run, drawing every frame.
//!
//! `traverse SEED METRES [WIDTH] [PNG_DIR]`. The path stays on dry ground.
//! Prints what each hundred metres cost, and saves a picture for each.
use hewn::error::Res;
use hewn::metal::{MTLCommandBuffer, MTLDevice, finish};
use hewn::renderer::*;
use hewn::valley::WorldSpec;
use objc2::rc::autoreleasepool;

fn row(v: &mut [f64]) -> String {
    if v.is_empty() { return "-".into(); }
    v.sort_unstable_by(f64::total_cmp);
    let at = |p: usize| v[(v.len() * p).div_ceil(100).max(1) - 1];
    format!("{:.1}/{:.1}/{:.1}", at(50), at(95), at(100))
}
fn main() -> Res {
    let args: Vec<String> = std::env::args().collect();
    let number = |i: usize, d: f32| args.get(i).and_then(|a| a.parse::<f32>().ok()).unwrap_or(d);
    let (seed, metres, width) = (number(1, 7.) as u64, number(2, 400.), number(3, 2560.) as i32);
    let height = width * 9 / 16;
    let mut r = Renderer::new()?;
    r.configure(width, height, AA_MSAA, DisplaySettings::default())?;
    r.look = 3;
    let mut w = Box::<World>::default();
    w.revision = WorldSpec::WIDE;
    w.generate(seed);
    w.build(None)?;
    r.upload(&w)?;
    let dst = r.texture(width, height, Renderer::PIXEL, true)?;
    let ui = Interface::default();
    let mut eye = w.spawn;
    let (mut step, mut draw, mut gpu, mut all) = (vec![], vec![], vec![], vec![]);
    let dry = |w: &World, p: V2| w.water.height(p) < w.ground(p.x, p.y) + 0.3 && 500. - max(p.x.abs(), p.y.abs()) > 30.;
    println!("metres,step,draw,gpu,frame (each p50/p95/max ms),plots,trees,triangles,metal_mib,water,wood");
    // A run of 5 m/s at 60 frames a second.
    const STRIDE: f32 = 5. / 60.;
    let frames = (metres / STRIDE) as i32;
    for k in 0..=frames {
        // Turn as little as possible to keep dry feet.
        let p = eye.p.xz();
        let turn = (0..36).flat_map(|i| [i as f32, -i as f32]).map(|i| i * TAU / 72.)
            .find(|t| [1., 4., 8.].iter().all(|&d| dry(&w, p + Eye { yaw: eye.yaw + t, ..eye }.forward().xz() * d))).unwrap_or(0.);
        eye.yaw += clamp(turn, -0.05, 0.05);
        if turn.abs() < 0.8 {
            let next = p + eye.forward().xz() * STRIDE;
            eye.p = up(next, w.ground(next.x, next.y) + 1.58);
        }
        let begin = seconds();
        w.step(eye, 1. / 60.);
        let stepped = seconds();
        let cost = autoreleasepool(|_| -> Res<(f64, f64)> {
            let cmd = r.render(&w, eye, k as f32 / 60., &dst, Some(&ui))?;
            cmd.commit();
            let cpu = (seconds() - stepped) * 1000.;
            finish(&cmd)?;
            Ok((cpu, (cmd.GPUEndTime() - cmd.GPUStartTime()) * 1000.))
        })?;
        let world = (stepped - begin) * 1000.;
        step.push(world);
        draw.push(cost.0);
        gpu.push(cost.1);
        all.push(max(world as f32 + cost.0 as f32, cost.1 as f32) as f64);
        let every = (100. / STRIDE) as i32;
        if k % every == every - 1 || k == frames {
            println!("{:.0},{},{},{},{},{},{},{},{:.0},{},{}", k as f32 * STRIDE, row(&mut step), row(&mut draw), row(&mut gpu), row(&mut all),
                w.plots.grown.len(), w.forest.trees.len(), r.triangles(), r.device.currentAllocatedSize() as f64 / 1048576.,
                w.water.waking().unwrap_or(0), w.forest.wood.iter().filter(|b| b.moving()).count());
            for v in [&mut step, &mut draw, &mut gpu, &mut all] { v.clear(); }
            if let Some(dir) = args.get(4) {
                std::fs::create_dir_all(dir)?;
                r.png(&dst, &format!("{dir}/{seed}-{:03.0}.png", k as f32 * STRIDE))?;
            }
        }
    }
    Ok(())
}
