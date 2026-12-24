//! What a tree remembers of a lost branch. Every cut goes through
//! `treeparts::split_with`, which leaves a `Scar` on both sides. Scars are kept
//! in the coordinates of the stem they are in, so they survive falling,
//! splitting, carrying and saving, and they are drawn on whatever surface of
//! that wood is exposed today.
//!
//! A new scar has no date until the cut is committed to the world. Previews
//! and generated windfall never get that far.
use crate::error::Res;
use crate::grain::Stock;
use crate::mesh::*;
use crate::tree_parts::treeparts;

/// The surface that one scar shows on, on one limb. Each vertex comes with
/// its index in the wood and its place in the mark.
#[derive(Clone)]
struct Mark { scar: usize, limb: i32, species: crate::grain::Species, skin: Vec<(u32, Vertex, V3)> }

/// All marks of a piece of wood, in its own coordinates. They change only when
/// the wood is cut, however far it falls and however old they grow.
#[derive(Clone, Default)]
pub struct Marks { list: Vec<Mark>, skin: (usize, usize, usize), scars: Vec<Scar> }
impl Marks {
    fn key(m: &Mesh) -> (usize, usize, usize) { (m.v.as_ptr() as usize, m.v.len(), m.limbs.len()) }
    /// Whether these are still the marks of this wood.
    pub fn fresh(&self, m: &Mesh) -> bool {
        self.skin == Self::key(m) && self.scars.len() == m.scars.len()
            && self.scars.iter().zip(&m.scars).all(|(a, b)| (a.limb, a.p, a.axis, a.radius, a.end) == (b.limb, b.p, b.axis, b.radius, b.end))
            && self.list.iter().flat_map(|k| &k.skin).all(|(i, v, _)| { let u = &m.v[*i as usize]; (u.x, u.y, u.z, u.normal, u.albedo, u.attrs) == (v.x, v.y, v.z, v.normal, v.albedo, v.attrs) })
    }
    pub fn of(m: &Mesh) -> Marks {
        let mut list = vec![];
        for (scar, s) in m.scars.iter().enumerate() {
            let home = m.limbs.iter().position(|l| l.uid == s.limb && l.role != TreeRole::Foliage);
            let stock = match home {
                Some(i) => Stock::of(m, &m.limbs[i]),
                None if m.limbs.is_empty() => m.v.chunks_exact(3).filter(|t| t[0].grained())
                    .max_by(|a, b| area(a).total_cmp(&area(b))).and_then(Stock::fit),
                None => None,
            };
            let Some(stock) = stock else { continue };
            let axis = unit(stock.x * s.axis.x + stock.y * s.axis.y + stock.z * s.axis.z);
            let center = stock.point(s.p);
            // The mark's own axes. A side wound looks along the lost branch and an
            // end keeps the axes of its stem, so its rings continue in place.
            let (x, y, z) = if s.end { (stock.x, stock.y, stock.z) } else {
                let y = unit(stock.y - axis * dot(stock.y, axis));
                (axis, y, cross(axis, y))
            };
            let reach = s.radius * if s.end { 1.12 } else { 6.5 };
            let mut trace = |limb: i32, first: usize, count: usize| {
                let mut skin = vec![];
                for (k, t) in m.v[first..first + count].chunks_exact(3).enumerate() {
                    let kind = t[0].attrs & 255;
                    let side = kind == TIMBER;
                    if !(side || kind == HANDLE) || !t[0].grained() || (s.end && side) { continue; }
                    let p = [t[0].pos(), t[1].pos(), t[2].pos()];
                    // Most of the stem is nowhere near the wound.
                    let (lo, hi) = (vmin(vmin(p[0], p[1]), p[2]), vmax(vmax(p[0], p[1]), p[2]));
                    if distance_squared(vmax(lo, vmin(hi, center)), center) > reach * reach * 1.001 { continue; }
                    if distance_squared(crate::stone_damage::mineral::closest_point(center, p[0], p[1], p[2]), center) > reach * reach { continue; }
                    let n = face(p[0], p[1], p[2]);
                    if dot(n, axis) < if s.end { 0.25 } else { 0.05 } { continue; }
                    skin.extend((first + 3 * k..).zip(t).map(|(i, v)| {
                        let d = v.pos() - center;
                        // A wound is small, so it uses finer steps up the stem.
                        (i as u32, *v, v3(dot(d, x), dot(d, y) * 4. + 16., dot(d, z)))
                    }));
                }
                if !skin.is_empty() { list.push(Mark { scar, limb, species: stock.species, skin }); }
            };
            if m.limbs.is_empty() { trace(-1, 0, m.v.len()); continue; }
            let home = home.unwrap();
            for (i, l) in m.limbs.iter().enumerate() {
                // A wound at a joint also shows on the next piece of the stem.
                let joined = l.role != TreeRole::Foliage && l.role != TreeRole::Branch && (l.parent == home as i32 || m.limbs[home].parent == i as i32);
                if i == home || joined { trace(i as i32, l.first as usize, l.count as usize); }
            }
        }
        Marks { list, skin: Self::key(m), scars: m.scars.clone() }
    }
    /// Draw the marks at time `now`. `place` moves a point of a limb and `turn`
    /// a direction into the drawn frame.
    pub fn draw(&self, m: &Mesh, now: u64, out: &mut Mesh, place: impl Fn(i32, V3) -> V3, turn: impl Fn(i32, V3) -> V3) {
        out.v.reserve(self.list.iter().map(|k| k.skin.len()).sum());
        for k in &self.list {
            let s = &m.scars[k.scar];
            let word = s.word(now);
            let frozen = if s.died == 0 { 0 } else { (s.healed(s.died) * 7.) as u32 };
            for (_, v, q) in &k.skin {
                let mut w = Vertex { albedo: word, attrs: WOUND, normal: 0, ..*v };
                w.set_pos(place(k.limb, v.pos()));
                w.normal = Vertex::encode(turn(k.limb, v.normal_vector()));
                w.set_grain(crate::grain::Grain { p: *q, species: k.species, girth: frozen });
                out.v.push(w);
            }
        }
    }
}
/// Draw the wounds of `m` at time `now`.
pub fn dress(m: &Mesh, now: u64, out: &mut Mesh, place: impl Fn(i32, V3) -> V3, turn: impl Fn(i32, V3) -> V3) {
    if !m.scars.is_empty() { Marks::of(m).draw(m, now, out, place, turn); }
}
fn area(t: &[Vertex]) -> f32 { length_squared(cross(t[1].pos() - t[0].pos(), t[2].pos() - t[0].pos())) }

/// The scar left on the piece holding limb `l`, seen from a cut at `p`.
/// `axis` points out of the wood that stays.
pub fn mark(m: &Mesh, l: &TreeLimb, p: V3, axis: V3, radius: f32, end: bool) -> Option<Scar> {
    let s = Stock::of(m, l)?;
    let mut at = s.local(p);
    if !end {
        // Branches begin at the pith. The wound is where it left the bark.
        let t = saturate(treeparts::projection(l, p));
        let out = unit(axis - s.y * dot(axis, s.y));
        at = s.local(blend(l.a, l.b, t) + s.y * (dot(axis, s.y) / max(0.2, dot(axis, out)) * blend(l.r0, l.r1, t)) + out * blend(l.r0, l.r1, t));
    }
    Some(Scar { limb: l.uid, p: at, axis: v3(dot(axis, s.x), dot(axis, s.y), dot(axis, s.z)), radius, end, ..Default::default() })
}
/// Give new scars their date, and stop the healing in wood without roots.
pub fn settle(m: &mut Mesh, now: u64, rooted: bool) {
    let now = now.max(1);
    for s in &mut m.scars {
        if s.born == 0 { s.born = now; }
        if !rooted && s.died == 0 { s.died = now; }
    }
}
/// Keep the scars that lie in this piece of the stem.
pub fn keep(m: &mut Mesh) {
    if m.scars.is_empty() { return; }
    let mut scars = std::mem::take(&mut m.scars);
    scars.retain(|s| m.limbs.iter().any(|l| l.uid == s.limb && Stock::of(m, l).is_some_and(|k| {
        let (a, b) = (k.local(l.a).y, k.local(l.b).y);
        s.p.y > min(a, b) - s.radius && s.p.y < max(a, b) + s.radius
    })));
    m.scars = scars;
}
pub fn archive(ar: &mut crate::archive::Archive, m: &mut Mesh) -> Res {
    ar.list(&mut m.scars, 65536, |ar, s| {
        crate::archive::fields!(ar; s.limb, s.p, s.axis, s.radius, s.end, s.torn, s.born, s.died);
        crate::archive::check(length_squared(s.p) < 1.0e4 && (0.9..1.1).contains(&length_squared(s.axis)) && s.radius > 0. && s.radius < 10.)
    })
}
