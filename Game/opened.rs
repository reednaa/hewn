//! Opens the scenery where a look passes: trees standing or down, rock, houses,
//! what lies on the ground and what hangs on walls. A solid that the look
//! reaches is left out of the picture and its half behind the plane is drawn
//! instead, with what is inside it. The world itself doesn't change.
use crate::error::FastMap;
use crate::insides::Interior;
use crate::material_cells::cells::Kind;
use crate::slicing::{self, Body, Look, Plane};
use crate::world::*;
use std::borrow::Cow;

/// The meshes that hold scenery.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source { Props, Wood, Houses, Loose, Baskets }
const SOURCES: usize = 5;

/// One solid as it stands in the world.
#[derive(Clone)]
struct Solid { skin: Mesh, inside: Interior, house: bool }
/// What the choice of solids depends on.
#[derive(Clone, Copy, PartialEq)]
struct Key { at: V3, reach: f32, revisions: [i32; 6] }

#[derive(Clone, Default)]
pub struct Opened {
    /// Vertex ranges of each source that are drawn from here, in order.
    ranges: [Vec<(u32, u32)>; SOURCES],
    /// Tells one choice of ranges from the next. Zero while a source is whole.
    marks: [i32; SOURCES],
    solids: Vec<Solid>,
    key: Option<Key>,
    plane: Option<Plane>,
    /// What is left of the solids behind the plane.
    pub mesh: Mesh,
    pub revision: i32,
}
impl Opened {
    /// Changes with the source and with what is left out of it.
    pub fn stamp(&self, s: Source, revision: i32) -> i32 { revision ^ self.marks[s as usize] << 16 }
    pub fn hides(&self, s: Source, first: i32) -> bool { self.ranges[s as usize].binary_search_by_key(&(first as u32), |r| r.0).is_ok() }
    /// The vertices of a source that are drawn from here.
    pub fn ranges(&self, s: Source) -> &[(u32, u32)] { &self.ranges[s as usize] }
    /// How many solids of a source are open.
    pub fn count(&self, s: Source) -> usize { self.ranges[s as usize].len() }
    /// A source without what is drawn from here.
    pub fn rest<'a>(&self, s: Source, mesh: &'a Mesh) -> Cow<'a, Mesh> {
        let hidden = &self.ranges[s as usize];
        if hidden.is_empty() { return Cow::Borrowed(mesh); }
        let mut v = Vec::with_capacity(mesh.v.len());
        let mut from = 0;
        for &(a, b) in hidden { v.extend_from_slice(&mesh.v[from..a as usize]); from = b as usize; }
        v.extend_from_slice(&mesh.v[from..]);
        Cow::Owned(Mesh { v, ..Mesh::default() })
    }
    /// A look into whatever the eye rests on, `depth` below its surface and
    /// facing the eye, or turned away from it by an angle.
    pub fn ahead(w: &World, eye: Eye, depth: f32, reach: f32, turn: f32) -> Option<Look> {
        let (a, b) = (eye.p, eye.p + eye.forward() * 40.);
        let mut hits = vec![w.housing.trace(a, b)];
        let mut p = V3::ZERO;
        for (index, mesh) in [(&w.rock_index, &w.props), (&w.forest.index, &w.forest.standing)] { hits.push(index.trace(mesh, a, b, &mut p).then_some(p)); }
        hits.extend(w.ordnance.plates.iter().map(|q| q.trace(a, b)));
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
        out
    }
    /// Find the solids within reach, unless nothing changed since the last time.
    fn choose(&mut self, w: &World) {
        let look = w.look.filter(|l| l.reach > 0.);
        let key = look.map(|l| Key { at: l.at, reach: l.reach, revisions: [w.rock_revision, w.stone_damage.revision, w.forest.revision ^ w.forest.root_revision << 16, w.housing.revision, w.survival.revision, w.storage.revision] });
        if key == self.key { return; }
        self.key = key;
        self.solids.clear();
        self.plane = None;
        self.mesh.v.clear();
        let mut found: [Vec<(u32, u32)>; SOURCES] = Default::default();
        if let Some(look) = look {
            let still = |_: &Vertex| 0.;
            found[Source::Props as usize] = self.islands(&w.props, &look, |v| w.rock_index.offset(v), |v| w.meadow.flowers.stem(v.anchor()) < 0);
            found[Source::Loose as usize] = self.islands(&w.survival.mesh, &look, still, |_| true);
            found[Source::Baskets as usize] = self.islands(&w.storage.mesh, &look, still, |_| true);
            let spans = w.forest.spans.iter().map(|s| (s.first as u32, s.end as u32));
            found[Source::Wood as usize] = self.listed(&w.forest.standing, &look, spans, false);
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
        let first = v.iter().find(|v| !matches!(v.attrs & 255, LEAF | FALLEN | PETAL)).unwrap_or(&v[0]);
        let mut inside = Interior::from_skin(first, hash32(first.x.to_bits() ^ first.z.to_bits().rotate_left(9)));
        // Several materials can share one mesh. Each piece of a cut follows its own skin.
        if inside.cells.kind != Kind::Wood { inside.cells.kind = Kind::Mixed; }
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
