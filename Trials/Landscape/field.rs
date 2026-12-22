use hewn::app::*;
use hewn::artifact::*;
use hewn::error::{Error, Res, fail};
use hewn::metal::{MTLCommandBuffer, Texture, finish};
use hewn::forage_shapes::forage::grow;
use hewn::workbench::work;
use hewn::world_generator::WorldGenerator;
use objc2::rc::autoreleasepool;
use std::io::Write;
use std::sync::Arc;
#[path = "expedition.rs"]
mod expedition;
use expedition::Expedition;

/// A test flume in a generated valley. Only the trial executable prepares
/// the bed, fills the headpond and ties the test timbers. All motion and
/// breakage after the first frame go through World::step.
fn flume(game: &mut Session) -> Res<Eye> {
    let mut g = WorldGenerator::new(game.options.world_seed);
    g.generate();
    const N: usize = WorldGenerator::N as usize;
    for j in 0..N {
        for i in 0..N {
            let (x, z) = (0.5 * i as f32 - 120., 0.5 * j as f32 - 120.);
            let bank = smooth(0.69, 1.5, x.abs());
            let bed = 0.24 + 0.014 * z + 0.91 * bank + 0.9 * smooth(10., 12., z.abs());
            let y = &mut g.elevation[j * N + i];
            *y = blend(bed, *y, smooth(0., 6., max(x.abs() - 3., z.abs() - 12.)));
        }
    }
    let mut w = Box::<World>::default();
    w.terrain = Some(Arc::new(g));
    w.build(None)?;
    w.spawn = Eye::at(v3(2.6, 2.27, -3.18));
    w.spawn.look_at(v3(0., 0.52, 0.38));
    // Posts either side, then individual hand-tied horizontal timbers.
    let mut sequence = 0;
    let mut stock = |item| { sequence += 1; grow(item, specimen_id(0x123a772adc474909, sequence), 0, false, false) };
    let mut nodes: Vec<work::Joint> = Vec::new();
    for side in [-1., 1.] {
        let member = stock(Item::Log);
        let p = v2(0.79 * side, -0.075);
        let pin = up(p, w.ground(p.x, p.y) - 0.22);
        let mut j = work::Joint { pin, capacity: 1.35e6 * sq(member.diameter), ..Default::default() };
        j.pose.origin = pin + Y * (0.5 * member.length);
        j.member = Some(member);
        nodes.push(j);
    }
    for i in 0..10 {
        let y = 0.229 + 0.067 * i as f32;
        let member = stock(Item::Log);
        let mut bag = Inventory::default();
        assert!(bag.put(stock(Item::Fibre)) && bag.put(stock(Item::Fibre)) && bag.craft(Item::Cord, true));
        let cord = bag.find(Item::Cord).unwrap();
        let (parent, other) = (&nodes[i % 2], &nodes[1 - i % 2]);
        let post = parent.member.as_ref().unwrap();
        let capacity = work::strength(&cord, work::wrap_radius(&member, post));
        if capacity <= 0. { fail!("Cord too short"); }
        let j = work::Joint {
            pose: shaping::along_ref(v3(0., y, 0.), X, Z), parent: post.id, bearing: other.member.as_ref().unwrap().id,
            pin: v3(parent.pin.x, y, 0.), rest: v3(-parent.pin.x, y, 0.), capacity, cord: Some(cord), member: Some(member), ..Default::default()
        };
        nodes.push(j);
    }
    w.housing.structure.nodes = nodes;
    w.housing.restore_frame();
    let f = &mut w.water;
    for i in 0..WaterSystem::COUNT {
        let p = WaterSystem::position(i);
        if p.x.abs() > 3. || p.y.abs() > 11. { continue; }
        let c = &mut f.cells[i as usize];
        c.depth = max(0., 0.29 + smooth(1.6, 3.9, p.y) * 0.77 - c.bed) as f64;
    }
    f.refresh();
    f.initial = f.volume();
    game.world = w;
    game.renderer.upload(&game.world)?;
    Ok(game.world.spawn)
}

struct Film { target: Texture, frames: i32, opt: Options }
impl Film {
    fn draw(&mut self, r: &mut Renderer, ui: &Interface, w: &World, eye: Eye, i: i32) -> Res {
        autoreleasepool(|_| {
            let cmd = r.render(w, eye, i as f32 / 30., &self.target, self.opt.hud.then_some(ui))?;
            cmd.commit();
            finish(&cmd)?;
            if self.opt.raw == "-" { std::io::stdout().write_all(&r.read(&self.target)).map_err(|_| Error::new("Video write failed"))?; }
            if !self.opt.output.is_empty() && self.frames % 30 == 0 { r.png(&self.target, &format!("{}-{}.png", self.opt.output, self.frames / 30))?; }
            self.frames += 1;
            Ok(())
        })
    }
    fn session(&mut self, s: &mut Session, eye: Eye, i: i32) -> Res { self.draw(&mut s.renderer, &s.ui, &s.world, eye, i) }
}

fn run() -> Res {
    let opt = Options::new(std::env::args().skip(1))?;
    let mut s = Session::new(opt.clone())?;
    s.ui.locked = true;
    let target = s.renderer.texture(opt.width, opt.height, Renderer::PIXEL, true)?;
    let mut film = Film { target, frames: 0, opt: opt.clone() };
    match opt.shot.as_str() {
        "expedition" => {
            let Session { world, renderer, ui, .. } = &mut s;
            let film = &mut film;
            let (sites, metres) = {
                let mut run = Expedition::new(world);
                run.film = Some(Box::new(|w, e, i| film.draw(renderer, ui, w, e, i).unwrap()));
                if !run.axe() { fail!("Could not complete the axe"); }
                for _ in 0..40 {
                    run.e.pitch = blend(run.e.pitch, -0.19, 0.082);
                    run.w.step(run.e, 1. / 30.);
                    run.frames += 1;
                    run.film.as_mut().unwrap()(run.w, run.e, run.frames);
                }
                (run.visited.len(), run.metres)
            };
            eprintln!("Axe made from {sites} sites {metres:.2}m in {:.2}s", film.frames as f32 / 30.);
        }
        "dam" => {
            let e = flume(&mut s)?;
            let members = s.world.housing.structure.nodes.len();
            for i in 0..opt.frames {
                if i % 15 == 0 {
                    let f = &s.world.water;
                    let depth = |z| f.cells[WaterSystem::id(v2(0.25, z)) as usize].depth;
                    eprintln!("{:.1}s {} members. Upstream {:.3}, downstream {:.3} m", i as f32 / 30., s.world.housing.structure.nodes.len(), depth(0.25), depth(-2.25));
                }
                for _ in 0..2 { s.world.step(e, 1. / 60.); }
                film.session(&mut s, e, i)?;
            }
            assert!(s.world.water.conserved() && s.world.housing.structure.nodes.len() < members);
        }
        "slots" => {
            let e = s.world.spawn;
            s.save();
            let file = s.file();
            assert!(file.exists());
            s.switch_to(1);
            assert!(s.world.terrain.is_none() && s.world.scene == 1);
            s.change_world(0, 3);
            assert!(s.world.terrain.is_some() && s.player.p == e.p);
            s.valley(opt.world_seed, None)?;
            assert!(s.file() != file);
            s.valley(0, Some(file.clone()))?;
            assert!(s.world.terrain.as_ref().unwrap().seed == opt.world_seed && s.file() == file);
            s.restore();
            let player = s.player;
            film.session(&mut s, player, 0)?;
            eprintln!("Loaded {} after a classic landscape and second valley", file.display());
        }
        "build" => {
            let mut e = s.world.spawn;
            let w = &mut *s.world;
            let k = w.survival.nearest(e.p, Item::Stick, Item::Count);
            let a = w.survival.nodes[k as usize].objects.pop().unwrap();
            Survival::restore_world(w);
            assert!(w.survival.inv.put(a.clone()));
            Actions::build_mode(w);
            w.housing.free_build = true;
            w.housing.fit = Fit::Embed;
            e.pitch = -0.78;
            for i in 0..opt.frames {
                let w = &mut *s.world;
                match i {
                    36 | 122 => assert!(Actions::build(w, e, false)),
                    37 | 123 => { Actions::build_mode(w); e.look_at(w.housing.structure.nodes[0].pose.origin); }
                    78 => {
                        Actions::build_mode(w);
                        w.housing.free_build = true;
                        assert!(Actions::build(w, e, true) && w.survival.inv.find_id(a.id).is_some_and(|b| Arc::ptr_eq(&a, &b)));
                    }
                    79..120 => { e.pitch = blend(e.pitch, -0.74, 0.22); e.yaw += 0.007; }
                    _ => {}
                }
                w.step(e, 1. / 30.);
                film.session(&mut s, e, i)?;
            }
        }
        _ => {
            let spawn = s.world.spawn;
            let mut e = spawn;
            let mut walker = Walker::default();
            for i in 0..opt.frames {
                e.yaw = spawn.yaw + 0.42 * (i as f32 / opt.frames as f32 * TAU).sin();
                walker.advance(&mut s.world, &mut e, v2(0., 1.), false, false, 1. / 30.);
                s.world.step(e, 1. / 30.);
                film.session(&mut s, e, i)?;
            }
            eprintln!("Displacement {:.2}m. Pages streamed {}", distance(e.p.xz(), spawn.p.xz()), s.renderer.valley_draw.detailed());
        }
    }
    Ok(())
}
fn main() -> std::process::ExitCode {
    match run() { Ok(()) => 0.into(), Err(e) => { eprintln!("Field test failed {e}"); 1.into() } }
}
