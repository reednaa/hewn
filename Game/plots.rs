//! A wide land is known everywhere and grown only around the people in it.
//! What stands where is settled for the whole map at once. A plot of twenty
//! metres gets its limbs, rocks, finds and grass when somebody comes near.
//! Everything is appended, so every index that is held elsewhere stays valid,
//! and a save only names the plots in the order in which they grew.
use crate::ecology::{Biome, Ecology, Stem};
use crate::error::{fail, FastMap, Res};
use crate::world::shaping::Extents;
use crate::undergrowth;
use crate::valley::{boulders, buried, rocks, Area};
use crate::work_ranges::work_each;
use crate::world::*;
use crate::yard::Pavement;

/// Side of a plot in metres.
pub const SIDE: i32 = 20;
/// Land is grown this far around a person.
pub const REACH: f32 = 60.;
/// Beyond this from everybody, plants that nobody touched give up their wood.
pub const REST: f32 = 100.;
/// Stones that one plot keeps in its soil.
const STONES: usize = 31;

/// A plot and what its neighbours will hold near its edge.
pub(crate) struct Near { pub low: V2, pub margin: f32, pub trunks: Vec<Support>, pub rocks: Vec<(V2, f32)>, pub paved: Vec<Pavement> }
impl Near {
    /// Whether laid stone keeps everything this far from a place.
    pub fn paved(&self, p: V2, margin: f32) -> bool { self.paved.iter().any(|f| f.covers(p, margin)) }
    pub fn holds(&self, p: V2) -> bool {
        let q = p - self.low;
        q.ge(-self.margin).all() && q.lt(SIDE as f32 + self.margin).all()
    }
}

#[derive(Clone, Default)]
pub struct Plots {
    stems: Vec<Stem>,
    bushes: Vec<Stem>,
    /// Trees and bushes of every plot, as positions in the lists above.
    held: Vec<(Vec<u32>, Vec<u32>)>,
    /// Plots in the order in which they grew.
    pub grown: Vec<i32>,
    done: Vec<bool>,
    /// The first tree of every grown plot, and whether its plants are asleep.
    /// The trees keep their places in the forest, so nothing has to follow.
    first: Vec<u32>,
    asleep: Vec<bool>,
    /// Where the trunks lay that came with the land.
    logs: FastMap<u64, V3>,
    /// Counts everything that grew, fell asleep or woke.
    pub revision: i32,
    across: i32,
    half: f32,
}
impl Plots {
    /// Whether the land is grown in plots at all.
    pub fn used(&self) -> bool { self.across > 0 }
    pub fn count(&self) -> usize { self.done.len() }
    pub fn done(&self, k: usize) -> bool { self.done[k] }
    pub fn awake(&self, k: usize) -> bool { self.done[k] && !self.asleep[k] }
    pub fn sleeping(&self) -> usize { self.asleep.iter().filter(|a| **a).count() }
    pub fn known(&self) -> (usize, usize) { (self.stems.len(), self.bushes.len()) }
    fn low(&self, k: i32) -> V2 { v2((k % self.across * SIDE) as f32, (k / self.across * SIDE) as f32) - self.half }
    fn at(&self, p: V2) -> usize {
        let q = (p + self.half) / SIDE as f32;
        let i = |v: f32| clamp(v.floor() as i32, 0, self.across - 1);
        (i(q.y) * self.across + i(q.x)) as usize
    }
    pub fn is_grown(&self, p: V2) -> bool { !self.used() || self.done[self.at(p)] }
    /// Where in the forest the plants stand whose limbs may reach a circle.
    pub fn standing(&self, p: V2, reach: f32, all: usize) -> Vec<std::ops::Range<usize>> {
        if !self.used() { return vec![0..all]; }
        let i = |v: f32| (((v + self.half) / SIDE as f32).floor() as i32).clamp(0, self.across - 1);
        let (x, z) = (i(p.x - reach)..=i(p.x + reach), i(p.y - reach)..=i(p.y + reach));
        z.flat_map(|z| x.clone().map(move |x| (z * self.across + x) as usize)).filter(|&k| self.awake(k)).map(|k| self.range(k)).collect()
    }
    /// Bare and sleeping plots that a circle touches, the nearest first.
    fn missing(&self, p: V2, reach: f32) -> Vec<i32> {
        let i = |v: f32| (((v + self.half) / SIDE as f32).floor() as i32).clamp(0, self.across - 1);
        let (x, z) = (i(p.x - reach)..=i(p.x + reach), i(p.y - reach)..=i(p.y + reach));
        let mut out: Vec<(f32, i32)> = z.flat_map(|z| x.clone().map(move |x| z * self.across + x)).filter(|&k| !self.awake(k as usize)).filter_map(|k| {
            let lo = self.low(k);
            let d = distance(p, vclamp(p, lo, lo + SIDE as f32));
            (d < reach).then_some((d, k))
        }).collect();
        out.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        out.into_iter().map(|x| x.1).collect()
    }

    /// No trunk will come up through laid stone. What grew before stays.
    pub(crate) fn keep_off(&mut self, ground: &Pavement) {
        let Plots { stems, bushes, held, done, .. } = self;
        for (held, _) in held.iter_mut().zip(done).filter(|(_, done)| !**done) {
            held.0.retain(|&i| !ground.covers(stems[i as usize].p, 0.04 * stems[i as usize].height));
            held.1.retain(|&i| !ground.covers(bushes[i as usize].p, 0.05 + 0.045 * bushes[i as usize].height));
        }
    }

    /// Settle what stands where, fill the rivers and grow the first land.
    pub fn open(w: &mut World, g: &WorldGenerator) -> Res {
        let e = Ecology::new(g);
        let extent = g.extent();
        let across = (extent.metres + SIDE - 1) / SIDE;
        let count = (across * across) as usize;
        let mut plots = Plots { across, half: extent.half(), done: vec![false; count], asleep: vec![false; count], first: vec![0; count], held: vec![Default::default(); count], ..Default::default() };
        plots.stems = e.trees();
        plots.bushes = e.bushes(&plots.stems);
        for (i, t) in plots.stems.iter().enumerate() { let k = plots.at(t.p); plots.held[k].0.push(i as u32); }
        for (i, t) in plots.bushes.iter().enumerate() { let k = plots.at(t.p); plots.held[k].1.push(i as u32); }
        w.plots = plots;
        w.rock_index.reach = extent.half();
        w.forest.index.reach = extent.half();
        w.stone_contact.wide = true;
        w.forest.loose = true;
        w.forest.rebuild(true);
        w.index_rocks();
        Survival::restore_world(w);
        w.water.create(g);
        for p in Self::starts(g) {
            let first = w.plots.missing(p, REACH);
            Self::grow(w, &first)?;
            if let Ok(eye) = SpawnResolver::near(w, p, 24) { w.spawn = eye; return Ok(()); }
        }
        fail!("The land has no place to start")
    }
    /// Good places to wake up, the best first: dry open ground close to
    /// water, with several kinds of land within a short walk.
    fn starts(g: &WorldGenerator) -> Vec<V2> {
        let half = g.extent().metres / 2 - 80;
        let mut out = Vec::new();
        for z in (-half..=half).step_by(20) { for x in (-half..=half).step_by(20) {
            let p = v2(x as f32, z as f32);
            let dry = g.height(p) - g.level(p);
            if !(0.6..6.).contains(&dry) { continue; }
            let open = match g.sampled(p) { Some(Biome::Meadow | Biome::Birchwood) => 1., Some(Biome::Oakwood | Biome::Heath | Biome::Pinewood) => 0.5, _ => continue };
            let mut kinds = [false; Biome::COUNT];
            let mut wet = 0.;
            for (ring, r) in [30f32, 70., 130.].into_iter().enumerate() { for k in 0..12 {
                let q = p + radial(k as f32 * TAU / 12.).xz() * r;
                if let Some(b) = g.sampled(q) { kinds[b as usize] = true; }
                // Fresh water, not the sea.
                if ring < 2 && g.level(q) > 0.3 && g.height(q) < g.level(q) { wet = 1.; }
            } }
            out.push((open + 1.5 * wet + 0.5 * kinds.iter().filter(|&&k| k).count() as f32 - 0.001 * length(p), p));
        } }
        out.sort_by(|a, b| b.0.total_cmp(&a.0));
        out.truncate(12);
        out.into_iter().map(|x| x.1).collect()
    }

    /// Grow the nearest bare plot around the people, one in a few ticks, and
    /// at once whatever something in motion is about to meet.
    pub fn advance(w: &mut World, eye: Eye, dt: f32) {
        // Drawing the same moment again grows nothing.
        if !w.plots.used() || dt <= 0. { return; }
        let moving = Self::moving(w, dt);
        let mut urgent: Vec<i32> = moving.iter().flat_map(|&(p, reach)| w.plots.missing(p, reach)).collect();
        if !urgent.is_empty() {
            urgent.sort_unstable();
            urgent.dedup();
            if let Err(e) = Self::grow(w, &urgent) { eprintln!("A plot stayed bare: {}", e.0); }
        }
        if w.age % 12 != 0 { return; }
        let people: Vec<V2> = std::iter::once(eye.p.xz()).chain(w.party.players.iter().filter(|p| p.present()).map(|p| p.eye.p.xz())).collect();
        // Several people far apart share the work of a frame.
        let next = people.iter().filter_map(|&p| w.plots.missing(p, REACH).first().map(|&k| (w.plots.gap(k, p), k))).min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, k)) = next { if let Err(e) = Self::grow(w, &[k]) { eprintln!("A plot stayed bare: {}", e.0); } return; }
        // Sleep a few plots at a time, so that one rebuild serves them all.
        let plots = &w.plots;
        let mut far: Vec<i32> = plots.grown.iter().copied().filter(|&k| plots.awake(k as usize)
            && people.iter().all(|&p| plots.gap(k, p) > REST) && moving.iter().all(|&(p, reach)| plots.gap(k, p) > reach + 6.)
            && plots.range(k as usize).all(|i| Self::untouched(&w.forest.trees[i]))).collect();
        if far.len() < 6 { return; }
        let leaning = Self::leaning(w);
        far.retain(|&k| leaning.iter().all(|&(p, reach)| w.plots.gap(k, p) > reach));
        if far.len() >= 6 { Self::rest(w, &far[..far.len().min(12)]); }
    }
    /// Metres from a place to a plot.
    fn gap(&self, k: i32, p: V2) -> f32 {
        let lo = self.low(k);
        distance(p, vclamp(p, lo, lo + SIDE as f32))
    }
    /// Whatever falls, floats or flies meets the same trees as a person. A
    /// fast thing needs them before it gets there.
    fn moving(w: &World, dt: f32) -> Vec<(V2, f32)> {
        let ahead = |v: V3| 2. * dt * length(v);
        let mut out: Vec<(V2, f32)> = w.forest.wood.iter().filter(|b| b.moving()).map(|b| (b.motion.center(&b.pose).xz(), 14.)).collect();
        out.extend(w.actions.bow.shafts.iter().filter(|s| s.impact == Impact::Flight).map(|s| (s.point.xz(), 6. + ahead(s.velocity))));
        out.extend(w.actions.airborne.moving.iter().map(|b| (b.pose.origin.xz(), 6. + ahead(b.velocity))));
        out.extend(w.ordnance.munitions.iter().map(|m| (m.pose.origin.xz(), 6. + ahead(m.v))));
        out.extend(w.ordnance.swarm.all.iter().filter(|f| f.flying()).map(|f| (f.pose.origin.xz(), 6. + ahead(f.v))));
        out
    }
    /// Things at rest that a tree may be holding: arrows in its wood, and
    /// timber that did not lie there from the start.
    fn leaning(w: &World) -> Vec<(V2, f32)> {
        let mut out: Vec<(V2, f32)> = w.actions.bow.shafts.iter().filter(|s| !matches!(s.impact, Impact::Flight | Impact::Arm | Impact::Person))
            .map(|s| (s.point.xz(), 3.)).collect();
        for b in w.forest.wood.iter().filter(|b| !b.moving()) {
            if w.plots.logs.get(&b.id).is_some_and(|&p| distance(p, b.pose.origin) < 0.5) { continue; }
            let mut e = Extents::default();
            for l in &b.shape.limbs { e.add(b.pose.point(l.a)); e.add(b.pose.point(l.b)); }
            // A crown reaches out from its trunk.
            if e.lo.x <= e.hi.x { out.push((e.mid().xz(), 0.5 * length(e.size().xz()) + 4.)); }
        }
        out
    }
    fn range(&self, k: usize) -> std::ops::Range<usize> {
        let first = self.first[k] as usize;
        first..first + self.held[k].0.len() + self.held[k].1.len()
    }
    /// The same test by which a save leaves a tree out.
    fn untouched(t: &Tree) -> bool { !t.cut.changed && t.stir == 0. }
    /// The plant that stands in place `i` of the forest.
    fn plant(&self, k: usize, i: usize) -> (&Stem, bool) {
        let (stems, bushes) = &self.held[k];
        let j = i - self.first[k] as usize;
        stems.get(j).map_or_else(|| (&self.bushes[bushes[j - stems.len()] as usize], true), |&s| (&self.stems[s as usize], false))
    }
    fn thin(t: &mut Tree) {
        t.shape = Mesh { tree_id: t.shape.tree_id, decay: t.shape.decay, ..Default::default() };
        t.leaves = Default::default();
    }
    fn rest(w: &mut World, list: &[i32]) {
        for &k in list {
            for i in w.plots.range(k as usize) { Self::thin(&mut w.forest.trees[i]); }
            w.plots.asleep[k as usize] = true;
        }
        w.plots.revision += 1;
        Self::rebuild(w, list);
    }
    fn rebuild(w: &mut World, list: &[i32]) {
        let changed: Vec<_> = list.iter().filter(|&&k| w.plots.done[k as usize]).map(|&k| w.plots.range(k as usize)).collect();
        w.forest.rebuild_trees(&changed);
    }
    /// Give sleeping plants their wood back. The caller rebuilds the forest.
    fn wake(w: &mut World, g: &WorldGenerator, list: &[i32]) {
        for &k in list {
            let (plots, range) = (&w.plots, w.plots.range(k as usize));
            work_each(&mut w.forest.trees[range.clone()], |i, t| if t.shape.v.is_empty() {
                let (stem, bush) = plots.plant(k as usize, range.start + i);
                undergrowth::wood(g, stem, bush, t);
            });
            w.plots.asleep[k as usize] = false;
        }
    }
    /// Put the same plots to sleep as in a saved world.
    pub(crate) fn nap(w: &mut World, grown: &[i32], naps: &[bool]) {
        let Some(terrain) = w.base.terrain.clone() else { return };
        let change = |nap: bool| -> Vec<i32> {
            grown.iter().zip(naps).filter(|&(&k, &n)| n == nap && w.plots.asleep[k as usize] != nap).map(|x| *x.0).collect()
        };
        let (rest, wake) = (change(true), change(false));
        Self::wake(w, &terrain, &wake);
        Self::rest(w, &rest);
    }
    /// Append everything that belongs to some plots.
    pub fn grow(w: &mut World, list: &[i32]) -> Res {
        let Some(terrain) = w.base.terrain.clone() else { fail!("The land has no terrain") };
        let g = &*terrain;
        let known = |k: &i32| (0..w.plots.done.len() as i32).contains(k);
        let (old, list): (Vec<i32>, Vec<i32>) = list.iter().copied().filter(known).partition(|&k| w.plots.done[k as usize]);
        let old: Vec<i32> = old.into_iter().filter(|&k| w.plots.asleep[k as usize]).collect();
        w.plots.revision += 1;
        if !old.is_empty() {
            Self::wake(w, g, &old);
            Self::rebuild(w, &old);
        }
        if list.is_empty() { return Ok(()); }
        Self::fresh(w, g, &list, false)
    }
    /// Append plots that never grew before. `asleep` leaves out their wood.
    fn fresh(w: &mut World, g: &WorldGenerator, list: &[i32], asleep: bool) -> Res {
        let e = Ecology::new(g);
        let kept = w.stone_damage.open_end(&mut w.props);
        let mut grown = Ok(());
        for &k in list {
            w.plots.done[k as usize] = true;
            w.plots.first[k as usize] = w.forest.trees.len() as u32;
            w.plots.grown.push(k);
            // Flowers are numbered plot by plot, so that they get the same
            // numbers whether the plots grew one by one or all at once.
            let (begin, logs) = (w.props.v.len(), w.forest.wood.len());
            grown = Self::one(w, g, &e, k);
            Blossoms::grow_from(w, begin);
            let World { plots, forest, .. } = &mut *w;
            plots.logs.extend(forest.wood[logs..].iter().map(|b| (b.id, b.pose.origin)));
            if grown.is_err() { break; }
            if asleep {
                for i in w.plots.range(k as usize) { Self::thin(&mut w.forest.trees[i]); }
                w.plots.asleep[k as usize] = true;
            }
        }
        w.stone_damage.close_end(&mut w.props);
        w.meadow.revision += 1;
        Self::rebuild(w, list);
        let (mut lo, mut hi) = (V2::splat(f32::INFINITY), V2::splat(f32::NEG_INFINITY));
        for &k in list { lo = vmin(lo, w.plots.low(k)); hi = vmax(hi, w.plots.low(k) + SIDE as f32); }
        // A rock may lean over the edge of its plot.
        w.index_rocks_from(kept, lo - 5., hi + 5.);
        w.update_cover();
        WaterSystem::barriers(w);
        grown
    }
    /// Every tree and bush of a plot. The flag tells a bush.
    pub(crate) fn each(&self, k: usize, mut visit: impl FnMut(&Stem, bool)) {
        for &i in &self.held[k].0 { visit(&self.stems[i as usize], false); }
        for &i in &self.held[k].1 { visit(&self.bushes[i as usize], true); }
    }
    /// A plot with what stands in and around it.
    fn area<'a>(&self, g: &'a WorldGenerator, k: i32, margin: f32) -> Area<'a> {
        let mut trunks = Vec::new();
        for z in -1..=1 { for x in -1..=1 {
            let (i, j) = (k % self.across + x, k / self.across + z);
            if i < 0 || j < 0 || i >= self.across || j >= self.across { continue; }
            self.each((j * self.across + i) as usize, |t, bush| {
                trunks.push(Support { p: t.p, radius: if bush { 0.05 + 0.045 * t.height } else { 0.04 * t.height }, tree: 0 });
            });
        } }
        Area { g, plot: Some(Near { low: self.low(k), margin, trunks, rocks: Vec::new(), paved: Vec::new() }) }
    }
    /// Places and sizes of the boulders in a plot.
    pub(crate) fn boulders(&self, g: &WorldGenerator, e: &Ecology, k: i32) -> Vec<(V2, f32)> { boulders(&self.area(g, k, 0.), e) }
    fn one(w: &mut World, g: &WorldGenerator, e: &Ecology, k: i32) -> Res {
        let (mut stems, mut bushes) = (Vec::new(), Vec::new());
        w.plots.each(k as usize, |t, bush| if bush { bushes.push(*t) } else { stems.push(*t) });
        let mut area = w.plots.area(g, k, 4.);
        area.plot.as_mut().unwrap().paved = w.paved.clone();
        let covered = boulders(&area, e);
        let near = area.plot.as_mut().unwrap();
        near.margin = 0.;
        near.rocks = covered;
        undergrowth::plants(w, g, &stems, &bushes);
        rocks(w, &area, Some(e))?;
        let first = w.survival.nodes.len();
        undergrowth::finds(w, &area, e);
        let mut stones = buried(w, &area);
        if stones.len() > STONES {
            let mut ranks: Vec<u64> = stones.iter().map(|n| n.objects[0].id).collect();
            let last = *ranks.select_nth_unstable(STONES - 1).1;
            stones.retain(|n| n.objects[0].id <= last);
        }
        w.survival.nodes.append(&mut stones);
        w.survival.adopt(first);
        undergrowth::trunks(w, &area, &stems);
        undergrowth::carpet(w, &area, e);
        // A flower needs an anchor to be more than a picture.
        if w.anchor_cells.len() + 400 > World::ANCHORS { return Ok(()); }
        undergrowth::flowers(w, &area, e)
    }
    /// Grow the same plots in the same order as a saved world did.
    pub fn replay(w: &mut World, saved: &[i32]) -> Res {
        let have = w.plots.grown.len();
        if saved.len() < have || saved[..have] != w.plots.grown[..] { fail!("The save names other land than this seed grows"); }
        let rest = &saved[have..];
        let mut seen = w.plots.done.clone();
        for &k in rest {
            if usize::try_from(k).ok().and_then(|k| seen.get_mut(k)).is_none_or(|s| std::mem::replace(s, true)) { fail!("The save names a plot that is not there"); }
        }
        if rest.is_empty() { return Ok(()); }
        let Some(terrain) = w.base.terrain.clone() else { fail!("The land has no terrain") };
        Self::fresh(w, &terrain, rest, true)
    }
}
