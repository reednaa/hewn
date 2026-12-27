pub use crate::kerf::*;
pub use crate::material_work::*;
pub use crate::wood_debris::*;
use crate::error::FastSet;
use mineral::{Fracture, Grid, Surface};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
#[repr(u8)]
pub enum StoneDriver { #[default] Pick, Axe, Timber,
    /// A bullet or a flying splinter. Nearly all of its energy goes into its
    /// own ruin and into dust, and what it breaks out is a shallow dish.
    Shot }
impl StoneDriver {
    /// The share of a blow that can drive a long crack. The shock of a bullet
    /// has mostly passed before one can follow it.
    pub fn crack(self) -> f32 { if self == StoneDriver::Shot { 0.05 } else { 1. } }
}

#[derive(Clone, Copy, Debug)]
pub struct StoneStrike {
    /// First vertex of the actual struck triangle, or -1 to search.
    pub face: i32,
    /// World coordinates, with the motion into the surface.
    pub point: V3, pub motion: V3,
    /// Joules and contact patch in square metres.
    pub energy: f32, pub area: f32,
    pub driver: StoneDriver,
}
impl Default for StoneStrike {
    fn default() -> Self { StoneStrike { face: -1, point: V3::ZERO, motion: V3::ZERO, energy: 0., area: 0., driver: StoneDriver::Pick } }
}
impl StoneStrike {
    pub(crate) fn contact(&self, p: V3, point: V3, normal: V3) -> Option<(mineral::Aim, f32, f32, f32)> {
        // Default contact patch and share of the work which reaches the stone.
        let (reach, patch, share) = match self.driver {
            StoneDriver::Timber => (0.12, 0.00042, 0.049),
            StoneDriver::Pick => (0.003, 0.000023, 0.64),
            StoneDriver::Axe => (0.003, 0.000093, 0.254),
            // 7.95 g of brass and lead at 539 m/s leave a dish 40 mm wide and
            // 5 mm deep in sandstone of 40 MPa (Campbell et al. 2023,
            // doi 10.1371/journal.pone.0292351).
            StoneDriver::Shot => (0.003, 0.000049, 0.0045),
        };
        if distance_squared(p, point) > sq(reach) { return None; }
        let motion = unit(self.motion);
        let mut n = normal;
        if dot(n, motion) > 0. { n = -n; }
        let incidence = -dot(n, motion);
        if incidence < 0.055 { return None; }
        let area = if self.area > 0. { self.area } else { patch };
        let normal_work = self.energy * sq(incidence);
        let pressure = normal_work / (area * 0.0038);
        if pressure < 1.395e7 && area < 0.0001 { return None; }
        Some((Fracture::aim(point, n, motion, self.driver), normal_work, pressure, share))
    }
    /// Grazing contact loses work to sliding. Below local yield there is no fatigue.
    pub(crate) fn work(normal_work: f32, pressure: f32, share: f32, hardness: f32) -> f32 {
        normal_work * saturate(1. - 0.45 * hardness / pressure) * share
    }
}
#[derive(Clone, Copy, Debug)]
pub struct StoneEffect {
    pub atoms: i32, pub fragments: i32, pub milligrams: i32,
    pub work: f32, pub depth: f32, pub hardness: f32,
    pub normal: V3,
    pub source: u64,
    pub low: V2, pub high: V2,
}
impl Default for StoneEffect {
    fn default() -> Self {
        StoneEffect { atoms: 0, fragments: 0, milligrams: 0, work: 0., depth: 0., hardness: 0., normal: V3::ZERO, source: 0,
            low: V2::splat(f32::INFINITY), high: V2::splat(f32::NEG_INFINITY) }
    }
}
impl StoneEffect {
    pub fn changed(&self) -> bool { self.atoms > 0 }
    /// A smoothed surface also moves a little around the missing cells.
    /// Whatever rests there has to look for its support again.
    fn widen(&mut self, r: &StoneRock) {
        if !scar_surface_on(r) { return; }
        let gap = V2::splat(crate::scar_surface::MARGIN * r.grid.pitch);
        (self.low, self.high) = (self.low - gap, self.high + gap);
    }
}

/// Exposed walls of one excised cell. `exposed` has a bit for each side.
#[derive(Clone, Debug, Default)]
struct Cavity { id: i32, exposed: u32, skin: Mesh }

#[derive(Clone, Debug, Default)]
pub struct StoneRock {
    pub fracture: crate::fracture::FractureState,
    pub(crate) front: Option<crate::cleavage::Front>,
    pub(crate) scars: crate::cleavage::Scars,
    // The source face, excised cell addresses and residual fracture work
    // are the entire persistent state. Everything below is reconstructible.
    pub face: i32,
    pub milligrams: i64,
    pub removed: Vec<i32>,
    pub wear: Vec<Crack>,

    pub source: u64,
    pub anchor: u32,
    pub density: f32, pub hardness: f32, pub fracture_energy: f32,
    pub original_milligrams: i64, pub released_nanograms: i64,
    pub grid: Grid,
    pub faces: Vec<Surface>,
    pub(crate) crust: mineral::Crust,
    pub original: Mesh, pub skin: Mesh,
    /// Remaining triangles of each original face touched by a missing cell.
    pub(crate) patches: Vec<Option<Vec<Vertex>>>,
    /// In the order of `removed`.
    cavity: Vec<Cavity>,
    /// Where its new faces begin in the mesh, and how far they are spread.
    first_extra: i32, room: usize,
    /// Changes with every new skin. Zero until there is one.
    pub(crate) stamp: i32,
    /// Natural rock, as opposed to a worked piece with an edge to keep.
    pub(crate) natural: bool,
    pub(crate) fills: std::sync::Arc<std::sync::RwLock<crate::error::FastMap<[i32; 3], f32>>>,
    pub(crate) smooth: crate::scar_surface::Field,
}
impl StoneRock {
    pub(crate) fn preview_copy(&self, local: bool) -> Self {
        Self { fracture:self.fracture.clone(), scars:self.scars.view(), grid: self.grid.clone(), faces: self.faces.clone(), crust: self.crust.clone(), removed: self.removed.clone(),
            wear: if local { self.wear.clone() } else { vec![] },
            density: self.density, hardness: self.hardness, fracture_energy: self.fracture_energy,
            source: self.source, anchor: self.anchor, natural: self.natural, ..Default::default() }
    }
    pub fn propagating(&self) -> bool { self.front.is_some() }
    pub fn remaining(&self) -> i64 { self.original_milligrams - self.milligrams }
    pub fn count(&self) -> i64 { self.grid.sites() }
    pub fn contains(&self, atom: i32) -> bool { self.grid.valid(atom) && self.removed.binary_search(&atom).is_err() }
    /// `contains` for an address, which may not have a number yet.
    pub(crate) fn holds(&self, base: V3) -> bool { self.grid.inside(base) && self.removed.binary_search(&self.grid.find(base)).is_err() }
    /// The faces that a rock has gained, spread over a stretch of the mesh with
    /// triangles without area in between. Where a face goes follows from where
    /// it lies on the rock. A new scar then leaves nearly all others in place,
    /// and a loaded world is laid out like the one that was saved.
    fn spread(&self) -> Vec<Vertex> {
        const PLACE: f32 = 0.011;
        const PAGE: usize = 3 * 256;
        let extra = &self.skin.v[self.original.v.len()..];
        if extra.is_empty() { return vec![]; }
        let mut order: Vec<(u32, u32)> = (0..).zip(extra.chunks_exact(3)).map(|(i, t)| {
            let p = (t[0].pos() + t[1].pos() + t[2].pos()) * (1. / (3. * PLACE));
            let [x, y, z] = [p.x, p.y, p.z].map(|x| x.floor() as i32 as u32);
            (hash32(x.wrapping_mul(0x9e3779b9) ^ hash32(y.wrapping_mul(0x85ebca6b) ^ hash32(z))), i)
        }).collect();
        order.sort_unstable();
        let slots = (order.len() * 3 / 2).next_power_of_two().max(256);
        let blank = self.original.v[0];
        let mut out = vec![blank; 3 * slots];
        let mut next = 0;
        for (hash, i) in order {
            let k = next.max((hash as u64 * slots as u64 >> 32) as usize);
            if out.len() < 3 * k + 3 { out.resize(out.len() + PAGE, blank); }
            out[3 * k..3 * k + 3].copy_from_slice(&extra[3 * i as usize..3 * i as usize + 3]);
            next = k + 1;
        }
        out
    }
    /// Its share of the suffix, counted in triangles.
    pub(crate) fn extra(&self) -> std::ops::Range<usize> { let k = self.first_extra as usize; k / 3..(k + self.room) / 3 }
    pub fn owns(&self, k: i32) -> bool {
        self.extra().contains(&(k as usize / 3)) || self.faces.binary_search_by_key(&k, |f| f.face).is_ok()
    }
}

fn scar_surface_on(r: &StoneRock) -> bool { r.natural && crate::scar_surface::enabled() }

/// The surroundings of natural stone.
pub trait StoneWorld: TimberWorld {
    fn scene(&self) -> i32;
    fn stone_parts(&mut self) -> (&mut StoneDamage, &mut Mesh, &mut WoodDebris);
}

#[derive(Clone, Debug, Default)]
pub struct StoneDamage {
    pub rocks: Vec<StoneRock>, pub revision: i32, pub(crate) crack_revision: i32, base_size: usize,
    /// Changes when the scenery itself did, and not just the skin of a rock.
    pub(crate) scenery: i32,
    /// The faces replaced since the indexes last followed.
    swaps: Vec<Swap>,
}
impl StoneDamage {
    /// The nearest stone triangle to a point, or -1.
    pub fn closest<W: TimberWorld + ?Sized>(w: &W, props: &Mesh, point: V3, max_distance: f32) -> i32 {
        if !treeparts::finite(point) || !(max_distance >= 0.) { return -1; }
        let mut best = -1;
        let mut r2 = sq(max_distance);
        for (i, t) in props.v.chunks_exact(3).enumerate() {
            if t[0].attrs & 255 != STONE { continue; }
            let [a, b, c] = [t[0].pos(), t[1].pos(), t[2].pos()];
            let (lo, hi) = (vmin(a, vmin(b, c)), vmax(a, vmax(b, c)));
            if distance_squared(point.xz(), vclamp(point.xz(), lo.xz(), hi.xz())) > r2 { continue; }
            let dy = stone_offset(w, t[0].attrs >> 16);
            let k = i as i32 * 3;
            if !dy.is_finite() || !mineral::usable(props, k, false) { continue; }
            let p = point - Y * dy;
            let d = distance_squared(p, mineral::closest_point(p, a, b, c));
            if d < r2 || (best < 0 && d <= r2) { r2 = d; best = k; }
        }
        best
    }
    /// Replace damaged rocks in their existing slots. Additional exposed
    /// surface triangles form a deterministic suffix in first-impact order.
    /// Every face that changes is noted.
    fn publish(&mut self, m: &mut Mesh, fresh: std::ops::Range<usize>) {
        self.revision += 1;
        let swaps = &mut self.swaps;
        let mut put = |m: &mut Mesh, k: usize, t: &[Vertex]| {
            let old = &mut m.v[k..k + 3];
            if vertex_bytes(old) == vertex_bytes(t) { return; }
            swaps.push(Swap { face: k as i32, old: [old[0], old[1], old[2]] });
            old.copy_from_slice(t);
        };
        let mut at = self.base_size + self.rocks[..fresh.start].iter().map(|r| r.room).sum::<usize>();
        for (i, r) in self.rocks.iter_mut().enumerate().skip(fresh.start) {
            let struck = fresh.contains(&i);
            // The rocks behind stay where they are unless the stretch grew.
            if !struck && r.first_extra as usize == at { return; }
            if struck {
                r.stamp = self.revision;
                for (f, t) in r.faces.iter().zip(r.skin.v.chunks_exact(3)) { put(m, f.face as usize, t); }
            }
            let extra = r.spread();
            (r.first_extra, r.room) = (at as i32, extra.len());
            if m.v.len() < at + extra.len() { m.v.resize(at + extra.len(), r.original.v[0]); }
            for (k, t) in extra.chunks_exact(3).enumerate() { put(m, at + 3 * k, t); }
            at += extra.len();
        }
        for (k, t) in m.v[at..].chunks_exact(3).enumerate() { swaps.push(Swap { face: (at + 3 * k) as i32, old: [t[0], t[1], t[2]] }); }
        m.v.truncate(at);
        swaps.truncate(Self::MANY);
    }
    /// Scenery was added behind the faces that the rocks have gained. Move
    /// those faces to the end again, so that no blow takes it for its own.
    pub fn make_room(&mut self, m: &mut Mesh) {
        self.scenery += 1;
        self.revision += 1;
        let gained: usize = self.rocks.iter().map(|r| r.room).sum();
        let added = m.v.len().saturating_sub(self.base_size + gained);
        if self.base_size == 0 || added == 0 { return; }
        m.v[self.base_size..].rotate_left(gained);
        self.base_size += added;
        for r in &mut self.rocks { r.first_extra += added as i32; }
    }
    /// The faces replaced since the last call, or None if there are so many
    /// that it is quicker to read the whole mesh again.
    pub fn swapped(&mut self) -> Option<Vec<Swap>> { Some(std::mem::take(&mut self.swaps)).filter(|s| s.len() < Self::MANY) }
    const MANY: usize = 30000;
    /// Reconstruct everything from the persistent state of the rocks.
    pub fn restore<W: StoneWorld + ?Sized>(w: &mut W) -> bool {
        let scene = w.scene();
        let (damage, props, _) = w.stone_parts();
        if damage.rocks.is_empty() { return true; }
        damage.base_size = props.v.len();
        let mut used = FastSet::default();
        for saved in &mut damage.rocks {
            let Some(mut r) = mineral::source(props, props.v.len(), saved.face, scene, None) else { return false };
            if r.face != saved.face || !r.faces.iter().all(|f| used.insert(f.face)) || !r.grid.restore(std::mem::take(&mut saved.grid.pages)) { return false; }
            r.removed = std::mem::take(&mut saved.removed);
            r.wear = std::mem::take(&mut saved.wear);
            r.fracture = std::mem::take(&mut saved.fracture);
            if !r.removed.is_sorted_by(|a, b| a < b) || !r.wear.is_sorted_by(|a, b| a.atom < b.atom) { return false; }
            for &id in &r.removed {
                if !r.grid.valid(id) { return false; }
                let atom = mineral::measure(&r, r.grid.base(id)).atom;
                if atom.fill <= 0. { return false; }
                r.released_nanograms += mineral::nanograms(&r, &atom);
            }
            r.milligrams = (r.released_nanograms + 500000) / 1000000;
            if r.milligrams != saved.milligrams || r.milligrams > r.original_milligrams { return false; }
            for h in &r.wear {
                if !r.contains(h.atom) || !(h.joules > 0. && h.joules < 100.) || mineral::measure(&r, r.grid.base(h.atom)).atom.fill <= 0. { return false; }
            }
            if let Some(mut f) = saved.front.take() {
                if !f.restore(&mut r) { return false; }
                r.front = Some(f);
            }
            crate::cleavage::index(&mut r, &[]);
            mineral::rebuild(&mut r, None);
            *saved = r;
        }
        damage.publish(props, 0..damage.rocks.len());
        damage.scenery += 1;
        true
    }
    pub fn strike<W: StoneWorld + ?Sized>(w: &mut W, hit: &StoneStrike) -> StoneEffect {
        let (damage, props, _) = w.stone_parts();
        let (mut damage, mut props) = (std::mem::take(damage), std::mem::take(props));
        let (out, chips) = damage.blow(w, &mut props, hit).unwrap_or_default();
        let parts = w.stone_parts();
        (*parts.0, *parts.1) = (damage, props);
        for chip in chips { parts.2.launch(chip); }
        out
    }
    fn blow<W: StoneWorld + ?Sized>(&mut self, w: &W, mesh: &mut Mesh, hit: &StoneStrike) -> Option<(StoneEffect, Vec<WoodChip>)> {
        if !(hit.energy > 0. && hit.energy.is_finite()) || !hit.area.is_finite() || hit.area < 0.
            || !treeparts::finite(hit.motion) || !treeparts::finite(hit.point) || length_squared(hit.motion) < 1.0e-10 { return None; }
        let k = if hit.face < 0 { Self::closest(w, mesh, hit.point, 0.12) } else { hit.face };
        if !mineral::usable(mesh, k, false) { return None; }
        let v = &mesh.v[k as usize..k as usize + 3];
        let offset = stone_offset(w, v[0].attrs >> 16);
        if !offset.is_finite() { return None; }
        let (a, b, c) = (v[0].pos(), v[1].pos(), v[2].pos());
        let p = hit.point - Y * offset;
        let point = mineral::closest_point(p, a, b, c);
        let (aim, normal_work, pressure, share) = hit.contact(p, point, face(a, b, c))?;
        if self.base_size == 0 { self.base_size = mesh.v.len(); }
        let known = self.rocks.iter().position(|r| r.owns(k));
        if known.is_none() { self.rocks.push(mineral::source(mesh, self.base_size, k, w.scene(), None)?); }
        let index = known.unwrap_or(self.rocks.len() - 1);
        let rock = &mut self.rocks[index];
        if rock.front.is_some() {
            return Some((StoneEffect{source:rock.source,hardness:rock.hardness,normal:aim.normal,..Default::default()},vec![]))
        }
        if let Some(est)=crate::cleavage::estimate(rock,aim,normal_work*hit.driver.crack(),hit.area,||true)
            && (est.work>0. || est.result.failed) {
            let out=StoneEffect{work:est.work,normal:aim.normal,source:rock.source,hardness:rock.hardness,..Default::default()};
            let (state, failed) = (est.state.clone(), est.result.failed);
            let front = if failed { crate::cleavage::Front::start(rock, est) } else { None };
            // A crack with no rock to run through leaves an ordinary chip.
            if !failed || front.is_some() {
                rock.fracture = state;
                rock.front = front;
                self.crack_revision += 1;
                return Some((out, vec![]));
            }
        }
        let budget = StoneStrike::work(normal_work, pressure, share, rock.hardness);
        let result = Self::excavate(rock, w, aim, offset, budget);
        // A new rock is not recorded until some work has been spent on it.
        if known.is_none() && result.as_ref().is_none_or(|(out, _)| out.work <= 0.) { self.rocks.pop(); }
        if result.as_ref().is_some_and(|(out, _)| out.changed()) { self.publish(mesh, index..index + 1); }
        else if result.as_ref().is_some_and(|(out, _)| out.work > 0.) { self.crack_revision += 1; }
        result
    }
    pub fn advance<W: StoneWorld + ?Sized>(w: &mut W) -> Option<StoneEffect> {
        let mut allowance = crate::cleavage::BONDS_PER_TICK;
        let (damage, _, _) = w.stone_parts();
        let idx = damage.rocks.iter().position(|r| r.front.is_some())?;
        let anchor = damage.rocks[idx].anchor;
        let offset = stone_offset(w, anchor);
        let (damage, _, _) = w.stone_parts();
        let r = &mut damage.rocks[idx];
        let mut f = r.front.take()?;
        if !f.advance(r, &mut allowance) {
            r.front = Some(f);
            return None;
        }
        damage.crack_revision += 1;
        // The same rule as for chips. Only rock above the soil carries ore.
        let seam: Vec<(i32, V3)> = f.cells.iter().map(|&id| (id, r.grid.center(id))).filter(|c| mineral::grade(c.1) > 0.).collect();
        let (open, buried): (Vec<_>, Vec<_>) = seam.into_iter().partition(|(_, p)| p.y + offset >= w.ground(p.x, p.z));
        if !buried.is_empty() {
            let (damage, _, _) = w.stone_parts();
            let r = &damage.rocks[idx];
            let content = |cells: &[(i32, V3)]| cells.iter().map(|&(id, p)| {
                let grain = mineral::measure(r, r.grid.base(id));
                mineral::grade(p) as f64 * mineral::nanograms(r, &grain.atom) as f64
            }).sum::<f64>();
            let above = content(&open);
            f.ore *= above / (above + content(&buried)).max(1.);
        }
        let (damage, mesh, debris) = w.stone_parts();
        let r = &mut damage.rocks[idx];
        if f.cells.is_empty() || f.shape.v.is_empty() {
            return None;
        }
        let mass = (r.released_nanograms.checked_add(f.lost)? + 500000) / 1000000;
        let mg = i32::try_from(mass - r.milligrams).ok()?;
        if mg < 1 || mass > r.original_milligrams {
            return None;
        }
        let mut out = StoneEffect {
            source: r.source,
            atoms: f.cells.len() as i32,
            milligrams: mg,
            work: f.work,
            fragments: 1,
            normal: f.section.normal,
            ..Default::default()
        };
        for v in &f.shape.v {
            out.low = vmin(out.low, v.pos().xz());
            out.high = vmax(out.high, v.pos().xz());
            out.depth = out.depth.max(dot(f.section.center - v.pos(), f.section.normal));
        }
        out.widen(r);
        r.released_nanograms += f.lost;
        r.milligrams = mass;
        r.removed.extend_from_slice(&f.cells);
        r.removed.sort_unstable();
        let fracture = f.detach_damage(r);
        crate::cleavage::index(r, &f.cells);
        mineral::rebuild(r, Some((&f.cells, &mineral::Grains::default())));
        if scar_surface_on(r) { f.shape = mineral::chip(r, &f.cells, &mineral::Grains::default()); }
        let speed = (0.042 * f.work / (mg as f32 * 1e-6)).sqrt().min(3.);
        let mut chip = WoodChip {
            fracture,
            shape: f.shape,
            atoms: f.cells,
            origin: r.source,
            mineral: true,
            milligrams: mg,
            velocity: (out.normal + f.section.x * 0.23) * speed,
            omega: f.section.y * speed,
            ..Default::default()
        };
        chip.pose.origin = Y * offset;
        chip.matter.ore = ((f.ore / 1e6).round() as i64).min(mg as i64);
        let gone = chip.atoms.clone();
        debris.launch(chip);
        let (mut damage, mut mesh) = (std::mem::take(damage), std::mem::take(mesh));
        let more = Self::orphans(&mut damage.rocks[idx], w, &gone, out.normal, offset);
        damage.publish(&mut mesh, idx..idx + 1);
        let parts = w.stone_parts();
        (*parts.0, *parts.1) = (damage, mesh);
        if let Some((o, chips)) = more {
            out.atoms += o.atoms;
            out.milligrams += o.milligrams;
            out.fragments += o.fragments;
            (out.low, out.high, out.depth) = (vmin(out.low, o.low), vmax(out.high, o.high), max(out.depth, o.depth));
            for chip in chips { parts.2.launch(chip); }
        }
        Some(out)
    }
    /// The cells that a rock has lost may have been the last hold of others.
    /// Those come loose as well.
    pub fn orphans<W: StoneWorld + ?Sized>(rock: &mut StoneRock, w: &W, gone: &[i32], normal: V3, offset: f32) -> Option<(StoneEffect, Vec<WoodChip>)> {
        let aim = Fracture::aim(rock.grid.center(*gone.first()?), normal, -normal, StoneDriver::Pick);
        let out = StoneEffect { normal, source: rock.source, hardness: rock.hardness, ..Default::default() };
        let mut fracture = Fracture::new(rock, aim);
        let parts = fracture.release_around(gone);
        let Fracture { grains, freed, wear, lost, .. } = fracture;
        if freed.is_empty() { return None; }
        Self::carry_off(rock, w, aim, offset, out, Loose { parts, grains, freed, wear, lost })
    }
    fn excavate<W: StoneWorld + ?Sized>(rock: &mut StoneRock, w: &W, aim: mineral::Aim, offset: f32, budget: f32) -> Option<(StoneEffect, Vec<WoodChip>)> {
        let n = aim.normal;
        let mut out = StoneEffect { normal: n, source: rock.source, hardness: rock.hardness, ..Default::default() };
        if !(budget > 0.00001) { return Some((out, vec![])); }
        let mut fracture = Fracture::new(rock, aim);
        out.work = fracture.propagate(budget);
        if out.work <= 0. { return Some((out, vec![])); }
        let parts = fracture.release_pieces();
        let Fracture { grains, freed, wear, lost, .. } = fracture;
        if freed.is_empty() {
            rock.wear = wear;
            return Some((out, vec![]));
        }
        Self::carry_off(rock, w, aim, offset, out, Loose { parts, grains, freed, wear, lost })
    }
    /// Turn the released cells into chips and close the skin behind them.
    fn carry_off<W: StoneWorld + ?Sized>(rock: &mut StoneRock, w: &W, aim: mineral::Aim, offset: f32, mut out: StoneEffect, loose: Loose) -> Option<(StoneEffect, Vec<WoodChip>)> {
        let (point, n, motion) = (aim.point, aim.normal, aim.incoming);
        let Loose { parts, grains, freed, wear, lost } = loose;
        let mass = (rock.released_nanograms + lost + 500000) / 1000000;
        let gone = mass - rock.milligrams;
        let count = parts.len();
        if mass > rock.original_milligrams || gone > i32::MAX as i64 || gone < count as i64 { return None; }
        let mut remaining = gone as i32;
        let mut material = lost;
        let speed = min(5.4, (0.05 * out.work / (remaining as f32 * 1.0e-6)).sqrt());
        let mut shapes = vec![Mesh::default(); count];
        mineral::striped(&mut shapes, if freed.len() < 24 { 1 } else { min(12, count) }, |i, shape| *shape = mineral::chip(rock, &parts[i], &grains));
        let mut debris = Vec::with_capacity(count);
        for (i, (ids, shape)) in parts.into_iter().zip(shapes).enumerate() {
            if shape.v.is_empty() { return None; }
            let mass_of = |id: i32| mineral::nanograms(rock, &grains[&id].atom);
            let amount: i64 = ids.iter().map(|&id| mass_of(id)).sum();
            if amount <= 0 || material < amount { return None; }
            let later = (count - i - 1) as i32;
            let mg = if later > 0 { clamp((remaining as f64 * amount as f64 / material as f64).round() as i32, 1, remaining - later) } else { remaining };
            remaining -= mg;
            material -= amount;
            let ore: f64 = ids.iter().map(|&id| {
                let p = rock.grid.center(id);
                if p.y + offset >= w.ground(p.x, p.z) { mineral::grade(p) as f64 * mass_of(id) as f64 } else { 0. }
            }).sum();
            for q in &shape.v {
                let v = q.pos();
                out.depth = max(out.depth, dot(point - v, n));
                out.low = vmin(out.low, v.xz());
                out.high = vmax(out.high, v.xz());
            }
            // The mesh is born in its exact previous pose. Only the velocity
            // changes. Reserve at most 2.5 percent of spent work for launch.
            let mut spray = RNG { seed: hash32(rock.source as u32 ^ ids[0] as u32) };
            let scatter = radial(spray.f() * TAU) + Y * spray.range(-1., 1.);
            let sideways = scatter - n * dot(n, scatter);
            let tangent = motion - n * dot(n, motion);
            let radius = max(0.001, length(shaping::bounds(&shape).size()));
            let mut item = WoodChip { milligrams: mg, origin: rock.source, mineral: true, atoms: ids, shape, ..Default::default() };
            item.matter.ore = (mg as f64 * ore / amount as f64).round() as _;
            item.pose.origin = Y * offset;
            item.velocity = unit(n * 0.85 + sideways * 0.93 + tangent * 0.48) * (speed * spray.range(0.42, 0.9));
            item.omega = unit(cross(n, scatter)) * min(107., 0.28 * speed / radius);
            debris.push(item);
        }
        out.widen(rock);
        out.atoms = freed.len() as i32;
        out.fragments = count as i32;
        out.milligrams = gone as i32;
        crate::cleavage::index(rock,&freed);
        rock.removed.extend_from_slice(&freed);
        rock.removed.sort_unstable();
        rock.milligrams = mass;
        rock.released_nanograms += lost;
        rock.wear = wear;
        mineral::rebuild(rock, Some((&freed, &grains)));
        Some((out, debris))
    }
}

/// What a blow has released, before it becomes chips.
struct Loose { parts: Vec<Vec<i32>>, grains: mineral::Grains, freed: Vec<i32>, wear: Vec<Crack>, lost: i64 }

pub mod mineral {
    use super::*;
    use crate::error::FastMap;
    use cells::Lattice;
    use kerf::detail::PolygonBuffer;
    use crate::scar_surface;
    use shaping::Frame;
    use std::cmp::Reverse;
    use std::collections::BinaryHeap;

    pub const PITCH: f32 = 0.004;
    /// Every cell has two sides on each of its axes, numbered `2 * axis + (sign > 0)`.
    pub const SIDES: usize = 2 * Lattice::AXES;
    /// Smaller areas and volumes, in cell units, do not transmit a load.
    const CONTACT: f32 = 1.0e-7;
    const MARGIN: V3 = v3(0.38, 0.38, 0.38);
    pub(crate) type Polygon = PolygonBuffer<40>;
    pub(crate) type Triangle = [V3; 3];

    /// Run over all items in `jobs` interleaved lanes.
    pub(crate) fn striped<T: Send>(items: &mut [T], jobs: usize, run: impl Fn(usize, &mut T) + Sync) {
        let (count, shared) = (items.len(), Shared::new(items));
        // SAFETY: the lanes visit disjoint indices.
        work_ranges(jobs, |lane| for i in (lane..count).step_by(jobs) { run(i, unsafe { shared.at(i) }) });
    }

    pub fn closest_point(p: V3, a: V3, b: V3, c: V3) -> V3 {
        let (u, v) = (b - a, c - a);
        let n = cross(u, v);
        let flat = p - n * (dot(n, p - a) / max(1.0e-30, length_squared(n)));
        if dot(cross(u, flat - a), n) >= 0. && dot(cross(c - b, flat - b), n) >= 0. && dot(cross(a - c, flat - c), n) >= 0. { return flat; }
        let mut best = a;
        let mut distance = f32::INFINITY;
        for (x, y) in [(a, b), (a, c), (b, c)] {
            let d = y - x;
            let q = x + d * saturate(dot(d, p - x) / max(1.0e-30, length_squared(d)));
            let gap = distance_squared(p, q);
            if gap < distance { distance = gap; best = q; }
        }
        best
    }
    /// Whether a sound triangle of stone begins at `k`. Handheld stock can be steel.
    pub fn usable(m: &Mesh, k: i32, stock: bool) -> bool {
        if k < 0 || k % 3 != 0 || k as usize + 2 >= m.v.len() { return false; }
        let t = &m.v[k as usize..k as usize + 3];
        let kind = t[0].attrs & 255;
        (kind == STONE || (stock && kind == STEEL)) && length_squared(cross(t[1].pos() - t[0].pos(), t[2].pos() - t[0].pos())) > 1.0e-22
    }

    /// A source triangle in local mineral coordinates, in cell units.
    #[derive(Clone, Copy, Debug)]
    pub struct Surface { pub face: i32, pub a: V3, pub b: V3, pub c: V3, pub lo: V3, pub hi: V3, pub reverse: bool }
    impl Surface { #[inline(always)] pub(crate) fn touches(&self, lo: V3, hi: V3) -> bool { !self.lo.gt(hi).any() && !self.hi.lt(lo).any() } }

    /// Bounds of runs of neighbouring faces, halved down to a few at a time.
    /// Faces are visited in their own order, so a search finds just what a
    /// walk over all of them would.
    #[derive(Clone, Debug, Default)]
    pub(crate) struct Crust { runs: Vec<(V3, V3)>, leaves: usize }
    impl Crust {
        const RUN: usize = 6;
        fn new(faces: &[Surface]) -> Crust {
            let leaves = faces.len().div_ceil(Self::RUN).max(1).next_power_of_two();
            let mut runs = vec![(V3::splat(f32::INFINITY), V3::splat(f32::NEG_INFINITY)); 2 * leaves];
            for (run, faces) in runs[leaves..].iter_mut().zip(faces.chunks(Self::RUN)) {
                for f in faces { *run = (vmin(run.0, f.lo), vmax(run.1, f.hi)); }
            }
            for i in (1..leaves).rev() { runs[i] = (vmin(runs[2 * i].0, runs[2 * i + 1].0), vmax(runs[2 * i].1, runs[2 * i + 1].1)); }
            Crust { runs, leaves }
        }
        /// Visit the faces of every run that `may` hold what is looked for,
        /// until `visit` returns false.
        #[inline(always)] fn search(&self, faces: &[Surface], may: impl Fn(V3, V3) -> bool, mut visit: impl FnMut(usize, &Surface) -> bool) {
            let mut open = [0u32; 40];
            let mut n = 1;
            open[0] = 1;
            while n > 0 {
                n -= 1;
                let i = open[n] as usize;
                let (lo, hi) = self.runs[i];
                if lo.x > hi.x || !may(lo, hi) { continue; }
                if i < self.leaves { (open[n], open[n + 1]) = (2 * i as u32 + 1, 2 * i as u32); n += 2; continue; }
                let first = (i - self.leaves) * Self::RUN;
                for (k, f) in faces[first..min(first + Self::RUN, faces.len())].iter().enumerate() { if !visit(first + k, f) { return; } }
            }
        }
        /// Every face whose own bounds meet the box.
        #[inline(always)] fn touching(&self, faces: &[Surface], lo: V3, hi: V3, mut visit: impl FnMut(usize, &Surface)) {
            self.search(faces, |a, b| !a.gt(hi).any() && !b.lt(lo).any(), |i, f| { if f.touches(lo, hi) { visit(i, f); } true });
        }
    }

    /// A sea cliff can span billions of potential addresses at the same
    /// pitch as a hand flake. Map touched 16^3 tiles only on those outcrops.
    /// A tile ordinal never changes. Its archived coordinate and a chip's
    /// low 12 bits identify the original cell after the surface is recut.
    #[derive(Clone, Debug, Default)]
    pub struct Grid {
        pub pitch: f32,
        pub nx: i32, pub ny: i32, pub nz: i32,
        pub frame: Frame,
        pub pages: Vec<u64>,
        lookup: FastMap<u64, i32>,
        pub structure: cells::Structure,
    }
    impl Grid {
        pub(crate) fn address(&self, q: V3) -> V3 { self.structure.field.address(q) }
        fn bond(&self, a: V3, side: usize, ore: bool) -> f32 {
            let b = self.step(a, side);
            let cost = self.structure.bond(a, b);
            // Inclusions along the margin of an ore seam interrupt the
            // host rock. The same bands determine grade in detached chips.
            if !ore { cost } else { cost * (1. - 0.47 * (grade(self.site_center(a)) - grade(self.site_center(b))).abs()) }
        }
    }
    fn page_base(key: u64) -> V3 {
        let part = |shift: u32| (((key >> shift) & 0x1fffff) * 16) as f32;
        v3(part(0), part(42), part(21))
    }
    impl Grid {
        pub const MAX_PAGES: usize = 1 << 19;
        pub fn sites(&self) -> i64 { self.nx as i64 * self.ny as i64 * self.nz as i64 }
        #[inline] pub fn paged(&self) -> bool { self.sites() > i32::MAX as i64 }
        pub fn tile(i: i32, j: i32, k: i32) -> u64 { (i >> 4) as u64 | ((k >> 4) as u64) << 21 | ((j >> 4) as u64) << 42 }
        #[inline] pub fn inside(&self, p: V3) -> bool { !p.lt(V3::ZERO).any() && p.lt(v3(self.nx as f32, self.ny as f32, self.nz as f32)).all() }
        #[inline] fn number(&self, p: V3, page: impl FnOnce(u64) -> i32) -> i32 {
            if !self.inside(p) { return -1; }
            let (i, j, k) = (p.x as i32, p.y as i32, p.z as i32);
            if !self.paged() { return i + self.nx * (k + self.nz * j); }
            let page = page(Self::tile(i, j, k));
            if page < 0 { -1 } else { page << 12 | (j & 15) << 8 | (k & 15) << 4 | (i & 15) }
        }
        /// The number of an address, or -1 outside or without one.
        #[inline] pub fn find(&self, p: V3) -> i32 { self.number(p, |key| self.lookup.get(&key).copied().unwrap_or(-1)) }
        /// The number of an address, mapping its tile if necessary.
        pub fn cell(&mut self, p: V3) -> i32 {
            let id = self.find(p);
            if id >= 0 || !self.inside(p) || self.pages.len() == Self::MAX_PAGES { return id; }
            let key = Self::tile(p.x as i32, p.y as i32, p.z as i32);
            self.lookup.insert(key, self.pages.len() as i32);
            self.pages.push(key);
            self.find(p)
        }
        /// The integer address of a valid number.
        #[inline] pub fn base(&self, id: i32) -> V3 {
            if self.paged() { return page_base(self.pages[id as usize >> 12]) + v3((id & 15) as f32, ((id >> 8) & 15) as f32, ((id >> 4) & 15) as f32); }
            let row = id / self.nx;
            v3((id % self.nx) as f32, (row / self.nz) as f32, (row % self.nz) as f32)
        }
        pub fn valid(&self, id: i32) -> bool {
            if !self.paged() { return id >= 0 && (id as i64) < self.sites(); }
            id >= 0 && ((id >> 12) as usize) < self.pages.len() && self.inside(self.base(id))
        }
        /// Take saved tiles into a grid which has none yet.
        pub fn restore(&mut self, input: Vec<u64>) -> bool {
            if !self.pages.is_empty() { return false; }
            if !self.paged() { return input.is_empty(); }
            if input.len() > Self::MAX_PAGES { return false; }
            for (i, &key) in input.iter().enumerate() {
                if key >> 63 != 0 || !self.inside(page_base(key)) || self.lookup.insert(key, i as i32).is_some() { return false; }
            }
            self.pages = input;
            true
        }
        /// The address across a side.
        #[inline] pub fn step(&self, base: V3, side: usize) -> V3 {
            let sign = (side & 1) as i32 * 2 - 1;
            base + Lattice::STEPS[side / 2] * sign as f32
        }
        #[inline] pub fn neighbor(&mut self, id: i32, side: usize) -> i32 { self.cell(self.step(self.base(id), side)) }
        #[inline] pub fn site(&self, base: V3) -> V3 { self.structure.field.site(base) }
        pub fn normal(&self, base: V3, side: usize) -> V3 { unit(self.site(self.step(base, side)) - self.site(base)) }
        #[inline] pub fn local(&self, p: V3) -> V3 { shaping::inverse_point(&self.frame, p) }
        #[inline] pub fn world(&self, p: V3) -> V3 { self.frame.point(p) }
        fn site_center(&self, base: V3) -> V3 { self.world(self.site(base) * self.pitch) }
        pub fn center(&self, id: i32) -> V3 { self.site_center(self.base(id)) }
        pub fn at(&mut self, p: V3) -> i32 {
            let q = self.local(p) / self.pitch;
            self.cell(self.address(q))
        }
        /// Material properties depend on physical coordinates, never on the
        /// order in which different tiles first came into contact with tools.
        fn texture(&self, p: V3) -> i32 {
            if !self.paged() || !self.inside(p) { return self.find(p); }
            hash32(p.x as u32 ^ hash32(p.y as u32 ^ hash32(p.z as u32))) as i32
        }
    }

    /// A corner rounded to hundredths of a millimetre.
    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    pub struct Position { x: i32, y: i32, z: i32 }
    impl Position {
        pub fn new(p: V3) -> Position {
            let r = |f: f32| (f * 100000.).round() as i32;
            Position { x: r(p.x), y: r(p.y), z: r(p.z) }
        }
    }
    /// Numbers for equal corners. Small stock can have finer details than a
    /// `Position` resolves.
    fn weld(v: &[Vertex]) -> Vec<u32> {
        if v.len() < 1536 {
            let mut known: Vec<V3> = vec![];
            return v.iter().map(|v| {
                let p = v.pos();
                known.iter().position(|&q| distance_squared(q, p) <= 1.0e-14).unwrap_or_else(|| { known.push(p); known.len() - 1 }) as u32
            }).collect();
        }
        let mut known = FastMap::default();
        v.iter().map(|v| { let next = known.len() as u32; *known.entry(Position::new(v.pos())).or_insert(next) }).collect()
    }
    /// Triangles connected to `first`, in order, with whether each is turned
    /// against it. None if they do not form a closed oriented surface.
    fn component(ids: &[u32], first: usize) -> Option<Vec<(usize, bool)>> {
        let mut links = vec![[None::<(usize, bool)>; 3]; ids.len() / 3];
        let mut open: FastMap<u64, (usize, usize, bool)> = FastMap::default();
        for (i, t) in ids.chunks_exact(3).enumerate() {
            for j in 0..3 {
                let (a, b) = (t[j], t[(j + 1) % 3]);
                if a == b { continue; }
                let key = (min(a, b) as u64) << 32 | max(a, b) as u64;
                let Some((other, corner, direct)) = open.remove(&key) else { open.insert(key, (i, j, a < b)); continue };
                let turned = (a < b) == direct;
                links[i][j] = Some((other, turned));
                links[other][corner] = Some((i, turned));
            }
        }
        let mut turned = vec![None; links.len()];
        turned[first] = Some(false);
        let mut found = vec![first];
        let mut at = 0;
        while at < found.len() {
            let i = found[at];
            at += 1;
            for link in links[i] {
                let (other, flip) = link?;
                let next = turned[i] != Some(flip);
                match turned[other] {
                    Some(known) if known != next => return None,
                    Some(_) => {}
                    None => { turned[other] = Some(next); found.push(other); }
                }
            }
        }
        if found.len() < 4 { return None; }
        found.sort_unstable();
        Some(found.into_iter().map(|i| (i, turned[i] == Some(true))).collect())
    }
    /// Recover the closed component around triangle `face` from shared edges
    /// once, before its first impact. Spatially overlapping rocks remain
    /// independent bodies. Only the first `limit` vertices are original.
    /// `stock` is the handheld piece the mesh is from.
    pub fn source(m: &Mesh, limit: usize, face: i32, scene: i32, stock: Option<&Artifact>) -> Option<StoneRock> {
        source_at(m, limit, face, scene, stock, 0)
    }
    /// A cropped, read-only snapshot must retain the original world's
    /// vertex numbering for the bedding, hardness and crystal seed.
    pub(crate) fn source_at(m: &Mesh, limit: usize, face: i32, scene: i32, stock: Option<&Artifact>, origin: usize) -> Option<StoneRock> {
        if face < 0 || face as usize >= limit || !usable(m, face, stock.is_some()) { return None; }
        let face = face as usize;
        let attrs = m.v[face].attrs;
        let start = face - 3 * m.v[..face].chunks_exact(3).rev().take_while(|t| t[0].attrs == attrs).count();
        let end = face + 3 * m.v[face..limit].chunks_exact(3).take_while(|t| t[0].attrs == attrs).count();
        let part = component(&weld(&m.v[start..end]), (face - start) / 3)?;

        let mut r = StoneRock { face: (start + part[0].0 * 3) as i32, anchor: attrs >> 16, fracture_energy: 1260., natural: stock.is_none(), ..Default::default() };
        r.source = specimen_id(0x53544f4e45000000 + scene as u32 as u64, (origin + r.face as usize) as u32);
        let datum = m.v[r.face as usize].pos();
        let mut volume = 0f64;
        for &(i, reverse) in &part {
            let t = &m.v[start + i * 3..start + i * 3 + 3];
            let six = dot(t[0].pos() - datum, cross(t[1].pos() - datum, t[2].pos() - datum)) as f64;
            volume += if reverse { -six } else { six } / 6.;
            r.original.v.extend_from_slice(t);
        }
        if volume.abs() < 1.0e-10 { return None; }
        let seed = hash32(r.source as u32 ^ (r.source >> 32) as u32);
        let quartz = (seed & 1023) as f32 / 1023.;
        (r.density, r.hardness) = (2360. + quartz * 430., 3.1e7 + quartz * 3.9e7);
        if let Some(a) = stock {
            let mat = work::material(a);
            (r.density, r.hardness, r.fracture_energy) = (mat.density, mat.hardness, mat.fracture_energy);
        }
        r.original_milligrams = (volume.abs() * r.density as f64 * 1.0e6).round() as i64;
        if r.original_milligrams == 0 { return None; }

        let g = &mut r.grid;
        if let Some(a) = stock {
            // Flakes are cropped out of the parent material. Mounting and
            // recentering them must not choose a new orientation or phase.
            g.structure = cells::Structure::new(a);
            g.pitch = g.structure.scale.x;
            g.frame = Frame { origin: -g.structure.origin, ..Default::default() };
        } else {
            // The same crystal lattice stays fixed to this rock for its entire
            // lifetime. A rigid, slightly sloped bedding plane gives each boulder
            // its own lines of cleavage, independent of the incoming tool.
            g.pitch = PITCH;
            g.structure.field.seed = seed;
            g.structure.bedding = 0.48 - 0.31 * quartz;
            let angle = TAU * (seed >> 10) as f32 / 4194304.;
            let y = unit(Y + radial(angle) * (0.16 + 0.33 * quartz));
            let z = unit(cross(radial(angle + 0.623), y));
            g.frame = Frame::new(datum, unit(cross(y, z)), y, z);
        }
        let mut cuboid = shaping::Extents::default();
        for v in &r.original.v { cuboid.add(g.local(v.pos()) / g.pitch); }
        let mut low = cuboid.lo - v3(0.4711, 0.5637, 0.7139);
        if stock.is_some() {
            low = v3(low.x.floor(), low.y.floor(), low.z.floor());
            g.structure.field.origin = low;
        }
        let size = cuboid.hi + MARGIN - low;
        g.frame.origin = g.world(low * g.pitch);
        (g.nx, g.ny, g.nz) = (size.x.ceil() as i32, size.y.ceil() as i32, size.z.ceil() as i32);
        if [g.nx, g.ny, g.nz].iter().any(|n| !(1..1 << 21).contains(n)) { return None; }
        // A generated cuboid may have inward-wound faces. The exposed
        // cavity, the original skin and released fragments must agree.
        for (t, &(i, reverse)) in r.original.v.chunks_exact_mut(3).zip(&part) {
            if reverse != (volume < 0.) {
                t.swap(1,2);
                let normal=Vertex::encode(crate::math::face(t[0].pos(),t[1].pos(),t[2].pos()));
                for v in t.iter_mut() { v.normal=normal; }
            }
            let [a, b, c] = [0, 1, 2].map(|j| g.local(t[j].pos()) / g.pitch);
            r.faces.push(Surface { face: (start + i * 3) as i32, a, b, c, lo: vmin(a, vmin(b, c)), hi: vmax(a, vmax(b, c)), reverse: false });
        }
        r.skin = r.original.clone();
        r.crust = Crust::new(&r.faces);
        Some(r)
    }

    /// Parity of the crossings along +X. Shared edges are evaluated from the
    /// same end by both triangles, so a ray cannot slip between them.
    fn enclosed(r: &StoneRock, p: V3) -> bool {
        let right = |a: V3, b: V3| {
            if (a.y <= p.y) == (b.y <= p.y) { return false; }
            let (a, b) = if a.y < b.y { (a, b) } else { (b, a) };
            a.z + (p.y - a.y) * ((b.z - a.z) / (b.y - a.y)) > p.z
        };
        let ray = v3(f32::INFINITY, p.y, p.z);
        let mut inside = false;
        r.crust.touching(&r.faces, p, ray, |_, f| inside ^= (right(f.a, f.b) ^ right(f.b, f.c) ^ right(f.c, f.a)) && {
            let n = cross(f.b - f.a, f.c - f.a);
            f.a.x - (n.y * (p.y - f.a.y) + n.z * (p.z - f.a.z)) / n.x > p.x
        });
        inside
    }

    #[derive(Clone, Copy)]
    struct Edge { a: V2, b: V2 }
    impl Edge {
        fn new(a: V2, b: V2) -> Edge { if a.x > b.x { Edge { a: b, b: a } } else { Edge { a, b } } }
        fn spans(&self, x: f64) -> bool { self.a.x as f64 <= x && self.b.x as f64 > x }
        fn at(&self, x: f64) -> f64 {
            let (ax, ay) = (self.a.x as f64, self.a.y as f64);
            ay + (x - ax) * (self.b.y as f64 - ay) / (self.b.x as f64 - ax)
        }
    }
    /// The part of one side of a cell which lies in the rock. Returns its area.
    ///
    /// Use the lower site's frame on both sides of each bond. The visible
    /// chip and the cavity therefore receive the same facets in reverse order.
    /// A mineral can have several disjoint contours on an oblique bisector.
    /// `near` has at least the faces which touch the cell.
    fn panel(r: &StoneRock, near: &[Surface], base: V3, side: usize, out: &mut Vec<Triangle>) -> f32 {
        let g = &r.grid;
        let (axis, upper) = (side / 2, side & 1 == 1);
        let base = if upper { base } else { g.step(base, side) };
        let mut rim = Polygon::default();
        let (u, v) = cells::Cell::new(&g.structure.field, base).panel(&mut rim, axis);
        let first = out.len();
        let area = within(r, near, rim.points(), u, v, out);
        if !upper { for t in &mut out[first..] { t.swap(1, 2); } }
        area
    }
    pub(crate) fn touching(r: &StoneRock, lo: V3, hi: V3) -> Vec<Surface> {
        let mut near = vec![];
        r.crust.touching(&r.faces, lo, hi, |_, f| near.push(*f));
        near
    }
    /// Roughly how much of a cell is rock, from the depth of its site.
    pub(crate) fn occupancy(r: &StoneRock, base: V3) -> f32 {
        let p = r.grid.site(base);
        let near = touching(r, base - MARGIN, base + 1. + MARGIN);
        let depth = near.iter().fold(1., |d: f32, f| d.min(distance(p, closest_point(p, f.a, f.b, f.c))));
        saturate(0.5 + if enclosed(r, p) { depth } else { -depth })
    }
    /// The part of a convex polygon inside the rock, wound about `u x v`.
    pub(crate) fn within(r: &StoneRock, near: &[Surface], rim: &[V3], u: V3, v: V3, out: &mut Vec<Triangle>) -> f32 {
        if rim.len() < 3 { return 0.; }
        let origin = rim[0];
        let n = cross(u, v);
        let mut emit = |a: V3, b: V3, c: V3| out.push([a, b, c]);

        // Most sides are far from the skin of the rock.
        let mut cuboid = shaping::Extents::default();
        for &p in rim { cuboid.add(p); }
        let (lo, hi) = (cuboid.lo - 0.0001, cuboid.hi + 0.0001);
        if !near.iter().any(|f| f.touches(lo, hi)) {
            if !enclosed(r, cuboid.mid()) { return 0.; }
            let mut area = 0.;
            for t in rim[1..].windows(2) {
                emit(origin, t[0], t[1]);
                area += 0.5 * dot(cross(t[0] - origin, t[1] - origin), n);
            }
            return area;
        }

        let flatten = |q: V3| v2(dot(q - origin, u), dot(q - origin, v));
        let restore = |x: f32, y: f64| origin + u * x + v * y as f32;
        let mut boundary: Vec<Edge> = Vec::with_capacity(16);
        let mut stops: Vec<f32> = Vec::with_capacity(32);
        for (i, &p) in rim.iter().enumerate() {
            let e = Edge::new(flatten(p), flatten(rim[(i + 1) % rim.len()]));
            if e.b.x > e.a.x {
                stops.extend([e.a.x, e.b.x]);
                boundary.push(e);
            }
        }
        if boundary.len() < 2 { return 0.; }
        let (x0, x1) = stops.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), &x| (lo.min(x), hi.max(x)));
        let mut shell: Vec<Edge> = vec![];
        // Leave out runs of faces that lie clear of the plane, or beside the
        // polygon. The slack covers any rounding in the tests below.
        let may = |lo: V3, hi: V3| {
            let (c, h) = ((lo + hi) * 0.5 - origin, (hi - lo) * 0.5);
            let slack = 0.02 + 1.0e-5 * (reduce_max(vmax(vmax(lo, -lo), vmax(hi, -hi))) + reduce_max(vmax(origin, -origin)));
            let reach = |axis: V3| dot(h, vmax(axis, -axis)) + slack * (axis.x.abs() + axis.y.abs() + axis.z.abs());
            let (side, wide) = (dot(c, u), reach(u));
            dot(c, n).abs() <= reach(n) && side - wide < x1 && side + wide > x0
        };
        r.crust.search(&r.faces, may, |_, f| {
            let (da, db, dc) = (dot(f.a - origin, n), dot(f.b - origin, n), dot(f.c - origin, n));
            if (da <= 0.) == (db <= 0.) && (db <= 0.) == (dc <= 0.) { return true; }
            // Exactly two of the edges cross the plane.
            let mut points = [V2::ZERO; 2];
            let mut count = 0;
            for (a, b, h, j) in [(f.a, f.b, da, db), (f.b, f.c, db, dc), (f.c, f.a, dc, da)] {
                if (h <= 0.) != (j <= 0.) { points[count] = flatten(Polygon::crossing(a, b, h, j)); count += 1; }
            }
            let s = Edge::new(points[0], points[1]);
            if s.a.x >= x1 || s.b.x <= x0 || s.b.x <= s.a.x { return true; }
            shell.push(s);
            stops.extend([s.a.x, s.b.x].iter().filter(|&&x| x > x0 && x < x1));
            // The order of shell and panel lines can change only at a
            // corner or where the two segments cross.
            for e in &boundary {
                let (low, high) = (s.a.x.max(e.a.x), s.b.x.min(e.b.x));
                if low >= high { continue; }
                let cross2 = |p: V2, q: V2| p.x as f64 * q.y as f64 - p.y as f64 * q.x as f64;
                let det = cross2(s.b - s.a, e.b - e.a);
                if det == 0. { continue; }
                let x = (s.a.x as f64 + (s.b.x - s.a.x) as f64 * cross2(e.a - s.a, e.b - e.a) / det) as f32;
                if x > low && x < high { stops.push(x); }
            }
            true
        });
        if shell.is_empty() { return 0.; }
        stops.sort_unstable_by(f32::total_cmp);
        let mut crossing: Vec<(f64, usize)> = vec![];
        let mut area = 0f32;
        for s in stops.windows(2) {
            let (left, right) = (s[0], s[1]);
            if right <= left { continue; }
            let (from, to) = (left as f64, right as f64);
            let x = 0.5 * (from + to);
            let mut walls = boundary.iter().filter(|e| e.spans(x));
            let (Some(mut low), Some(mut high)) = (walls.next(), walls.next()) else { continue };
            if low.at(x) > high.at(x) { std::mem::swap(&mut low, &mut high); }
            let (floor, roof) = (low.at(x), high.at(x));
            crossing.clear();
            crossing.extend(shell.iter().enumerate().filter(|(_, e)| e.spans(x)).map(|(i, e)| (e.at(x), i)));
            crossing.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            for pair in crossing.chunks_exact(2) {
                if pair[1].0 <= floor || pair[0].0 >= roof { continue; }
                let bottom = if pair[0].0 < floor { low } else { &shell[pair[0].1] };
                let top = if pair[1].0 > roof { high } else { &shell[pair[1].1] };
                let (a, b) = (bottom.at(from), bottom.at(to));
                let (c, d) = (b.max(top.at(to)), a.max(top.at(from)));
                let (p, q) = (restore(left, a), restore(right, c));
                if c > b { emit(p, restore(right, b), q); }
                if d > a { emit(p, q, restore(left, d)); }
                area += 0.5 * (right - left) * ((c - b) + (d - a)) as f32;
            }
        }
        area
    }

    /// `visit(face, a, b, c)` for the pieces of the rock's skin in one cell.
    pub(crate) fn exterior(r: &StoneRock, base: V3, mut visit: impl FnMut(usize, V3, V3, V3)) {
        let g = &r.grid;
        let (lo, hi) = (base - MARGIN, base + 1. + MARGIN);
        let mut grain = None;
        r.crust.touching(&r.faces, lo, hi, |i, f| {
            let mut p = Polygon::of(&[f.a, f.b, f.c]);
            grain.get_or_insert_with(|| cells::Cell::new(&g.structure.field, base)).exterior(&mut p);
            let p = p.points();
            for j in 2..p.len() { if f.reverse { visit(i, p[0], p[j], p[j - 1]) } else { visit(i, p[0], p[j - 1], p[j]) } }
        });
    }

    /// Occupied volume in cubic pitches, and the area touching each neighbour.
    #[derive(Clone, Copy, Debug, Default)]
    pub struct Atom { pub fill: f32, pub links: [f32; SIDES] }
    /// The volume integral has already clipped all bisectors. Keep the
    /// resulting triangles for the duration of this strike so the flying
    /// fragment and the cavity can emit the very same corners.
    #[derive(Clone, Debug, Default)]
    pub struct Grain { pub atom: Atom, triangles: Vec<Triangle>, end: [u32; SIDES + 1] }
    impl Grain { pub(crate) fn side(&self, side: usize) -> &[Triangle] { &self.triangles[self.end[side] as usize..self.end[side + 1] as usize] } }
    pub type Grains = FastMap<i32, Grain>;

    pub fn measure(r: &StoneRock, base: V3) -> Grain { measure_with(r, base, |_| None) }
    /// `known(side)` can supply the grain on the other side of a bond.
    fn measure_with<'a>(r: &StoneRock, base: V3, known: impl Fn(usize) -> Option<&'a Grain>) -> Grain {
        let g = &r.grid;
        let mut grain = Grain::default();
        let (lo, hi) = (base - MARGIN - 0.001, base + 1.001 + MARGIN);
        let center = g.site(base);
        let near = touching(r, lo, hi);
        if near.is_empty() && !enclosed(r, center) { return grain; }
        let mut six_volume = 0f64;
        if !near.is_empty() { exterior(r, base, |_, a, b, c| six_volume += dot(a - center, cross(b - a, c - a)) as f64); }
        for side in 0..SIDES {
            let area = if let Some(other) = known(side) {
                grain.triangles.extend(other.side(side ^ 1).iter().map(|&[a, b, c]| [a, c, b]));
                other.atom.links[side ^ 1]
            } else { panel(r, &near, base, side, &mut grain.triangles) };
            grain.atom.links[side] = area;
            // The height of the tetrahedra is half the site separation.
            if area > 0. { six_volume += (area * distance(center, g.site(g.step(base, side)))) as f64; }
            grain.end[side + 1] = grain.triangles.len() as u32;
        }
        grain.atom.fill = max(0., (six_volume / 6.) as f32);
        grain
    }
    pub fn nanograms(r: &StoneRock, atom: &Atom) -> i64 {
        let pitch = r.grid.pitch as f64;
        (pitch * pitch * pitch * atom.fill as f64 * r.density as f64 * 1.0e12).round() as i64
    }

    pub(crate) fn surface_vertex(r: &StoneRock, i: usize, q: V3, loose: bool) -> Vertex {
        let f = &r.faces[i];
        let corner = [f.a, f.b, f.c].iter().position(|&p| p == q);
        let mut v = r.original.v[3 * i + corner.unwrap_or(0)];
        if corner.is_none() { v.set_pos(r.grid.world(q * r.grid.pitch)); }
        if loose { v.attrs &= 255; }
        v
    }

    /// Iron-bearing bands cross exposed rock in world space. The same folds
    /// colour the skin and determine grade for individual detached cells.
    pub fn grade(p: V3) -> f32 {
        let seam = p.y + 0.27 * p.x + 0.19 * p.z + 0.062 * (4. * p.x - 2. * p.z).sin();
        0.76 * saturate((0.088 - (seam - 0.53 * (seam / 0.53).round()).abs()) * 38.)
    }
    fn fracture_face(r: &StoneRock, dst: &mut Mesh, base: V3, side: usize, loose: bool, grain: Option<&Grain>) {
        let mut fresh = vec![];
        let triangles = match grain {
            Some(grain) => grain.side(side),
            None => { panel(r, &r.faces, base, side, &mut fresh); &fresh[..] }
        };
        if triangles.is_empty() { return; }
        let g = &r.grid;
        let out = g.frame.direction(g.normal(base, side)) * if loose { 1. } else { -1. };
        let lower = g.texture(if side & 1 == 0 { g.step(base, side) } else { base });
        let salt = r.source as u32 ^ (r.source >> 32) as u32;
        let axis = side as i32 / 2;
        let (layer, grain) = (random2(base.y as i32, axis, salt), random2(lower, axis, salt));
        let first = r.original.v[0];
        let mut color = shade(mix_color(first.albedo, 0xc8c9ce, 0.41), 0.79 + 0.16 * layer + 0.19 * grain);
        if grain > 0.962 { color = mix_color(color, 0xffefd0, 0.37); }
        let attrs = (first.attrs & 255) | if loose { 0 } else { r.anchor << 16 };
        let color = crate::boulders::Rock::broken(&first, color);
        for t in triangles {
            let [p, q, s] = t.map(|p| g.world(p * g.pitch));
            if length_squared(cross(q - p, s - p)) < 1.0e-25 { continue; }
            let tint = if r.anchor != 0 { crate::boulders::Rock::broken(&first, mix_color(color, 0xc25529, grade((p + q + s) / 3.))) } else { color };
            if loose { dst.tri_n(p, q, s, tint, attrs, out) } else { dst.tri_n(p, s, q, tint, attrs, out) }
        }
    }

    pub(crate) fn append_surface(r: &StoneRock, dst: &mut Mesh, id: i32, mask: u32, grain: &Grain) {
        let base = r.grid.base(id);
        exterior(r, base, |i, a, b, c| dst.v.extend([a, b, c].map(|p| surface_vertex(r, i, p, true))));
        for side in 0..SIDES {
            if mask & (1 << side) != 0 {
                fracture_face(r, dst, base, side, true, Some(grain));
            }
        }
    }

    /// Each chip receives its own original exterior and each face where one of
    /// its bonds broke. A neighbouring atom in the same chip hides the seam.
    pub fn chip(r: &StoneRock, ids: &[i32], grains: &Grains) -> Mesh {
        if r.natural && scar_surface::enabled() && let Some(m) = scar_surface::chip(r, ids, grains) { return m; }
        let mut result = Mesh::default();
        let members: FastSet<i32> = ids.iter().copied().collect();
        for &id in ids {
            let base = r.grid.base(id);
            exterior(r, base, |i, a, b, c| result.v.extend([a, b, c].map(|p| surface_vertex(r, i, p, true))));
            for side in 0..SIDES {
                if !members.contains(&r.grid.find(r.grid.step(base, side))) { fracture_face(r, &mut result, base, side, true, grains.get(&id)); }
            }
        }
        result
    }

    /// Bisect a surface only where it intersects a missing atom. Partition
    /// their sparse addresses at the same plane to avoid walking an entire
    /// rock-sized grid. No resampling of previously chipped triangles occurs.
    /// Returns whether any of the surface is missing.
    fn trim(r: &StoneRock, i: usize, p: &Polygon, cells: &mut [V3], dst: &mut Vec<Vertex>) -> bool {
        if p.count() < 3 { return false; }
        let keep = |p: &Polygon, dst: &mut Vec<Vertex>| {
            let p = p.points();
            for j in 2..p.len() { dst.extend([p[0], p[j - 1], p[j]].map(|q| surface_vertex(r, i, q, false))); }
        };
        let g = &r.grid;
        let mut cuboid = shaping::Extents::default();
        for &q in p.points() { cuboid.add(q); }
        let (lo, hi) = (cuboid.lo, cuboid.hi);
        let touches = |q: V3| (q - MARGIN).lt(hi).all() && (q + 1. + MARGIN).gt(lo).all();
        let mut count = 0;
        for k in 0..cells.len() { if touches(cells[k]) { cells.swap(k, count); count += 1; } }
        let cells = &mut cells[..count];
        if cells.is_empty() { keep(p, dst); return false; }
        let mut span = shaping::Extents::default();
        for &q in cells.iter() { span.add(q); }
        let mut plane = None;
        let mut extent = 0f32;
        for k in 0..3 {
            let (a, b, h) = (span.lo[k] - 1., span.hi[k] + 2., hi[k] - lo[k]);
            if h <= extent { continue; }
            let cut = if lo[k] < a { a } else if hi[k] > b { b } else { (0.5 * (lo[k] + hi[k]) + 0.5).floor() };
            if cut > lo[k] && cut < hi[k] { extent = h; plane = Some((k, cut)); }
        }
        if let Some((axis, cut)) = plane {
            // A transverse cell may overlap both search bins.
            let (low, high) = p.divide(axis, cut);
            return trim(r, i, &low, cells, dst) | trim(r, i, &high, cells, dst);
        }
        let mut removed = false;
        let bin = (lo + hi) * 0.5;
        let bin = v3(bin.x.floor(), bin.y.floor(), bin.z.floor());
        for base in std::iter::once(bin).chain((0..SIDES).map(|side| g.step(bin, side))) {
            if !touches(base) { continue; }
            let mut q = p.clone();
            cells::Cell::new(&g.structure.field, base).exterior(&mut q);
            if q.count() >= 3 {
                if cells.contains(&base) { removed = true; } else { keep(&q, dst); }
            }
        }
        removed
    }

    /// Bring the skin up to date with `removed`. After a strike `fresh` has the
    /// newly removed cells, and only the surroundings of those are recut.
    pub fn rebuild(r: &mut StoneRock, fresh: Option<(&[i32], &Grains)>) {
        if r.natural && scar_surface::enabled() {
            return scar_surface::Field::scar(r, fresh.map(|f| f.0));
        }
        let (mut patches, old) = (std::mem::take(&mut r.patches), std::mem::take(&mut r.cavity));
        // Without a record of the earlier damage every cell is new.
        let added = match fresh { Some((ids, _)) if ids.len() + old.len() == r.removed.len() => ids, _ => &r.removed };
        let grains = fresh.map(|f| f.1);
        let rock = &*r;
        let g = &rock.grid;
        patches.resize(rock.faces.len(), None);
        let removed: Vec<V3> = rock.removed.iter().map(|&id| g.base(id)).collect();
        let new: Vec<V3> = added.iter().map(|&id| g.base(id)).collect();
        let jobs = if new.len() < 64 { 1 } else { min(12, patches.len()) };
        striped(&mut patches, jobs, |i, patch| {
            let f = &rock.faces[i];
            let touches = |q: &&V3| (**q - MARGIN).lt(f.hi).all() && (**q + 1. + MARGIN).gt(f.lo).all();
            if !new.iter().any(|q| touches(&q)) { return; }
            let mut cells: Vec<V3> = removed.iter().filter(touches).copied().collect();
            let mut v = vec![];
            *patch = trim(rock, i, &Polygon::of(&[f.a, f.b, f.c]), &mut cells, &mut v).then_some(v);
        });

        // Excavation only removes cells. An existing panel set is still
        // current if none of its former neighbours disappeared.
        let mut stale: FastSet<i32> = added.iter().copied().collect();
        for &q in &new { stale.extend((0..SIDES).map(|side| g.find(g.step(q, side)))); }
        let mut old = old.into_iter().peekable();
        let mut cavity: Vec<Cavity> = rock.removed.iter().map(|&id| old.next_if(|c| c.id == id).unwrap_or(Cavity { id, exposed: u32::MAX, skin: Mesh::default() })).collect();
        striped(&mut cavity, if new.len() < 48 { 1 } else { 12 }, |i, c| {
            if !stale.contains(&c.id) { return; }
            let base = removed[i];
            let exposed = (0..SIDES).filter(|&side| c.exposed >> side & 1 == 1 && rock.holds(g.step(base, side))).fold(0u32, |mask, side| mask | 1 << side);
            if exposed == c.exposed { return; }
            c.exposed = exposed;
            c.skin.v.clear();
            let grain = grains.and_then(|grains| grains.get(&c.id));
            for side in 0..SIDES { if exposed >> side & 1 == 1 { fracture_face(rock, &mut c.skin, base, side, false, grain); } }
        });

        let walls: Vec<&[Vertex]> = cavity.iter().map(|c| &c.skin.v[..]).collect();
        let dst = assemble(rock, &patches, &walls);
        r.skin.v = dst;
        (r.patches, r.cavity) = (patches, cavity);
    }
    /// Original slots first, then everything else.
    pub(crate) fn assemble(rock: &StoneRock, patches: &[Option<Vec<Vertex>>], walls: &[&[Vertex]]) -> Vec<Vertex> {
        let mut dst = rock.original.v.clone();
        dst.reserve(patches.iter().flatten().map(Vec::len).chain(walls.iter().map(|w| w.len())).sum());
        let mut holes = vec![];
        for (i, patch) in patches.iter().enumerate() {
            match patch.as_deref() {
                None => {}
                Some([]) => holes.push(i * 3),
                Some(v) => { dst[i * 3..i * 3 + 3].copy_from_slice(&v[..3]); dst.extend_from_slice(&v[3..]); }
            }
        }
        for w in walls { dst.extend_from_slice(w); }
        // Original slots remain stable. A completely consumed face can
        // receive an exposed inner face. If the whole rock is gone its
        // reserved slots become zero-area triangles with no contact.
        for k in holes {
            if dst.len() > rock.original.v.len() {
                let last = dst.len() - 3;
                dst.copy_within(last.., k);
                dst.truncate(last);
            } else { let v = dst[k]; dst[k + 1..k + 3].fill(v); }
        }
        dst
    }

    /// A blow on the surface, with the outward normal and direction of motion.
    #[derive(Clone, Copy, Debug)]
    pub struct Aim { pub point: V3, pub normal: V3, pub incoming: V3, pub driver: StoneDriver }
    /// The pressure front walks existing mineral bonds. Every visited node
    /// has a concrete occupied volume, and every link has a measured face area.
    pub struct Fracture<'a> {
        r: &'a mut StoneRock,
        aim: Aim,
        pub grains: Grains,
        gone: FastSet<i32>,
        pub freed: Vec<i32>,
        pub wear: Vec<Crack>,
        pub lost: i64,
    }
    impl<'a> Fracture<'a> {
        pub fn aim(point: V3, normal: V3, incoming: V3, driver: StoneDriver) -> Aim { Aim { point, normal, incoming, driver } }
        pub fn new(r: &'a mut StoneRock, aim: Aim) -> Fracture<'a> {
            let wear = r.wear.clone();
            Fracture { r, aim, grains: Grains::default(), gone: FastSet::default(), freed: vec![], wear, lost: 0 }
        }
        fn fresh(&self, id: i32) -> Grain {
            let g = &self.r.grid;
            let base = g.base(id);
            measure_with(self.r, base, |side| self.grains.get(&g.find(g.step(base, side))))
        }
        /// Measure cells that will probably be asked for, side by side. The
        /// result of each depends on the rock alone.
        fn measure_ahead(&mut self, ids: impl Iterator<Item = i32>, most: usize) {
            let ids: Vec<i32> = ids.filter(|id| !self.grains.contains_key(id)).take(most).collect();
            if ids.len() < 8 { return; }
            let mut batch = vec![Grain::default(); ids.len()];
            striped(&mut batch, min(8, ids.len() / 2), |i, grain| *grain = self.fresh(ids[i]));
            self.grains.extend(ids.into_iter().zip(batch));
        }
        fn atom(&mut self, id: i32) -> &Atom {
            if !self.grains.contains_key(&id) { let grain = self.fresh(id); self.grains.insert(id, grain); }
            &self.grains[&id].atom
        }
        fn present(&self, id: i32) -> bool { self.r.contains(id) && !self.gone.contains(&id) }
        fn strength(&self, base: V3) -> f32 {
            let seed = self.r.source as u32 ^ (self.r.source >> 32) as u32;
            0.66 + 0.33 * random2(base.y as i32, base.z as i32 / 5, seed) + 0.35 * random2(self.r.grid.texture(base), 0, seed)
        }
        fn bond(&self, a: V3, side: usize) -> f32 {
            self.r.grid.bond(a, side, self.r.anchor != 0)
        }
        fn first(&mut self) -> Option<i32> {
            let pitch = self.r.grid.pitch;
            let id = self.r.grid.at(self.aim.point - self.aim.normal * (pitch * 0.001));
            if self.present(id) && self.atom(id).fill > CONTACT { return Some(id); }
            // A contact on a lattice corner can belong to any incident
            // cell. Only consider surviving cells touching this point.
            let q = self.r.grid.local(self.aim.point) / pitch;
            let mut best = None;
            let mut gap = 1.0e-5;
            for n in 0..27 {
                let base = v3(q.x.floor() + (n / 9 - 1) as f32, q.y.floor() + (n / 3 % 3 - 1) as f32, q.z.floor() + (n % 3 - 1) as f32);
                let g = &mut self.r.grid;
                let distance = sq(max(0., cells::Cell::new(&g.structure.field, base).outside(q)));
                if distance > gap { continue; }
                let id = g.cell(base);
                if !self.present(id) || self.atom(id).fill <= CONTACT { continue; }
                gap = distance;
                best = Some(id);
            }
            // A smoothed face can pass in front of the first surviving cell.
            if best.is_none() && self.r.natural && scar_surface::enabled() {
                for k in 1..=14 {
                    let id = self.r.grid.at(self.aim.point - self.aim.normal * (pitch * 0.25 * k as f32));
                    if self.present(id) && self.atom(id).fill > CONTACT { return Some(id); }
                }
            }
            best
        }
        fn cost(&mut self, id: i32) -> f32 {
            let Atom { fill, links } = *self.atom(id);
            let g = &self.r.grid;
            let base = g.base(id);
            let holding: f32 = (0..SIDES).filter(|&side| links[side] != 0. && {
                let next = g.step(base, side);
                self.r.holds(next) && !self.gone.contains(&g.find(next))
            }).map(|side| links[side] * self.bond(base, side)).sum();
            // Separation energy is proportional to the faces still bonded.
            // Compressive work scales with the amount of rock inside the cell.
            let tear = holding * sq(g.pitch) * self.r.fracture_energy;
            let crush = fill * sq(g.pitch) * g.pitch * self.r.hardness * 0.009;
            (tear + crush) * self.strength(base)
        }
        fn release(&mut self, id: i32) {
            if let Ok(i) = self.wear.binary_search_by_key(&id, |w| w.atom) { self.wear.remove(i); }
            self.gone.insert(id);
            self.freed.push(id);
            let atom = *self.atom(id);
            self.lost += nanograms(self.r, &atom);
        }
        /// Resistance on the way to a cell, the order in which the front advances.
        fn metric(&self, base: V3) -> f32 {
            let (g, aim) = (&self.r.grid, &self.aim);
            let d = (g.site_center(base) - aim.point) / g.pitch;
            let z = max(0., -dot(d, aim.normal));
            let depth = match aim.driver { StoneDriver::Pick => 0.81, StoneDriver::Axe => 1.9, StoneDriver::Timber => 3.25, StoneDriver::Shot => 14. };
            let tangent = d - aim.incoming * max(0., dot(aim.incoming, d));
            (length_squared(tangent) + sq(z) * depth + 0.35 * sq(dot(g.frame.y, d))) * self.strength(base)
        }
        /// Returns the work spent.
        pub fn propagate(&mut self, joules: f32) -> f32 {
            self.walk::<false>(joules, |_, _, _, _| true)
        }
        /// A speculative walk can yield between grains. It must never dispatch
        /// the normal parallel prefetch or resolve debris for an unfinished cut.
        pub(crate) fn walk<const PREVIEW: bool>(&mut self, joules: f32, mut visit: impl FnMut(&StoneRock, i32, &Grain, bool) -> bool) -> f32 {
            let Some(start) = self.first() else { return 0. };
            // The bits of positive floats sort like their values.
            let mut front = BinaryHeap::from([Reverse((0u32, start))]);
            let mut queued = FastSet::from_iter([start]);
            let mut budget = joules;
            while budget > 0. {
                let Some(Reverse((_, id))) = front.pop() else { break };
                // The next site still comes from the serial priority queue.
                // Measure immutable geometry for a small batch of candidates
                // ahead of it. No work, wear or page addresses change here.
                if !PREVIEW && front.len() >= 16 && !self.grains.contains_key(&id) {
                    self.measure_ahead(std::iter::once(id).chain(front.iter().map(|n| n.0.1)), 64);
                }
                let atom = *self.atom(id);
                if atom.fill <= CONTACT { continue; }
                let history = self.wear.binary_search_by_key(&id, |w| w.atom);
                let needed = max(0., self.cost(id) - history.map_or(0., |i| self.wear[i].joules));
                if needed > budget {
                    if PREVIEW { visit(self.r, id, &self.grains[&id], false); }
                    match history {
                        Ok(i) => self.wear[i].joules += budget,
                        Err(i) => self.wear.insert(i, Crack { atom: id, joules: budget }),
                    }
                    return joules;
                }
                budget -= needed;
                self.release(id);
                if PREVIEW && !visit(self.r, id, &self.grains[&id], true) { break; }
                for side in 0..SIDES {
                    if atom.links[side] <= CONTACT { continue; }
                    let next = self.r.grid.neighbor(id, side);
                    if self.present(next) && queued.insert(next) { front.push(Reverse((self.metric(self.r.grid.base(next)).to_bits(), next))); }
                }
            }
            joules - budget
        }
        /// Release severed islands, then divide everything into fragments.
        pub fn release_pieces(&mut self) -> Vec<Vec<i32>> {
            if self.freed.is_empty() { return vec![]; }
            self.unsupported(&self.freed.clone());
            self.pieces()
        }
        /// Release what only cells that are gone already still held.
        pub fn release_around(&mut self, gone: &[i32]) -> Vec<Vec<i32>> {
            // Most of a long section lies away from what is left.
            let g = &self.r.grid;
            let beside: Vec<i32> = gone.iter().copied().filter(|&id| (0..SIDES).any(|side| {
                let q = g.step(g.base(id), side);
                let next = g.find(q);
                if next < 0 { g.inside(q) } else { self.present(next) }
            })).collect();
            self.measure_ahead(beside.iter().copied(), usize::MAX);
            self.unsupported(&beside);
            self.pieces()
        }
        /// A fragment can be severed without being crushed. Search from every
        /// cell around the hole at once, the smallest search first. Searches
        /// that meet have found one piece. One that runs out of cells has
        /// found an island, which is released. The last one left is the rock
        /// once it has grown larger than any of the islands. Of the rock only
        /// what lies near the hole is looked at.
        fn unsupported(&mut self, gone: &[i32]) {
            /// A piece that takes longer to walk over counts as held. That is
            /// about six kilograms. Larger ones part along a crack instead.
            const LIMIT: usize = 40000;
            #[derive(Default)]
            struct Search { cells: Vec<i32>, open: Vec<i32>, deep: Vec<i32>, done: bool, heavy: bool }
            fn root(up: &mut [usize], mut i: usize) -> usize { while up[i] != i { up[i] = up[up[i]]; i = up[i]; } i }
            let mut all: Vec<Search> = vec![];
            let mut owner: FastMap<i32, usize> = FastMap::default();
            for &id in gone {
                let links = self.atom(id).links;
                for side in 0..SIDES {
                    if links[side] <= CONTACT { continue; }
                    let next = self.r.grid.neighbor(id, side);
                    if !self.present(next) || owner.contains_key(&next) { continue; }
                    owner.insert(next, all.len());
                    all.push(Search { cells: vec![next], open: vec![next], ..Search::default() });
                }
            }
            let mut up: Vec<usize> = (0..all.len()).collect();
            loop {
                let going: Vec<usize> = (0..all.len()).filter(|&i| up[i] == i && !all[i].done).collect();
                // The last search is over once it has grown larger than any
                // island. If the rock has been found already, even the last
                // one has to run its course.
                let most = (0..all.len()).filter(|&i| up[i] == i && all[i].done).map(|i| if all[i].heavy { usize::MAX } else { all[i].cells.len() }).max().unwrap_or(0);
                if going.is_empty() || going.len() == 1 && all[going[0]].cells.len() > most { break; }
                let least = going.iter().map(|&i| all[i].cells.len()).min().unwrap();
                let mut front: Vec<(usize, i32, bool)> = vec![];
                for i in going {
                    let s = &mut all[i];
                    if s.cells.len() > 2 * least { continue; }
                    if s.cells.len() > LIMIT { (s.done, s.heavy) = (true, true); continue; }
                    // A deep cell surely holds the six nearest. Whether it
                    // also holds the others only matters if that leads nowhere.
                    let (open, late) = (std::mem::take(&mut s.open), !s.deep.is_empty());
                    if !open.is_empty() { front.extend(open.into_iter().map(|id| (i, id, !self.grains.contains_key(&id) && self.deep(id)))); }
                    else if late { front.extend(std::mem::take(&mut s.deep).into_iter().map(|id| (i, id, false))); }
                    else { s.done = true; }
                }
                self.measure_ahead(front.iter().filter(|f| !f.2).map(|f| f.1), 4096);
                for (i, id, deep) in front {
                    let mut i = root(&mut up, i);
                    let links = if deep { all[i].deep.push(id); None } else { Some(self.atom(id).links) };
                    for side in 0..if deep { 6 } else { SIDES } {
                        if links.is_some_and(|l| l[side] <= CONTACT) { continue; }
                        let next = self.r.grid.neighbor(id, side);
                        if !self.present(next) { continue; }
                        let Some(&other) = owner.get(&next) else {
                            owner.insert(next, i);
                            all[i].cells.push(next);
                            all[i].open.push(next);
                            continue;
                        };
                        let j = root(&mut up, other);
                        if i == j { continue; }
                        let (keep, gone) = if all[i].cells.len() >= all[j].cells.len() { (i, j) } else { (j, i) };
                        let g = std::mem::take(&mut all[gone]);
                        let k = &mut all[keep];
                        k.cells.extend(g.cells);
                        k.open.extend(g.open);
                        k.deep.extend(g.deep);
                        k.heavy |= g.heavy;
                        k.done = k.heavy;
                        up[gone] = keep;
                        i = keep;
                    }
                }
            }
            let mut islands: Vec<Vec<i32>> = vec![];
            let mut rock = false;
            for (i, s) in all.into_iter().enumerate() {
                if up[i] != i { continue; }
                if s.done && !s.heavy { islands.push(s.cells); } else { rock = true; }
            }
            // What is left of a small rock can be walked over to the end.
            if !rock && let Some(k) = (0..islands.len()).max_by_key(|&k| (islands[k].len(), Reverse(k))) { islands.remove(k); }
            for mut cells in islands {
                cells.sort_unstable();
                for id in cells { if self.atom(id).fill > 0. { self.release(id); } }
            }
        }
        /// Whether a cell lies so deep that no skin of the rock passes through
        /// it. It is whole then, and holds on to all of its neighbours.
        fn deep(&self, id: i32) -> bool {
            let base = self.r.grid.base(id);
            let mut clear = true;
            self.r.crust.search(&self.r.faces, |a, b| !a.gt(base + 1. + MARGIN).any() && !b.lt(base - MARGIN).any(), |_, f| {
                clear = !f.touches(base - MARGIN, base + 1. + MARGIN);
                clear
            });
            clear && enclosed(self.r, self.r.grid.site(base))
        }
        /// Connected groups of released cells.
        fn pieces(&self) -> Vec<Vec<i32>> {
            let g = &self.r.grid;
            let mut groups = vec![];
            let mut taken = FastSet::default();
            for &start in &self.freed {
                if !taken.insert(start) { continue; }
                let mut part = vec![start];
                let mut at = 0;
                while at < part.len() {
                    let id = part[at];
                    at += 1;
                    let (atom, base) = (&self.grains[&id].atom, g.base(id));
                    for side in 0..SIDES {
                        let area = atom.links[side];
                        if area <= CONTACT { continue; }
                        let q = g.step(base, side);
                        let next = g.find(q);
                        if !self.gone.contains(&next) || taken.contains(&next) { continue; }
                        let lower = if side & 1 == 0 { q } else { base };
                        // Weak bedding planes split most readily. A very
                        // thin edge sliver travels with the bonded neighbour.
                        let cohesion = 0.43 * sq(self.bond(base, side)) * self.strength(lower) * area.sqrt();
                        let load = random2(g.texture(lower), side as i32 / 2, self.r.source as u32);
                        if load > cohesion && min(atom.fill, self.grains[&next].atom.fill) > 0.002 { continue; }
                        taken.insert(next);
                        part.push(next);
                    }
                }
                groups.push(part);
            }
            groups
        }
    }
}
