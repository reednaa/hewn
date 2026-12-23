//! Every loose piece in flight. Contacts resolve in the order in which they
//! happen, over the whole path of a step. No speed lets a piece skip one.
use crate::frames::*;
use crate::math::*;
use crate::medium::Medium;
use crate::mesh::Mesh;
use std::cmp::{Ordering, Reverse};
use std::collections::BinaryHeap;

/// Where a piece came from. Injuries keep it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Origin { Blast, Hull, Flake, Casing, Preformed, Chip }

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum State {
    Flying,
    Settled,
    /// Held by part `part` of owner `owner`, at `at` in its frame.
    Lodged { owner: u64, part: u32, at: Frame },
}
/// A cell of the parent within a fragment. It owns the triangles up to `end`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Grain { pub end: u32, pub mass: f32, pub centre: V3 }
#[derive(Clone, Debug)]
pub struct Fragment {
    pub id: u64,
    pub origin: Origin,
    /// Rest position in the object it broke from.
    pub source: V3,
    pub mass: f32,
    /// Centred on the centre of mass.
    pub shape: Mesh,
    pub grains: Vec<Grain>,
    pub radius: f32,
    /// Mean projected area and the half width of the leading edge.
    pub presented: f32,
    pub edge: f32,
    pub pose: Frame,
    pub v: V3,
    pub w: V3,
    pub age: f32,
    pub state: State,
    pub contacts: u32,
}
impl Fragment {
    /// Fit the contact data to a mesh already centred on its mass.
    pub fn new(id: u64, origin: Origin, mass: f32, shape: Mesh, grains: Vec<Grain>, pose: Frame, v: V3, w: V3) -> Fragment {
        let (mut lo, mut hi, mut area, mut radius) = (V3::splat(f32::INFINITY), V3::splat(f32::NEG_INFINITY), 0f32, 0f32);
        for t in shape.v.chunks_exact(3) {
            area += 0.5 * length(cross(t[1].pos() - t[0].pos(), t[2].pos() - t[0].pos()));
            for v in t { lo = vmin(lo, v.pos()); hi = vmax(hi, v.pos()); radius = max(radius, length(v.pos())); }
        }
        let size = if shape.v.is_empty() { V3::splat(0.004) } else { hi - lo };
        // A convex body presents a quarter of its surface on average.
        Fragment { id, origin, source: pose.origin, mass, shape, grains, radius, presented: max(0.25 * area, 1e-6),
            edge: clamp(0.5 * reduce_min(size), 0.0005, 0.016), pose, v, w, age: 0., state: State::Flying, contacts: 0 }
    }
    pub fn flying(&self) -> bool { self.state == State::Flying }
    /// Pull the grains apart into two halves about the plane through the
    /// middle with normal `n`. `work` is lost. `next` names the second half.
    pub fn split(&self, n: V3, work: f32, next: u64) -> Option<(Fragment, Fragment)> {
        if self.grains.len() < 2 { return None; }
        let local = v3(dot(self.pose.x, n), dot(self.pose.y, n), dot(self.pose.z, n));
        let mut order: Vec<usize> = (0..self.grains.len()).collect();
        order.sort_by(|&a, &b| dot(self.grains[a].centre, local).total_cmp(&dot(self.grains[b].centre, local)).then(a.cmp(&b)));
        let mut left = 0.5 * self.mass;
        let cut = clamp(order.iter().take_while(|&&i| { left -= self.grains[i].mass; left > 0. }).count(), 1, order.len() - 1);
        let kept = max(0., self.energy() - work) / max(1e-12, self.energy());
        let half = |ids: &[usize], id: u64| {
            let mass: f32 = ids.iter().map(|&i| self.grains[i].mass).sum();
            let centre = ids.iter().fold(V3::ZERO, |a, &i| a + self.grains[i].centre * self.grains[i].mass) / mass;
            let (mut shape, mut grains) = (Mesh::default(), Vec::new());
            for &i in ids {
                let first = if i == 0 { 0 } else { self.grains[i - 1].end };
                for v in &self.shape.v[first as usize..self.grains[i].end as usize] { let mut v = *v; v.set_pos(v.pos() - centre); shape.v.push(v); }
                grains.push(Grain { end: shape.v.len() as u32, centre: self.grains[i].centre - centre, ..self.grains[i] });
            }
            let mut pose = self.pose;
            pose.origin = self.pose.point(centre);
            // The halves keep the motion they had within the spinning whole.
            let v = (self.v + cross(self.w, pose.origin - self.pose.origin)) * kept.sqrt();
            let mut f = Fragment::new(id, self.origin, mass, shape, grains, pose, v, self.w);
            (f.source, f.age, f.contacts) = (self.source, self.age, self.contacts);
            f
        };
        Some((half(&order[..cut], self.id), half(&order[cut..], next)))
    }
    pub fn energy(&self) -> f32 { 0.5 * self.mass * length_squared(self.v) }
}

#[derive(Clone, Copy, Debug)]
pub struct Contact<T> {
    /// Share of the tested path at first touch.
    pub t: f32,
    pub point: V3,
    /// Points back at the piece.
    pub normal: V3,
    /// What was touched, in the arena's own terms.
    pub target: T,
}
/// What the arena did to the piece. It changes `v` and `w` itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Outcome { Continue, Rest, Lodge { owner: u64, part: u32, at: Frame }, Leave }

pub trait Arena {
    type Target: Copy;
    fn medium(&self, p: V3) -> Medium;
    /// First touch along the straight path of the centre.
    /// `begin..end` are seconds since the start of the step.
    fn first(&mut self, f: &Fragment, from: V3, to: V3, begin: f32, end: f32) -> Option<Contact<Self::Target>>;
    /// Exchange energy and momentum at the contact.
    fn strike(&mut self, f: &mut Fragment, c: &Contact<Self::Target>, now: f32) -> Outcome;
    /// New pieces made by a strike.
    fn born(&mut self) -> Vec<Fragment> { Vec::new() }
}

impl Fragment {
    /// Move freely for a time.
    fn drift(&mut self, dt: f32) {
        self.age += dt;
        self.pose.origin += self.v * dt;
        let turn = self.w * dt;
        let angle = length(turn);
        if angle <= 1e-6 { return; }
        let axis = turn / angle;
        let (s, c) = angle.sin_cos();
        let spin = |v: V3| v * c + cross(axis, v) * s + axis * (dot(axis, v) * (1. - c));
        let x = unit(spin(self.pose.x));
        let z = unit(cross(x, spin(self.pose.y)));
        (self.pose.x, self.pose.y, self.pose.z) = (x, cross(z, x), z);
    }
}
#[derive(Clone, Copy, PartialEq)]
struct When(f32, usize);
impl Eq for When {}
impl PartialOrd for When { fn partial_cmp(&self, b: &When) -> Option<Ordering> { Some(self.cmp(b)) } }
impl Ord for When { fn cmp(&self, b: &When) -> Ordering { self.0.total_cmp(&b.0).then(self.1.cmp(&b.1)) } }

#[derive(Clone, Debug, Default)]
pub struct Swarm { pub all: Vec<Fragment> }
impl Swarm {
    const CONTACTS: u32 = 24;
    pub fn flying(&self) -> usize { self.all.iter().filter(|f| f.flying()).count() }
    /// `late` holds pieces that appear part way through the step, each with
    /// the time it still has to travel.
    pub fn advance<A: Arena>(&mut self, arena: &mut A, dt: f32, late: Vec<(Fragment, f32)>) {
        if dt <= 0. { return; }
        // Position in the step at which each piece last changed course.
        let mut clock = vec![0f32; self.all.len()];
        for (f, left) in late { self.all.push(f); clock.push(clamp(dt - left, 0., dt)); }
        for (f, t) in self.all.iter_mut().zip(&clock) {
            if !f.flying() { continue; }
            let (m, h) = (arena.medium(f.pose.origin), dt - t);
            f.v += m.gravity * h;
            let flow = f.v - m.carrier.at(f.pose.origin);
            let drag = 0.5 * 1.1 * m.density * f.presented / f.mass;
            f.v -= flow * (1. - 1. / (1. + drag * length(flow) * h));
        }
        fn aim<A: Arena>(arena: &mut A, f: &Fragment, now: f32, dt: f32) -> Option<(f32, Contact<A::Target>)> {
            if !f.flying() || now >= dt || f.v == V3::ZERO { return None; }
            let from = f.pose.origin;
            arena.first(f, from, from + f.v * (dt - now), now, dt).map(|c| (now + c.t * (dt - now), c))
        }
        let mut queue = BinaryHeap::new();
        let mut hits = vec![0u32; self.all.len()];
        for i in 0..self.all.len() { if let Some((t, _)) = aim(arena, &self.all[i], clock[i], dt) { queue.push(Reverse(When(t, i))); } }
        while let Some(Reverse(When(t, i))) = queue.pop() {
            // An earlier contact may have opened or closed this path.
            let Some((now, c)) = aim(arena, &self.all[i], clock[i], dt) else { continue };
            if now > t + 1e-7 { queue.push(Reverse(When(now, i))); continue; }
            let f = &mut self.all[i];
            f.drift(now - clock[i]);
            clock[i] = now;
            hits[i] += 1;
            f.contacts += 1;
            match arena.strike(f, &c, now) {
                Outcome::Continue => {}
                Outcome::Rest => { f.state = State::Settled; (f.v, f.w) = (V3::ZERO, V3::ZERO); }
                Outcome::Lodge { owner, part, at } => { f.state = State::Lodged { owner, part, at }; (f.v, f.w) = (V3::ZERO, V3::ZERO); }
                Outcome::Leave => { f.mass = 0.; f.state = State::Settled; }
            }
            // A piece wedged between two faces has nowhere left to go.
            if hits[i] >= Self::CONTACTS { let f = &mut self.all[i]; f.v = V3::ZERO; clock[i] = dt; }
            let new = self.all.len();
            for f in arena.born() { self.all.push(f); clock.push(now); hits.push(hits[i]); }
            for k in std::iter::once(i).chain(new..self.all.len()) {
                if let Some((t, _)) = aim(arena, &self.all[k], clock[k], dt) { queue.push(Reverse(When(t, k))); }
            }
        }
        for (f, t) in self.all.iter_mut().zip(&clock) {
            if f.flying() { f.drift(dt - t); } else { f.age += dt - t; }
        }
        self.all.retain(|f| f.mass > 0.);
    }
}
