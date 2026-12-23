//! How many trees fit in a frame? Plants an even, artificial wood around the
//! start of a generated valley and measures it. Normal generation never sees
//! these trees. See Trees.md.
use hewn::error::Res;
use hewn::growth::plant;
use hewn::metal::{MTLCommandBuffer, finish};
use hewn::pass_profile;
use hewn::renderer::*;
use objc2::rc::autoreleasepool;
use std::collections::BTreeMap;

/// Radius of the planted wood. Beyond it the valley keeps its own trees.
const REACH: f32 = 60.;

/// Replace the trees near the start by `density` trees per hectare.
fn grove(w: &mut World, density: i32) -> usize {
    if density <= 0 { return w.forest.trees.len(); }
    let (centre, revision) = (w.spawn.p.xz(), w.base.revision);
    w.forest.trees.retain(|t| distance(t.base.xz(), centre) > REACH);
    let pitch = 100. / (density as f32).sqrt();
    let n = (REACH / pitch).ceil() as i32;
    for j in -n..=n { for i in -n..=n {
        let key = ((j + n) * (2 * n + 1) + i + n) as u32;
        let mut r = RNG::new(hash32(key ^ 0x6d2b79f5));
        let p = centre + (v2(i as f32, j as f32) + v2(r.range(-0.4, 0.4), r.range(-0.4, 0.4))) * pitch;
        // Keep a small glade, so the view is not one trunk.
        if !(2.2..REACH).contains(&distance(p, centre)) || w.water.height(p) > w.ground(p.x, p.y) { continue; }
        let height = r.range(3.1, 8.6);
        let base = up(p, w.ground(p.x, p.y) - 0.034);
        let mut t = Tree { base, height, radius: height * 0.036, ..Default::default() };
        treeparts::record(&mut t.shape, specimen_id(0x67f0_11d3, key));
        // Patches of one species, as the next forests will have.
        let (species, tint) = match (p.x * 0.031).sin() + (p.y * 0.043).cos() + r.range(-0.3, 0.3) {
            v if v > 0.55 => (treeparts::Species::Fir, 0x31594f),
            v if v < -0.55 => (treeparts::Species::Maple, 0x7d9a45),
            _ => (treeparts::Species::Pine, 0x466f47),
        };
        plant(&mut t.shape, revision, species, &mut r, base, height, tint, 1);
        w.forest.trees.push(t);
    } }
    w.forest.rebuild(true);
    w.forest.trees.len()
}
fn argument(args: &[String], i: usize, default: i32) -> i32 { args.get(i).and_then(|s| s.parse().ok()).unwrap_or(default) }
fn percentile(v: &mut [f64], p: usize) -> f64 {
    if v.is_empty() { return 0.; }
    v.sort_unstable_by(f64::total_cmp);
    v[(v.len() * p).div_ceil(100).max(1) - 1]
}

fn main() -> Res {
    let args: Vec<String> = std::env::args().collect();
    let flag = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1));
    let density = argument(&args, 1, 0);
    let views = argument(&args, 2, 8).max(1);
    let rounds = argument(&args, 3, 6).max(1);
    let (width, height) = (argument(&args, 4, 2560), argument(&args, 4, 2560) * 9 / 16);
    let mut r = Renderer::new()?;
    r.configure(width, height, AA_MSAA, DisplaySettings::default())?;
    let mut w = Box::<World>::default();
    w.generate(std::env::var("HEWN_TRIAL_SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(7));
    w.build(None)?;
    r.look = 3;
    let trees = grove(&mut w, density);
    let start = w.spawn;
    let ui = Interface::default();
    w.step(start, 1. / 60.);
    let begin = seconds();
    r.upload(&w)?;
    eprintln!("{density} trees per hectare, {trees} in all, uploaded in {:.0} ms, Metal {:.0} MiB", (seconds() - begin) * 1000.,
        hewn::metal::MTLDevice::currentAllocatedSize(&*r.device) as f64 / 1048576.);
    let streams = [("terrain", &r.terrain), ("objects", &r.objects), ("anchored", &r.anchored), ("litter", &r.litter), ("fragments", &r.fragments),
        ("pickups", &r.pickups), ("structures", &r.structures), ("baskets", &r.baskets), ("wounds", &r.wounds)];
    let mut counts: Vec<(&str, i32)> = streams.iter().map(|(n, g)| (*n, g.count / 3)).collect();
    counts.extend([("standing", r.forest.count / 3), ("downwood", r.downwood.count / 3), ("moving", w.moving.v.len() as i32 / 3), ("blades", w.meadow.stems.len() as i32 * 6), ("flower heads", w.meadow.flowers.heads.len() as i32)]);
    eprintln!("resident triangles {counts:?}");
    let dst = r.texture(width, height, Renderer::PIXEL, true)?;
    let mut eyes: Vec<Eye> = (0..views).map(|i| Eye { yaw: start.yaw + TAU * i as f32 / views as f32, ..start }).collect();
    if let Some(back) = flag("--back") {
        let d: f32 = back.parse().unwrap_or(0.);
        for e in &mut eyes { let p = e.p.xz() - e.forward().xz() * d; e.p = up(p, w.floor(p) + 1.58); }
    }
    let frame = |r: &mut Renderer, eye: Eye, sun: bool| -> Res<(f64, f64)> {
        autoreleasepool(|_| {
            if sun { r.fixed_dirty = true; r.shadow_dirty = true; }
            let begin = seconds();
            let cmd = r.render(&w, eye, 1., &dst, Some(&ui))?;
            cmd.commit();
            let cpu = (seconds() - begin) * 1000.;
            finish(&cmd)?;
            Ok(((cmd.GPUEndTime() - cmd.GPUStartTime()) * 1000., cpu))
        })
    };
    // Let the ground pages near every eye arrive first.
    for _ in 0..40 { frame(&mut r, eyes[0], false)?; std::thread::sleep(std::time::Duration::from_millis(5)); }
    if let Some(dir) = flag("--png") {
        std::fs::create_dir_all(dir)?;
        for (i, &eye) in eyes.iter().enumerate() { for reduced in [true, false] {
            r.reduced = reduced;
            frame(&mut r, eye, true)?;
            r.png(&dst, &format!("{dir}/{density}-{i}{}.png", if reduced { "" } else { "-full" }))?;
        } }
        return Ok(());
    }
    // One row per mode. Rounds visit the views in turn, so load on the
    // machine falls on every mode alike.
    let modes = ["still", "sun", "full still", "full sun"];
    let mut gpu = vec![Vec::new(); modes.len()];
    let mut cpu = vec![Vec::new(); modes.len()];
    for _ in 0..rounds { for &eye in &eyes { for m in 0..modes.len() {
        r.reduced = m < 2;
        let (g, c) = frame(&mut r, eye, m % 2 == 1)?;
        gpu[m].push(g);
        cpu[m].push(c);
    } } }
    println!("trees_ha,mode,frames,gpu_min,gpu_p50,gpu_p95,cpu_p50,cpu_p95");
    for m in 0..modes.len() {
        let least = percentile(&mut gpu[m], 1);
        println!("{density},{},{},{least:.2},{:.2},{:.2},{:.2},{:.2}", modes[m], gpu[m].len(), percentile(&mut gpu[m], 50), percentile(&mut gpu[m], 95), percentile(&mut cpu[m], 50), percentile(&mut cpu[m], 95));
    }
    // The timestamps split passes at tile boundaries and cost a little, so
    // these frames are apart from the ones above.
    let mut passes: BTreeMap<String, (usize, f64, f64, Vec<f64>, Vec<f64>)> = BTreeMap::new();
    for round in 0..2 * rounds.min(3) { for &eye in &eyes {
        r.reduced = round % 2 == 0;
        pass_profile::begin(&r.device)?;
        let result = frame(&mut r, eye, true);
        for p in pass_profile::take() {
            let e = passes.entry(if r.reduced { p.name } else { p.name + ", full trees" }).or_default();
            e.0 += 1;
            e.1 += p.drawn.draws as f64;
            e.2 += p.drawn.vertices as f64 / 3.;
            e.3.push(p.vertex_ms);
            e.4.push(p.fragment_ms);
        }
        result?;
    } }
    println!("pass,draws,triangles,vertex_ms_p50,fragment_ms_p50");
    for (name, (n, draws, triangles, mut vertex, mut fragment)) in passes {
        println!("{name},{:.0},{:.0},{:.2},{:.2}", draws / n as f64, triangles / n as f64, percentile(&mut vertex, 50), percentile(&mut fragment, 50));
    }
    Ok(())
}
