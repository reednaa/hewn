//! Two renderers draw the same World and their pixels are compared.
//!
//! By default the second renderer submits everything, so a difference is an
//! error of the visibility tests. With `--cfg render_reference` it comes from
//! an older tree in build/render-reference, with its own shaders and
//! resources. See FrameRate.md.
use hewn::error::{Error, Res};
use hewn::exhibit::Exhibit;
use hewn::metal::{MTLCommandBuffer, MTLDevice, finish};
use hewn::renderer::*;
use hewn::walker::Walker;
use objc2::rc::autoreleasepool;
use std::io::Write;
#[path = "render_practice.rs"]
mod trial;
use trial::argument;
#[cfg(render_reference)]
#[path = "../../build/render-reference/Engine/renderer.rs"]
mod reference;
#[cfg(not(render_reference))]
use hewn::renderer as reference;
#[cfg(render_reference)]
use hewn::*;

macro_rules! render {
    ($r:expr, $w:expr, $eye:expr, $time:expr, $target:expr, $ui:expr) => {{
        let start = seconds();
        let command = $r.render($w, $eye, $time, $target, Some($ui))?;
        command.commit();
        let cpu = seconds() - start;
        finish(&command)?;
        [cpu * 1000., (command.GPUEndTime() - command.GPUStartTime()) * 1000., (seconds() - start) * 1000.]
    }};
}

fn main() -> Res {
    let args: Vec<String> = std::env::args().collect();
    let frames = argument(&args, 1, 430);
    let shot = args.get(2).map_or("cutaway", |s| s);
    let [width, mode, scene, inspect] = [(3, 1280), (4, AA_MSAA), (5, 0), (6, 0)].map(|(i, d)| argument(&args, i, d));
    if frames <= 0 || !(128..=16384).contains(&width) || !(0..=6).contains(&mode) || !(0..=2).contains(&scene) || !(0..=3).contains(&inspect)
        || (trial::staged(shot) && scene != 0)
        || !(Exhibit::has(shot) || trial::staged(shot) || matches!(shot, "walk" | "mow" | "dig" | "idle" | "ground" | "hover")) {
        eprintln!("usage: {} [frames [shot [width [aa [scene [inspect]]]]]]", args[0]);
        std::process::exit(2);
    }
    let height = width * 9 / 16;
    let root = std::env::current_dir()?;
    if cfg!(render_reference) { std::env::set_current_dir(root.join("build/render-reference"))?; }
    let mut old = reference::Renderer::new()?;
    old.configure(width, height, mode, DisplaySettings::default())?;
    std::env::set_current_dir(root)?;
    let mut opt = Renderer::new()?;
    opt.configure(width, height, mode, DisplaySettings::default())?;
    old.culling = cfg!(render_reference);
    let mut w = Box::<World>::default();
    w.scene = scene;
    trial::landscape(&mut w, shot)?;
    w.build(None)?;
    (old.look, opt.look) = (3, 3);
    (old.inspect, opt.inspect) = (inspect, inspect);
    let a = opt.texture(width, height, Renderer::PIXEL, true)?;
    let b = opt.texture(width, height, Renderer::PIXEL, true)?;
    let mut ui = Interface::default();
    let mut still = trial::begin(&mut w, shot, &mut ui)?;
    ui.locked = true;
    old.upload(&w)?;
    opt.upload(&w)?;
    let (mut exhibit, mut walker) = (Exhibit::default(), Walker::default());
    eprintln!("{}, {shot}, {width}x{height}, {frames} frames", opt.device.name());
    let mut out = std::io::stdout().lock();
    writeln!(out, "frame,cpu_base,gpu_base,wall_base,cpu_opt,gpu_opt,wall_opt,changed_bytes")?;
    let mut mismatches = 0;
    for i in -10..frames {
        autoreleasepool(|_| -> Res {
            let t = i.max(0) as f32 / (frames - 1).max(1) as f32;
            let dt = if i < 0 { 0. } else { 1. / 60. };
            let mut eye = w.camera(t);
            const TICK: f64 = 1. / 120.;
            match shot {
                "spin" => { eye.yaw += TAU * t; w.step(eye, TICK); }
                "idle" | "valley" => {
                    walker.advance(&mut w, &mut still, V2::ZERO, false, false, TICK as f32);
                    eye = still;
                    w.step(eye, TICK);
                }
                _ if trial::staged(shot) => { eye = still; trial::simulate_practice(&mut w, eye, shot, i)?; }
                "ground" => { eye = w.grass_camera(0.5); w.step(eye, TICK); }
                "hover" => {
                    // Invalidate the camera bounds and exercise all HUD paths.
                    eye = w.camera((t * 10.).floor() * 0.1);
                    w.step(eye, TICK);
                    ui.locked = i / 10 % 2 == 0;
                    ui.notes = i / 10 % 3 == 1;
                    ui.hidden = i / 10 % 5 == 2;
                    ui.home_hints = i / 15 % 3 != 1;
                    if i == 34 { ui.show(&mut w, -1); }
                    if i == 62 { ui.close(); }
                }
                "mow" => {
                    w.meadow.mower.equipped = t < 0.761;
                    w.meadow.mower.powered = (0.063..0.735).contains(&t);
                    eye = w.grass_camera(smooth(0.085, 0.708, t));
                    w.step(eye, dt * 2.);
                }
                "dig" => {
                    let z = 3.45;
                    let x = w.path(z);
                    eye = Eye::new(v3(x, w.height(x, z) + 1.58, z), if t >= 0.55 { 0.54 } else { 0. }, -1.02);
                    let world = &mut *w;
                    world.tool.equipped = true;
                    if i == 3 { world.tool.start(&mut world.bed, eye); }
                    world.tool.tipping = (0.55..=0.87).contains(&t);
                    w.step(eye, dt);
                }
                "walk" => w.step(eye, dt),
                _ => eye = exhibit.animate(&mut w, shot, t, dt as f32)?,
            }
            let time = t * 3.;
            let (before, after);
            if i & 1 != 0 {
                after = render!(opt, &w, eye, time, &b, &ui);
                before = render!(old, &w, eye, time, &a, &ui);
            } else {
                before = render!(old, &w, eye, time, &a, &ui);
                after = render!(opt, &w, eye, time, &b, &ui);
            }
            if i < 0 { return Ok(()); }
            let (left, right) = (opt.read(&a), opt.read(&b));
            let differences = || left.iter().zip(&right).enumerate().filter(|(_, (l, r))| l != r);
            let changed = if left == right { 0 } else { differences().count() };
            if changed != 0 {
                let largest = differences().map(|(_, (l, r))| l.abs_diff(*r)).max().unwrap();
                let first = differences().next().unwrap().0 / 4;
                if mismatches < 4 { eprintln!("frame {i} changed {changed} bytes, max {largest}, first at {},{}", first % width as usize, first / width as usize); }
                mismatches += 1;
            }
            let row: Vec<String> = before.iter().chain(&after).map(|x| format!("{x:.6}")).collect();
            writeln!(out, "{i},{},{changed}", row.join(","))?;
            Ok(())
        })?;
    }
    eprintln!("{mismatches} of {frames} frames differ");
    if mismatches != 0 { return Err(Error::new("The renderers disagree")); }
    Ok(())
}
