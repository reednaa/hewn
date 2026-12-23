//! Sustained rendering with several frames in flight.
use hewn::error::Res;
use hewn::exhibit::Exhibit;
use hewn::metal::{Commands, MTLCommandBuffer, MTLDevice, finish};
use hewn::metal_bed::MetalBed;
use hewn::renderer::*;
use hewn::walker::Walker;
use objc2::rc::autoreleasepool;
#[path = "render_practice.rs"]
mod trial;
use trial::argument;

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
        || !(trial::staged(shot) || matches!(shot, "idle" | "walk" | "ground") || Exhibit::has(shot)) {
        eprintln!("usage: {} [frames [shot [width [aa [in-flight [hud [scene]]]]]]]", args[0]);
        eprintln!("       {} --residency", args[0]);
        std::process::exit(2);
    }
    let (height, depth) = (width * 9 / 16, depth as usize);
    let mut r = Renderer::new()?;
    r.configure(width, height, aa, DisplaySettings::default())?;
    let mut w = Box::<World>::default();
    w.scene = scene;
    trial::landscape(&mut w, shot)?;
    w.style = BedStyle::Voronoi;
    if w.terrain.is_some() { w.build(None)?; } else { let mut caps = MetalBed::new(Some(&r.queue), w.style); w.build(Some(&mut caps))?; }
    r.look = 3;
    let mut ui = Interface::default();
    let mut eye = trial::begin(&mut w, shot, &mut ui)?;
    ui.locked = hud == 1 || hud == 4;
    if hud == 4 { ui.survival = false; }
    r.upload(&w)?;
    let (mut walker, mut exhibit) = (Walker::default(), Exhibit::default());
    if hud == 3 { ui.show(&mut w, -1); }
    const WARM: usize = 30;
    let total = frames as usize + WARM;
    let mut rows = vec![Sample::default(); total];
    let targets = (0..depth).map(|_| r.texture(width, height, Renderer::PIXEL, false)).collect::<Res<Vec<_>>>()?;
    let mut commands: Vec<Option<Commands>> = vec![None; depth];
    let complete = |cmd: Option<Commands>, row: &mut Sample| -> Res {
        let cmd = cmd.unwrap();
        finish(&cmd)?;
        row.gpu = (cmd.GPUEndTime() - cmd.GPUStartTime()) * 1000.;
        row.end = cmd.GPUEndTime();
        Ok(())
    };
    for i in 0..total {
        autoreleasepool(|_| -> Res {
            if i >= depth { complete(commands[i % depth].take(), &mut rows[i - depth])?; }
            let begin = seconds();
            let tick = i as i32 - WARM as i32;
            let t = tick.max(0) as f32 / (frames - 1).max(1) as f32;
            let mut time = i as f32 / 120.;
            match shot {
                "idle" | "valley" => {
                    walker.advance(&mut w, &mut eye, V2::ZERO, false, false, 1. / 120.);
                    w.step(eye, 1. / 120.);
                }
                "spin" => { eye = w.camera(0.); eye.yaw += TAU * t; w.step(eye, 1. / 120.); }
                _ if trial::staged(shot) => trial::simulate_practice(&mut w, eye, shot, tick)?,
                "walk" | "ground" => {
                    eye = if shot == "walk" { w.camera(t) } else { w.grass_camera(0.5) };
                    w.step(eye, 1. / 120.);
                }
                _ => {
                    time = tick.max(0) as f32 / 60.;
                    eye = exhibit.animate(&mut w, shot, t, if tick < 0 { 0. } else { 1. / 60. })?;
                }
            }
            let encode = seconds();
            let cmd = r.render(&w, eye, time, &targets[i % depth], (hud != 0).then_some(&ui))?;
            cmd.commit();
            commands[i % depth] = Some(cmd);
            rows[i] = Sample { step: (encode - begin) * 1000., encode: (seconds() - encode) * 1000., moving: w.moving.v.len(), ..Sample::default() };
            Ok(())
        })?;
    }
    for i in total - depth..total { complete(commands[i % depth].take(), &mut rows[i])?; }
    // Adjacent GPU completion times include any idle gaps caused by
    // simulation or submission. Individual command durations overlap.
    println!("frame,step_ms,encode_ms,gpu_ms,interval_ms,moving_vertices");
    let mut gaps: Vec<f64> = rows[WARM - 1..].windows(2).map(|p| (p[1].end - p[0].end) * 1000.).collect();
    for (i, (s, gap)) in rows[WARM..].iter().zip(&gaps).enumerate() {
        println!("{i},{:.6},{:.6},{:.6},{gap:.6},{}", s.step, s.encode, s.gpu, s.moving);
    }
    gaps.sort_unstable_by(f64::total_cmp);
    let elapsed = rows[total - 1].end - rows[WARM - 1].end;
    eprintln!("{}, {shot}, {width}x{height}, AA {aa}, {depth} in flight, HUD {hud}, scene {scene}, {frames} frames", r.device.name());
    let mean = |f: fn(&Sample) -> f64| rows[WARM..].iter().map(f).sum::<f64>() / frames as f64;
    eprintln!("mean {:.3} ms, p95 {:.3} ms, {:.1} completions/s", 1000. * elapsed / frames as f64, gaps[(95 * frames as usize - 1) / 100], frames as f64 / elapsed);
    eprintln!("mean step {:.3} ms, encode {:.3} ms, GPU {:.3} ms", mean(|s| s.step), mean(|s| s.encode), mean(|s| s.gpu));
    Ok(())
}
