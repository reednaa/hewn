pub use crate::assembly::*;
pub use crate::pockets::*;
use std::sync::Arc;

/// Both the structure and cargo are material stock. A pack stowed here is a
/// physical object and confers no extra carrying capacity on the player.
#[derive(Clone, Debug, Default)]
pub struct Basket { pub p: V3, pub yaw: f32, pub frame: Stock, pub contents: Stock, pub pockets: Pockets }
impl Basket {
    pub const CAPACITY: i32 = 40000;
    pub const RADIUS: f32 = 0.38;
    pub fn stock(&self) -> &Stock { &self.contents }
    pub fn count(&self, item: Item) -> i32 { stock_count(&self.contents, item) }
    pub fn grams(&self) -> i32 { stock_grams(&self.contents) }
    pub fn is_empty(&self) -> bool { self.contents.is_empty() }
    pub fn of(&self, item: Item) -> Stock { workshop::of(&self.contents, item) }
    pub fn find(&self, item: Item) -> Option<&ArtifactRef> { self.contents.iter().find(|a| a.item == item) }
    /// Short wood can stand upright like a shaft. A whole trunk cannot
    /// disappear into a small woven container.
    pub fn accepts(a: &Artifact) -> bool { a.item != Item::Log || (a.length <= 0.72 && a.diameter <= 0.176) }
}

pub mod basket_art {
    use super::shaping::{self, Frame};
    use super::*;

    #[derive(Clone, Copy, Debug)]
    pub struct Bend { pub radius: f32, pub turn: f32, pub flat: f32, pub arc: f32, pub top: f32 }
    impl Bend { pub fn fits(&self) -> bool { self.turn < self.radius && self.top > 0.097 } }
    fn sticks(frame: &Stock) -> impl Iterator<Item = &ArtifactRef> { frame.iter().filter(|p| p.item == Item::Stick) }
    pub fn dimensions(frame: &Stock) -> Bend {
        let (mut total, mut shortest, mut widest) = (0f32, f32::INFINITY, 0f32);
        for p in sticks(frame) {
            total += p.length;
            shortest = min(shortest, p.length);
            widest = max(widest, p.diameter);
        }
        let radius = clamp(0.062 * total, 0.098, 0.185);
        let turn = max(0.32 * radius, 0.54 * widest);
        let (flat, arc) = (radius - turn, 0.5 * PI * turn);
        Bend { radius, turn, flat, arc, top: min(0.39, shortest * 0.5 - flat - arc + turn + 0.046) }
    }
    /// Grams this particular basket can hold.
    pub fn limit(b: &Basket) -> i32 {
        let fit = dimensions(&b.frame);
        let section: f32 = sticks(&b.frame).map(|p| sq(p.diameter)).sum();
        let volume = PI * sq(fit.radius) * fit.top;
        clamp(min(section * 2.0e7, volume * 2.65e6), 0., Basket::CAPACITY as f32) as i32
    }

    const R: i32 = 12;
    const SIDE: i32 = 2 * R + 1;
    const EXTENT: i32 = 4 * R + 1;
    fn index(i: i32, j: i32) -> Option<usize> { (i.abs() <= R && j.abs() <= R).then(|| (i + R + (j + R) * SIDE) as usize) }

    /// Conservative vertical contacts in the basket's own coordinates. Each
    /// rigid shape rests on the ribs and cargo below it. The temporary columns
    /// approximate contact only and never replace the mesh or its ownership.
    struct Pile { pitch: f32, bed: [f32; (SIDE * SIDE) as usize] }
    impl Pile {
        fn project(&self, v: &[Vertex], mut map: impl FnMut(V3) -> V3, mut record: impl FnMut(i32, i32, f32, f32)) {
            let cell = |u: f32| clamp((u / self.pitch).round() as i32, -2 * R, 2 * R);
            for t in v.chunks_exact(3) {
                let [a, b, c] = [0, 1, 2].map(|k| map(t[k].pos()));
                let (lo, hi) = (vmin(a, vmin(b, c)), vmax(a, vmax(b, c)));
                for j in cell(lo.z)..=cell(hi.z) { for i in cell(lo.x)..=cell(hi.x) { record(i, j, lo.y, hi.y); } }
            }
        }
        fn new(ribs: &[Vertex], basis: &Frame, radius: f32) -> Pile {
            let mut pile = Pile { pitch: radius / R as f32, bed: [0.021; _] };
            let mut bed = pile.bed;
            pile.project(ribs, |p| shaping::inverse_point(basis, p), |i, j, _, high| if let Some(k) = index(i, j) { bed[k] = max(bed[k], high); });
            pile.bed = bed;
            pile
        }
        fn seat(&mut self, a: &Artifact, basis: &Frame) -> Frame {
            let upright = a.length > LONG;
            let out = radial(TAU * (hash32(a.seed) & 65535) as f32 / 65536.);
            let axis = unit(Y + out * if upright { 0.116 } else { 0.285 });
            let mut f = shaping::along_ref(V3::ZERO, axis, cross(Y, out));
            // Lean long objects away from the opening, keeping their foot inside.
            if upright { f.origin = up(axis.xz() * (0.5 * a.length), 0.); }
            let mut columns = [(f32::INFINITY, f32::NEG_INFINITY); (EXTENT * EXTENT) as usize];
            let (mut width, mut low) = (0.5 * a.diameter, f32::INFINITY);
            self.project(&a.shape.v, |p| {
                let q = f.point(p);
                low = min(low, q.y);
                if !upright { width = max(width, length(q.xz())); }
                q
            }, |i, j, lo, hi| {
                let c = &mut columns[(i + 2 * R + (j + 2 * R) * EXTENT) as usize];
                *c = (min(c.0, lo), max(c.1, hi));
            });
            let footprint: Vec<(i32, i32, f32, f32)> = (0..).zip(&columns).filter(|(_, c)| c.0 <= c.1)
                .map(|(k, c)| (k % EXTENT - 2 * R, k / EXTENT - 2 * R, c.0, c.1)).collect();

            let range = clamp((R as f32 - width / self.pitch - 1.).floor() as i32, 0, R);
            let (mut x, mut z, mut best, mut y) = (0, 0, f32::INFINITY, 0.);
            for j in -range..=range {
                for i in -range..=range {
                    if i * i + j * j > range * range { continue; }
                    let mut h = 0.021 - low;
                    for &(u, v, lo, _) in &footprint { if let Some(k) = index(i + u, j + v) { h = max(h, self.bed[k] - lo); } }
                    let penalty = if upright { -0.001 * (i as f32 * out.x + j as f32 * out.z) } else { 0.00004 * (i * i + j * j) as f32 };
                    if h + penalty < best { best = h + penalty; x = i; z = j; y = h; }
                }
            }
            for &(u, v, _, hi) in &footprint { if let Some(k) = index(x + u, z + v) { self.bed[k] = max(self.bed[k], y + hi); } }
            f.origin += v3(x as f32 * self.pitch, y, z as f32 * self.pitch);
            shaping::combined(basis, &f)
        }
    }
    /// Pieces longer than this stand upright in the basket.
    const LONG: f32 = 0.262;

    #[derive(Clone, Debug)]
    pub struct Placement { pub object: ArtifactRef, pub pose: Frame, pub first: i32, pub end: i32, pub bound: bool }

    /// Bend the actual four branches around the bottom and up the sides. The
    /// neutral axis follows two quarter circles joined by a straight run. The
    /// forks, bark and individual overhanging ends stay attached to their ribs.
    /// Returns where each component went.
    pub fn emit(g: &mut Mesh, b: &Basket, slope: V2) -> Vec<Placement> {
        let mut parts = Vec::with_capacity(b.frame.len() + b.contents.len());
        let [ribs, fibres, ties] = [Item::Stick, Item::Fibre, Item::Cord].map(|item| workshop::of(&b.frame, item));
        if ribs.len() != 4 || fibres.len() != 8 || ties.len() != 2 { return parts; }
        let mut place = |g: &mut Mesh, object: &ArtifactRef, bound: bool, draw: &mut dyn FnMut(&mut Mesh) -> Frame| {
            let first = g.v.len() as i32;
            let pose = draw(g);
            parts.push(Placement { object: object.clone(), pose, first, end: g.v.len() as i32, bound });
        };

        let n = unit(v3(-slope.x, 1., -slope.y));
        let x = radial(b.yaw);
        let x = unit(x + Y * dot(slope, x.xz()));
        let z = cross(x, n);
        let across = |a: f32| x * a.cos() + z * a.sin();
        let Bend { radius, turn, flat, arc, top } = dimensions(&b.frame);
        let first = g.v.len();

        for (k, branch) in ribs.iter().enumerate() {
            let outward = across(k as f32 * PI / 4.);
            let side = cross(outward, n);
            let base = b.p + n * (0.028 + 0.011 * k as f32);
            place(g, branch, true, &mut |g| {
                workshop::flex_mesh(g, &branch.shape, 0.026, |p| {
                    let (s, sign) = (p.y.abs(), if p.y < 0. { -1. } else { 1. });
                    let (sin, cos) = clamp((s - flat) / turn, 0., 0.5 * PI).sin_cos();
                    let d = min(s, flat) + turn * sin;
                    let h = turn * (1. - cos) + max(0., s - flat - arc);
                    let tangent = outward * cos + n * (sign * sin);
                    base + outward * (sign * d) + n * h + side * p.x + cross(side, tangent) * p.z
                });
                shaping::along_ref(base, outward, side)
            });
        }

        let basis = Frame::new(b.p, x, n, z);
        let mut pile = Pile::new(&g.v[first..], &basis, radius);

        // Each stalk starts where its predecessor ends. Longer stalks make
        // more turns. The alternating offset weaves in and out of the ribs.
        let length: f32 = fibres.iter().map(|a| a.length).sum();
        let mut used = 0.;
        for a in &fibres {
            let middle = used + 0.5 * a.length;
            place(g, a, true, &mut |g| {
                workshop::flex_mesh(g, &a.shape, 0.041, |p| {
                    let s = middle + p.y;
                    let angle = s / radius;
                    b.p + across(angle) * (radius + 0.016 * (angle * 4.).cos() + p.x) + n * (blend(0.054, top, s / length) + p.z)
                });
                let angle = middle / radius;
                shaping::along_ref(b.p + across(angle) * radius + n * blend(0.054, top, middle / length), across(angle + 0.5 * PI), n)
            });
            used += a.length;
        }
        for (cord, height) in ties.iter().zip([0.053, top]) {
            place(g, cord, true, &mut |g| {
                let pose = shaping::along_ref(b.p + n * height, n, x);
                workshop::binding(g, cord, &pose, radius + 0.015, 0.031);
                pose
            });
        }

        // Preferences alter withdrawal order only. Stable placement by identity
        // means choosing a different item in the UI never shuffles the pile.
        let mut cargo: Vec<&ArtifactRef> = b.contents.iter().collect();
        cargo.sort_unstable_by(|a, b| (a.length > LONG).cmp(&(b.length > LONG)).then(b.diameter.total_cmp(&a.diameter)).then(a.id.cmp(&b.id)));
        for a in cargo {
            place(g, a, false, &mut |g| {
                let pose = pile.seat(a, &basis);
                shaping::rigid(g, &a.shape, &pose);
                pose
            });
        }
        parts
    }
}
