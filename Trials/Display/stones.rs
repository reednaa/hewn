//! Photographs of stone: a large outcrop of each rock, one cobble carried to
//! two places, a broken face, an opened outcrop, and ore before and after it
//! comes loose. `stones <folder>`
use hewn::boulders::Rock;
use hewn::error::{Error, Res};
use hewn::interface::Interface;
use hewn::renderer::*;
use hewn::slicing::Look;
use hewn::stone_damage::{mineral, StoneDriver, StoneStrike};
use hewn::world::{forage, shaping};
use hewn::metal::{finish, MTLCommandBuffer};

const SIZE: (i32, i32) = (1200, 800);
struct Outcrop { first: usize, end: usize, lo: V3, hi: V3 }

/// Rocks stay together in the mesh and share an anchor.
fn outcrops(w: &World, kind: Rock) -> Vec<Outcrop> {
    let mut all: Vec<Outcrop> = vec![];
    let mut last = (0, 0);
    for (i, v) in w.props.v.iter().enumerate() {
        let key = (v.attrs >> 16, v.albedo);
        if v.attrs & 255 != STONE || v.attrs >> 16 == 0 || v.albedo & (7 << 24) != kind.tag() { last = (0, 0); continue; }
        if key != last { all.push(Outcrop { first: i, end: i, lo: v.pos(), hi: v.pos() }); last = key; }
        let o = all.last_mut().unwrap();
        (o.end, o.lo, o.hi) = (i + 1, vmin(o.lo, v.pos()), vmax(o.hi, v.pos()));
    }
    all
}
fn toward(from: V3, to: V3) -> Eye {
    let d = unit(to - from);
    Eye { p: from, yaw: d.x.atan2(-d.z), pitch: d.y.asin(), ..Eye::default() }
}
struct Studio { r: Renderer, folder: String, target: objc2::rc::Retained<hewn::metal::TextureRef> }
impl Studio {
    fn shoot(&mut self, w: &World, eye: Eye, name: &str) -> Res {
        self.r.upload(w)?;
        // The first frame fills caches that the second one reads.
        for _ in 0..2 {
            let c = self.r.render(w, eye, 1., &self.target, None::<&Interface>)?;
            c.commit();
            finish(&c)?;
        }
        self.r.png(&self.target, &format!("{}/{name}.png", self.folder))
    }
}
fn main() -> Res {
    let folder = std::env::args().nth(1).ok_or_else(|| Error::new("usage: stones <folder>"))?;
    std::fs::create_dir_all(&folder).map_err(|e| Error::new(e.to_string()))?;
    let mut w = Box::<World>::default();
    w.generate(7);
    w.build(None)?;
    let mut r = Renderer::new()?;
    r.configure(SIZE.0, SIZE.1, AA_MSAA, DisplaySettings::default())?;
    let target = r.texture(SIZE.0, SIZE.1, Renderer::PIXEL, true)?;
    let mut s = Studio { r, folder, target };

    let view = |w: &World, o: &Outcrop, far: f32| {
        let (mid, size) = ((o.lo + o.hi) * 0.5, length(o.hi - o.lo));
        // Look from the side with the most open sky.
        let (_, from) = (0..16).map(|k| {
            let p = mid + radial(k as f32 * TAU / 16.) * (size * far);
            let g = w.ground(p.x, p.z);
            let p = v3(p.x, max(g + 0.6, mid.y + 0.2 * size), p.z);
            let clear = hewn::actions::Actions::clear(w, p, mid + unit(p - mid) * (0.55 * size));
            ((clear as i32 as f32) * 10. - (g - mid.y).abs(), p)
        }).max_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
        toward(from, mid)
    };
    for kind in [Rock::Granite, Rock::Sandstone, Rock::Chalk, Rock::Slate] {
        let mut all = outcrops(&w, kind);
        all.sort_by(|a, b| length(b.hi - b.lo).total_cmp(&length(a.hi - a.lo)));
        println!("{kind:?}: {} outcrops", all.len());
        let Some(o) = all.iter().find(|o| { let e = view(&w, o, 0.95); hewn::actions::Actions::clear(&w, e.p, (o.lo + o.hi) * 0.5 + unit(e.p - (o.lo + o.hi) * 0.5) * (0.55 * length(o.hi - o.lo))) }) else { continue };
        let eye = view(&w, o, 0.95);
        s.shoot(&w, eye, &format!("rock-{kind:?}").to_lowercase())?;
    }

    // One cobble held up before two places.
    let stone = (0..200).map(|i| forage::loose_stone(9000 + i, 0, true)).find(|a| a.length > 0.18).ok_or_else(|| Error::new("No large cobble"))?;
    let spawn = w.camera(0.);
    for (k, step) in [V3::ZERO, v3(0.21, 0.13, 0.34)].into_iter().enumerate() {
        let eye = Eye { p: spawn.p + step, ..spawn };
        w.moving.v.clear();
        shaping::rigid(&mut w.moving, &stone.shape, &shaping::Frame { origin: eye.p + eye.forward() * 0.45, ..Default::default() });
        s.shoot(&w, eye, &format!("held-{k}"))?;
    }
    w.moving.v.clear();

    // Ore in an outcrop, then after some blows, with the pieces that fell.
    let ore = (0..w.props.v.len() / 3).map(|k| 3 * k).filter(|&k| {
        let t = &w.props.v[k..k + 3];
        let mid = (t[0].pos() + t[1].pos() + t[2].pos()) / 3.;
        t[0].attrs & 255 == STONE && t[0].attrs >> 16 != 0 && t[0].albedo >> 24 != 0 && mineral::grade(mid) > 0.7 && mid.y > w.ground(mid.x, mid.z) + 0.35
            && t[0].normal_vector().y.abs() < 0.5 && { let n = t[0].normal_vector(); hewn::actions::Actions::clear(&w, mid + n * 1.2, mid + n * 0.05) }
    }).min_by(|&a, &b| distance(w.props.v[a].pos(), spawn.p).total_cmp(&distance(w.props.v[b].pos(), spawn.p))).ok_or_else(|| Error::new("No ore in sight"))?;
    let t = &w.props.v[ore..ore + 3];
    let (at, n, anchor) = ((t[0].pos() + t[1].pos() + t[2].pos()) / 3., t[0].normal_vector(), t[0].attrs >> 16);
    let eye = toward(at + n * 1.1 + Y * 0.25, at);
    s.shoot(&w, eye, "ore-0")?;
    for i in 0..14 {
        let hit = StoneStrike { face: -1, point: at + radial(i as f32 * 2.4) * 0.03, motion: -n * 5., energy: 90., area: 0.00001, driver: StoneDriver::Pick };
        w.strike_stone(&hit);
        for _ in 0..12 { w.step(eye, 1. / 120.); }
    }
    s.shoot(&w, eye, "ore-1")?;
    // The first piece that kept some of the old skin, turned to show it.
    let chip = w.forest.debris.chips.iter().filter(|c| c.mineral).max_by_key(|c| c.milligrams).map(|c| c.shape.clone());
    if let Some(shape) = chip {
        println!("largest chip: {} triangles", shape.v.len() / 3);
        let mid = shaping::bounds(&shape).mid();
        let e = Eye { p: spawn.p, ..spawn };
        let f = shaping::Frame { x: -cross(n, Y), y: Y, z: -n, ..Default::default() };
        shaping::rigid(&mut w.moving, &shape, &shaping::Frame { origin: e.p + e.forward() * 0.25 - f.direction(mid), ..f });
        s.shoot(&w, e, "ore-2")?;
        w.moving.v.clear();
    }
    // Open the same outcrop.
    if let Some(o) = [Rock::Granite, Rock::Sandstone, Rock::Chalk, Rock::Slate].iter().flat_map(|&k| outcrops(&w, k)).find(|o| w.props.v[o.first].attrs >> 16 == anchor) {
        let eye = toward(at + n * 2.4 + Y * 0.4, at);
        w.look = Some(Look::at((o.lo + o.hi) * 0.5, 3., n, 0.));
        w.step(eye, 1. / 120.);
        s.shoot(&w, eye, "opened")?;
    }
    Ok(())
}
