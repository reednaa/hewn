use crate::Res;
use crate::renderer::*;
use crate::world::*;
use objc2::rc::autoreleasepool;
use objc2_metal::*;
use std::fmt::Write as _;
use std::io::Write;

pub struct Options {
    width: usize, height: usize,
    scene: i32, style: i32, frames: i32, fps: i32, benchmark: i32,
    start: f32, end: f32,
    method: i32,
    look: i32, inspect: i32, island: i32,
    study: bool,
    sun: Option<V3>,
    output: String, raw: String, shot: String, report: String,
}
/// The longest numeric prefix, or zero, as `atof` and `atoi` read a value.
fn number(text: &str) -> f64 {
    let text = text.trim_start();
    (1..=text.len()).rev().filter_map(|n| text.get(..n)?.parse().ok()).next().unwrap_or(0.)
}
fn resolution(text: &str) -> Option<(usize, usize)> {
    let (w, h) = text.split_once('x')?;
    let side = |s: &str| s.trim().parse().ok().filter(|n| (64..=4096).contains(n));
    Some((side(w)?, side(h)?))
}
fn direction(text: &str) -> Option<V3> {
    let v: Vec<f32> = text.split(',').map(|s| s.trim().parse().ok()).collect::<Option<_>>()?;
    let &[x, y, z] = &v[..] else { return None };
    (y > 0. && (x != 0. || z != 0.)).then(|| unit(v3(x, y, z)))
}
impl Options {
    pub fn parse(args: &[String]) -> Res<Options> {
        let mut o = Options { width: 800, height: 450, scene: 0, style: 3, frames: 0, fps: 30, benchmark: 0, start: 0., end: 1.,
            method: 0, look: 3, inspect: 0, island: 1, study: false, sun: None,
            output: String::new(), raw: String::new(), shot: "walk".into(), report: String::new() };
        let mut live_test = 0;
        let mut args = args.iter();
        while let Some(a) = args.next() {
            let mut next = || args.next().ok_or_else(|| format!("Missing value after {a}"));
            match a.as_str() {
                "--size" => (o.width, o.height) = resolution(next()?).ok_or("Invalid --size")?,
                "--sun" => o.sun = Some(direction(next()?).ok_or("Use --sun x,y,z")?),
                "--shot" => o.shot = next()?.clone(),
                "--scene" => o.scene = number(next()?) as i32,
                "--sun-mode" => {
                    let v = next()?;
                    let modes = ["raster", "whole", "tiles", "contact", "local", "split"];
                    o.method = modes.iter().position(|m| m == v).ok_or_else(|| format!("Unknown sunlight mode: {v}"))? as i32;
                }
                "--look" => o.look = number(next()?) as i32,
                "--inspect" => o.inspect = number(next()?) as i32,
                "--island" => o.island = number(next()?) as i32,
                "--style" => o.style = number(next()?) as i32,
                "--time" => o.start = number(next()?) as f32,
                "--end" => o.end = number(next()?) as f32,
                "--frames" => o.frames = number(next()?) as i32,
                "--fps" => o.fps = number(next()?) as i32,
                "--png" => o.output = next()?.clone(),
                "--raw" => o.raw = next()?.clone(),
                "--bench" => o.benchmark = number(next()?) as i32,
                "--report" => o.report = next()?.clone(),
                "--study" => o.study = true,
                // Accepted for the playable engine's command lines. The probe has no window.
                "--window-test" => live_test = number(next()?) as i32,
                "--tour" => {}
                _ => return Err(format!("Unrecognised option {a}").into()),
            }
        }
        if !(0..=2).contains(&o.scene) || !(0..=3).contains(&o.look) || !(0..=4).contains(&o.inspect) || !(0..=3).contains(&o.style)
            || !(1..=240).contains(&o.fps) || o.frames < 0 || o.benchmark < 0 || live_test < 0 {
            return Err("Invalid scene, style or timing".into());
        }
        Ok(o)
    }
    pub fn window(&self) -> bool { self.output.is_empty() && self.raw.is_empty() && self.benchmark == 0 }
}
/// One measured frame, in milliseconds and counts, in the order of the report columns.
struct Sample { cpu: f64, gpu: f64, wall: f64, hierarchy: f64, builds: i32, refits: i32 }

fn print_summary(times: &[Sample]) {
    let columns: [(&str, fn(&Sample) -> f64); 4] = [("CPU", |t| t.cpu), ("GPU", |t| t.gpu), ("Wall", |t| t.wall), ("AS", |t| t.hierarchy)];
    if times.is_empty() { return; }
    for (name, f) in columns {
        let mut a: Vec<f64> = times.iter().map(f).collect();
        a.sort_by(f64::total_cmp);
        let n = a.len();
        let p = |f: f64| a[min(n - 1, (f * n as f64) as usize)];
        eprintln!("{name:<12}   median {:6.2}  p95 {:6.2}  p99 {:6.2}  max {:7.2}  mean {:6.2} ms",
            p(0.5), p(0.95), p(0.99), a[n - 1], a.iter().sum::<f64>() / n as f64);
    }
}
fn mebibytes(device: &DeviceRef) -> f64 { device.currentAllocatedSize() as f64 / 1048576. }

pub struct Session { world: World, renderer: Renderer, options: Options, times: Vec<Sample> }
impl Session {
    pub fn new(device: Device, options: Options) -> Res<Session> {
        let mut renderer = Renderer::new(device, options.width, options.height, options.method, options.look, options.inspect)?;
        let begin = seconds();
        let mut world = World::build(Landscape { scene: options.scene, island: options.island, study: options.study }, BedStyle::from_index(options.style));
        if let Some(sun) = options.sun { world.sun = sun; }
        renderer.upload(&world)?;
        eprintln!("{} | scene {} | {}x{} | {} triangles | world {:.2} s | Metal {:.1} MiB", renderer.device.name(), options.scene,
            options.width, options.height, renderer.triangles(), seconds() - begin, mebibytes(&renderer.device));
        Ok(Session { world, renderer, options, times: vec![] })
    }
    /// Standing over the dig site.
    fn overlook(&self) -> Eye {
        let z = 3.45;
        let x = self.world.path(z);
        Eye::new(v3(x, self.world.height(x, z) + 1.58, z), 0., -1.02)
    }
    fn view_sun(&self, i: i32) -> Eye {
        match i % 3 { 0 => self.world.camera(0.), 1 => self.world.camera(0.481), _ => self.overlook() }
    }
    fn view(&self, t: f32) -> Res<Eye> {
        let camera = |t: f32| self.world.camera(t);
        let pitched = |t: f32, pitch: f32| Eye { pitch, ..camera(t) };
        let turned = |t: f32, yaw: f32| { let e = camera(t); Eye { yaw: e.yaw + yaw, ..e } };
        let back = || Eye { pitch: 0.16, ..turned(1., PI) };
        Ok(match self.options.shot.as_str() {
            "survey" => match (5. * t).round() as i32 {
                ..=0 => camera(0.),
                1 => camera(0.5),
                2 => camera(1.),
                3 => back(),
                4 => pitched(0.76, -1.04),
                _ => pitched(0.53, -1.47),
            },
            "walk" => camera(t),
            "macro" => {
                let z = 3.41;
                let x = self.world.path(z);
                Eye { p: v3(x, self.world.height(x, z) + 0.55, z), ..pitched(t, -0.93) }
            }
            "ground" => pitched(0.92, -1.06),
            "back" => back(),
            "side" => turned(0.85, 1.35),
            "spin" => turned(0.6, TAU * t),
            shot => return Err(format!("Unknown shot {shot}").into()),
        })
    }
    fn animate(&mut self, t: f32, dt: f32) -> Res<Eye> {
        let shot = self.options.shot.as_str();
        match shot {
            "mow" | "mowside" => {
                let f = smooth(0.085, 0.708, t);
                let operator = self.world.grass_camera(f);
                let m = &mut self.world.meadow.mower;
                m.equipped = t < 0.761;
                m.powered = (0.063..0.735).contains(&t);
                self.world.step(operator, dt as f64);
                let mut e;
                if shot == "mowside" {
                    e = Eye::at(operator.p + v3(1.73, -0.35, -0.78));
                    e.look_at(self.world.meadow.mower.pose.center + Y * 0.208);
                } else {
                    e = self.world.grass_camera(f - 0.94 * smooth(0.757, 0.981, t));
                    e.pitch += 0.327 * smooth(0.821, 1., t);
                }
                Ok(e)
            }
            "dig" | "cut" | "pile" => {
                let level = self.overlook();
                let mut e = level;
                let a = smooth(0.328, 0.472, t);
                let b = smooth(0.699, 0.86, t);
                e.yaw = 0.54 * a - 0.26 * b;
                e.pitch += 0.115 * a - 0.31 * b;
                let (shovel, bed) = (&mut self.world.tool, &mut self.world.bed);
                shovel.equipped = true;
                if t >= 0.08 && shovel.strokes == 0 { shovel.start(bed, e); }
                shovel.tipping = (0.478..0.702).contains(&t);
                if shot == "dig" { shovel.equipped = t < 0.862; } else {
                    let pile = shot == "pile";
                    shovel.start(bed, level);
                    e.pitch = -1.02;
                    for i in 0..288 {
                        e.yaw = if i < 92 { 0. } else { 0.54 };
                        shovel.tipping = pile && (98..214).contains(&i);
                        shovel.advance(bed, e, 1. / 60.);
                    }
                    e.yaw = if pile { 0.27 } else { 0. };
                    e.pitch = -1.14;
                    shovel.equipped = false;
                    shovel.tipping = false;
                }
                self.world.step(e, dt as f64);
                Ok(e)
            }
            _ => {
                let e = self.view(t)?;
                self.world.step(e, dt as f64);
                Ok(e)
            }
        }
    }
    fn write_report(&self) -> Res<()> {
        if self.options.report.is_empty() { return Ok(()); }
        let mut out = String::from("cpu_ms,gpu_ms,wall_ms,as_ms,builds,refits\n");
        for t in &self.times {
            let _ = writeln!(out, "{:.6},{:.6},{:.6},{:.6},{},{}", t.cpu, t.gpu, t.wall, t.hierarchy, t.builds, t.refits);
        }
        Ok(std::fs::write(&self.options.report, out).map_err(|_| "Report write failed")?)
    }
    fn frame(&mut self, i: i32, frames: i32, target: &TextureRef, stream: Option<&mut Box<dyn Write>>) -> Res<()> {
        const LIGHTS: [V3; 6] = [v3(-0.79, 0.66, 0.28), v3(-0.48, 0.93, -0.52), v3(0.71, 0.879, 0.367),
            v3(-0.59, 0.827, -0.133), v3(-0.84, 0.71, -0.57), v3(0.11, 0.78, -0.85)];
        let bench = self.options.benchmark > 0;
        let start = seconds();
        let shown = max(i, 0);
        let t = blend(self.options.start, self.options.end, shown as f32 / max(1, frames - 1) as f32);
        let mut time = shown as f32 / self.options.fps as f32;
        let eye = match self.options.shot.as_str() {
            "sunlight" => {
                self.world.sun = unit(LIGHTS[(shown / 3 % 6) as usize]);
                self.renderer.shadow_dirty = true;
                self.view_sun(i)
            }
            "looks" => {
                self.renderer.look = (i / 3) % 4;
                time = 0.;
                self.view_sun(i)
            }
            _ => self.animate(t, if i < 0 { 0. } else { 1. / self.options.fps as f32 })?,
        };
        let cmd = self.renderer.render(&self.world, eye, time, target)?;
        cmd.commit();
        let encoded = seconds();
        cmd.waitUntilCompleted();
        let ready = seconds();
        if let Some(e) = cmd.error() { return Err(describe(e).into()); }
        let rays = &self.renderer.rays;
        let hierarchy = rays.gpu_millis()?;
        let allocated = mebibytes(&self.renderer.device);
        if i == if bench { -30 } else { 0 } {
            eprintln!("Sun mode {}. Partition {:.2} ms, first hierarchy {hierarchy:.3} ms GPU, {} BVHs, Metal {allocated:.1} MiB",
                self.options.method, rays.startup_cpu, rays.builds);
        }
        if i == -1 { eprintln!("Ready: {} caster triangles, {allocated:.1} MiB Metal allocated", rays.triangles); }
        if i < 0 { return Ok(()); }
        self.times.push(Sample { cpu: (encoded - start) * 1000., gpu: rays.gpu_span(&cmd), wall: (ready - start) * 1000., hierarchy,
            builds: rays.builds, refits: rays.refits });
        if !bench && !self.options.output.is_empty() {
            let mut name = self.options.output.clone();
            if frames > 1 { let _ = write!(name, "-{i:03}.png"); }
            self.renderer.png(target, &name)?;
        }
        if let Some(stream) = stream { stream.write_all(&self.renderer.read(target)).map_err(|_| "BGRA write failed")?; }
        Ok(())
    }
    pub fn capture(&mut self) -> Res<()> {
        let bench = self.options.benchmark > 0;
        let frames = if bench { self.options.benchmark } else { max(1, self.options.frames) };
        let target = self.renderer.target(!bench)?;
        let mut stream: Option<Box<dyn Write>> = match self.options.raw.as_str() {
            "" => None,
            _ if bench => None,
            "-" => Some(Box::new(std::io::stdout().lock())),
            path => Some(Box::new(std::fs::File::create(path).map_err(|_| "Cannot open BGRA output")?)),
        };
        for i in if bench { -30 } else { 0 }..frames { autoreleasepool(|_| self.frame(i, frames, &target, stream.as_mut()))?; }
        if let Some(mut stream) = stream { stream.flush().map_err(|_| "BGRA write failed")?; }
        let grass = &self.world.meadow;
        if grass.cuts != 0 {
            eprintln!("{} stems, {} cuts, {} airborne, {} landed, {:.2} g removed", grass.stems.len(), grass.cuts, grass.airborne.len(),
                grass.settled.len(), grass.removed() as f64 * 1e-6);
        }
        let tool = &self.world.tool;
        if tool.strokes != 0 {
            eprintln!("{} strokes | {:.3} kg on blade | {} airborne | {:.3} kg across boundary | {} active cells", tool.strokes, tool.load.kg(),
                tool.parcels.len(), tool.escaped.kg(), self.world.bed.active.len());
        }
        print_summary(&self.times);
        self.write_report()
    }
}
