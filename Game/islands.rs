//! Timber islands solve against immutable surfaces and private peer
//! coordinates before earlier bodies commit. Keep
//! the original pose and velocities visible to peers until its turn. A new
//! contact, impulse, displaced surface or failure invalidates the prediction.
use crate::forest::*;
use crate::work_ranges::{Shared, work_each};
use shaping::Frame;

use std::cell::Cell;

/// Record the actual footprint of the collision and crown queries, including
/// deflected tips. A stone's anchor can be distant from the touched face, so
/// anchor reads conservatively depend on the whole bed.
struct Reads<'a, W> {
    surface: &'a W,
    low: Cell<V2>,
    high: Cell<V2>,
    anchor: Cell<bool>,
}
impl<W: TimberWorld> Reads<'_, W> {
    fn include(&self, p: V2) {
        self.low.set(vmin(self.low.get(), p));
        self.high.set(vmax(self.high.get(), p));
    }
}
impl<W: TimberWorld> TimberWorld for Reads<'_, W> {
    fn ground(&self, x: f32, z: f32) -> f32 {
        self.include(v2(x, z));
        self.surface.ground(x, z)
    }
    fn surface_ceiling(&self, p: V2, r: f32) -> Option<f32> {
        let h = self.surface.surface_ceiling(p, r)?;
        self.include(p - r);
        self.include(p + r);
        Some(h)
    }
    fn stone_contact(&self) -> Option<&StoneContact> {
        self.surface.stone_contact()
    }
    fn anchor_shift(&self, id: u32) -> f32 {
        self.anchor.set(true);
        self.surface.anchor_shift(id)
    }
    fn timber_solids(&self, p: V3, r: f32, add: &mut dyn FnMut(V3, V3, f32, i32)) {
        self.surface.timber_solids(p, r, add)
    }
}

#[derive(Clone, Copy, Default)]
struct Joint {
    angle: V3,
    rate: V3,
    prior: V3,
    peak: V3,
    incident: V3,
    span: f32,
    weight: f32,
    inverse: f32,
    pivot: V3,
    deformation: Frame,
}

#[derive(Clone, Default)]
struct Motion {
    pose: Frame,
    velocity: V3,
    omega: V3,
    quiet: f32,
    rest: crate::timber_dynamics::Rest,
    disturbed: bool,
    joints: Vec<Joint>,
}
impl Motion {
    // Exchange only mutable coordinates. Inertia, contact skins, bond limits
    // and immutable material grids stay where they were fitted. Hit records
    // are per-solve output and are overwritten by a retry before use.
    fn exchange(&mut self, p: &mut Downwood) {
        use std::mem::swap;
        swap(&mut self.pose, &mut p.pose);
        let m = &mut p.motion;
        swap(&mut self.velocity, &mut m.velocity);
        swap(&mut self.omega, &mut m.omega);
        swap(&mut self.quiet, &mut m.quiet);
        swap(&mut self.rest, &mut m.rest);
        swap(&mut self.disturbed, &mut m.disturbed);
        for (j, b) in self.joints.iter_mut().zip(&mut m.branches.bends) {
            swap(&mut j.angle, &mut b.angle);
            swap(&mut j.rate, &mut b.rate);
            swap(&mut j.prior, &mut b.prior);
            swap(&mut j.peak, &mut b.peak);
            swap(&mut j.incident, &mut b.incident);
            swap(&mut j.span, &mut b.incident_span);
            swap(&mut j.weight, &mut b.incident_weight);
            swap(&mut j.inverse, &mut b.inverse);
            swap(&mut j.pivot, &mut b.pivot);
            swap(&mut j.deformation, &mut b.deformation);
        }
    }
    fn save(&mut self, p: &Downwood) {
        let m = &p.motion;
        self.pose = p.pose;
        self.velocity = m.velocity;
        self.omega = m.omega;
        self.quiet = m.quiet;
        self.rest = m.rest;
        self.disturbed = m.disturbed;
        self.joints.clear();
        self.joints.extend(m.branches.bends.iter().map(|b| Joint {
            angle: b.angle,
            rate: b.rate,
            prior: b.prior,
            peak: b.peak,
            incident: b.incident,
            span: b.incident_span,
            weight: b.incident_weight,
            inverse: b.inverse,
            pivot: b.pivot,
            deformation: b.deformation,
        }));
    }
}

// Peers are sorted by body index in the ordinary contact traversal. Multiple
// contacts with one peer share the same evolving response across substeps.
#[derive(Clone, Default)]
struct Responses {
    peers: Vec<(usize, TimberDynamics)>,
}
impl Peers for Responses {
    fn peer(&mut self, body: i32) -> &mut TimberDynamics {
        let index = self.peers.binary_search_by_key(&(body as usize), |p| p.0).unwrap();
        &mut self.peers[index].1
    }
}
impl Responses {
    fn prepare(&mut self, own: usize, neighbors: &[TimberNeighbor], wood: &[Downwood]) -> bool {
        let mut count = 0;
        for n in neighbors.iter().filter(|n| n.body >= 0) {
            let i = n.body as usize;
            if count != 0 && self.peers[count - 1].0 == i {
                continue;
            }
            let p = &wood[i];
            // A previously stepped moving peer needs its new pose. An
            // unfitted sleeper is primed by the ordered solver instead.
            if (i < own && !p.resting) || p.motion.disturbed || !p.motion.fitted() {
                return false;
            }
            if count == self.peers.len() {
                self.peers.push(Default::default());
            }
            self.peers[count].0 = i;
            self.peers[count].1.copy_response(&p.motion);
            count += 1;
        }
        self.peers.truncate(count);
        true
    }
}

#[derive(Clone, Default)]
pub(crate) struct Prediction {
    response: Responses,
    motion: Motion,
    crown: Motion,
    points: Vec<FoliagePoint>,
    center: V2,
    radius: f32,
    pub settled: bool,
    pub ready: bool,
    pub swept: shaping::Extents,
    pub peers: Vec<TimberNeighbor>,
    segments: Vec<Segment>,
    fixed: Vec<TimberNeighbor>,
}
impl Prediction {
    fn solve(&mut self, p: &mut Downwood, w: &impl TimberWorld, dt: f32) {
        let reads = Reads {
            surface: w,
            low: Cell::new(p.pose.origin.xz()),
            high: Cell::new(p.pose.origin.xz()),
            anchor: Cell::new(false),
        };
        let w = &reads;
        self.motion.save(p);
        self.settled = p.motion.step(w, &mut p.pose, dt, None, None, &self.peers, &mut self.response);
        self.crown.save(p);
        self.points.clone_from(&p.leaves.points);
        p.leaves.step(w, &p.shape, &p.pose, &mut p.motion, dt, self.settled, None);
        std::mem::swap(&mut self.points, &mut p.leaves.points);
        self.crown.exchange(p);
        self.motion.exchange(p);
        self.center = (reads.low.get() + reads.high.get()) * 0.5;
        self.radius =
            if reads.anchor.get() { f32::INFINITY } else { length(reads.high.get() - self.center) + Bed::PITCH };
    }
    pub fn unaffected(&self, w: &(impl ForestWorld + ?Sized), earth: bool) -> bool {
        !earth
            || (self.radius.is_finite()
                && w.soil().is_some_and(|bed| {
                    bed.terrain.is_some() && !bed.changed_near(self.center, self.radius, bed.revision)
                }))
    }
    pub fn valid_peers(&self, wood: &[Downwood]) -> bool {
        self.response.peers.iter().all(|(i, _)| !wood[*i].motion.disturbed)
    }
    pub fn commit_motion(&mut self, p: &mut Downwood, wood: &mut [Downwood]) {
        self.motion.exchange(p);
        for (i, other) in &mut self.response.peers {
            wood[*i].motion.apply_response(other);
        }
    }
    pub fn commit_crown(&mut self, p: &mut Downwood) {
        self.crown.exchange(p);
        std::mem::swap(&mut self.points, &mut p.leaves.points);
    }
}

#[derive(Default)]
pub(crate) struct Islands {
    pub jobs: Vec<Prediction>,
    pub bounds: Vec<shaping::Extents>,
    masks: Vec<u32>,
}
// Disposable acceleration state never follows a cloned forest or an archive.
impl Clone for Islands {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl Islands {
    pub fn prepare<W: ForestWorld + ?Sized>(&mut self, w: &W, wood: &mut [Downwood], dt: f32) {
        self.bounds.resize(wood.len(), shaping::Extents::default());
        self.jobs.resize_with(wood.len(), Default::default);
        let trees = &w.forest().trees;
        let bounds = Shared::new(&mut self.bounds);
        work_each(&mut self.jobs, |i, job| {
            let p = &wood[i];
            // SAFETY: bounds and jobs have the same unique body index.
            *unsafe { bounds.at(i) } = Forest::body_bounds(p);
            job.ready = !p.resting && p.hinge < 0 && p.motion.fitted() && !p.motion.disturbed;
            job.peers.clear();
            job.fixed.clear();
            job.swept = if job.ready { Forest::segments(p, dt, &mut job.segments) } else { Default::default() };
        });
        let ticket = crate::compute::start(&self.bounds, self.jobs.iter().map(|j| j.swept));
        let separate = ticket.is_some();
        if separate {
            // Rooted stems can be searched while the GPU tests moving pairs.
            work_each(&mut self.jobs, |i, j| {
                if j.ready {
                    Forest::overlaps(trees, &[], i, &wood[i], &[], &mut j.fixed, j.swept, &j.segments, None);
                }
            });
        }
        let complete = ticket.is_some_and(|t| crate::compute::read(t, &mut self.masks));
        if complete {
            let _hit = crate::profile::Phase::GpuPairs.begin();
        }
        let stride = wood.len().div_ceil(32);
        work_each(&mut self.jobs, |i, job| {
            if !job.ready {
                return;
            }
            let bits = complete.then(|| &self.masks[i * stride..(i + 1) * stride]);
            Forest::overlaps(
                if separate { &[] } else { trees },
                wood,
                i,
                &wood[i],
                &self.bounds,
                &mut job.peers,
                job.swept,
                &job.segments,
                bits,
            );
            job.peers.append(&mut job.fixed);
            job.ready = job.response.prepare(i, &job.peers, wood);
        });
        {
            let world = w.still();
            let bodies = Shared::new(wood);
            work_each(&mut self.jobs, |i, job| {
                if job.ready {
                    // SAFETY: one job per body. No peer is read during solve.
                    job.solve(unsafe { bodies.at(i) }, &world, dt);
                }
            });
        }
    }
}
