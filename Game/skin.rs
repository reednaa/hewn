//! The skin a person wears: a smooth body modelled in Blender, bent by the
//! same sections that take hits. `Art/Body/export.py` writes the files.
//!
//! Sections say where the trunk, wrists and ankles are. The limbs between
//! them keep the true lengths of the model, so elbows and knees are solved
//! here. Bones are blended as dual quaternions, which keeps a bent elbow or a
//! twisted wrist from collapsing.
use crate::error::{fail, Error, Res};
use crate::human::anatomy::*;
use crate::math::*;
use crate::mesh::{Mesh, Vertex};
use crate::shaping::shaping::{combined, Frame};
use std::sync::LazyLock;

pub const BONES: usize = 51;
/// Bones of one side, counted from `side`.
const SHOULDER: usize = 0;
const UPPER: usize = 1;
const FORE: usize = 2;
const TWIST: usize = 3;
const PALM: usize = 4;
const DIGIT: usize = 5;
const THIGH: usize = 20;
const SHIN: usize = 21;
const FOOT: usize = 22;
const fn side(s: usize) -> usize { 5 + 23 * s }
/// The trunk's bones run up from the hips, the sections down from the head.
const fn trunk(part: Part) -> usize { HIPS - part }
/// Drawn by `Flesh` in World.metal. The next byte is wetness.
const FLESH: u32 = crate::limb::FLESH;

static SKINS: LazyLock<Res<Vec<Skin>>> = LazyLock::new(|| ["man", "woman"].into_iter().map(Skin::load).collect());
/// Load both skins, or say why the game cannot start.
pub fn ready() -> Res { SKINS.as_ref().map(|_| ()).map_err(|e| Error::new(e.0.clone())) }
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, PartialOrd, Ord)]
#[repr(usize)]
pub enum Build { #[default] Man, Woman }
impl Build {
    pub const NAMES: [&str; 2] = ["Man", "Woman"];
    pub fn from_index(i: usize) -> Build { if i == 1 { Build::Woman } else { Build::Man } }
    /// A guest's body follows from who they are, so it never changes.
    pub fn of_guest(self, id: u64) -> Build { Self::from_index((self as usize + (id % 2) as usize) % 2) }
    pub fn skin(self) -> &'static Skin {
        &SKINS.as_ref().unwrap_or_else(|e| panic!("{}", e.0))[self as usize]
    }
}

/// A rotation and a shift in one, ready to blend.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C)]
pub struct Bone { pub q: [f32; 4], pub d: [f32; 4] }
impl Bone {
    pub fn new(f: &Frame) -> Bone {
        let (x, y, z, t) = (f.x, f.y, f.z, f.origin);
        let trace = x.x + y.y + z.z;
        let q = if trace > 0. { [y.z - z.y, z.x - x.z, x.y - y.x, 1. + trace] }
            else if x.x > y.y && x.x > z.z { [1. + x.x - y.y - z.z, y.x + x.y, z.x + x.z, y.z - z.y] }
            else if y.y > z.z { [y.x + x.y, 1. - x.x + y.y - z.z, z.y + y.z, z.x - x.z] }
            else { [z.x + x.z, z.y + y.z, 1. - x.x - y.y + z.z, x.y - y.x] };
        let n = q.iter().map(|v| v * v).sum::<f32>().sqrt();
        let [a, b, c, w] = q.map(|v| v / n);
        let d = [0.5 * (t.x * w + t.y * c - t.z * b), 0.5 * (t.y * w + t.z * a - t.x * c), 0.5 * (t.z * w + t.x * b - t.y * a), -0.5 * (t.x * a + t.y * b + t.z * c)];
        Bone { q: [a, b, c, w], d }
    }
    pub fn mix(bones: &[Bone; BONES], v: &Point) -> Bone {
        Self::blend(v.bones.iter().zip(&v.weights).filter(|w| *w.1 > 0).map(|(&b, &w)| (bones[b as usize], w as f32 / 255.)))
    }
    /// One motion out of several, by their shares.
    pub fn blend(parts: impl Iterator<Item = (Bone, f32)>) -> Bone {
        let mut out = Bone::default();
        let mut first = None;
        for (b, w) in parts {
            let same = first.get_or_insert(b.q).iter().zip(&b.q).map(|(a, b)| a * b).sum::<f32>();
            let w = w * if same < 0. { -1. } else { 1. };
            for i in 0..4 { out.q[i] += w * b.q[i]; out.d[i] += w * b.d[i]; }
        }
        let n = 1. / out.q.iter().map(|v| v * v).sum::<f32>().sqrt();
        Bone { q: out.q.map(|v| v * n), d: out.d.map(|v| v * n) }
    }
    pub fn turn(&self, p: V3) -> V3 {
        let (r, w) = (v3(self.q[0], self.q[1], self.q[2]), self.q[3]);
        p + 2. * cross(r, cross(r, p) + p * w)
    }
    pub fn point(&self, p: V3) -> V3 { self.turn(p) + self.shift() }
    fn shift(&self) -> V3 {
        let (r, w, d) = (v3(self.q[0], self.q[1], self.q[2]), self.q[3], v3(self.d[0], self.d[1], self.d[2]));
        2. * (d * w - r * self.d[3] + cross(r, d))
    }
    /// Where a point was before the motion.
    pub fn back(&self, p: V3) -> V3 {
        let [x, y, z, w] = self.q;
        Bone { q: [-x, -y, -z, w], d: [0.; 4] }.turn(p - self.shift())
    }
}
pub(crate) fn inverse(f: &Frame) -> Frame {
    let (x, y, z) = (v3(f.x.x, f.y.x, f.z.x), v3(f.x.y, f.y.y, f.z.y), v3(f.x.z, f.y.z, f.z.z));
    let o = f.origin;
    Frame { origin: v3(-dot(f.x, o), -dot(f.y, o), -dot(f.z, o)), x, y, z }
}
/// `y` is kept, `x` only leans.
fn upright(origin: V3, y: V3, x: V3) -> Frame {
    let z = unit(cross(x, y));
    Frame { origin, x: cross(y, z), y, z }
}
fn spin(at: V3, axis: V3, angle: f32) -> Frame {
    let (s, c) = angle.sin_cos();
    let turn = |v: V3| v * c + cross(axis, v) * s + axis * (dot(axis, v) * (1. - c));
    Frame { origin: at - turn(at), x: turn(X), y: turn(Y), z: turn(Z) }
}
fn between(a: &Frame, b: &Frame, t: f32) -> Frame {
    if t <= 0. { return *a; }
    if t >= 1. { return *b; }
    let z = unit(blend(a.z, b.z, t) + a.x * (1.0e-4));
    let y = blend(a.y, b.y, t);
    let x = unit(cross(y, z));
    Frame { origin: blend(a.origin, b.origin, t), x, y: cross(z, x), z }
}
/// Two links from `a` towards `b`, bulging towards `pole`. Returns the middle
/// joint, the far end and the direction of the bulge.
fn chain(a: V3, b: V3, pole: V3, near: f32, far: f32) -> (V3, V3, V3) {
    let axis = unit(b - a);
    let d = clamp(distance(a, b), (near - far).abs() + 0.02, 0.9985 * (near + far));
    let v = pole - a;
    let side = v - axis * dot(v, axis);
    let side = if length_squared(side) > 1.0e-8 { unit(side) } else { unit(cross(axis, if axis.y.abs() < 0.9 { Y } else { Z })) };
    let along = (sq(d) + sq(near) - sq(far)) / (2. * d);
    (a + axis * along + side * max(0., sq(near) - sq(along)).sqrt(), a + axis * d, side)
}

/// One vertex as the GPU reads it.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct Point { p: [f32; 3], normal: u32, bones: [u8; 4], weights: [u8; 4] }
const _: () = assert!(size_of::<Point>() == 24);
impl Point {
    /// A point that moves with the bones of others, by their shares. Only the
    /// four strongest bones count.
    pub fn new(p: V3, normal: V3, with: &[(&Point, f32)]) -> Point {
        let mut found: Vec<(u8, f32)> = Vec::with_capacity(8);
        for &(o, share) in with { for (&b, &w) in o.bones.iter().zip(&o.weights) {
            if w == 0 || share <= 0. { continue; }
            let w = w as f32 * share;
            match found.iter_mut().find(|f| f.0 == b) { Some(f) => f.1 += w, None => found.push((b, w)) }
        } }
        found.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        found.truncate(4);
        let sum: f32 = found.iter().map(|f| f.1).sum();
        let (mut bones, mut weights, mut left) = ([0; 4], [0; 4], 255);
        for (i, &(b, w)) in found.iter().enumerate().rev() {
            // The strongest takes what rounding leaves.
            let w = if i == 0 { left } else { min((w * 255. / sum).round() as i32, left) };
            (bones[i], weights[i]) = (b, w as u8);
            left -= w;
        }
        let n = unit(normal) * 127.5 + 127.5;
        let level = |f: f32| clamp(f.round(), 0., 255.) as u32;
        Point { p: [p.x, p.y, p.z], normal: level(n.x) | level(n.y) << 8 | level(n.z) << 16, bones, weights }
    }
    /// A point inside the trunk moves with the trunk alone, one of a limb with
    /// its section alone. Hands have too many bones to say.
    pub(crate) fn within(p: V3, part: Part, with: &[(&Point, f32)]) -> Option<Point> {
        let own = |bones: [u8; 4], weights: [u8; 4]| Point { p: [p.x, p.y, p.z], normal: 0, bones, weights };
        if part > HIPS { return (part != L_HAND && part != R_HAND).then(|| own([follows(part) as u8, 0, 0, 0], [255, 0, 0, 0])); }
        let mut trunk = with.to_vec();
        let inner: Vec<Point> = trunk.iter().map(|w| own(w.0.bones, std::array::from_fn(|i| if (w.0.bones[i] as usize) < 5 { w.0.weights[i] } else { 0 }))).collect();
        for (t, i) in trunk.iter_mut().zip(&inner) { t.0 = i; }
        Some(Point::new(p, Y, &trunk)).filter(Point::bound)
    }
    /// Whether any bone moves it.
    pub fn bound(&self) -> bool { self.weights[0] > 0 }
    pub fn at(&self) -> V3 { v3(self.p[0], self.p[1], self.p[2]) }
    pub fn normal(&self) -> V3 { unit(v3((self.normal & 255) as f32, ((self.normal >> 8) & 255) as f32, ((self.normal >> 16) & 255) as f32) - 127.5) }
}
/// Parts of the surface that can be hidden: the rest, left arm, right arm,
/// neck and head.
pub const REGIONS: usize = 4;
pub const LEFT: usize = 1;
pub const RIGHT: usize = 2;
pub const CROWN: usize = 3;
#[derive(Clone, Default)]
pub struct Level {
    pub points: Vec<Point>,
    /// Resting colour, with wetness in the high byte.
    pub tint: Vec<u32>,
    pub index: Vec<u32>,
    /// Where each region starts in `index`, and the end of the last.
    pub region: [usize; REGIONS + 1],
    /// The section each vertex lies in, and its place there.
    part: Vec<u8>, local: Vec<V3>,
}
impl Level {
    /// Some faces of the skin in a pose. `tint` holds a colour for each point.
    pub fn bend(&self, bones: &[Bone; BONES], tint: &[u32], faces: std::ops::Range<usize>, out: &mut Mesh) {
        let mut done = vec![None; self.points.len()];
        out.v.reserve(faces.len());
        for &i in &self.index[faces] {
            out.v.push(*done[i as usize].get_or_insert_with(|| {
                let (p, c) = (&self.points[i as usize], tint[i as usize]);
                let b = Bone::mix(bones, p);
                Vertex::new(b.point(p.at()), b.turn(p.normal()), c & 0xffffff, FLESH | (c >> 24) << 8)
            }));
        }
    }
}
pub struct Skin {
    pub levels: Vec<Level>,
    joint: [[V3; 2]; BONES],
    /// Where each section lies in the resting model.
    rest: [Frame; PARTS],
    /// Length of a section against the same limb of the model.
    stretch: [f32; PARTS],
    palm: [Frame; 2],
    curl: [[V3; 15]; 2],
    heading: [V3; 2],
}
/// Which motion each section follows.
fn follows(part: Part) -> usize {
    match part {
        HEAD..=HIPS => trunk(part),
        _ => side((part - L_ARM) % 2) + [UPPER, FORE, PALM, THIGH, SHIN, FOOT][(part - L_ARM) / 2],
    }
}
fn section(bone: usize) -> Part {
    if bone < 5 { return HIPS - bone; }
    let (s, b) = ((bone - 5) / 23, (bone - 5) % 23);
    match b { SHOULDER => CHEST, UPPER => L_ARM + s, FORE | TWIST => L_FORE + s, THIGH => L_THIGH + s, SHIN => L_CALF + s, FOOT => L_FOOT + s, _ => L_HAND + s }
}
struct Reader<'a>(&'a [u8]);
impl Reader<'_> {
    fn take(&mut self, n: usize) -> Res<&[u8]> {
        if self.0.len() < n { fail!("The file ends early"); }
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        Ok(a)
    }
    fn u32(&mut self) -> Res<u32> { Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap())) }
    fn v3(&mut self) -> Res<V3> {
        let v = [self.u32()?, self.u32()?, self.u32()?].map(f32::from_bits);
        if v.iter().any(|f| !f.is_finite() || f.abs() > 10.) { fail!("A point is out of range"); }
        Ok(v3(v[0], v[1], v[2]))
    }
}
/// What a hand does. `at` and the axes are those of the wrist, as `Skin::palm`
/// defines them: y back along the hand, z out of the palm.
#[derive(Clone, Copy)]
struct Grip { hand: Frame, curl: [f32; 6], shift: f32 }
/// A handle in a hand. `palm` points out of the palm into the handle, `back`
/// from the fingers towards the wrist.
#[derive(Clone, Copy, Debug, Default)]
pub struct Hold { pub at: V3, pub along: V3, pub palm: V3, pub back: V3 }
/// Bend of the three finger joints, then of the thumb's.
const LOOSE_HAND: [f32; 6] = [0.18, 0.28, 0.14, 0.06, 0.08, 0.10];
const FIST: [f32; 6] = [0.98, 1.28, 0.62, 0.40, 0.52, 0.55];
const HOOK: [f32; 6] = [0.35, 1.25, 0.55, 0.20, 0.25, 0.25];

impl Skin {
    fn load(name: &str) -> Res<Skin> {
        let path = crate::metal::resource("Assets").join("Body").join(format!("{name}.skin"));
        let bytes = std::fs::read(&path).map_err(|e| Error::new(format!("Could not read {}. {e}", path.display())))?;
        Self::read(&bytes)
    }
    pub fn read(bytes: &[u8]) -> Res<Skin> {
        let mut r = Reader(bytes);
        if r.take(4)? != b"HSKN" || r.u32()? != 1 || r.u32()? as usize != BONES { fail!("Not a skin this build can read"); }
        let mut joint = [[V3::ZERO; 2]; BONES];
        for j in &mut joint { *j = [r.v3()?, r.v3()?]; }
        let count = r.u32()?;
        if !(1..=4).contains(&count) { fail!("A skin has one to four levels"); }
        let mut levels = Vec::new();
        for _ in 0..count {
            let n = r.u32()? as usize;
            if n > 1 << 20 { fail!("The skin is too large"); }
            let (mut points, mut tint) = (Vec::with_capacity(n), Vec::with_capacity(n));
            for _ in 0..n {
                let p = r.v3()?;
                let (normal, color) = (r.u32()?, r.u32()?);
                let b: [u8; 8] = r.take(8)?.try_into().unwrap();
                let (bones, weights) = ([b[0], b[1], b[2], b[3]], [b[4], b[5], b[6], b[7]]);
                if bones.iter().any(|&b| b as usize >= BONES) || weights.iter().map(|&w| w as u32).sum::<u32>() != 255 { fail!("A vertex has no bone"); }
                points.push(Point { p: [p.x, p.y, p.z], normal, bones, weights });
                tint.push(color);
            }
            let (mut index, mut region) = (Vec::new(), [0; REGIONS + 1]);
            for k in 0..REGIONS {
                let t = r.u32()? as usize;
                if t > 1 << 21 { fail!("The skin is too large"); }
                for _ in 0..t * 3 {
                    let i = r.u32()?;
                    if i as usize >= n { fail!("The skin is damaged"); }
                    index.push(i);
                }
                region[k + 1] = index.len();
            }
            levels.push(Level { points, tint, index, region, part: Vec::new(), local: Vec::new() });
        }
        if !r.0.is_empty() { fail!("The skin has extra data"); }
        let at = |s: usize, b: usize| joint[side(s) + b][0];
        // Only the eyes are this wet.
        let eyes: Vec<V3> = levels[0].points.iter().zip(&levels[0].tint).filter(|(_, c)| **c >> 24 == 250).map(|(p, _)| p.at()).collect();
        if eyes.is_empty() { fail!("The skin has no eyes"); }
        let eye = eyes.iter().fold(V3::ZERO, |a, &p| a + p) / eyes.len() as f32;
        // The heights are those of `Human::place`, below eyes at 1.58 m. The
        // trunk lies on its sections, and the eyes on the camera.
        let spine = joint[trunk(BELLY)][0].z;
        let mut rest = [Frame::default(); PARTS];
        for (p, y, z) in [(HIPS, -0.688, spine), (BELLY, -0.509, spine), (CHEST, -0.288, spine), (NECK, -0.122, blend(spine, eye.z + 0.079, 0.5)), (HEAD, 0., eye.z + 0.079)] {
            rest[p].origin = v3(0., eye.y + y, z);
        }
        let mut stretch = [1.; PARTS];
        let (mut palm, mut curl, mut heading) = ([Frame::default(); 2], [[V3::ZERO; 15]; 2], [V3::ZERO; 2]);
        for s in 0..2 {
            let inward = if s == 1 { -X } else { X };
            for (part, a, b, length) in [(L_ARM + s, UPPER, FORE, 0.29), (L_FORE + s, FORE, PALM, 0.29), (L_THIGH + s, THIGH, SHIN, 0.40), (L_CALF + s, SHIN, FOOT, 0.40)] {
                let (a, b) = (at(s, a), at(s, b));
                rest[part] = upright((a + b) * 0.5, unit(a - b), X);
                stretch[part] = length / distance(a, b);
            }
            let (wrist, knuckle) = (at(s, PALM), |d: usize| at(s, DIGIT + 3 * d));
            let y = unit(wrist - (knuckle(2) + knuckle(3)) * 0.5);
            let n = cross(y, knuckle(4) - knuckle(1));
            let n = unit(n) * if dot(n, inward) < 0. { -1. } else { 1. };
            palm[s] = Frame { origin: wrist, x: cross(y, n), y, z: n };
            rest[L_HAND + s] = Frame { origin: wrist - y * 0.046, ..palm[s] };
            let middle = (1..5).map(knuckle).fold(V3::ZERO, |a, b| a + b) / 4.;
            for d in 0..5 { for k in 0..3 {
                let [a, b] = joint[side(s) + DIGIT + 3 * d + k];
                let along = unit(b - a);
                let toward = if d == 0 { unit(middle - a + n * 0.6) } else { n };
                curl[s][3 * d + k] = unit(cross(along, toward - along * dot(toward, along)));
            } }
            let [ankle, toe] = joint[side(s) + FOOT];
            heading[s] = unit(v3(toe.x - ankle.x, 0., toe.z - ankle.z));
            let z = -heading[s];
            rest[L_FOOT + s] = Frame { origin: v3(ankle.x, 0.046, ankle.z) + heading[s] * 0.055, x: cross(Y, z), y: Y, z };
        }
        let mut skin = Skin { levels, joint, rest, stretch, palm, curl, heading };
        for i in 0..skin.levels.len() {
            let part: Vec<u8> = skin.levels[i].points.iter().map(|p| section(p.bones[0] as usize) as u8).collect();
            let local = skin.levels[i].points.iter().zip(&part).map(|(p, &s)| {
                let (f, k) = (&skin.rest[s as usize], skin.stretch[s as usize]);
                let v = p.at() - f.origin;
                v3(dot(v, f.x), dot(v, f.y) * k, dot(v, f.z))
            }).collect();
            (skin.levels[i].part, skin.levels[i].local) = (part, local);
        }
        Ok(skin)
    }
    /// Where each section lies in the resting model, and how much longer it is
    /// than the same limb there.
    pub fn sections(&self) -> ([Frame; PARTS], [f32; PARTS]) { (self.rest, self.stretch) }
    fn joint(&self, s: usize, b: usize) -> V3 { self.joint[side(s) + b][0] }

    /// The motion of every bone from the resting model to the world.
    pub fn pose(&self, body: &Human) -> [Frame; BONES] {
        let mut m = [Frame::default(); BONES];
        let curl = self.limbs(&mut m, body, &body.pose);
        for s in 0..2 { self.fingers(&mut m, s, &curl[s]); }
        m
    }
    /// Move the trunk and the limbs, and tell how far each hand closes.
    fn limbs(&self, m: &mut [Frame; BONES], body: &Human, pose: &Pose) -> [[f32; 6]; 2] {
        for p in HEAD..=HIPS { m[trunk(p)] = combined(&pose[p], &inverse(&self.rest[p])); }
        std::array::from_fn(|s| {
            self.leg(m, s, pose);
            let hold = if body.physics.falling { 0. } else { body.lift * smooth(0., 0.35, body.grip(s)) };
            let f = pose[L_HAND + s];
            let out = if s == 1 { 1f32 } else { -1. };
            let elbow = pose[L_FORE + s].point(Y * 0.145);
            if let Some(h) = body.hold[s].filter(|_| !body.physics.falling) {
                let chest = &pose[CHEST];
                return self.arm(m, s, self.closed(s, &h), chest.point(v3(0.42 * out, -0.28, 0.02)));
            }
            // At rest the palms face the thighs.
            let palm = unit(f.z * 0.35 - f.x * (out * 0.94));
            let rest = Frame { origin: f.origin + f.y * 0.046, x: cross(f.y, palm), y: f.y, z: palm };
            // One hand closes on the bow. The other hooks the string, palm in.
            let (z, curl, hook) = if s == 1 { (-f.z, HOOK, 0.95) } else { (f.z, FIST, 0.35) };
            let basis = Frame { origin: V3::ZERO, x: cross(f.y, z), y: f.y, z };
            let held = self.around(s, basis, f.origin - f.y * 0.006, hook);
            let hand = if hold > 0. { between(&rest, &held, hold) } else { rest };
            // A hand that falls with a tool stays closed around it.
            let (curl, closed) = if body.hold[s].is_some() { (FIST, 1.) } else { (curl, hold) };
            let bend = std::array::from_fn(|i| blend(LOOSE_HAND[i], curl[i], closed));
            self.arm(m, s, Grip { hand, curl: bend, shift: 0.10 * hold }, elbow)
        })
    }
    /// The motion of each section from the resting model, as the skin moves.
    pub fn carried(&self, body: &Human, pose: &Pose) -> [Frame; PARTS] {
        let mut m = [Frame::default(); BONES];
        self.limbs(&mut m, body, pose);
        std::array::from_fn(|p| m[follows(p)])
    }
    /// Move the sections of each arm that holds a tool to where the skin is.
    pub fn raise(&self, body: &mut Human) {
        if body.physics.falling || body.hold.iter().all(|h| h.is_none()) { return; }
        let m = self.pose(body);
        for s in 0..2 {
            if body.hold[s].is_none() { continue; }
            for part in [L_ARM + s, L_FORE + s, L_HAND + s] { body.pose[part] = combined(&m[follows(part)], &self.rest[part]); }
        }
    }
    /// Where a handle lies in a hand that hangs or has fallen.
    pub fn dropped(body: &Human, s: usize) -> Frame {
        let f = body.pose[L_HAND + s];
        let palm = unit(f.z * 0.35 - f.x * (if s == 1 { 0.94 } else { -0.94 }));
        Frame { origin: f.origin - f.y * 0.030 + palm * 0.027, x: palm, y: cross(palm, f.y), z: f.y }
    }
    /// Place a hand so that what it holds, at `grip`, lies in the palm. At
    /// `reach` 1 it lies in the first joint of the fingers instead.
    fn around(&self, s: usize, basis: Frame, grip: V3, reach: f32) -> Frame {
        let f = &self.palm[s];
        let knuckles = (self.joint(s, DIGIT + 3) + self.joint(s, DIGIT + 12)) * 0.5;
        let middle = (self.joint(s, DIGIT + 4) + self.joint(s, DIGIT + 7)) * 0.5;
        let hold = blend(blend(f.origin, knuckles, 0.80), middle, reach) + f.z * 0.027;
        let v = hold - f.origin;
        let v = v3(dot(v, f.x), dot(v, f.y), dot(v, f.z));
        Frame { origin: grip - basis.direction(v), ..basis }
    }
    fn arm(&self, m: &mut [Frame; BONES], s: usize, grip: Grip, pole: V3) -> [f32; 6] {
        let i = side(s);
        let [a, b, c] = [UPPER, FORE, PALM].map(|j| self.joint(s, j));
        let (near, far) = (distance(a, b), distance(b, c));
        let chest = m[trunk(CHEST)];
        let mut from = chest.point(a);
        // The shoulder blade follows a hand that reaches past the arm.
        let far_off = distance(from, grip.hand.origin) - 0.99 * (near + far);
        let shift = unit(grip.hand.origin - from) * clamp(far_off, 0., grip.shift);
        from += shift;
        m[i + SHOULDER] = Frame { origin: chest.origin + shift * 0.7, ..chest };
        let (elbow, wrist, bulge) = chain(from, grip.hand.origin, pole, near, far);
        let hinge = unit(cross(unit(wrist - from), -bulge));
        let resting = unit(cross(b - a, c - b));
        let link = |p: V3, q: V3, p0: V3, q0: V3| combined(&upright(p, unit(p - q), hinge), &inverse(&upright(p0, unit(p0 - q0), resting)));
        m[i + UPPER] = link(from, elbow, a, b);
        m[i + FORE] = link(elbow, wrist, b, c);
        m[i + PALM] = combined(&Frame { origin: wrist, ..grip.hand }, &inverse(&self.palm[s]));
        grip.curl
    }
    fn fingers(&self, m: &mut [Frame; BONES], s: usize, curl: &[f32; 6]) {
        let i = side(s);
        let [b, c] = [FORE, PALM].map(|j| self.joint(s, j));
        // The hand's turn about the forearm runs out along it to the elbow.
        let axis = unit(c - b);
        let q = Bone::new(&combined(&inverse(&m[i + FORE]), &m[i + PALM])).q;
        let mut angle = 2. * dot(v3(q[0], q[1], q[2]), axis).atan2(q[3]);
        if angle > PI { angle -= TAU } else if angle < -PI { angle += TAU }
        m[i + TWIST] = combined(&m[i + FORE], &spin(b, axis, angle));
        for d in 0..5 {
            let mut f = m[i + PALM];
            for k in 0..3 {
                let j = 3 * d + k;
                // The little finger closes a little more than the first.
                let bend = curl[if d == 0 { 3 + k } else { k }] * if d == 0 { 1. } else { 0.94 + 0.04 * d as f32 };
                f = combined(&f, &spin(self.joint(s, DIGIT + j), self.curl[s][j], bend));
                m[i + DIGIT + j] = f;
            }
        }
    }
    fn leg(&self, m: &mut [Frame; BONES], s: usize, pose: &Pose) {
        let i = side(s);
        let [a, b, c] = [THIGH, SHIN, FOOT].map(|j| self.joint(s, j));
        let foot = pose[L_FOOT + s];
        let out = if s == 1 { 1f32 } else { -1. };
        // Feet turn out a little when standing.
        let z = unit(foot.z - foot.x * (0.12 * out));
        let sole = Frame { origin: foot.origin + foot.y * (c.y - 0.046) + foot.z * 0.055, x: cross(foot.y, z), y: foot.y, z };
        let (knee, ankle, front) = chain(m[trunk(HIPS)].point(a), sole.origin, pose[L_CALF + s].point(Y * 0.2), distance(a, b), distance(b, c));
        let hip = m[trunk(HIPS)].point(a);
        let link = |p: V3, q: V3, p0: V3, q0: V3| {
            let (y, y0) = (unit(p - q), unit(p0 - q0));
            combined(&upright(p, y, cross(y, -front)), &inverse(&upright(p0, y0, cross(y0, -self.heading[s]))))
        };
        m[i + THIGH] = link(hip, knee, a, b);
        m[i + SHIN] = link(knee, ankle, b, c);
        let z = -self.heading[s];
        m[i + FOOT] = combined(&Frame { origin: ankle, ..sole }, &inverse(&Frame { origin: c, x: cross(Y, z), y: Y, z }));
    }
    /// The hand that closes around a handle.
    fn closed(&self, s: usize, h: &Hold) -> Grip {
        // A handle lies slantwise across the palm, so the wrist sits low.
        let y = unit(h.back - h.along * 0.42);
        let z = unit(h.palm - y * dot(h.palm, y));
        Grip { hand: self.around(s, Frame { origin: V3::ZERO, x: cross(y, z), y, z }, h.at, 0.12), curl: FIST, shift: 0.5 }
    }
    /// One arm alone, holding `h`. `shoulder` is where the arm comes from.
    pub fn arm_mesh(&self, out: &mut Mesh, left: bool, shoulder: Frame, h: &Hold, pole: V3) {
        let s = !left as usize;
        // The skin of the shoulder also hangs on the neck, the back and the
        // other shoulder. All of them go where the shoulder goes.
        let mut m = [combined(&shoulder, &inverse(&Frame { origin: self.joint(s, UPPER), ..Frame::default() })); BONES];
        let curl = self.arm(&mut m, s, self.closed(s, h), pole);
        self.fingers(&mut m, s, &curl);
        let bones: [Bone; BONES] = std::array::from_fn(|i| Bone::new(&m[i]));
        let level = &self.levels[0];
        level.bend(&bones, &level.tint, level.region[LEFT + s]..level.region[LEFT + s + 1], out);
    }
    /// The colours of one body's skin, with its open wounds painted on.
    pub fn paint(&self, level: usize, body: &Human) -> Vec<u32> {
        let l = &self.levels[level];
        let mut tint = l.tint.clone();
        Self::stain(body, &l.points, &mut tint, true);
        tint
    }
    /// Colour skin around the wounds that a body has. `shut` skin also gets the
    /// dark of the hole itself.
    pub fn stain(body: &Human, points: &[Point], tint: &mut [u32], shut: bool) {
        for h in &body.fluid.holes {
            // Mark the skin that lies nearest to the place that bleeds.
            let place = body.plan().model(h.part as usize, h.p);
            let Some(at) = points.iter().map(Point::at).min_by(|&a, &b| distance_squared(a, place).total_cmp(&distance_squared(b, place))) else { continue };
            let open = clamp(0.0035 + 0.0020 * h.area.sqrt(), 0.005, 0.016);
            for (p, c) in points.iter().zip(&mut *tint) {
                let d = distance(p.at(), at);
                if d > open * 4. || *c >> 24 == 250 { continue; }
                let q = p.at();
                let edge = open * (0.75 + 0.5 * noise(q.x * 140. + q.y * 80., q.z * 140. - q.y * 110., 7));
                let red = if shut { 0.8 } else { 0.5 } * (1. - smooth(edge, edge * 3.2, d));
                let raw = if shut { 1. - smooth(edge * 0.55, edge, d) } else { 0. };
                let tone = mix_color(mix_color(*c & 0xffffff, 0x8c1712, red), 0x42080a, raw);
                *c = tone | (max(40., 215. * max(red, raw)) as u32) << 24;
            }
        }
    }
    /// The widest gap between two bones that share a joint. The shoulder
    /// blade may slide, so it is left out.
    pub fn gaps(&self, m: &[Frame; BONES]) -> f32 {
        let mut worst = 0f32;
        for s in 0..2 {
            let i = side(s);
            let mut check = |a: usize, b: usize| worst = max(worst, distance(m[i + a].point(self.joint(s, b)), m[i + b].point(self.joint(s, b))));
            check(UPPER, FORE);
            check(FORE, PALM);
            check(THIGH, SHIN);
            check(SHIN, FOOT);
            for d in 0..5 { check(PALM, DIGIT + 3 * d); check(DIGIT + 3 * d, DIGIT + 3 * d + 1); check(DIGIT + 3 * d + 1, DIGIT + 3 * d + 2); }
            worst = max(worst, distance(m[trunk(HIPS)].point(self.joint(s, THIGH)), m[i + THIGH].point(self.joint(s, THIGH))));
        }
        worst
    }
    /// Distance from the knuckles of a hand to a point.
    pub fn reach(&self, m: &[Frame; BONES], s: usize, at: V3) -> f32 {
        distance(m[side(s) + PALM].point((self.joint(s, DIGIT + 3) + self.joint(s, DIGIT + 12)) * 0.5), at)
    }
    /// The corners of the posed skin.
    pub fn extent(&self, bones: &[Bone; BONES]) -> (V3, V3) {
        self.levels.last().unwrap().points.iter().map(|p| Bone::mix(bones, p).point(p.at()))
            .fold((V3::splat(99.), V3::splat(-99.)), |(lo, hi), p| (vmin(lo, p), vmax(hi, p)))
    }
    /// How far lost blood has drained the colour from the skin.
    pub fn pallor(body: &Human) -> f32 { 0.62 * saturate((0.94 - body.blood) / 0.45) }

    /// A band of cloth around a section at height `y`, on the skin itself.
    pub fn wrap(&self, out: &mut Mesh, body: &Human, part: Part, y: f32, color: C, splint: bool) {
        let l = self.levels.last().unwrap();
        let near: Vec<V3> = l.local.iter().zip(&l.part).filter(|(p, s)| **s as usize == part && (p.y - y).abs() < 0.035).map(|(&p, _)| p).collect();
        if near.is_empty() { return; }
        let motion = self.pose(body)[follows(part)];
        let f = combined(&motion, &self.rest[part]);
        let k = self.stretch[part];
        const SIDES: usize = 20;
        let middle = near.iter().fold(V3::ZERO, |a, &p| a + p) / near.len() as f32;
        // The widest reach of the skin in each direction, so nothing shows through.
        let row = |h: f32| -> [V3; SIDES] { std::array::from_fn(|i| {
            let a = TAU * i as f32 / SIDES as f32;
            let d = v3(a.cos(), 0., a.sin());
            let r = near.iter().filter(|p| (p.y - y - h).abs() < 0.02).map(|&p| dot(p - middle, d)).fold(0.012, max) + 0.0035;
            f.point(v3(middle.x + d.x * r, (y + h) / k, middle.z + d.z * r))
        }) };
        let (low, high) = (row(-0.03), row(0.03));
        for i in 0..SIDES { let j = (i + 1) % SIDES; out.quad(low[i], high[i], high[j], low[j], color, crate::mesh::LOOSE); }
        if splint {
            for i in [0, SIDES / 2] {
                let c = (low[i] + high[i]) * 0.5;
                let c = c + unit(c - f.point(v3(middle.x, y / k, middle.z))) * 0.008;
                out.rod(c - f.y * 0.15, c + f.y * 0.15, 0.011, 0.011, 6, 0xb78952, crate::mesh::HANDLE);
            }
        }
    }
}
