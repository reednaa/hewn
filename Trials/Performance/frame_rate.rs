//! Sustained rendering with several frames in flight.
use hewn::error::Res;
use hewn::exhibit::Exhibit;
use hewn::metal::{Commands, MTLCommandBuffer, MTLDevice, finish};
use hewn::metal_bed::MetalBed;
use hewn::renderer::*;
use hewn::pipeline::{RenderLane, Submission};
use hewn::walker::Walker;
use objc2::rc::autoreleasepool;
#[path = "render_practice.rs"]
mod trial;
use trial::argument;
mod allocation_counts;
mod activity;

#[derive(Clone, Copy, Default)]
struct Sample { step: f64, encode: f64, gpu: f64, end: f64, moving: usize }

/// Visit the classic bed, return to the first view, then switch landscapes.
/// Drain the queue before each memory sample. Readback stays out of timing runs.
fn residency() -> Res {
    use std::hash::{DefaultHasher, Hasher};
    let mut r = Renderer::new()?;
    r.configure(2560, 1440, AA_MSAA, DisplaySettings::default())?;
    r.look = 3;
    let dst = r.texture(2560, 1440, Renderer::PIXEL, true)?;
    let sample = |r: &mut Renderer, w: &World, eye: Eye, i: usize| -> Res {
        let digest = autoreleasepool(|_| -> Res<u64> {
            let cmd = r.render(w, eye, 0., &dst, None)?;
            cmd.commit();
            finish(&cmd)?;
            let mut hash = DefaultHasher::new();
            hash.write(&r.read(&dst));
            Ok(hash.finish())
        })?;
        let scene = if w.terrain.is_some() { "valley" } else { "cove" };
        println!("{scene},{i},{:.3},{digest:016x}", r.device.currentAllocatedSize() as f64 / 1048576.);
        Ok(())
    };
    println!("scene,view,metal_mib,pixel_hash");
    let mut w = Box::<World>::default();
    w.build(None)?;
    r.upload(&w)?;
    sample(&mut r, &w, w.camera(0.), 0)?;
    for row in 0..6 {
        let z = -5. + 6. * row as f32;
        for col in 0..7 {
            let x = (if row % 2 == 0 { col } else { 6 - col }) as f32 * 6. - 18.;
            let eye = Eye::new(v3(x, w.ground(x, z) + 1.58, z), 0., -0.72);
            sample(&mut r, &w, eye, 1 + row * 7 + col)?;
        }
    }
    sample(&mut r, &w, w.camera(0.), 43)?;
    drop(w);
    let mut valley = Box::<World>::default();
    valley.generate(7);
    valley.build(None)?;
    r.upload(&valley)?;
    sample(&mut r, &valley, valley.camera(0.), 0)
}

fn main() -> Res {
    let args: Vec<String> = std::env::args().collect();
    if args.len() == 2 && args[1] == "--residency" { return residency(); }
    let frames = argument(&args, 1, 240);
    let shot = args.get(2).map_or("idle", |s| s);
    let [width, aa, depth, hud, scene] = [(3, 2560), (4, AA_MSAA), (5, 2), (6, 1), (7, 0)].map(|(i, d)| argument(&args, i, d));
    if !(1..=1000000).contains(&frames) || !(128..=16384).contains(&width) || !(0..=6).contains(&aa) || !(1..=3).contains(&depth)
        || !(0..=4).contains(&hud) || !(0..=2).contains(&scene) || (trial::staged(shot) && scene != 0)
        || !(trial::staged(shot) || matches!(shot, "idle" | "walk" | "ground" | "dig" | "mow" | "explore" | "collapse" | "flood" | "debris") || Exhibit::has(shot)) {
        eprintln!("usage: {} [frames [shot [width [aa [in-flight [hud [scene]]]]]]]", args[0]);
        eprintln!("       {} --residency", args[0]);
        std::process::exit(2);
    }
    let (height, depth) = (width * 9 / 16, depth as usize);
    let pipeline = std::env::var_os("HEWN_PIPELINE").is_some();
    let mut r = RenderLane::from(Renderer::new()?);
    r.configure(width, height, aa, DisplaySettings::default())?;
    let mut w = Box::<World>::default();
    w.scene = scene;
    let landscape = if matches!(shot,"explore"|"collapse"|"flood"|"debris") { "valley" } else { shot };
    trial::landscape(&mut w, landscape)?;
    w.style = BedStyle::Voronoi;
    if w.terrain.is_some() { w.build(None)?; } else { let mut caps = MetalBed::new(Some(&r.queue), w.style); w.build(Some(&mut caps))?; }
    r.look = 3;
    let mut ui = Interface::default();
    let mut eye = trial::begin(&mut w, landscape, &mut ui)?;
    activity::stage(&mut w,eye,shot);
    ui.locked = hud == 1 || hud == 4;
    if hud == 4 { ui.survival = false; }
    r.upload(&w)?;
    let (mut walker, mut exhibit) = (Walker::default(), Exhibit::default());
    if hud == 3 { ui.show(&mut w, -1); }
    let opening = std::env::var_os("HEWN_OPENING").is_some();
    let warm: usize = if opening { 0 } else { 30 };
    let hz = if opening { 60. } else { 120. };
    let total = frames as usize + warm;
    let mut rows = vec![Sample::default(); total];
    let targets = (0..depth).map(|_| r.texture(width, height, Renderer::PIXEL, false)).collect::<Res<Vec<_>>>()?;
    enum Flight { Queued(Submission), Committed(Commands) }
    let mut commands: Vec<Option<Flight>> = (0..depth).map(|_|None).collect();
    let complete = |r:&RenderLane, cmd: Option<Flight>, row: &mut Sample| -> Res {
        let cmd = match cmd.unwrap() { Flight::Queued(ticket)=>r.submitted(ticket)?, Flight::Committed(cmd)=>cmd };
        finish(&cmd)?;
        row.gpu = (cmd.GPUEndTime() - cmd.GPUStartTime()) * 1000.;
        row.end = cmd.GPUEndTime();
        Ok(())
    };
    hewn::profile::report();
    allocation_counts::begin();
    let start = objc2_quartz_core::CACurrentMediaTime();
    for i in 0..total {
        autoreleasepool(|_| -> Res {
            if depth == 1 { r.drain()?; }
            if i >= depth { complete(&r,commands[i % depth].take(), &mut rows[i - depth])?; }
            let begin = seconds();
            let tick = i as i32 - warm as i32;
            let t = tick.max(0) as f32 / (frames - 1).max(1) as f32;
            let mut time = i as f32 / hz as f32;
            match shot {
                "dig" | "mow" => eye=hewn::session::Session::tool_trial(&mut w,shot,t,1./hz)?,
                "explore" => {
                    if i>0 && i%480==0 { eye.yaw+=1.35; }
                    walker.advance(&mut w,&mut eye,v2(0.,1.),false,false,1./hz as f32);
                    w.step_for_display(eye,1./hz);
                }
                "idle" | "valley" | "flood" | "collapse" | "debris" => {
                    walker.advance(&mut w, &mut eye, V2::ZERO, false, false, 1. / hz as f32);
                    w.step_for_display(eye, 1. / hz);
                }
                "spin" => { eye = w.camera(0.); eye.yaw += TAU * t; w.step_for_display(eye, 1. / hz); }
                _ if trial::staged(shot) => trial::simulate_practice(&mut w, eye, shot, tick)?,
                "walk" | "ground" => {
                    eye = if shot == "walk" { w.camera(t) } else { w.grass_camera(0.5) };
                    w.step_for_display(eye, 1. / hz);
                }
                _ => {
                    time = tick.max(0) as f32 / 60.;
                    eye = exhibit.animate(&mut w, shot, t, if tick < 0 { 0. } else { 1. / 60. })?;
                }
            }
            let encode = seconds();
            let ui = (hud != 0).then_some(&ui);
            let cmd = if pipeline { Flight::Queued(r.submit(&w, eye, time, &targets[i % depth], ui)?) } else {
                let cmd = r.render(&w, eye, time, &targets[i % depth], ui)?;
                cmd.commit();
                Flight::Committed(cmd)
            };
            commands[i % depth] = Some(cmd);
            rows[i] = Sample { step: (encode - begin) * 1000., encode: (seconds() - encode) * 1000., moving: w.display_vertex_count(), ..Sample::default() };
            Ok(())
        })?;
    }
    r.drain()?;
    for i in total.saturating_sub(depth)..total { complete(&r,commands[i % depth].take(), &mut rows[i])?; }
    allocation_counts::end();
    if shot=="collapse" { assert!(w.housing.structure.nodes.is_empty()); }
    if w.terrain.is_some() { assert!(w.water.conserved()); }
    // Adjacent GPU completion times include any idle gaps caused by
    // simulation or submission. Individual command durations overlap.
    println!("frame,step_ms,encode_ms,gpu_ms,interval_ms,moving_vertices");
    let origin = if opening { start } else { rows[warm - 1].end };
    let mut previous = origin;
    let mut gaps: Vec<f64> = rows[warm..].iter().map(|s| (s.end - std::mem::replace(&mut previous,s.end)) * 1000.).collect();
    hewn::profile::report();
    eprintln!("{:?}, pipeline {pipeline}", hewn::scheduler::config());
    for (part,samples) in [("opening",&gaps[..gaps.len().min(120)]),("sustained",&gaps[gaps.len().min(120)..])] {
        if samples.is_empty() { continue; }
        let mut sorted = samples.to_vec();
        sorted.sort_unstable_by(f64::total_cmp);
        let p = |n| sorted[(n*sorted.len()-1)/100];
        eprintln!("{part}, {} frames, p50 {:.3} p95 {:.3} p99 {:.3} ms", sorted.len(),p(50usize),p(95),p(99));
    }
    eprintln!("Metal residency {:.2} MiB", r.device.currentAllocatedSize() as f64 / 1048576.);
    for (i, (s, gap)) in rows[warm..].iter().zip(&gaps).enumerate() {
        println!("{i},{:.6},{:.6},{:.6},{gap:.6},{}", s.step, s.encode, s.gpu, s.moving);
    }
    gaps.sort_unstable_by(f64::total_cmp);
    let elapsed = rows[total - 1].end - origin;
    eprintln!("{}, {shot}, {width}x{height}, AA {aa}, {depth} in flight, HUD {hud}, scene {scene}, {frames} frames", r.device.name());
    let mean = |f: fn(&Sample) -> f64| rows[warm..].iter().map(f).sum::<f64>() / frames as f64;
    eprintln!("mean {:.3} ms, p95 {:.3} ms, {:.1} completions/s", 1000. * elapsed / frames as f64, gaps[(95 * frames as usize - 1) / 100], frames as f64 / elapsed);
    eprintln!("mean step {:.3} ms, encode {:.3} ms, GPU {:.3} ms", mean(|s| s.step), mean(|s| s.encode), mean(|s| s.gpu));
    Ok(())
}
