//! Things of the world on a bench, opened by one plane that sweeps through all
//! of them: a pipe, a log, a stone, an axe and an arm. Then it sweeps through
//! someone who stands beside the bench. Nothing is changed. The
//! plane is the world's own `look`, and each thing answers it with what it is
//! made of.
use crate::boulders::{self, Rock};
use crate::error::{fail, Error, FastMap, Res};
use crate::grain::{Species, Stock};
use crate::handcraft;
use crate::insides::Interior;
use crate::world::*;
use crate::limb::{Arm, Cause, Flesh, Plan, Surface, ELBOW, SHOULDER, WRIST};
use crate::shaping::shaping::{self, Frame};
use crate::slicing::{self, Look, Plane};

enum Matter { Object(ArtifactRef), Plain(Interior), Flesh(Box<(Plan, Arm)>) }
struct Thing { skin: Mesh, pose: Frame, matter: Matter }
impl Thing {
    fn draw(&self, place: &Frame, look: Option<Look>, out: &mut Mesh) {
        let pose = shaping::combined(place, &self.pose);
        let whole = if let Matter::Object(a) = &self.matter { &a.shape } else { &self.skin };
        let Some(look) = look else { shaping::rigid(out, whole, &pose); return };
        let plane = look.plane.local(&pose);
        let half = match &self.matter {
            Matter::Object(a) => a.behind(plane),
            Matter::Plain(inside) => slicing::behind(whole, plane, inside),
            Matter::Flesh(body) => slicing::behind(whole, plane, &Flesh { plan: &body.0, arm: &body.1, place: Frame::default() }),
        };
        // What can't be opened stays whole.
        shaping::rigid(out, half.as_ref().unwrap_or(whole), &pose);
    }
}
pub struct Bench {
    things: Vec<Thing>, pub place: Frame,
    /// How high the ground is where the person stands.
    ground: f32,
}

/// A closed solid of revolution about Y. The outline runs with the matter on
/// its left, seen with Y up and the radius to the right.
fn turned(outline: &[V2], sides: usize, color: C, attrs: u32) -> Mesh {
    let mut m = Mesh::default();
    let at = |i: usize, j: usize| { let o = outline[j % outline.len()]; radial(TAU * (i % sides) as f32 / sides as f32) * o.x + Y * o.y };
    let out = |i: f32, n: V2| radial(TAU * i / sides as f32) * n.x + Y * n.y;
    for j in 0..outline.len() {
        let d = outline[(j + 1) % outline.len()] - outline[j];
        let n = v2(d.y, -d.x) / max(1e-9, length(d));
        for i in 0..sides {
            let (a, b, c, d) = (at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1));
            let (p, q) = (out(i as f32, n), out(i as f32 + 1., n));
            for (t, m1) in [([a, c, b], [p, q, q]), ([a, d, c], [p, p, q])] {
                if t[0] == t[1] || t[1] == t[2] || t[2] == t[0] { continue; }
                for k in 0..3 { m.v.push(Vertex::new(t[k], m1[k], color, attrs)); }
            }
        }
    }
    m
}
/// A closed box of wood that grew along `along`.
fn plank(half: V3, along: Stock) -> Mesh {
    let mut m = Mesh::default();
    let p = |i: usize| half * v3(if i & 1 == 0 { -1. } else { 1. }, if i & 2 == 0 { -1. } else { 1. }, if i & 4 == 0 { -1. } else { 1. });
    for q in [[0, 4, 6, 2], [1, 3, 7, 5], [0, 1, 5, 4], [2, 6, 7, 3], [0, 2, 3, 1], [4, 5, 7, 6]] { m.quad(p(q[0]), p(q[1]), p(q[2]), p(q[3]), 0xdfae72, HANDLE); }
    for v in &mut m.v { along.mark(v); }
    m
}
/// The shell that a point of the mesh belongs to.
fn island(m: &Mesh, seed: V3) -> Mesh {
    let mut number: FastMap<(u32, u32, u32), u32> = FastMap::default();
    let ids: Vec<u32> = m.v.iter().map(|v| { let n = number.len() as u32; *number.entry((v.x.to_bits(), v.y.to_bits(), v.z.to_bits())).or_insert(n) }).collect();
    let mut up: Vec<u32> = (0..number.len() as u32).collect();
    fn root(up: &mut [u32], mut i: u32) -> u32 { while up[i as usize] != i { up[i as usize] = up[up[i as usize] as usize]; i = up[i as usize]; } i }
    for t in ids.chunks_exact(3) { for k in 1..3 { let (a, b) = (root(&mut up, t[0]), root(&mut up, t[k])); up[a as usize] = b; } }
    let near = (0..m.v.len()).min_by(|&a, &b| distance_squared(m.v[a].pos(), seed).total_cmp(&distance_squared(m.v[b].pos(), seed))).unwrap_or(0);
    let own = root(&mut up, ids[near]);
    Mesh { v: m.v.chunks_exact(3).zip(ids.chunks_exact(3)).filter(|(_, t)| root(&mut up, t[0]) == own).flat_map(|(t, _)| t.iter().copied()).collect(), ..Mesh::default() }
}

/// A place beside the path for something to look at, its front `turn` radians
/// past the sun. Every spot of `scene` should lie in the sun, be seen from the
/// eye it comes with, and have no trunk close behind it. The ground from `lo`
/// to `hi` should be level and free of flowers.
pub fn clearing(w: &World, turn: f32, scene: &[(V3, V3)], lo: V2, hi: V2) -> Frame {
    let turn = w.sun.x.atan2(w.sun.z) + turn;
    let front = v3(turn.sin(), 0., turn.cos());
    let flowers: Vec<_> = w.meadow.flowers.heads.iter().map(|h| &w.meadow.stems[h.stem as usize]).collect();
    let clear = |a: V3, b: V3| !w.forest.index.trace(&w.forest.standing, a, b, &mut V3::default()) && !w.rock_index.trace(&w.props, a, b, &mut V3::default());
    let cost = |place: &Frame| {
        let mut cost = 0.;
        for &(p, eye) in scene {
            let (q, eye) = (place.point(p), place.point(eye));
            if !clear(q, q + w.sun * 25.) { cost += 1.; }
            if !clear(q, eye) { cost += 1.; }
            if !clear(q, q + unit(q - eye) * 2.5) { cost += 0.5; }
        }
        cost *= 12. / scene.len() as f32;
        for i in 0..12 { cost += 2. * (w.floor(place.point(v3(blend(lo.x, hi.x, i as f32 / 11.), 0., 0.)).xz()) - place.origin.y).abs(); }
        for s in &flowers {
            let q = shaping::inverse_point(place, v3(s.base.x, s.base.y, s.base.z));
            if q.x > lo.x && q.x < hi.x && q.z > lo.y && q.z < hi.y && s.base.w > 0.4 { cost += 0.8; }
        }
        cost
    };
    let mut best = (f32::INFINITY, Frame::default());
    for k in 0..350 {
        let z = 15. - 0.25 * (k / 7) as f32;
        let p = v2(w.path(z) + 0.7 * (k % 7) as f32 - 2.1, z);
        let place = Frame::new(up(p, w.floor(p)), cross(Y, front), Y, front);
        let cost = cost(&place);
        if cost < best.0 { best = (cost, place); }
    }
    best.1
}

impl Bench {
    fn site(w: &World) -> Frame {
        let mut scene: Vec<(V3, V3)> = (0..12).map(|i| (v3(-1.1 + 0.2 * i as f32, 0.95, 0.02), v3(0.6, 1.6, 2.7))).collect();
        scene.extend((0..9).map(|i| (v3(Self::STAND, 0.3 + 0.2 * i as f32, 0.02), v3(Self::STAND - 0.2, 1.4, 2.8))));
        clearing(w, 0.45, &scene, v2(-1.4, -0.3), v2(Self::STAND + 0.5, 2.2))
    }
    pub fn new(w: &World) -> Res<Bench> {
        let place = Self::site(w);
        let ground = w.floor(place.point(X * Self::STAND).xz()) - place.origin.y;
        let mut b = Bench { things: Vec::new(), place, ground };
        const TOP: f32 = 0.72;
        // The bench: a slab across two rounds of a pine.
        let slab = Stock::grown(v3(-2., 0.22, -0.05), v3(2., 0.22, -0.05), 3., Species::Pine, 4);
        b.add(plank(v3(1.32, 0.035, 0.24), slab), Frame { origin: Y * (TOP - 0.035), ..Frame::default() }, 0x5a);
        for x in [-0.92, 0.92] {
            let round = Self::log(0.15, 0.65, 14, Species::Pine);
            b.add(round, Frame { origin: v3(x, 0.325, 0.), ..Frame::default() }, 0x5b);
        }
        // A cast iron pipe with a flange at each end.
        let (bore, wall, rim, half, thick) = (0.043, 0.055, 0.088, 0.17, 0.016);
        let pipe = turned(&[v2(bore, -half), v2(rim, -half), v2(rim, thick - half), v2(wall + 0.004, thick - half), v2(wall, thick - half + 0.006),
            v2(wall, half - thick - 0.006), v2(wall + 0.004, half - thick), v2(rim, half - thick), v2(rim, half), v2(bore, half)], 72, 0x77808a, STEEL);
        b.add(pipe, Frame { origin: v3(-1.08, TOP + half, 0.), ..Frame::default() }, 0x5c);
        // A log that lies with its end to the viewer.
        let log = Self::log(0.135, 0.42, 22, Species::Oak);
        let turn = shaping::along(v3(-0.70, TOP + 0.135, 0.), unit(v3(0.36, 0., 1.)));
        b.add(log, turn, 0x5d);
        // A granite boulder.
        let mut stone = Mesh::default();
        boulders::rock(&mut stone, Rock::Granite, boulders::WEATHERED, &mut RNG::new(27), V3::ZERO, v3(0.23, 0.18, 0.20), 0x9a958c);
        let low = shaping::bounds(&stone).lo.y;
        b.add(stone, Frame { origin: v3(-0.17, TOP - low - 0.004, 0.), ..Frame::default() }, 0x5e);
        b.things.push(Self::axe(v3(0.36, TOP - 0.03, 0.))?);
        b.things.push(Self::arm(v3(0.88, TOP, 0.))?);
        Ok(b)
    }
    fn add(&mut self, skin: Mesh, pose: Frame, seed: u32) {
        let inside = Interior::from_skin(&skin.v[0], seed);
        self.things.push(Thing { skin, pose, matter: Matter::Plain(inside) });
    }
    /// A round of a stem with both ends sawn as a player saws them, about its
    /// middle along Y.
    fn log(radius: f32, length: f32, sides: i32, species: Species) -> Mesh {
        let mut m = Mesh::default();
        treeparts::record(&mut m, 77 + sides as u64);
        treeparts::rod(&mut m, -1, TreeRole::Trunk, -Y * length, Y * length, radius * 1.05, radius * 0.96, sides, 0x6b5a49, species);
        let half = shaping::cleave(&m, Y, 0.5 * length, None).left;
        shaping::cleave(&half, Y, -0.5 * length, None).right
    }
    /// Smelted, forged and bound as a player does it.
    fn axe(foot: V3) -> Res<Thing> {
        let grown = |item, i| crate::forage_shapes::forage::grow(item, specimen_id(0x51ce, i), 0, false, true);
        let bloom = crate::industry::Bloomery::lump(specimen_id(0x51ce, 1), 900_000, 1150., true);
        let Some(head) = handcraft::preview(&bloom, Form::Axe) else { fail!("The iron would not take the shape of an axe") };
        let Some(wood) = (0..90).map(|i| grown(Item::Stick, 2000 + i)).find(|a| handcraft::handle(a) && a.length > 0.5) else { fail!("No stick suits an axe") };
        let axe = handcraft::bind(&wood, &head, &workshop::twist(&[grown(Item::Fibre, 3000), grown(Item::Fibre, 3001)])).map_err(Error::new)?;
        let low = shaping::bounds(&axe.shape).lo.y;
        Ok(Thing { skin: Mesh::default(), pose: Frame { origin: foot - Y * low, ..Frame::default() }, matter: Matter::Object(axe) })
    }
    /// The arm of the exhibit "limb", taken off below the shoulder. A blade has
    /// cut it, and the plane goes through that wound.
    fn arm(foot: V3) -> Res<Thing> {
        let plan = Plan::load("Assets/Body/male-arm.body")?;
        let mut arm = Arm::default();
        let joint = |j: usize| plan.joints[j].at;
        let down = unit(joint(ELBOW) - joint(SHOULDER));
        // The way the two bones face, and the side of the arm away from the body.
        let side = unit(cross(down, joint(WRIST) - joint(ELBOW)));
        let side = if side.x < 0. { -side } else { side };
        let out = cross(unit(joint(WRIST) - joint(ELBOW)), side);
        let hit = blend(joint(ELBOW), joint(WRIST), 0.38);
        let at = plan.bend(hit, &arm.pose(&plan));
        arm.strike(&plan, at + out * 0.08, at - out * 0.03, side, 0.024, 0.007, 60., Cause::Blade);
        let mut body = Mesh::default();
        Surface::build(&plan, &arm).draw(&plan, &arm, |p| p, &mut body);
        let cut = slicing::slice(&body, Plane::through(joint(SHOULDER) + down * 0.15, down), &Flesh { plan: &plan, arm: &arm, place: Frame::default() });
        let Ok(cut) = cut else { fail!("The arm could not be taken off") };
        let skin = island(&cut.front, joint(WRIST));
        // Stand it on the cut, its two bones in the plane that will open it.
        let base = joint(SHOULDER) + down * 0.15;
        // Rows of the turn that lays `down` on Y.
        let (x, y, z) = (cross(down, side), down, side);
        let turn = Frame { origin: V3::ZERO, x: v3(x.x, y.x, z.x), y: v3(x.y, y.y, z.y), z: v3(x.z, y.z, z.z) };
        let origin = foot - turn.direction(base);
        Ok(Thing { skin, pose: Frame { origin, ..turn }, matter: Matter::Flesh(Box::new((plan, arm))) })
    }
    /// Someone who stands beside the bench and looks at it, their left side to
    /// the viewer.
    pub fn person(&self, w: &World, build: crate::skin::Build) -> anatomy::Human {
        let p = self.place.point(X * Self::STAND).xz();
        let mut e = Eye { p: up(p, w.floor(p) + 1.58), ..Default::default() };
        e.look_at(e.p - self.place.x);
        let mut person = anatomy::Human { active: true, inspect: true, build, stride: 0.9, ..Default::default() };
        person.place(e, V3::ZERO, V3::ZERO, 0.);
        person.previous = person.pose;
        person
    }
    const STAND: f32 = 2.15;
    /// The plane at a moment of the film: from the front to the middle of
    /// everything on the bench, then back, and from the left side of the person
    /// to their middle.
    pub fn look(&self, t: f32) -> Option<Look> {
        // So far out the plane meets nothing yet.
        const ASIDE: f32 = 0.42;
        // The two halves of the brain leave only a gap in the very middle.
        let brain = 0.008 * (1. - smooth(0.88, 0.93, t));
        let depth = if t < 0.5 { blend(ASIDE, 0., smooth(0.03, 0.25, t)) } else if t < 0.58 { blend(0., ASIDE, smooth(0.50, 0.56, t)) } else { blend(ASIDE, brain, smooth(0.58, 0.79, t)) };
        // Everything on the bench follows the plane, whatever its reach.
        let (at, reach) = if t < 0.5 { (V3::ZERO, 0.) } else { (v3(Self::STAND, self.ground + 0.9, 0.), 0.3) };
        (depth < ASIDE).then(|| Look { plane: Plane::through(self.place.point(Z * depth), self.place.direction(Z)), at: self.place.point(at), reach })
    }
    /// Around the whole bench while it opens, close along all of it, and then
    /// to the person: all of them first, and close from head to hip at the end.
    pub fn view(&self, t: f32) -> (V3, f32, V3) {
        let (over, close, down) = (smooth(0.49, 0.58, t), smooth(0.78, 0.85, t), smooth(0.86, 1., t));
        let stand = v3(Self::STAND, self.ground, 0.);
        let focus = stand + blend(v3(0., 0.88, 0.), v3(0.065, blend(1.61, 1.05, down), 0.), close);
        let from = focus + blend(v3(-0.35, 0.25, 2.9), v3(-0.10, 0.05, blend(0.62, 0.86, down)), close);
        let (view, wide, center) = self.along(2. * t);
        (self.place.point(blend(view, from, over)), blend(wide, 38., over), self.place.point(blend(center, focus, over)))
    }
    fn along(&self, t: f32) -> (V3, f32, V3) {
        let near = smooth(0.42, 0.58, t);
        let yaw = blend(blend(-0.75f32, 0.35, smooth(0., 0.5, t)), 0.22, near);
        let along = blend(-1.0f32, 0.88, smooth(0.52, 0.98, t));
        // Look up at the head of the axe on the way.
        let up = 0.18 * smooth(0., 0.8, along) + 0.20 * smooth(0.12, 0.36, along) * (1. - smooth(0.50, 0.80, along));
        let focus = v3(near * along, 0.88 + near * up, 0.);
        let from = focus + v3(yaw.sin(), 0., yaw.cos()) * blend(2.75f32, blend(0.66, 0.5, smooth(0.4, 0.85, along)), near) + Y * blend(0.75f32, 0.16, near);
        (from, 47., focus)
    }
    pub fn draw(&self, look: Option<Look>, out: &mut Mesh) { for thing in &self.things { thing.draw(&self.place, look, out); } }
}
