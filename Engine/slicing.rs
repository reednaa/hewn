//! Cut any closed solid along a plane and see what is inside.
//!
//! A point on the plane counts as behind it, and a face that lies in the plane
//! goes with its matter. So every edge and corner has one side only, and a cut
//! leaves no thin sheets. A point counts as on the plane when it is as close as
//! rounding can tell, so the same cut a second time changes nothing. An edge
//! meets the plane at one point, worked out from its hind end, so every face
//! around it gets the same bits.
//!
//! The surface may hold several shells. A shell that faces inwards is a hollow.
//! Solids that lie inside or across one another are each cut and covered on
//! their own, just as `volume` counts each of them. Their cut faces share the
//! plane and ask the same `Inside`, so they look like one. Only where the faces
//! of a skin disagree about which way is out does depth decide instead: what lies
//! inside an odd number of rings is hollow.
use crate::cover::{self, P2, Region};
use crate::error::{FastMap, FastSet};
use crate::grain;
use crate::math::*;
use crate::mesh::{FALLEN, LEAF, Mesh, Vertex};

/// Whatever has `dot(n, p) > d` lies in front of the plane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plane { pub n: V3, pub d: f32 }
impl Plane {
    pub fn through(p: V3, n: V3) -> Plane { let n = unit(n); Plane { n, d: dot(n, p) } }
    #[inline(always)] pub fn above(&self, p: V3) -> f32 { dot(self.n, p) - self.d }
    /// The same plane in the coordinates of something placed at `f`.
    pub fn local(&self, f: &crate::frames::Frame) -> Plane {
        Plane { n: v3(dot(f.x, self.n), dot(f.y, self.n), dot(f.z, self.n)), d: self.d - dot(self.n, f.origin) }
    }
}
/// What a cut face shows at one place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fill { pub color: C, pub attrs: u32 }
/// Knows what an object is made of at any place inside it, in its own frame.
pub trait Inside {
    /// None where there is no matter, such as an open wound.
    fn fill(&self, p: V3) -> Option<Fill>;
    /// The same for many places, for matter that can look them up side by side.
    fn fills(&self, at: &[V3]) -> Vec<Option<Fill>> { at.iter().map(|&p| self.fill(p)).collect() }
    /// Width of the detail that a cut face has to show. Infinite when the
    /// object is the same all through.
    fn detail(&self) -> f32 { f32::INFINITY }
    /// Give a new vertex on the cut face what its material needs, such as its
    /// place in a stem.
    fn mark(&self, _v: &mut Vertex) {}
    /// Matter that follows the skin around one piece of the cut face, such as
    /// the wood of one branch among many.
    fn within(&self, _rim: &Rim) -> Option<Box<dyn Inside + '_>> { None }
    /// What a gap in the skin means, given a face beside it.
    fn gap(&self, _face: &[Vertex]) -> Gap { Gap::Flaw }
}
/// The skin around one piece of a cut face.
pub struct Rim<'a> { pub plane: Plane, pub skin: &'a Mesh, pub edges: Vec<([V3; 2], u32)> }
impl<'a> Rim<'a> {
    /// The face of the skin that an edge crosses. None beside another body.
    pub fn face(&self, face: u32) -> Option<&'a [Vertex]> { self.skin.v.get(face as usize * 3..face as usize * 3 + 3) }
}
/// How to treat a skin that misses a face.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gap {
    /// Nothing says what is inside. Refuse.
    Flaw,
    /// Close the outline straight across.
    Straight,
    /// A leaf or a cloth has no inside.
    Sheet,
}
/// The same all through.
impl Inside for Fill { fn fill(&self, _: V3) -> Option<Fill> { Some(*self) } }

#[derive(Clone, Debug, PartialEq)]
pub enum Flaw {
    /// The surface has a hole, so nothing says what is inside.
    Open { gaps: usize },
}
#[derive(Clone, Debug, Default)]
pub struct Halves {
    pub back: Mesh, pub front: Mesh,
    /// Where the cut face starts in each half.
    pub back_skin: usize, pub front_skin: usize,
    /// Area of the cut face.
    pub area: f64,
}
/// Cut a closed solid in two. Only a hole that the plane meets is a flaw.
pub fn slice(m: &Mesh, plane: Plane, inside: &dyn Inside) -> Result<Halves, Flaw> { open(&[Body { skin: m, inside }], plane, true).map(|mut h| h.remove(0)) }
/// Only the half behind the plane, to look inside.
pub fn behind(m: &Mesh, plane: Plane, inside: &dyn Inside) -> Result<Mesh, Flaw> { open(&[Body { skin: m, inside }], plane, false).map(|mut h| h.remove(0).back) }
/// One of several bodies that are fitted together.
#[derive(Clone, Copy)]
pub struct Body<'a> { pub skin: &'a Mesh, pub inside: &'a dyn Inside }
/// Cut fitted bodies by one plane. Where two of them share a place, the cut face
/// shows the first. The halves of the other then have a hole there, so cut
/// it on its own to cut it again.
pub fn slice_all(bodies: &[Body], plane: Plane) -> Result<Vec<Halves>, Flaw> { open(bodies, plane, true) }
/// Only the halves behind the plane.
pub fn behind_all(bodies: &[Body], plane: Plane) -> Result<Vec<Mesh>, Flaw> { open(bodies, plane, false).map(|h| h.into_iter().map(|h| h.back).collect()) }
fn open(bodies: &[Body], plane: Plane, both: bool) -> Result<Vec<Halves>, Flaw> {
    let flat = Flat::new(plane);
    let mut before: Vec<Outline> = Vec::new();
    bodies.iter().map(|body| {
        let mut p = part(body.skin, plane, both, body.inside.detail(), |_, _, a, b| a / (a - b));
        let mut h = Halves { back_skin: p.back.v.len(), front_skin: p.front.v.len(), ..Halves::default() };
        if !p.outline.edges.is_empty() {
            let mut found = p.outline.rings(&flat);
            if found.is_err() {
                p.outline.close(&flat, |face| body.inside.gap(&body.skin.v[face as usize * 3..][..3]))?;
                found = p.outline.rings(&flat);
            }
            let (mut at, mut pieces) = found?;
            let own = (bodies.len() > 1).then(|| p.outline.clone());
            for other in &before {
                let mut less = p.outline.clone();
                if less.without(other, &flat) && let Ok(found) = less.rings(&flat) { p.outline = less; (at, pieces) = found; }
            }
            before.extend(own);
            let face = Face::new(&flat, plane, body, &p.outline, at, &pieces);
            h.area = face.area;
            let n = unit(plane.n);
            p.back.v.reserve(face.tris.len() * 3);
            for t in &face.tris { p.back.v.extend(t.map(|i| face.v[i as usize])); }
            if both {
                let turned: Vec<Vertex> = face.v.iter().map(|v| { let mut v = *v; v.face(-n); v }).collect();
                p.front.v.reserve(face.tris.len() * 3);
                for &[a, b, c] in &face.tris { p.front.v.extend([a, c, b].map(|i| turned[i as usize])); }
            }
        }
        (h.back, h.front) = (p.back, p.front);
        Ok(h)
    }).collect()
}
/// Volume of a closed solid.
pub fn volume(m: &Mesh) -> f64 {
    let Some(o) = m.v.first().map(|v| [v.x as f64, v.y as f64, v.z as f64]) else { return 0. };
    let from = |v: &Vertex| [v.x as f64 - o[0], v.y as f64 - o[1], v.z as f64 - o[2]];
    m.v.chunks_exact(3).map(|t| {
        let (a, b, c) = (from(&t[0]), from(&t[1]), from(&t[2]));
        a[0] * (b[1] * c[2] - b[2] * c[1]) + a[1] * (b[2] * c[0] - b[0] * c[2]) + a[2] * (b[0] * c[1] - b[1] * c[0])
    }).sum::<f64>() / 6.
}

/// Opens the picture along a plane. Whatever comes within `reach` of `at` is
/// opened as a whole. It changes nothing in the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look { pub plane: Plane, pub at: V3, pub reach: f32 }
impl Look {
    /// Look at what is within reach of a point, through a plane that lies in
    /// front of it by `ahead`.
    pub fn at(at: V3, reach: f32, n: V3, ahead: f32) -> Look { Look { plane: Plane::through(at + unit(n) * ahead, n), at, reach } }
    /// Whether a face comes within reach, going by the box around it.
    pub fn meets(&self, t: &[Vertex]) -> bool {
        let (lo, hi) = t[1..].iter().fold((t[0].pos(), t[0].pos()), |(lo, hi), v| (vmin(lo, v.pos()), vmax(hi, v.pos())));
        self.near(lo, hi)
    }
    pub fn near(&self, lo: V3, hi: V3) -> bool { length_squared(self.at - vmax(lo, vmin(hi, self.at))) < self.reach * self.reach }
}

/// Exact place of a point. Both zeros are the same place.
#[inline(always)] fn bits(p: V3) -> (u64, u32) { ((p.x + 0.).to_bits() as u64 | ((p.y + 0.).to_bits() as u64) << 32, (p.z + 0.).to_bits()) }
/// A vertex `t` of the way from `a` to `b`, with all that its surface needs.
pub fn between(a: &Vertex, b: &Vertex, t: f32, p: V3) -> Vertex {
    if t <= 0. { return *a; }
    if t >= 1. { return *b; }
    let mut v = grain::between(a, b, t, p);
    if a.grained() { if (a.albedo ^ b.albedo) & 0xffffff != 0 { v.tint(mix_color(a.albedo, b.albedo, t)); } return v; }
    if (a.normal ^ b.normal) & 0xffffff != 0 { v.face(unit(blend(a.normal_vector(), b.normal_vector(), t))); }
    if (a.albedo ^ b.albedo) & 0xffffff != 0 { v.tint(mix_color(a.albedo, b.albedo, t)); }
    if matches!(a.attrs & 255, LEAF | FALLEN) && (a.albedo ^ b.albedo) >> 24 != 0 {
        // The high byte of a leaf is its place on the blade, half a byte each way.
        let along = |shift: u32| (blend((a.albedo >> shift & 15) as f32, (b.albedo >> shift & 15) as f32, t).round() as u32) << shift;
        v.albedo = v.albedo & 0xffffff | along(24) | along(28);
    }
    v
}

/// Both sides of a skin and the line between them, before anything covers it.
#[derive(Clone, Debug, Default)]
pub struct Parted { pub back: Mesh, pub front: Mesh, pub outline: Outline }
/// The line where a plane meets a skin. Seen from the front, the matter behind
/// the plane is on the left of each edge.
#[derive(Clone, Debug, Default)]
pub struct Outline {
    pub points: Vec<V3>, pub edges: Vec<[u32; 2]>,
    /// The face of the skin that each edge crosses.
    pub faces: Vec<u32>,
}
/// Part a skin along a plane. Whole faces keep their vertices bit for bit.
/// `meet` says how far along an edge the cut goes, from an end behind the plane to
/// one in front, given both ends and their heights. It must depend on nothing
/// else. No edge of the outline is longer than `step`.
pub fn part(m: &Mesh, plane: Plane, both: bool, step: f32, meet: impl Fn(V3, V3, f32, f32) -> f32) -> Parted {
    let kin = || Mesh { scars: m.scars.clone(), decay: m.decay, ..Mesh::default() };
    let mut cut = Parted { back: kin(), front: if both { kin() } else { Mesh::default() }, ..Parted::default() };
    let mut ends: Vec<[V3; 2]> = Vec::new();
    let reach = m.v.iter().fold(V3::ZERO, |r, v| vmax(r, vabs(v.pos())));
    let close = 4e-7 * max(reduce_max(reach), plane.d.abs()) * length(plane.n);
    let height = |v: &Vertex| { let d = plane.above(v.pos()); if d.abs() <= close { 0. } else { d } };
    // Copy whole runs of faces that lie on one side.
    let (mut start, mut side) = (0, false);
    cut.back.v.reserve(m.v.len());
    if both { cut.front.v.reserve(m.v.len()); }
    for (i, t) in m.v.chunks_exact(3).enumerate() {
        let d = [height(&t[0]), height(&t[1]), height(&t[2])];
        let up = [d[0] > 0., d[1] > 0., d[2] > 0.];
        let mut whole = up[0] == up[1] && up[1] == up[2];
        let mut now = up[0];
        // A face that only touches the plane stays whole. One that lies in it
        // belongs to the side it is the skin of.
        if (!whole || d[0] == 0.) && d[0] >= 0. && d[1] >= 0. && d[2] >= 0. {
            let p = [t[0].pos(), t[1].pos(), t[2].pos()];
            now = !whole || dot(cross(p[1] - p[0], p[2] - p[0]), plane.n) < 0.;
            whole = true;
            if now { for k in 0..3 { let l = (k + 1) % 3; if !up[k] && !up[l] { ends.push([p[k], p[l]]); cut.outline.faces.push(i as u32); } } }
        }
        if whole && now == side { continue; }
        if !side || both { (if side { &mut cut.front } else { &mut cut.back }).v.extend_from_slice(&m.v[start * 3..i * 3]); }
        (start, side) = (i, now);
        if whole { continue; }
        start = i + 1;
        let mut hit = [t[0]; 3];
        for j in 0..3 {
            let k = (j + 1) % 3;
            if up[j] == up[k] { continue; }
            let (a, b) = if up[j] { (k, j) } else { (j, k) };
            let (p, q) = (t[a].pos(), t[b].pos());
            let s = clamp(meet(p, q, d[a], d[b]), 0., 1.);
            hit[j] = between(&t[a], &t[b], s, blend(p, q, s));
        }
        // From where the rim of the front half leaves it to where it returns.
        let leave = (0..3).find(|&j| up[j] && !up[(j + 1) % 3]).unwrap();
        let enter = (0..3).find(|&j| !up[j] && up[(j + 1) % 3]).unwrap();
        let (p, q) = (hit[leave].pos(), hit[enter].pos());
        let n = if step.is_finite() { clamp((distance(p, q) / step).ceil(), 1., 4096.) as usize } else { 1 };
        let along = |k: usize| if k == 0 { hit[leave] } else if k == n { hit[enter] } else { let f = k as f32 / n as f32; between(&hit[leave], &hit[enter], f, blend(p, q, f)) };
        let mut last = p;
        for k in 1..=n {
            let next = along(k).pos();
            if bits(last) != bits(next) { ends.push([last, next]); cut.outline.faces.push(i as u32); last = next; }
        }
        for which in [false, true] {
            if which && !both { continue; }
            let mut ring = [t[0]; 4];
            let mut size = 0;
            let mut add = |v: Vertex| if size == 0 || bits(ring[size - 1].pos()) != bits(v.pos()) { ring[size] = v; size += 1; };
            // Begin after the rim, so that its points come last.
            let first = if n > 1 { (if which { enter } else { leave }) + 1 } else { 0 };
            for j in first..first + 3 {
                let j = j % 3;
                if up[j] == which { add(t[j]); }
                if up[j] != up[(j + 1) % 3] { add(hit[j]); }
            }
            let to = if which { &mut cut.front } else { &mut cut.back };
            let mut add = |t: [Vertex; 3]| { let [a, b, c] = [0, 1, 2].map(|k| bits(t[k].pos())); if a != b && b != c && c != a { to.v.extend(t); } };
            if n > 1 {
                if size == 4 { add([ring[0], ring[1], ring[2]]); }
                for k in 0..n { let (a, b) = if which { (k, k + 1) } else { (n - k, n - k - 1) }; add([ring[0], along(a), along(b)]); }
            } else { for j in 2..size { add([ring[0], ring[j - 1], ring[j]]); } }
        }
    }
    if !side || both { (if side { &mut cut.front } else { &mut cut.back }).v.extend_from_slice(&m.v[start * 3..m.v.len() / 3 * 3]); }
    let mut number: FastMap<(u64, u32), u32> = FastMap::default();
    number.reserve(ends.len());
    let points = &mut cut.outline.points;
    cut.outline.edges = ends.into_iter().map(|e| e.map(|p| *number.entry(bits(p)).or_insert_with(|| { points.push(p); points.len() as u32 - 1 }))).collect();
    cut
}

/// Axes in a plane, seen from its front.
#[derive(Clone, Copy, Debug)]
pub struct Flat { u: [f64; 3], v: [f64; 3], n: [f64; 3], o: [f64; 3] }
impl Flat {
    pub fn new(plane: Plane) -> Flat {
        let n = plane.n.array().map(|f| f as f64);
        let size = n.iter().map(|f| f * f).sum::<f64>().sqrt().max(1e-30);
        let n = n.map(|f| f / size);
        let mut side = [0.; 3];
        side[(0..3).min_by(|&a, &b| n[a].abs().total_cmp(&n[b].abs())).unwrap()] = 1.;
        let u = cross64(side, n);
        let across = u.iter().map(|f| f * f).sum::<f64>().sqrt();
        let u = u.map(|f| f / across);
        Flat { u, v: cross64(n, u), n, o: n.map(|f| f * plane.d as f64 / size) }
    }
    #[inline] pub fn see(&self, p: V3) -> P2 {
        let p = [p.x as f64, p.y as f64, p.z as f64];
        [self.u, self.v].map(|a| a[0] * p[0] + a[1] * p[1] + a[2] * p[2])
    }
    #[inline] pub fn place(&self, q: P2) -> V3 { let c = |i: usize| (self.o[i] + self.u[i] * q[0] + self.v[i] * q[1]) as f32; v3(c(0), c(1), c(2)) }
}
impl Outline {
    /// Join ends that lie within `slack` of each other and fit no other end.
    pub fn mend(&mut self, slack: f32) {
        let mut excess = vec![0i32; self.points.len()];
        for e in &self.edges { excess[e[0] as usize] += 1; excess[e[1] as usize] -= 1; }
        let mut odd: Vec<u32> = (0..self.points.len() as u32).filter(|&i| excess[i as usize] != 0).collect();
        if odd.is_empty() { return; }
        let at = |i: u32| self.points[i as usize];
        odd.sort_by(|&a, &b| at(a).x.total_cmp(&at(b).x));
        let mut same: Vec<u32> = (0..self.points.len() as u32).collect();
        for (k, &i) in odd.iter().enumerate() {
            for &j in &odd[k + 1..] {
                if at(j).x - at(i).x > slack || excess[i as usize] == 0 { break; }
                if excess[j as usize] == 0 || distance(at(i), at(j)) > slack { continue; }
                same[j as usize] = same[i as usize];
                excess[j as usize] += excess[i as usize];
                excess[i as usize] = 0;
                break;
            }
        }
        for e in &mut self.edges { *e = e.map(|i| same[i as usize]); }
    }
    /// Mend a skin that misses faces, as far as `gap` allows it for a face beside
    /// each gap. Ends that rounding parted meet again.
    pub fn close(&mut self, flat: &Flat, gap: impl Fn(u32) -> Gap) -> Result<(), Flaw> {
        let faces = &self.faces;
        let odd = cover::loose(self.points.len(), &self.edges);
        if odd.is_empty() { return Ok(()); }
        if self.edges.iter().zip(faces).any(|(e, &f)| e.iter().any(|p| odd.contains(p)) && gap(f) == Gap::Flaw) { return Err(Flaw::Open { gaps: odd.len().div_ceil(2) }); }
        self.mend(1e-6);
        let at: Vec<P2> = self.points.iter().map(|&p| flat.see(p)).collect();
        cover::close(&at, &mut self.edges, |path| gap(self.faces[path[0] as usize]) == Gap::Straight);
        self.faces.resize(self.edges.len(), u32::MAX);
        Ok(())
    }
    /// Leave out what lies inside another outline in the same plane. False if the two don't
    /// meet, or touch so closely that rounding can't tell them apart.
    pub fn without(&mut self, other: &Outline, flat: &Flat) -> bool {
        let see = |o: &Outline| -> Vec<P2> { o.points.iter().map(|&p| flat.see(p)).collect() };
        let Some(cut) = cover::without(&see(self), &self.edges, &see(other), &other.edges) else { return false };
        self.points.extend_from_slice(&other.points);
        self.points.extend(cut.crossings.iter().map(|&q| flat.place(q)));
        self.faces = cut.source.iter().map(|&e| if e == u32::MAX { e } else { self.faces[e as usize] }).collect();
        self.edges = cut.edges;
        true
    }
    /// The points in the plane and the pieces that the outline bounds, as edges.
    pub fn rings(&mut self, flat: &Flat) -> Result<(Vec<P2>, Vec<Region>), Flaw> {
        let at: Vec<P2> = self.points.iter().map(|&p| flat.see(p)).collect();
        let open = |gaps| Flaw::Open { gaps };
        let rings = match cover::rings(&at, &self.edges) {
            Ok(rings) => rings,
            Err(_) => { cover::orient(&at, &mut self.edges).map_err(open)?; cover::rings(&at, &self.edges).map_err(open)? }
        };
        let pieces = cover::regions(&at, &self.edges, rings);
        Ok((at, pieces))
    }
}

/// The face that a cut leaves, seen from the front.
#[derive(Default)]
struct Face { v: Vec<Vertex>, tris: Vec<[u32; 3]>, area: f64 }
impl Face {
    fn new(flat: &Flat, plane: Plane, body: &Body, outline: &Outline, mut at: Vec<P2>, pieces: &[Region]) -> Face {
        let mut face = Face::default();
        let rim = outline.points.len();
        let normal = v3(flat.n[0] as f32, flat.n[1] as f32, flat.n[2] as f32);
        let mut number = vec![u32::MAX; rim];
        for piece in pieces {
            let edges = || piece.iter().flatten().map(|&e| e as usize);
            let own = body.inside.within(&Rim { plane, skin: body.skin, edges: edges().map(|e| (outline.edges[e].map(|i| outline.points[i as usize]), outline.faces[e])).collect() });
            let inside = own.as_deref().unwrap_or(body.inside);
            at.truncate(rim);
            let mut tris = Vec::with_capacity(edges().count() + 8);
            cover::cover(&mut at, &cover::points(&outline.edges, piece), inside.detail() as f64, &mut tris);
            // Only the points of this piece.
            number.truncate(rim);
            number.resize(at.len(), u32::MAX);
            let mut s = Sample { inside, points: Vec::new(), fills: Vec::new(), rim: FastSet::default(), border: FastMap::default(), found: Vec::new(), place: FastMap::default() };
            for i in tris.iter_mut().flatten() {
                let n = &mut number[*i as usize];
                if *n == u32::MAX { *n = s.points.len() as u32; s.points.push(if (*i as usize) < rim { outline.points[*i as usize] } else { flat.place(at[*i as usize]) }); }
                *i = *n;
            }
            s.fills = inside.fills(&s.points);
            s.rim = edges().map(|e| { let [a, b] = outline.edges[e].map(|i| number[i as usize]); (a.min(b), a.max(b)) }).collect();
            for e in edges() { number[outline.edges[e][0] as usize] = u32::MAX; }
            let tris = s.sharpen(tris);
            let first = face.v.len() as u32;
            face.v.extend(s.points.iter().zip(&s.fills).map(|(&p, f)| {
                let f = f.unwrap_or(Fill { color: 0, attrs: 0 });
                let mut v = Vertex::new(p, normal, f.color, f.attrs);
                inside.mark(&mut v);
                v
            }));
            for t in tris {
                let [a, b, c] = t.map(|i| flat.see(s.points[i as usize]));
                face.area += 0.5 * ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]));
                face.tris.push(t.map(|i| first + i));
            }
        }
        face
    }
}
fn cross64(a: [f64; 3], b: [f64; 3]) -> [f64; 3] { [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]] }
/// Points on the face and what they show.
struct Sample<'a> {
    inside: &'a dyn Inside, points: Vec<V3>, fills: Vec<Option<Fill>>, rim: FastSet<(u32, u32)>, border: FastMap<(u32, u32), [u32; 2]>,
    /// Sides between two kinds of matter, closed in from both ends.
    found: Vec<((u32, u32), [(V3, Option<Fill>); 2])>, place: FastMap<(u32, u32), u32>,
}
impl Sample<'_> {
    fn add(&mut self, p: V3, f: Option<Fill>) -> u32 { self.points.push(p); self.fills.push(f); self.points.len() as u32 - 1 }
    fn kind(&self, i: u32) -> Option<u32> { self.fills[i as usize].map(|f| f.attrs) }
    /// Close in on the place where the matter changes along each side of the
    /// given faces that has two kinds of it at its ends.
    fn search(&mut self, tris: &[[u32; 3]]) {
        let mut seen: FastSet<(u32, u32)> = FastSet::default();
        for t in tris { for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            if self.kind(a) != self.kind(b) && seen.insert((a.min(b), a.max(b))) { self.found.push(((a.min(b), a.max(b)), [a.min(b), a.max(b)].map(|i| (self.points[i as usize], self.fills[i as usize])))); }
        } }
        for _ in 0..10 {
            let middle: Vec<V3> = self.found.iter().map(|(_, [p, q])| (p.0 + q.0) * 0.5).collect();
            for ((key, ends), (m, h)) in self.found.iter_mut().zip(middle.iter().zip(self.inside.fills(&middle))) {
                let own = h.map(|h| h.attrs) == self.fills[key.0 as usize].map(|f| f.attrs);
                ends[!own as usize] = (*m, h);
            }
        }
        self.place = self.found.iter().enumerate().map(|(i, f)| (f.0, i as u32)).collect();
    }
    /// Where the matter changes between two points, once for each side.
    fn between(&mut self, a: u32, b: u32) -> [u32; 2] {
        let key = (a.min(b), a.max(b));
        let ends = if let Some(&m) = self.border.get(&key) { m } else {
            let [(p, f), (q, mut g)] = self.found[self.place[&key] as usize].1;
            // A third kind between the two is too thin to show.
            if g.map(|g| g.attrs) != self.kind(key.1) { g = self.fills[key.1 as usize]; }
            // The skin has no corner in the middle of its edge, so there the
            // border runs into the nearer end.
            let (a, b, m) = (self.points[key.0 as usize], self.points[key.1 as usize], (p + q) * 0.5);
            let m = if !self.rim.contains(&key) { m } else if distance_squared(a, m) < distance_squared(m, b) { a } else { b };
            let m = [self.add(m, f), self.add(m, g)];
            self.border.insert(key, m);
            m
        };
        if a < b { ends } else { [ends[1], ends[0]] }
    }
    /// Draw a sharp border wherever the matter changes, and leave out places
    /// without any.
    fn sharpen(&mut self, tris: Vec<[u32; 3]>) -> Vec<[u32; 3]> {
        if self.fills.windows(2).all(|f| f[0].map(|f| f.attrs) == f[1].map(|f| f.attrs)) && self.fills.first().is_some_and(|f| f.is_some()) { return tris; }
        let mut kept = Vec::with_capacity(tris.len() * 2);
        self.search(&tris);
        for t in tris {
            let kinds = t.map(|i| self.kind(i));
            let mut keep = |s: &Self, ring: &[u32]| if s.kind(ring[0]).is_some() { for j in 2..ring.len() {
                let t = [ring[0], ring[j - 1], ring[j]];
                let [a, b, c] = t.map(|i| bits(s.points[i as usize]));
                if a != b && b != c && c != a { kept.push(t); }
            } };
            if kinds[0] == kinds[1] && kinds[1] == kinds[2] { keep(self, &t); continue; }
            if let Some(k) = (0..3).find(|&k| kinds[(k + 1) % 3] == kinds[(k + 2) % 3]) {
                let (a, b, c) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
                let (m, n) = (self.between(a, b), self.between(a, c));
                keep(self, &[a, m[0], n[0]]);
                keep(self, &[m[1], b, c, n[1]]);
                continue;
            }
            let mid = (self.points[t[0] as usize] + self.points[t[1] as usize] + self.points[t[2] as usize]) / 3.;
            for k in 0..3 {
                let (a, m, n) = (t[k], self.between(t[k], t[(k + 1) % 3]), self.between(t[k], t[(k + 2) % 3]));
                let o = self.add(mid, self.fills[a as usize]);
                keep(self, &[a, m[0], o, n[0]]);
            }
        }
        kept
    }
}
