//! A line-up of the woody plants for looking at bark, leaves and habit.
//! Usage: landscape_plants OUT_PREFIX
use hewn::error::Res;
use hewn::field_run::*;
use hewn::forest::Tree;
use hewn::growth::plant;
use hewn::metal::{MTLCommandBuffer, finish};
use hewn::renderer::*;
use hewn::woodland;
use hewn::world_generator::WorldSpec;
use objc2::rc::autoreleasepool;
use treeparts::Species;

fn main() -> Res {
    let out = std::env::args().nth(1).expect("an output prefix");
    let mut w = Box::new(World::new());
    w.generate(7);
    w.build(None)?;
    // A level, dry place for the whole row.
    let g = w.terrain.clone().unwrap();
    let mut site = (f32::INFINITY, V3::ZERO);
    for i in -8..=8 { for j in -8..=8 {
        let c = v2(i as f32 * 10., j as f32 * 10.);
        let level: Vec<f32> = (-3..=3).flat_map(|a| (-1..=2).map(move |b| c + v2(a as f32 * 5., b as f32 * 6.))).map(|p| g.height(p)).collect();
        let (lo, hi) = level.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), &h| (a.min(h), b.max(h)));
        if lo > g.level(c) + 1. && hi - lo < site.0 { site = (hi - lo, up(c, g.height(c) + 1.6)); }
    } }
    let mut start = Eye::at(site.1);
    start.look_at(site.1 + Z);
    let (ahead, right) = (Z, start.right());
    w.forest.trees.clear();
    let mut add = |right_m: f32, ahead_m: f32, h: f32, radius: f32, grow: &dyn Fn(&mut Mesh, &mut RNG, V3)| {
        let q = start.p + right * right_m + ahead * ahead_m;
        let base = v3(q.x, w.ground(q.x, q.z), q.z);
        let id = specimen_id(0x9a17, w.forest.trees.len() as u32);
        let mut t = Tree { base, height: h, radius, ..Default::default() };
        treeparts::record(&mut t.shape, id);
        grow(&mut t.shape, &mut RNG::new(id as u32), base);
        w.forest.trees.push(t);
        base
    };
    let green = 0x5f8a3c;
    let trees = [(Species::Pine, 0x3d6248), (Species::Maple, green), (Species::Birch, 0x7da24a), (Species::Oak, 0x54783a), (Species::Willow, 0x8fa564)];
    let mut feet = vec![];
    for (i, (species, tint)) in trees.into_iter().enumerate() {
        let x = i as f32 * 7. - 14.;
        feet.push(add(x, 17., 8., 0.25, &|m, r, p| match species {
            Species::Pine | Species::Maple => plant(m, WorldSpec::REVISION, species, r, p, 8., tint, 2),
            _ => woodland::tree(m, species, r, p, 8., tint, 2),
        }));
        add(x + 3.2, 14., 2.4, 0.03, &|m, r, p| match species {
            Species::Pine | Species::Maple => plant(m, WorldSpec::REVISION, species, r, p, 2.4, tint, 1),
            _ => woodland::tree(m, species, r, p, 2.4, tint, 1),
        });
    }
    for (i, (species, tint)) in [(Species::Hazel, 0x6b8f3e), (Species::Willow, 0x8fa564), (Species::Juniper, 0x4d6b55)].into_iter().enumerate() {
        feet.push(add(i as f32 * 2.6 - 2.6, 5.2, 1.9, 0.02, &|m, r, p| woodland::bush(m, species, r, p, 1.9, tint)));
    }
    w.forest.rebuild(true);
    let mut r = Renderer::new()?;
    let (width, height) = (1600, 900);
    r.configure(width, height, AA_MSAA, DisplaySettings::default())?;
    r.look = 3;
    r.upload(&w)?;
    let dst = r.texture(width, height, Renderer::PIXEL, true)?;
    let mut still = |name: &str, from: V3, to: V3| -> Res {
        let mut eye = Eye::at(from);
        eye.look_at(to);
        autoreleasepool(|_| {
            let cmd = r.render(&w, eye, 0., &dst, None)?;
            cmd.commit();
            finish(&cmd)?;
            r.png(&dst, &format!("{out}-{name}.png"))
        })
    };
    still("trees", start.p + Y * 1.2, feet[2] + Y * 3.6)?;
    still("bushes", feet[6] - ahead * 3.4 + Y * 1.5, feet[6] + Y * 0.8)?;
    for (i, name) in [(2, "birch"), (3, "oak"), (4, "willow")] {
        still(name, feet[i] - ahead * 1.5 + Y * 1.6, feet[i] + Y * 1.5)?;
    }
    Ok(())
}
