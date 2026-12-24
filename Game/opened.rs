//! Opens the scenery where a look passes: trees standing or down, rock, houses,
//! what lies on the ground and what hangs on walls. A solid that the look
//! reaches is left out of the picture and its half behind the plane is drawn
//! instead, with what is inside it. The world itself doesn't change.
use crate::contact::ContactTriangle;
use crate::error::FastMap;
use engine::frames::Frame;
use crate::insides::Interior;
use crate::material_cells::cells::Kind;
use crate::slicing::{self, Body, Look, Plane};
use crate::world::*;
use std::borrow::Cow;

/// The meshes that hold scenery.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source { Props, Wood, Houses, Loose, Baskets, Wounds }
const SOURCES: usize = 6;

/// One solid as it stands in the world.
#[derive(Clone)]
struct Solid { skin: Mesh, inside: Interior, house: bool }
/// What the choice of solids depends on.
#[derive(Clone, Copy, PartialEq)]
struct Key { at: V3, reach: f32, revisions: [i32; 7] }

#[derive(Clone, Default)]
pub struct Opened {
    /// Vertex ranges of each source that are drawn from here, in order.
    ranges: [Vec<(u32, u32)>; SOURCES],
    /// Tells one choice of ranges from the next. Zero while a source is whole.
    marks: [i32; SOURCES],
    solids: Vec<Solid>,
    /// Scars on the solids. They lie on the skin and have no inside.
    scars: Mesh,
    key: Option<Key>,
    plane: Option<Plane>,
    /// What is left of the solids behind the plane.
    pub mesh: Mesh,
    pub revision: i32,
}

/// Whether a look comes near the faces of a mesh from `first` on.
fn reaches(look: Option<Look>, m: &Mesh, first: usize) -> Option<Look> { look.filter(|l| l.reach > 0. && m.v[first..].chunks_exact(3).any(|t| l.meets(t))) }
/// Adds a solid that moves to a mesh, open if the look reaches it. It is cut in
/// its own frame, so what is inside moves with it, and `seed` keeps it the same
/// from one frame to the next. Tells whether it was opened.
pub fn moving(look: Option<Look>, out: &mut Mesh, pose: &Frame, seed: u32, submit: impl FnOnce(&mut Mesh)) -> bool {
    let first = out.v.len();
    submit(out);
    let Some(l) = reaches(look, out, first) else { return false };
    let mut skin = Mesh::default();
    shaping::rigid_slice(&mut skin, &out.v[first..], &crate::skin::inverse(pose));
    // What can't be opened stays whole.
    let Ok(half) = slicing::behind(&skin, l.plane.local(pose), &fillings(&skin.v, seed)) else { return false };
    out.v.truncate(first);
    shaping::rigid(out, &half, pose);
    true
}
/// The same for an object, which knows all its parts.
pub fn object(look: Option<Look>, out: &mut Mesh, a: &Artifact, pose: &Frame) {
    let near = |l: &Look| { let b = shaping::bounds(&a.shape); l.reach > 0. && Look { at: shaping::inverse_point(pose, l.at), ..*l }.near(b.lo, b.hi) };
    let half = look.filter(near).and_then(|l| a.behind(l.plane.local(pose)).ok());
    shaping::rigid(out, half.as_ref().unwrap_or(&a.shape), pose);
}
/// Scars and thin cords, which have no inside to show. They go with what they
/// lie on, so there is a look only if that is open.
pub fn surface(look: Option<Look>, out: &mut Mesh, submit: impl FnOnce(&mut Mesh)) {
    let first = out.v.len();
    submit(out);
    let Some(l) = look else { return };
    let skin = Mesh { v: out.v.split_off(first), ..Mesh::default() };
    out.v.extend(slicing::part(&skin, l.plane, false, f32::INFINITY, |_, _, a, b| a / (a - b)).back.v);
}
/// The first corner that belongs to the solid and not to its leaves.
fn leading(v: &[Vertex]) -> &Vertex { v.iter().find(|v| !matches!(v.attrs & 255, LEAF | FALLEN | PETAL)).unwrap_or(&v[0]) }
/// What fills a solid that is only known by its faces.
fn fillings(v: &[Vertex], seed: u32) -> Interior {
    let mut inside = Interior::from_skin(leading(v), seed);
    // Several materials can share one mesh. Each piece of a cut follows its own skin.
    if inside.cells.kind != Kind::Wood { inside.cells.kind = Kind::Mixed; }
    inside
}
impl Opened {
    /// Changes with the source and with what is left out of it.
    pub fn stamp(&self, s: Source, revision: i32) -> i32 { revision ^ self.marks[s as usize] << 16 }
    pub fn hides(&self, s: Source, first: i32) -> bool { self.ranges[s as usize].binary_search_by_key(&(first as u32), |r| r.0).is_ok() }
    /// How many solids of a source are open.
    pub fn count(&self, s: Source) -> usize { self.ranges[s as usize].len() }
    /// A source without what is drawn from here. Its triangles shrink to points
    /// where they are, so that nothing after them moves in the mesh.
    pub fn rest<'a>(&self, s: Source, mesh: &'a Mesh) -> Cow<'a, Mesh> {
        let hidden = &self.ranges[s as usize];
        if hidden.is_empty() { return Cow::Borrowed(mesh); }
        let mut v = mesh.v.clone();
        for &(a, b) in hidden { for t in v[a as usize..b as usize].chunks_exact_mut(3) { (t[1], t[2]) = (t[0], t[0]); } }
        Cow::Owned(Mesh { v, ..Mesh::default() })
    }
    /// A look into whatever the eye rests on, `depth` below its surface and
    /// facing the eye, or turned away from it by an angle.
    pub fn ahead(w: &World, eye: Eye, depth: f32, reach: f32, turn: f32) -> Option<Look> {
        let (a, b) = (eye.p, eye.p + eye.forward() * 40.);
        let mut p = V3::ZERO;
        let mut hits = vec![(sweep_contact(w, a, b, &mut p) != Impact::Flight).then_some(p)];
        hits.extend(w.ordnance.plates.iter().map(|q| q.trace(a, b)));
        // What moves has no place among the things at rest.
        let ray = eye.forward();
        let mut trace = |m: &Mesh| {
            let mut limit = 1.;
            for t in m.v.chunks_exact(3) { ContactTriangle::new(t[0].pos(), t[1].pos(), t[2].pos(), 0).trace(a, b - a, &mut limit); }
            if limit < 1. { hits.push(Some(blend(a, b, limit))); }
        };
        let mut m = Mesh::default();
        for p in w.forest.wood.iter().filter(|p| p.moving()) { p.submit(&mut m); }
        for t in &w.actions.airborne.moving { shaping::rigid(&mut m, &t.object.shape, &t.pose); }
        trace(&m);
        // People too, but not the one who looks.
        let players = w.party.players.iter().filter(|p| p.present()).map(|p| &p.body);
        for body in Some(&w.body).filter(|b| b.active && b.inspect).into_iter().chain(players).chain(&w.figures) {
            let hips = body.pose[anatomy::HIPS].origin;
            if distance_squared(a + ray * max(0., dot(hips - a, ray)), hips) > sq(1.5) { continue; }
            trace(&crate::open_body::posed(body, None));
        }
        let hit = hits.into_iter().flatten().min_by(|p, q| distance_squared(a, *p).total_cmp(&distance_squared(a, *q)))?;
        let n = unit(up(a.xz() - hit.xz(), 0.));
        let plane = Plane::through(hit - n * depth, n * turn.cos() + cross(Y, n) * turn.sin());
        Some(Look { plane, at: hit, reach })
    }
    pub fn follow(w: &mut World) {
        let mut own = std::mem::take(&mut w.opened);
        own.choose(w);
        let plane = w.look.map(|l| l.plane).filter(|_| !own.solids.is_empty());
        if own.plane != plane {
            own.plane = plane;
            own.mesh = plane.map_or_else(Mesh::default, |p| own.behind(p));
            own.revision += 1;
        }
        w.opened = own;
    }
    fn behind(&self, plane: Plane) -> Mesh {
        let mut out = Mesh::default();
        // Members of a frame are let into one another, so they are cut as one.
        let (frame, single): (Vec<&Solid>, Vec<&Solid>) = self.solids.iter().partition(|s| s.house);
        let bodies: Vec<Body> = frame.iter().map(|s| Body { skin: &s.skin, inside: &s.inside }).collect();
        let whole = slicing::behind_all(&bodies, plane);
        let alone = if whole.is_err() { &frame[..] } else { &[] };
        for m in whole.into_iter().flatten() { out.v.extend(m.v); }
        for s in single.iter().chain(alone) {
            // What can't be opened stays whole.
            match slicing::behind(&s.skin, plane, &s.inside) { Ok(m) => out.v.extend(m.v), Err(_) => out.v.extend_from_slice(&s.skin.v) }
        }
        out.v.extend(slicing::part(&self.scars, plane, false, f32::INFINITY, |_, _, a, b| a / (a - b)).back.v);
        out
    }
    /// Find the solids within reach, unless nothing changed since the last time.
    fn choose(&mut self, w: &World) {
        let look = w.look.filter(|l| l.reach > 0.);
        let key = look.map(|l| Key { at: l.at, reach: l.reach, revisions: [w.rock_revision, w.stone_damage.revision, w.forest.revision ^ w.forest.root_revision << 16, w.housing.revision, w.survival.revision, w.storage.revision, w.support_revision] });
        if key == self.key { return; }
        self.key = key;
        self.solids.clear();
        self.plane = None;
        self.mesh.v.clear();
        self.scars.v.clear();
        let mut found: [Vec<(u32, u32)>; SOURCES] = Default::default();
        if let Some(look) = look {
            let still = |_: &Vertex| 0.;
            // Small things rest on soil. They go down with it, and are gone where it was dug away.
            let lift = |v: &Vertex| if v.anchor() == 0 { 0. } else { w.anchor_support(v.anchor()).x };
            let rests = |v: &Vertex| v.anchor() == 0 || w.anchor_support(v.anchor()).y <= if v.attrs & 255 == STONE { 0.048 } else { 0.025 };
            found[Source::Props as usize] = self.islands(&w.props, &look, lift, |v| w.meadow.flowers.stem(v.anchor()) < 0 && rests(v));
            found[Source::Loose as usize] = self.islands(&w.survival.mesh, &look, still, |_| true);
            found[Source::Baskets as usize] = self.islands(&w.storage.mesh, &look, still, |_| true);
            let spans = w.forest.spans.iter().map(|s| (s.first as u32, s.end as u32));
            let open = self.listed(&w.forest.standing, &look, spans, false);
            let mut from = 0;
            for &(tree, body, end) in &w.forest.wounded {
                if from < end && w.forest.spans.iter().any(|s| s.tree == tree && s.body == body && open.binary_search_by_key(&(s.first as u32), |r| r.0).is_ok()) {
                    self.scars.v.extend_from_slice(&w.forest.wounds.v[from as usize..end as usize]);
                    found[Source::Wounds as usize].push((from, end));
                }
                from = end;
            }
            found[Source::Wood as usize] = open;
            let members = w.housing.members.iter().map(|m| (m.first as u32, m.end as u32));
            found[Source::Houses as usize] = self.listed(&w.housing.solids, &look, members, true);
        }
        for ((old, new), mark) in self.ranges.iter_mut().zip(found).zip(&mut self.marks) {
            if *old == new { continue; }
            *mark = if new.is_empty() { 0 } else { self.revision % 0x7ffe + 1 };
            *old = new;
        }
        self.revision += 1;
    }
    fn add(&mut self, v: Vec<Vertex>, house: bool) {
        let first = leading(&v);
        let inside = fillings(&v, hash32(first.x.to_bits() ^ first.z.to_bits().rotate_left(9)));
        self.solids.push(Solid { skin: Mesh { v, ..Mesh::default() }, inside, house });
    }
    fn listed(&mut self, m: &Mesh, look: &Look, spans: impl Iterator<Item = (u32, u32)>, house: bool) -> Vec<(u32, u32)> {
        let mut out: Vec<(u32, u32)> = spans.filter(|&(a, b)| a < b && m.v[a as usize..b as usize].chunks_exact(3).any(|t| look.meets(t))).collect();
        out.sort_unstable();
        out.dedup();
        for &(a, b) in &out { self.add(m.v[a as usize..b as usize].to_vec(), house); }
        out
    }
    /// Solids that no list tells apart: the faces that share corners.
    fn islands(&mut self, m: &Mesh, look: &Look, lift: impl Fn(&Vertex) -> f32, drawn: impl Fn(&Vertex) -> bool) -> Vec<(u32, u32)> {
        let raised = |t: &[Vertex]| { let up = lift(&t[0]); [0, 1, 2].map(|k| Vertex { y: t[k].y + up, ..t[k] }) };
        if !m.v.chunks_exact(3).any(|t| drawn(&t[0]) && look.meets(&raised(t))) { return Vec::new(); }
        let mut corner: FastMap<(u32, u32, u32), u32> = FastMap::default();
        let mut up: Vec<u32> = (0..m.v.len() as u32 / 3).collect();
        fn root(up: &mut [u32], mut i: u32) -> u32 { while up[i as usize] != i { up[i as usize] = up[up[i as usize] as usize]; i = up[i as usize]; } i }
        for (i, v) in m.v.iter().enumerate() {
            let face = i as u32 / 3;
            let other = *corner.entry(((v.x + 0.).to_bits(), (v.y + 0.).to_bits(), (v.z + 0.).to_bits())).or_insert(face);
            let (a, b) = (root(&mut up, face), root(&mut up, other));
            up[a.max(b) as usize] = a.min(b);
        }
        let mut open: FastMap<u32, Vec<Vertex>> = FastMap::default();
        for (i, t) in m.v.chunks_exact(3).enumerate() { if drawn(&t[0]) && look.meets(&raised(t)) { open.entry(root(&mut up, i as u32)).or_default(); } }
        let mut out: Vec<(u32, u32)> = Vec::new();
        for (i, t) in m.v.chunks_exact(3).enumerate() {
            let Some(own) = open.get_mut(&root(&mut up, i as u32)) else { continue };
            // What rests on soil is drawn where the soil has carried it.
            own.extend(raised(t).map(|v| Vertex { attrs: if v.anchor() != 0 { v.attrs & 0xffff } else { v.attrs }, ..v }));
            let i = 3 * i as u32;
            match out.last_mut() { Some(r) if r.1 == i => r.1 += 3, _ => out.push((i, i + 3)) }
        }
        let mut own: Vec<_> = open.into_iter().collect();
        own.sort_unstable_by_key(|o| o.0);
        for (_, v) in own { self.add(v, false); }
        out
    }
}
