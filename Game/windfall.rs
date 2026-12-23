use crate::growth::plant;
pub use crate::forest::*;
pub use crate::plants::*;
use crate::world::World;
use shaping::Frame;

// Generate old storm debris with the same pine and the same junction cut
// as a living tree. The neighbouring standing trees grow independently.
// The entire bough, its grain and its needles remain one physical object.
struct Spray { frame: treeparts::Frame, forward: V3, side: V3, needles: Vec<V3> }
impl Spray {
    /// None unless the bough is an armful which spreads out on the ground.
    fn describe(m: &Mesh) -> Option<Spray> {
        let frame = treeparts::frame(m);
        let s = &frame.size;
        if s.length < 0.76 || s.length > 1.68 || s.diameter > 0.134 || frame.grams > 6300 { return None; }
        let forward = unit(up(s.b.xz() - s.a.xz(), 0.));
        let side = cross(forward, Y);
        let mut needles: Vec<V3> = vec![];
        let (mut lo, mut hi) = (0f32, 0f32);
        for l in m.limbs.iter().filter(|l| l.role == TreeRole::Foliage) {
            for v in &m.v[l.first as usize..(l.first + l.count) as usize] {
                let p = v.pos();
                // Leave enough exposed stem to aim at and pick up.
                if dot(p - s.a, forward) < 0.16 { return None; }
                let x = dot(p - s.b, side);
                (lo, hi) = (lo.min(x), hi.max(x));
                if !needles.iter().any(|&q| distance_squared(p, q) < 0.0001) { needles.push(p); }
            }
        }
        (hi - lo > 1.04 && hi - lo < 1.77).then_some(Spray { frame, forward, side, needles })
    }
}

/// Roll the branch onto its broken end and the low side of the spray.
/// Sample actual needles along the slope. Only the rigid pose changes.
fn settle(w: &World, body: &mut Downwood, spray: &Spray, mid: V2, direction: V3) -> bool {
    let s = &spray.frame.size;
    let half = distance(s.a.xz(), s.b.xz()) * 0.5;
    let (a, b) = (mid - direction.xz() * half, mid + direction.xz() * half);
    let ground = w.ground(a.x, a.y);
    let rise = w.ground(b.x, b.y) - ground;
    if ground < 0.35 || rise.abs() > half * 1.25 { return false; }
    let stem = body.shape.limbs[0];
    let base = up(a, ground + 0.91 * stem.r0);
    let side = cross(direction, Y);
    let mut pitch = rise.atan2(2. * half);
    for _ in 0..4 {
        let run = direction * pitch.cos() + Y * pitch.sin();
        let normal = cross(side, run);
        let rotate = |p: V3| run * dot(p, spray.forward) + normal * p.y + side * dot(p, spray.side);
        body.pose = Frame { origin: base - rotate(s.a), x: rotate(X), y: rotate(Y), z: rotate(Z) };
        body.pose.origin.y -= body.clearance(w, &body.pose, false);
        let (mut lowest, mut lever) = (f32::INFINITY, 0.);
        for &needle in &spray.needles {
            let p = body.pose.point(needle);
            let d = p.y - w.ground(p.x, p.z);
            if d < lowest { (lowest, lever) = (d, dot(p - base, direction)); }
        }
        if (-0.081..=0.025).contains(&lowest) {
            if body.pose.point(s.a).y - base.y > 0.07 { return false; }
            let grip = body.pose.point(blend(stem.a, stem.b, 0.38));
            return !w.rock_index.trace(&w.props, grip + Y * 1.61, grip, &mut { V3::ZERO });
        }
        pitch -= clamp((lowest + 0.025) / max(0.42, lever), -0.26, 0.26);
    }
    false
}

struct Site { handle: V2, tip: V2 }

fn clear(w: &World, p: V2, margin: f32) -> bool {
    if w.trunks.iter().any(|t| distance_squared(p, t.p) < sq(t.radius + margin)) { return false; }
    !w.survival.nodes.iter().any(|n| {
        let mut d = p - n.p.xz();
        let mut radius = n.radius();
        if n.item() == Item::Log {
            let half = 0.5 * n.objects[0].length;
            d -= n.axis * clamp(dot(d, n.axis), -half, half);
            // The axis already accounts for the length of a fallen log.
            radius = 0.26;
        }
        length_squared(d) < sq(radius + margin)
    })
}
fn open_site(w: &World, p: V2, placed: &[Site]) -> bool {
    p.x.abs() <= 16.48 && p.y >= 2.12 && p.y <= 20.44 && p.x.abs() >= 5.5 && (p.x - w.path(p.y)).abs() >= 5.93
        && !placed.iter().any(|o| distance_squared(p, 0.5 * (o.handle + o.tip)) < sq(1.76)) && clear(w, p, 0.54)
}

pub fn populate_windfall(w: &mut World) {
    if w.study || w.forest.trees.is_empty() { return; }
    const TARGET: usize = 32;
    let scene = w.scene as u32;
    let (mut growth, mut site) = (RNG::new(0x84abf9 + scene), RNG::new(0xd9aba8 + scene));
    let mut placed: Vec<Site> = vec![];
    for i in 0..24 {
        if placed.len() >= TARGET { break; }
        let mut pinewood = Mesh::default();
        treeparts::record(&mut pinewood, specimen_id((0x370000 + scene) as u64, i));
        let tint = mix_color(0x336046, if scene == 1 { 0xc28335 } else { 0x92a13f }, growth.range(0.18, 0.68));
        let height = growth.range(5.13, 6.94);
        plant(&mut pinewood, w.base.revision, treeparts::Species::Pine, &mut growth, V3::ZERO, height, tint, 1);
        for j in (1..pinewood.limbs.len()).rev() {
            if placed.len() >= TARGET { break; }
            // Each cut also takes the limbs beyond it out of the tree.
            if pinewood.limbs.get(j).is_none_or(|l| l.role != TreeRole::Branch) { continue; }
            let mut body = Downwood::default();
            let joint = treeparts::cut_at(&pinewood, j as i32, 0.);
            if !treeparts::split(&mut pinewood, joint, &mut body.shape) { continue; }
            // It fell long before anyone was here to see.
            pinewood.scars.clear();
            body.shape.scars.clear();
            let Some(spray) = Spray::describe(&body.shape) else { continue };
            for _ in 0..220 {
                let parent = site.pick(w.forest.trees.len() as i32);
                let away = radial(site.f() * TAU).xz() * site.range(1.63, 3.86);
                let p = w.forest.trees[parent as usize].base.xz() + away;
                if !open_site(w, p, &placed) { continue; }
                let direction = radial(site.f() * TAU);
                if !settle(w, &mut body, &spray, p, direction) { continue; }
                let measure = &spray.frame.size;
                let (handle, tip) = (body.pose.point(measure.a).xz(), body.pose.point(measure.b).xz());
                let near = |a: V2, b: V2, r: f32| distance_squared(a, b) < sq(r);
                if !clear(w, handle, 0.24) || !clear(w, tip, 0.64) || placed.iter().any(|o|
                    near(tip, o.tip, 1.46) || near(handle, o.tip, 0.91) || near(tip, o.handle, 0.91)) { continue; }
                body.grams = spray.frame.grams;
                body.id = specimen_id(body.shape.tree_id, body.shape.limbs[0].uid);
                body.resting = true;
                w.forest.wood.push(body);
                placed.push(Site { handle, tip });
                break;
            }
        }
    }
}
