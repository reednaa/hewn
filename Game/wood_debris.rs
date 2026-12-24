pub use crate::bed::*;
pub use crate::branch_strain::BranchStrain;
pub use crate::kerf::*;
pub use crate::plant_sweep::*;
pub use crate::stone_contact::*;
pub use crate::vertex_runs::*;
use crate::error::FastSet;
use crate::work_ranges::{Shared, work_ranges};

/// The surroundings of loose fragments. The bed and the wind are optional.
pub trait DebrisWorld: TimberWorld {
    /// The same surfaces frozen for one flight pass, readable by every worker.
    type Still<'a>: TimberWorld + Sync where Self: 'a;
    fn still(&self) -> Self::Still<'_>;
    /// Current time of the wind over the meadow.
    fn wind_clock(&self) -> Option<f32> { None }
    /// Changes whenever the soil has moved.
    fn bed_revision(&self) -> Option<i32> { None }
    /// Lets settled fragments ignore edits in distant patches.
    fn soil(&self) -> Option<&Bed> { None }
}
/// `DebrisWorld::Still` for any world which is already safe to share.
pub struct Still<'a, W: ?Sized>(pub &'a W);
impl<W: TimberWorld + ?Sized> TimberWorld for Still<'_, W> {
    #[inline(always)] fn surface_ceiling(&self, p: V2, r: f32) -> Option<f32> { self.0.surface_ceiling(p, r) }
    #[inline(always)] fn ground(&self, x: f32, z: f32) -> f32 { self.0.ground(x, z) }
    #[inline(always)] fn stone_contact(&self) -> Option<&StoneContact> { self.0.stone_contact() }
    #[inline(always)] fn anchor_shift(&self, anchor: u32) -> f32 { self.0.anchor_shift(anchor) }
    fn timber_solids(&self, p: V3, radius: f32, add: &mut dyn FnMut(V3, V3, f32, i32)) { self.0.timber_solids(p, radius, add) }
}

/// A chip is a connected set of excised wood cells. Its shape, identity and
/// mass never change during flight, settlement or a terrain edit.
#[derive(Clone, Default, Debug)]
pub struct WoodChip {
    pub fracture:crate::fracture::FractureState,
    pub shape: Mesh,
    pub pose: shaping::Frame,
    pub origin: u64,
    pub uid: u32,
    pub atoms: Vec<i32>,
    /// Centres in shape coordinates for flakes whose parent grid can disappear.
    pub source_sites: Vec<V3>,
    pub milligrams: i32,
    pub matter: Composition,
    pub cell_seed: u32,
    pub cell_origin: V3,
    pub velocity: V3, pub omega: V3,
    pub age: f32,
    /// How far the litter has taken it in, below the surface it landed on.
    pub buried: f32,
    pub settled: bool,
    pub foliage: bool, pub crushed: bool, pub mineral: bool,
}

/// Contact data derived from the shape. `first..end` are its unique corners.
#[derive(Clone, Copy, Debug)]
struct Geometry { center: V3, inverse: V3, radius: f32, first: u32, end: u32 }
impl Geometry {
    #[inline(always)] fn corners<'a>(&self, all: &'a [V3]) -> &'a [V3] { &all[self.first as usize..self.end as usize] }
}

#[derive(Clone, Debug)]
pub struct WoodDebris {
    pub chips: Vec<WoodChip>,
    pub landed: Mesh,
    blocks:Vec<(usize,i32)>,
    pub natural: usize,
    pub revision: i32,
    /// Changes only if an existing vertex can have moved.
    /// Between rebuilds landed geometry only ever grows at its tail.
    pub generation: i32,
    cache: Vec<Geometry>,
    corners: Vec<V3>,
    flying: Vec<usize>,
    patch_versions: Vec<i32>,
    last_bed: i32,
}
impl Default for WoodDebris {
    fn default() -> Self {
        WoodDebris { blocks:vec![],chips: vec![], landed: Mesh::default(), natural: 0, revision: 0, generation: 0, cache: vec![], corners: vec![],
            flying: vec![], patch_versions: vec![], last_bed: -1 }
    }
}

fn rotate(f: &mut shaping::Frame, speed: V3, dt: f32) {
    let magnitude = length(speed);
    if magnitude < 1.0e-7 { return; }
    let axis = speed / magnitude;
    let (s, c) = (magnitude * dt).sin_cos();
    let turn = |p: V3| p * c + cross(axis, p) * s + axis * (dot(axis, p) * (1. - c));
    f.x = unit(turn(f.x));
    f.z = unit(cross(f.x, turn(f.y)));
    f.y = cross(f.z, f.x);
}
fn append_poses(mesh: &mut Mesh, chips: &[WoodChip], ids: &[usize]) {
    append_runs(mesh, ids.len(), |i| chips[ids[i]].shape.v.len(), |i| {
        let c = &chips[ids[i]];
        shaping::rigid_vertices(&c.shape.v, c.pose)
    });
}

impl WoodDebris {
    /// The initial leaf litter uses the same support as a falling leaf.
    /// Rebuild once after every rock has been generated.
    pub fn ground_litter<W: TimberWorld + ?Sized>(&mut self, w: &W) {
        self.natural = self.chips.len();
        if self.natural == 0 { return; }
        let y = |q: V3| wood_support(w, q.x, q.z);
        for c in &mut self.chips {
            let p = c.pose.origin;
            let d = 0.034f32;
            let n = unit(v3(y(p - X * d) - y(p + X * d), 2. * d, y(p - Z * d) - y(p + Z * d)));
            c.pose = shaping::along(p, unit(n + Y * 0.24));
            let rise = c.shape.v.iter().map(|v| { let q = c.pose.point(v.pos()); y(q) - q.y }).fold(f32::NEG_INFINITY, f32::max);
            c.pose.origin.y += rise + 0.00012;
        }
        self.rebuild();
    }
    pub(crate) fn slab_center(&self, index: usize) -> Option<V3> { self.cache.get(index).map(|g| g.center) }
    /// Prefer a palm-sized or larger section over the grit resting on
    /// its surface. The landing index avoids a scan of every flake.
    pub(crate) fn aimed_slab(&self, eye: Eye, reach: f32, visible: impl Fn(V3) -> bool) -> Option<usize> {
        let forward = eye.forward();
        let mut best = f32::INFINITY;
        let mut found = None;
        for &(i, _) in &self.blocks {
            let g = &self.cache[i];
            let center = self.chips[i].pose.point(g.center);
            let d = center - eye.p;
            let along = dot(d, forward);
            if along <= 0. || along > reach { continue; }
            let distance = length(d - forward * along);
            if distance > g.radius.clamp(0.043, 0.12) { continue; }
            let score = distance + along * 0.015;
            if score < best && visible(center) {
                best = score;
                found = Some(i);
            }
        }
        found
    }
    pub fn solid_revision(&self) -> i32 {
        if self.blocks.is_empty() { 0 } else { self.revision + 1 }
    }
    pub fn solid_faces(&self, lo: V3, hi: V3, add: &mut dyn FnMut(&Mesh, i32, i32, Impact, i32)) {
        for &(i, first) in &self.blocks {
            let c = &self.chips[i];
            let g = &self.cache[i];
            let p = c.pose.point(g.center);
            if !(p - g.radius).gt(hi).any() && !(p + g.radius).lt(lo).any() {
                add(&self.landed, first, first + c.shape.v.len() as i32, Impact::Fragment, i as i32);
            }
        }
    }
    pub fn launch(&mut self, chip: WoodChip) {
        self.revision += chip.settled as i32;
        self.chips.push(chip);
        self.prepare(self.chips.len() - 1);
    }
    #[inline] pub fn active(&self) -> usize { self.flying.len() }
    pub fn rebuild(&mut self) {
        self.generation += 1;
        self.revision += 1;
        self.blocks.clear();
        self.landed.v.clear();
        self.flying.clear();
        self.cache.clear();
        self.corners.clear();
        self.cache.reserve(self.chips.len());
        for i in 0..self.chips.len() { self.prepare(i); }
    }
    /// The chips are public. Catch up after a restore or a removal.
    /// `chips` is open to its owner, who may have replaced them. Workers rely
    /// on `flying` naming each chip once.
    fn synchronize(&mut self) {
        if self.cache.len() != self.chips.len() || !self.flying.is_sorted_by(|a, b| a < b) { self.rebuild(); }
    }
    /// Indices of the pieces in flight, ascending.
    pub fn airborne(&self) -> &[usize] { &self.flying }
    pub fn tick<W: DebrisWorld + ?Sized>(&mut self, world: &W, dt: f32) {
        let _debris = crate::profile::Phase::Debris.begin();
        if !(dt > 0.) || !dt.is_finite() { return; }
        self.synchronize();
        if let Some(revision) = world.bed_revision().filter(|&r| r != self.last_bed) {
            if self.last_bed >= 0 && !self.landed.v.is_empty() { self.resettle(world); }
            if let Some(bed) = world.soil() {
                self.patch_versions.clear();
                self.patch_versions.extend(bed.patches.iter().map(|p| p.revision));
            }
            self.last_bed = revision;
        }
        if self.flying.is_empty() { return; }
        let dt = min(dt, 0.5);
        let steps = clamp((dt * 120. - 0.0001).ceil() as i32, 1, 60);
        let h = dt / steps as f32;
        // A flight pass reads a frozen terrain surface. Each job owns
        // distinct chip states. Merge landings strictly in input order.
        // The last few splinters often carry the largest contact meshes.
        // Shrink blocks as the cloud settles so one worker doesn't inherit
        // the whole collision pass while other cores are idle.
        let block = self.flying.len().div_ceil(32).clamp(8, 48);
        let (clock, still) = (world.wind_clock(), world.still());
        {
            let chips = Shared::new(&mut self.chips);
            let (flying, cache, corners) = (&self.flying, &self.cache, &self.corners);
            let advance_block = |job: usize| for &id in &flying[job * block..flying.len().min((job + 1) * block)] {
                // SAFETY: `synchronize` verified that `flying` is strictly ascending.
                let chip = unsafe { chips.at(id) };
                // During free flight every rotation stays within the fitted
                // radius. Wind-driven leaves have no ballistic guarantee.
                use crate::adaptive::{flight,level,Level};
                let g=&cache[id];
                let gap = if !chip.foliage && steps>1 && dt<=1./30. && !crate::scheduler::config().reference {
                    flight(&still,chip.pose.point(g.center),chip.velocity,1.8*g.radius+0.002,dt)
                } else { None };
                let detail=level(chip.settled,false,gap,0.);
                if detail==Level::Sleeping { continue; }
                for _ in 0..steps {
                    if chip.settled { break; }
                    advance(&still, clock, chip, g, g.corners(corners), h, detail==Level::Aggregate);
                }
            };
            let jobs = flying.len().div_ceil(block);
            if jobs >= 4 { work_ranges(jobs, advance_block); } else { (0..jobs).for_each(advance_block); }
        }
        // The archive stores chip order, not the frame on which each one
        // landed. Merge new arrivals into that same order so equal-distance
        // slab picks and swept hits have the same tie break after a reload.
        let Some(&start) = self.flying.iter().find(|&&i| self.chips[i].settled) else { return };
        let mut added = 0;
        self.flying.retain(|&id| {
            let chip = &self.chips[id];
            if chip.settled { added += chip.shape.v.len(); }
            !chip.settled
        });
        let resting: Vec<_> = (start..self.chips.len()).filter(|&i|self.chips[i].settled).collect();
        let suffix = resting.iter().map(|&i| self.chips[i].shape.v.len()).sum::<usize>() - added;
        if suffix > 0 {
            self.generation += 1;
            self.landed.v.truncate(self.landed.v.len() - suffix);
        }
        self.blocks.truncate(self.blocks.partition_point(|&(i,_)|i < start));
        self.append_resting(&resting);
        self.revision += 1;
    }
    /// A newly opened rock face can remove support without any soil
    /// revision. Recheck only fragments whose footprints overlap the scar.
    pub fn rock_changed<W: TimberWorld + ?Sized>(&mut self, w: &W, low: V2, high: V2) {
        self.synchronize();
        let mut changed = false;
        for (c, g) in self.chips.iter_mut().zip(&self.cache).filter(|(c, _)| c.settled) {
            let q = c.pose.point(g.center).xz();
            if (q + g.radius).lt(low).any() || (q - g.radius).gt(high).any() { continue; }
            if lift(w, &c.pose, g.center, g.corners(&self.corners)) - c.buried < -0.00015 { c.settled = false; changed = true; }
        }
        if changed { self.refresh_poses(); }
    }
    /// Only the triangles touched by the moving sole, edge or projectile
    /// receive momentum. A kick wakes the same settled object in place.
    pub fn brush(&mut self, sweep: &mut PlantSweep) {
        if self.chips.is_empty() || sweep.path.is_empty() || sweep.energy <= sweep.spent { return; }
        self.synchronize();
        let mut changed = false;
        for (c, g) in self.chips.iter_mut().zip(&self.cache).filter(|(c, _)| c.settled && c.milligrams > 0) {
            if c.mineral && c.cell_seed == 0 && c.atoms.len() >= 512 {continue}
            let center = c.pose.point(g.center);
            if !sweep.near(center - g.radius, center + g.radius) { continue; }
            let mut hit = SweepHit::default();
            for t in c.shape.v.chunks_exact(3) {
                sweep.triangle(c.pose.point(t[0].pos()), c.pose.point(t[1].pos()), c.pose.point(t[2].pos()), &mut hit);
            }
            if !hit.valid() { continue; }
            let kg = c.milligrams as f32 * 1.0e-6;
            let speed = length(hit.velocity);
            let work = min(0.5 * kg * sq(speed), sweep.energy - sweep.spent);
            if work <= kg * 0.012 { continue; }
            let (limit, hop) = if c.foliage { (0.51f32, 0.62f32) } else { (0.26, 0.39) };
            let shove = up(hit.velocity.xz(), max(0.13 * speed, hit.velocity.y));
            let v = 4.6f32.min(limit.min(0.011 / (0.011 + kg)) * speed).min((work / kg).sqrt());
            if v < 0.1 { continue; }
            c.velocity = unit(shove + Y * (speed * hop)) * v;
            c.omega = cross(hit.point - center, c.velocity) / max(0.000008, sq(g.radius));
            if length_squared(c.omega) > sq(60.) { c.omega = unit(c.omega) * 60.; }
            sweep.spent += kg * v * v;
            c.age = 0.;
            c.buried = 0.;
            c.settled = false;
            changed = true;
        }
        if changed { self.refresh_poses(); }
    }
    pub fn draw(&self, moving: &mut Mesh, look: Option<crate::slicing::Look>) {
        if look.is_none() { return append_poses(moving, &self.chips, &self.flying); }
        for (i, c) in self.flying.iter().map(|&i| (i, &self.chips[i])) { crate::opened::moving(look, moving, &c.pose, hash32(i as u32), |g| shaping::rigid(g, &c.shape, &c.pose)); }
    }

    fn prepare(&mut self, id: usize) {
        let chip = &self.chips[id];
        let bounds = shaping::bounds(&chip.shape);
        // Diagonal box inertia per unit mass. A chip has no interacting
        // neighbour during this solve, so its mass cancels in the impulse.
        let square = bounds.size() * bounds.size();
        let axis = v3(square.y + square.z, square.x + square.z, square.x + square.y);
        let mut center = if chip.foliage { bounds.mid() } else { kerf::center(&chip.shape) };
        if !treeparts::finite(center) || center.lt(bounds.lo).any() || center.gt(bounds.hi).any() { center = bounds.mid(); }
        // A connected chip repeats each grid corner in several triangles.
        // Only one copy is needed by the contact solver.
        let first = self.corners.len();
        let mut seen = FastSet::default();
        self.corners.extend(chip.shape.v.iter().filter(|v| seen.insert([v.x.to_bits(), v.y.to_bits(), v.z.to_bits()])).map(|v| v.pos() - center));
        let radius2 = self.corners[first..].iter().map(|&p| length_squared(p)).fold(0., f32::max);
        self.cache.push(Geometry { center, inverse: V3::splat(12.) / vmax(axis, V3::splat(1.0e-9)), radius: radius2.sqrt(),
            first: first as u32, end: self.corners.len() as u32 });
        if chip.settled {
            if chip.mineral && chip.cell_seed == 0 && chip.atoms.len() >= 512 {self.blocks.push((id,self.landed.v.len() as i32))}
            shaping::rigid(&mut self.landed, &chip.shape, &chip.pose); }
        else { self.flying.push(id); }
    }
    fn resettle<W: DebrisWorld + ?Sized>(&mut self, w: &W) {
        let mut changed = false;
        let (soil, still) = (w.soil(), w.still());
        // Every chip is measured against the same frozen ground. Then all of
        // them move in their own order.
        let measure = |chip: &WoodChip, g: &Geometry| -> Option<f32> {
            // Only changed terrain tiles can disturb settled chips.
            // Include neighbouring irregular cells along tile seams.
            if let Some(b) = soil.filter(|b| b.terrain.is_some()) {
                let p = chip.pose.point(g.center).xz();
                // A rock's anchor can lie beyond the chip's footprint.
                // Include any stone in these bins, even after it sank.
                if b.revision > self.last_bed && !b.changed_near(p, g.radius, self.last_bed)
                    && !near_stone(&still, up(p, f32::MIN), g.radius + 0.001) { return None; }
            } else if let Some(b) = soil {
                let center = chip.pose.point(g.center);
                let r = g.radius;
                if center.x + r < Bed::X0 || center.x - r > Bed::X1 || center.z + r < Bed::Z0 || center.z - r > Bed::Z1 { return None; }
                let (span, r) = (Bed::PITCH * Bed::TILE as f32, r + Bed::PITCH * 2.);
                let tiles = |x: f32, x0: f32, n: i32| {
                    let at = |x: f32| clamp(((x - x0) / span) as i32, 0, n - 1);
                    at(x - r)..=at(x + r)
                };
                let touched = tiles(center.z, Bed::Z0, Bed::DOWN).any(|j| tiles(center.x, Bed::X0, Bed::ACROSS).any(|k| {
                    let slot = (j * Bed::ACROSS + k) as usize;
                    self.patch_versions.get(slot) != Some(&b.patches[slot].revision)
                }));
                if !touched { return None; }
            }
            Some(lift(&still, &chip.pose, g.center, g.corners(&self.corners)) - chip.buried)
        };
        let settled: Vec<usize> = (0..self.chips.len()).filter(|&i| self.chips[i].settled).collect();
        let mut rise = vec![None; settled.len()];
        const BLOCK: usize = 64;
        let out = Shared::new(&mut rise);
        let run = |job: usize| for k in job * BLOCK..settled.len().min((job + 1) * BLOCK) {
            let i = settled[k];
            // SAFETY: each index belongs to one block.
            *unsafe { out.at(k) } = measure(&self.chips[i], &self.cache[i]);
        };
        let jobs = settled.len().div_ceil(BLOCK);
        if jobs >= 4 && !crate::scheduler::config().reference { work_ranges(jobs, run); } else { (0..jobs).for_each(run); }
        for (i, dy) in settled.into_iter().zip(rise) {
            let Some(dy) = dy.filter(|dy| dy.abs() > 0.0015) else { continue };
            let chip = &mut self.chips[i];
            if dy < 0. { chip.settled = false; } else { chip.pose.origin.y += dy; }
            changed = true;
        }
        if changed { self.refresh_poses(); }
    }
    /// Let the pieces that `keep` refuses go. The others keep their contact data.
    pub(crate) fn weather(&mut self, mut keep: impl FnMut(usize, &mut WoodChip) -> Option<bool>) {
        self.synchronize();
        let (mut changed, mut at, mut fate) = (false, 0, Vec::with_capacity(self.chips.len()));
        self.chips.retain_mut(|c| {
            let answer = keep(at, c);
            at += 1;
            changed |= answer.is_some();
            fate.push(answer.unwrap_or(true));
            *fate.last().unwrap()
        });
        let mut fate = fate.into_iter();
        self.cache.retain(|_| fate.next().unwrap());
        if changed { self.refresh_poses(); }
    }
    /// A moved support can change the pose of a resting chip. Its material
    /// corners, inertia and mass are unchanged and remain reusable.
    fn refresh_poses(&mut self) {
        self.revision += 1;
        self.generation += 1;
        self.landed.v.clear();
        let (resting, flying): (Vec<_>, Vec<_>) = (0..self.chips.len()).partition(|&i| self.chips[i].settled);
        self.flying = flying;
        self.blocks.clear();
        self.append_resting(&resting);
    }
    fn append_resting(&mut self, resting:&[usize]) {
        let mut first=self.landed.v.len() as i32;
        for &i in resting {
            let c=&self.chips[i];
            if c.mineral && c.cell_seed==0 && c.atoms.len()>=512 { self.blocks.push((i,first)); }
            first+=c.shape.v.len() as i32;
        }
        append_poses(&mut self.landed, &self.chips, resting);
    }
}

fn lift<W: TimberWorld + ?Sized>(w: &W, pose: &shaping::Frame, center: V3, corners: &[V3]) -> f32 {
    let center = pose.point(center);
    corners.iter().map(|&corner| {
        let p = center + pose.direction(corner);
        wood_support(w, p.x, p.z) - p.y
    }).fold(f32::NEG_INFINITY, f32::max)
}

/// Integrate wind pressure over both sides of a folded sheet. A leaf falling
/// edge-on offers less area. Unequal pressure on the two halves also changes
/// its angular speed. `inverse` is the inverse inertia per unit mass.
#[allow(clippy::too_many_arguments)]
pub(crate) fn sail(shape: &Mesh, f: &shaping::Frame, center: V3, radius: f32, inverse: V3, mass: f32, wind: V3, velocity: &mut V3, omega: &mut V3, dt: f32) {
    let local = BranchStrain::local;
    let (flow, spin) = (local(f, wind - *velocity), local(f, *omega));
    let (mut force, mut moment) = (V3::ZERO, V3::ZERO);
    for v in shape.v.chunks_exact(3) {
        let (a, b, d) = (v[0].pos() - center, v[1].pos() - center, v[2].pos() - center);
        let mut n = cross(b - a, d - a);
        let twice = length(n);
        if twice <= 1.0e-10 { continue; }
        n /= twice;
        let lever = (a + b + d) * (1. / 3.);
        let vel = flow - cross(spin, lever);
        let speed = dot(n, vel);
        let load = (n * (speed * speed.abs()) + vel * (0.052 * length(vel))) * (0.30625 * twice);
        force += load;
        moment += cross(lever, load);
    }
    let (dv, dw) = (force * (dt / mass), moment * inverse * (dt / mass));
    let limit = max(0.015, length(flow) + radius * length(spin));
    let rate = max(length(dv), length(dw) * radius);
    let fraction = limit / (limit + rate);
    *velocity += f.direction(dv) * fraction;
    *omega = (*omega + f.direction(dw) * fraction) * (-dt * 2.34).exp();
}

fn advance<W: TimberWorld + ?Sized>(w: &W, clock: Option<f32>, c: &mut WoodChip, m: &Geometry, corners: &[V3], dt: f32, clear:bool) {
    c.age += dt;
    let local = BranchStrain::local;
    if c.foliage {
        let p = c.pose.point(m.center);
        let wind = plant_wind(p, clock.unwrap_or(c.age), p.y - w.ground(p.x, p.z) - m.radius);
        sail(&c.shape, &c.pose, m.center, m.radius, m.inverse, c.milligrams as f32 * 1.0e-6, wind, &mut c.velocity, &mut c.omega, dt);
    }
    let center = c.pose.point(m.center) + (c.velocity - Y * (4.905 * dt)) * dt;
    c.velocity.y -= 9.81 * dt;
    rotate(&mut c.pose, c.omega, dt);
    let f = &mut c.pose;
    f.origin = center - f.direction(m.center);

    if clear { return; }
    let stone = near_stone(w, center, m.radius + 0.001);
    if !stone && center.y - w.ground(center.x, center.z) > 1.8 * m.radius + 0.001 { return; }
    let d = clamp(m.radius, 0.009, 0.052);
    let dx = w.ground(center.x - d, center.z) - w.ground(center.x + d, center.z);
    let dz = w.ground(center.x, center.z - d) - w.ground(center.x, center.z + d);
    let mut n = unit(v3(dx, 2. * d, dz));
    let mut contact = V3::ZERO;
    let mut depth = f32::NEG_INFINITY;
    if stone {
        // A chip can straddle two stone faces or hit one side before
        // its centre clears the edge. Use the actual contacting corner.
        let soil = n;
        for &corner in corners {
            let p = center + f.direction(corner);
            let mut face = soil;
            let overlap = (wood_support_n(w, p.x, p.z, &mut face) - p.y) * face.y;
            if overlap > depth { depth = overlap; contact = corner; n = face; }
        }
        if depth < -0.0001 { return; }
        f.origin += n * depth;
    } else {
        let direction = local(f, n);
        let mut least = f32::INFINITY;
        for &q in corners {
            let h = dot(direction, q);
            if h < least { least = h; contact = q; }
        }
        let p = center + f.direction(contact);
        depth = w.ground(p.x, p.z) - p.y;
        if depth < -0.0001 { return; }
        f.origin.y += depth;
    }
    let f = *f;
    let direction = local(&f, n);

    // Distribute the impulse over the contacting face as it rolls flat.
    // Solving a single corner forever would drive a spurious spin.
    let mut patch = [V3::ZERO; 8];
    patch[0] = f.direction(contact);
    let mut count = 1;
    let skin = dot(direction, contact) + min(m.radius * 0.53, depth + 0.00032);
    // Keep the most widely separated supporting corner even on a
    // long splinter with many coplanar samples at one end. Taking
    // the first eight in mesh order can sustain a false rocking mode.
    let mut spread = 0f32;
    for &q in corners {
        if dot(q, direction) > skin || q == contact { continue; }
        let distance = length_squared(q - contact);
        if count < 8 { patch[count] = f.direction(q); count += 1; }
        else if distance > spread { patch[7] = f.direction(q); }
        spread = max(spread, distance);
    }
    let inv = |t: V3| f.direction(local(&f, t) * m.inverse);
    let effective = |arm: V3, axis: V3| { let lever = cross(arm, axis); 1. + dot(lever, inv(lever)) };
    let mut total = 0f32;
    for pass in 0..if count > 1 { 3 } else { 1 } {
        for &arm in &patch[..count] {
            let strike = dot(n, c.velocity + cross(c.omega, arm));
            if strike >= 0. { continue; }
            let restitution = if pass == 0 && strike < -0.49 { 0.23f32 } else { 0. };
            let j = -(1. + restitution) * strike / effective(arm, n);
            total += j;
            let mut apply = |j: V3| { c.velocity += j; c.omega += inv(cross(arm, j)); c.velocity + cross(c.omega, arm) };
            let mut tangent = apply(n * j);
            tangent -= n * dot(tangent, n);
            let speed = length(tangent);
            if speed > 1.0e-7 {
                let right = tangent / speed;
                apply(-right * min(0.76 * j, speed / effective(arm, right)));
            }
        }
    }
    let roll = m.radius * length(c.omega);
    c.omega *= max(0., 1. - 0.57 * total / (roll + 0.001));
    let energy = length_squared(c.velocity) + sq(m.radius) * length_squared(c.omega);
    if energy < 0.011 && n.y > 0.64 {
        c.pose.origin.y += lift(w, &c.pose, m.center, corners);
        (c.velocity, c.omega) = (V3::ZERO, V3::ZERO);
        c.settled = true;
    }
}
