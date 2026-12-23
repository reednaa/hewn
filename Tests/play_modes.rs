use hewn::archive::{self, Bytes};
use hewn::error::Error;
use hewn::practice::*;
use std::collections::BTreeSet;

struct Game { slots: PlaySlots, w: Box<World>, eye: Eye, time: f32 }
impl Game {
    fn load(scene: i32, data: &Bytes, start: usize) -> (Box<World>, Eye, f32) {
        let mut next = Box::new(World::new());
        next.scene = scene;
        assert!(next.style == BedStyle::Voronoi);
        next.build(None).unwrap();
        let mut time = 0.;
        let mut eye = if start != 0 { practice_start(&mut next, start).unwrap() } else { next.camera(0.) };
        if !data.is_empty() { archive::resume(&mut next, &mut eye, &mut time, data).unwrap(); }
        (next, eye, time)
    }
    fn shift(&mut self, mode: usize, scene: i32) {
        let (eye, time) = (self.eye, self.time);
        let (out_eye, out_time) = (&mut self.eye, &mut self.time);
        self.slots.select(mode, scene, &mut self.w, eye, time, |w, scene, data, start| {
            (*w, *out_eye, *out_time) = Self::load(scene, data, start);
            Ok(())
        }).unwrap();
        assert!(self.slots.mode == mode && self.w.scene == scene);
    }
    fn select(&mut self, mode: usize) { self.shift(mode, self.slots.groups[mode].last_scene); }
    fn snapshot(&mut self) -> Bytes { archive::capture(&mut self.w, self.eye, self.time).unwrap() }
}

/// Exercise the same switching and practice setup as the macOS menus.
/// No display, external saves or prepared initial world are required.
fn main() {
    let (w, eye, time) = Game::load(0, &Bytes::new(), 0);
    let mut g = Game { slots: PlaySlots::default(), w, eye, time };
    assert!(g.w.survival.inv.grams() == 0);
    // A survival scene, then an independent second landscape.
    FieldRun::new(&mut g.w).first_tools().unwrap();
    let cove = g.snapshot();
    g.shift(0, 1);
    g.time = 13.25;
    let river = g.snapshot();
    let mut names = BTreeSet::from([g.slots.prefix()]);
    let mut after = vec![Bytes::new()];
    for (mode, play) in PLAY_MODES.iter().enumerate().skip(1) {
        g.select(mode);
        assert!(names.insert(g.slots.prefix()));
        exercise(&mut g, mode, play);
        after.push(g.snapshot());
    }
    g.select(0);
    assert!(g.w.scene == 1 && g.snapshot() == river);
    g.shift(0, 0);
    assert!(g.snapshot() == cove);
    for (mode, saved) in after.iter().enumerate().skip(1) {
        g.select(mode);
        assert!(g.snapshot() == *saved);
    }
    let failed = g.slots.select(0, 0, &mut g.w, g.eye, g.time, |_, _, _, _| Err(Error::new("Test failure")));
    assert!(failed.is_err() && g.slots.mode == after.len() - 1 && g.snapshot() == *after.last().unwrap());
    g.select(0);
    assert!(g.snapshot() == cove);
    println!("  Survival and practice restored independently, including a failed switch.");
}
fn exercise(g: &mut Game, mode: usize, play: &PlayMode) {
    let (w, eye) = (&mut *g.w, &mut g.eye);
    if play.human() || play.arm() {
        assert!(w.actions.held == Item::Bow && if play.human() { w.body.active && w.body.practice } else { w.arm.active });
        assert!(Archery::incoming(w));
        for _ in 0..30 { w.step(*eye, 1. / 120.); }
        assert!(if play.human() { !w.body.wounds.is_empty() && w.body.lungs() < 1. } else { !w.arm.cuts.is_empty() && w.arm.limit() < 1. });
        return;
    }
    if play.shot == Some("breach") {
        const R: u16 = 15;
        const ATTACHED: f64 = 9.;
        assert!(w.room.is_some() && w.body.active && w.body.practice && !w.ordnance.plates.is_empty());
        hewn::breach::key(w, R);
        for _ in 0..360 { w.step(*eye, 1. / 120.); }
        assert!(w.ordnance.last_burst > 0. && w.ordnance.plates[0].shell.area() < ATTACHED);
        assert!(!w.body.wounds.is_empty() && w.room.unwrap().air() < 0.999);
        println!("  Hull breach, {} pieces of steel, {} wounds", w.ordnance.swarm.all.len(), w.body.wounds.len());
        // The same key sets the scene up again.
        hewn::breach::key(w, R);
        assert!(w.body.wounds.is_empty() && w.ordnance.swarm.all.is_empty());
        return;
    }
    if play.shot==Some("split-rock") {
        assert!(Actions::use_(w,*eye));
        Actions::release_use(w,*eye);
        for _ in 0..90 {w.step(*eye,1./60.);}
        assert!(w.forest.debris.chips.iter().any(|c|c.mineral && c.atoms.len()>512),"{}",w.actions.message);
        return
    }
    if play.workshop() {
        let inv = &w.survival.inv;
        assert!(w.actions.held == Item::Count && !inv.has(Item::Axe, 1) && !inv.has(Item::Cord, 1));
        assert!(inv.has(Item::Stick, 1) && inv.has(Item::Stone, 2) && inv.has(Item::Fibre, 2));
        assert!(g.slots.prefix() == "practice-workshop");
        println!("  Inventory and Crafting, {} gathered objects, no tools", inv.stock().len());
        return;
    }
    if play.powered_trial {
        assert!(w.survival.inv.grams() == 0 && w.meadow.mower.equipped);
        let all = w.meadow.total();
        assert!(Actions::use_(w, *eye));
        let mut walk = Walker::default();
        for _ in 0..75 {
            walk.advance(w, eye, v2(0., 1.), false, false, 1. / 60.);
            w.step(*eye, 1. / 60.);
        }
        assert!(w.meadow.cuts > 100 && w.meadow.total() == all && w.meadow.conserved());
        assert!(Actions::use_(w, *eye) && !w.meadow.mower.powered);
        println!("  Mower sandbox, {} cuts.", w.meadow.cuts);
        return;
    }
    assert!(w.actions.held == if mode == 3 { Item::Pick } else { Item::Axe });
    let shot = play.shot.unwrap();
    let grass = shot == "grasscut";
    let mut walker = Walker::default();
    for _ in 0..60 {
        walker.advance(w, eye, V2::ZERO, false, mode == 2 || grass, 1. / 60.);
        w.step(*eye, 1. / 60.);
    }
    let before = w.forest.debris.chips.len();
    let (mass, cuts) = (w.meadow.total(), w.meadow.cuts);
    let mut f = FieldRun::new(w);
    f.eye = *eye;
    if grass || shot == "bough" {
        f.chop().unwrap();
        let m = &w.meadow;
        if grass {
            assert!(m.cuts > cuts && m.total() == mass && m.conserved());
            println!("  Crouching stroke cut {} stems", m.cuts - cuts);
        } else {
            let leaves = w.forest.debris.chips[before..].iter().filter(|c| c.foliage).count();
            assert!(leaves > 0);
            println!("  Raised stroke detached {leaves} leaves");
        }
        return;
    }
    let hit = f.forecast(*eye);
    assert!(hit.valid());
    assert!(hit.surface == match mode { 2 => Impact::Rock, 4 => Impact::House, _ => Impact::Tree });
    f.chop().unwrap();
    let released = w.forest.debris.chips.len() - before;
    assert!(released > 0);
    if mode == 2 { assert!(w.actions.edge.loss > 0); }
    // Ordinary work with a tool doesn't injure whoever does it.
    println!("  {} wounds, {:.3} blood", w.body.wounds.len(), w.body.blood);
    assert!(w.body.blood > 0.99);
    println!("  {}, {:.3} J, {released} released fragments", play.title, hit.energy);
}
