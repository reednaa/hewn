//! Prototype of the new body: one arm, from the shoulder to the fingertips.
//! `Art/Body` bakes it. The drawn skin and the tissue an arrow meets come from
//! one asset and bend through one function, `Plan::bend`. A hit runs that
//! function backwards, so the two cannot drift apart at a joint.
use crate::error::{fail, FastMap, Res};
use crate::math::*;
use crate::mesh::{Mesh, Vertex};
use std::collections::{BTreeMap, BTreeSet};

pub const NONE: u8 = 0;
pub const SKIN: u8 = 1;
pub const FAT: u8 = 2;
pub const MUSCLE: u8 = 3;
pub const TENDON: u8 = 4;
pub const MEMBRANE: u8 = 5;
pub const VEIN: u8 = 6;
pub const ARTERY: u8 = 7;
pub const NERVE: u8 = 8;
pub const BONE: u8 = 9;
/// Work to open one 2 mm cell, in joules. The values of the current body.
pub const WORK: [f32; 10] = [0., 0.27, 0.055, 0.12, 0.22, 0.2, 0.055, 0.055, 0.11, 1.6];
const COLORS: [C; 10] = [0x7c2a22, 0xc98a70, 0xe3bd72, 0x8f2f28, 0xddd3bb, 0xc9b9a8, 0x5a2436, 0xa81f1c, 0xdcc98c, 0xe9dcc0];
/// Drawn by `Flesh` in World.metal. The next byte is wetness.
pub const FLESH: u32 = 24;

pub const JOINTS: usize = 18;
pub const SHOULDER: usize = 0;
pub const ELBOW: usize = 1;
pub const WRIST: usize = 2;
pub const DIGITS: [&str; 5] = ["thumb", "index", "middle", "ring", "little"];
/// Half the length over which each joint folds the flesh around it, in metres.
const FOLD: [f32; 6] = [0.060, 0.032, 0.024, 0.011, 0.008, 0.007];
/// Cross-sections of a structure are counted over this length.
const SLICE: f32 = 0.004;
const TRUNK: u8 = 255;
/// Injuries one arm can remember.
pub const WOUNDS: usize = 4096;

#[derive(Clone, Copy, Debug)]
pub struct Joint { pub at: V3, pub axis: V3, normal: V3 }
#[derive(Clone, Debug)]
pub struct Structure { pub name: String, pub kind: u8, link: u8, cells: u32 }
/// How far each joint above a point turns it. At most one digit applies.
#[derive(Clone, Copy, Debug, Default)]
struct Bends { arm: [f32; 3], digit: usize, finger: [f32; 3] }

pub struct Plan {
    pub joints: Vec<Joint>, tips: [V3; 5],
    pub parts: Vec<Structure>,
    low: V3, pub cell: f32, size: [usize; 3],
    kind: Vec<u8>, owner: Vec<u8>,
    pub skin: Vec<V3>, tris: Vec<[u32; 3]>, tint: Vec<C>,
    /// Whole cross-sections, by structure, digit and distance down the arm.
    slices: BTreeMap<(u8, u8), BTreeMap<i32, Section>>,
    /// The bore of each vessel in cubic centimetres per centimetre.
    bore: Vec<f32>,
    /// Names this exact anatomy. A wound's cells mean nothing in another.
    pub id: u64,
}
/// One cross-section of a structure. Its fibres keep their place in the
/// bundle from end to end, however the bundle tapers or curves.
#[derive(Clone, Debug, Default)]
struct Section { cells: u32, center: V3, spread: f32, fibres: [u16; FIBRES] }
const FIBRES: usize = 24;

fn turn(p: V3, at: V3, axis: V3, angle: f32) -> V3 {
    if angle == 0. { return p; }
    let (s, c) = angle.sin_cos();
    let v = p - at;
    at + v * c + cross(axis, v) * s + axis * (dot(axis, v) * (1. - c))
}
fn to_segment(p: V3, a: V3, b: V3) -> f32 {
    let d = b - a;
    distance(p, a + d * saturate(dot(p - a, d) / length_squared(d)))
}
struct Reader<'a>(&'a [u8]);
impl Reader<'_> {
    fn take(&mut self, n: usize) -> Res<&[u8]> {
        if self.0.len() < n { fail!("The file ends early"); }
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        Ok(a)
    }
    fn u8(&mut self) -> Res<u8> { Ok(self.take(1)?[0]) }
    fn u16(&mut self) -> Res<u16> { Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap())) }
    fn u32(&mut self) -> Res<u32> { Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap())) }
    fn u64(&mut self) -> Res<u64> { Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap())) }
    fn f32(&mut self) -> Res<f32> {
        let f = f32::from_bits(self.u32()?);
        if !f.is_finite() { fail!("A number is not finite"); }
        Ok(f)
    }
    fn v3(&mut self) -> Res<V3> { Ok(v3(self.f32()?, self.f32()?, self.f32()?)) }
    fn count(&mut self, limit: usize) -> Res<usize> {
        let n = self.u32()? as usize;
        if n > limit { fail!("A count of {n} is too large"); }
        Ok(n)
    }
}

impl Plan {
    pub fn load(path: &str) -> Res<Plan> {
        Self::read(&std::fs::read(path).map_err(|e| crate::error::Error::new(format!("Could not read {path}. {e}")))?)
    }
    pub fn read(bytes: &[u8]) -> Res<Plan> {
        let id = bytes.iter().fold(0xcbf29ce484222325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100000001b3));
        let mut r = Reader(bytes);
        if r.take(4)? != b"HBDY" || r.u32()? != 1 { fail!("Not a body this build can read"); }
        if r.count(64)? != JOINTS { fail!("An arm has {JOINTS} joints"); }
        let mut joints = Vec::new();
        for _ in 0..JOINTS { joints.push(Joint { at: r.v3()?, axis: r.v3()?, normal: V3::ZERO }); }
        let mut tips = [V3::ZERO; 5];
        for t in &mut tips { *t = r.v3()?; }
        let mut parts = Vec::new();
        for _ in 0..r.count(255)? {
            let (kind, n) = (r.u8()?, r.u8()? as usize);
            if kind > BONE { fail!("Unknown tissue {kind}"); }
            let name = String::from_utf8_lossy(r.take(n)?).into_owned();
            parts.push(Structure { link: Self::link(&name), name, kind, cells: 0 });
        }
        let (low, cell) = (r.v3()?, r.f32()?);
        let size = [r.count(1024)?, r.count(1024)?, r.count(1024)?];
        let total = size[0] * size[1] * size[2];
        if !(0.001..=0.01).contains(&cell) || total == 0 || total > 1 << 25 { fail!("The tissue has an impossible size"); }
        let runs = r.count(1 << 24)?;
        let lengths: Vec<u16> = r.take(runs * 2)?.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
        let (mut kind, mut owner) = (Vec::with_capacity(total), Vec::with_capacity(total));
        for n in lengths {
            let v = r.u16()?;
            let (k, o) = (v as u8, (v >> 8) as u8);
            if k > BONE || o as usize >= parts.len() || kind.len() + n as usize > total { fail!("The tissue is damaged"); }
            if o == 0 && n > 0 && matches!(k, ARTERY | VEIN) { fail!("A vessel has no name"); }
            kind.resize(kind.len() + n as usize, k);
            owner.resize(owner.len() + n as usize, o);
        }
        if kind.len() != total { fail!("The tissue is incomplete"); }
        let mut skin = Vec::new();
        for _ in 0..r.count(1 << 20)? { skin.push(r.v3()?); }
        let mut tris = Vec::new();
        for _ in 0..r.count(1 << 21)? {
            let t = [r.u32()?, r.u32()?, r.u32()?];
            if t.iter().any(|&i| i as usize >= skin.len()) { fail!("The skin is damaged"); }
            tris.push(t);
        }
        // Each joint folds across the plane that halves its rest angle.
        for j in 0..JOINTS {
            let (before, after) = match j {
                0 => (joints[1].at - joints[0].at, joints[1].at - joints[0].at),
                1 => (joints[1].at - joints[0].at, joints[2].at - joints[1].at),
                2 => (joints[2].at - joints[1].at, joints[9].at - joints[2].at),
                _ => {
                    let (d, k) = ((j - 3) / 3, (j - 3) % 3);
                    let next = if k == 2 { tips[d] } else { joints[j + 1].at };
                    (joints[j].at - if k == 0 { joints[2].at } else { joints[j - 1].at }, next - joints[j].at)
                }
            };
            joints[j].normal = unit(unit(before) + unit(after));
        }
        let mut plan = Plan { joints, tips, parts, low, cell, size, kind, owner, skin, tris, tint: Vec::new(), slices: BTreeMap::new(), bore: Vec::new(), id };
        for id in 0..total as u32 {
            let o = plan.owner[id as usize];
            if o == 0 { continue; }
            plan.parts[o as usize].cells += 1;
            let key = plan.slice(id);
            let p = plan.site(id);
            let s = plan.slices.entry((o, key.0)).or_default().entry(key.1).or_default();
            s.cells += 1;
            s.center += p;
        }
        for s in plan.slices.values_mut().flat_map(|s| s.values_mut()) { s.center = s.center / s.cells as f32; }
        let named = |plan: &Plan| (0..total as u32).filter(|&id| plan.owner[id as usize] != 0).collect::<Vec<u32>>();
        let named = named(&plan);
        for pass in 0..2 {
            for &id in &named {
                let (o, key) = (plan.owner[id as usize], plan.slice(id));
                let f = if pass == 1 { plan.fibre(id) } else { 0 };
                let p = plan.site(id);
                let s = plan.slices.get_mut(&(o, key.0)).unwrap().get_mut(&key.1).unwrap();
                if pass == 0 { s.spread += distance_squared(p, s.center) / s.cells as f32; } else { s.fibres[f] += 1; }
            }
        }
        plan.bore = (0..plan.parts.len()).map(|part| {
            let mut areas: Vec<u32> = plan.slices.range((part as u8, 0)..=(part as u8, TRUNK)).flat_map(|(_, s)| s.values()).map(|s| s.cells).collect();
            areas.sort_unstable();
            areas.get(areas.len() / 2).map_or(0., |&n| n as f32 * sq(plan.cell * 100.) * (plan.cell / SLICE))
        }).collect();
        plan.tint = plan.skin.iter().map(|&p| plan.complexion(p)).collect();
        Ok(plan)
    }
    /// The rigid link a bone belongs to: trunk, upper arm, forearm, hand,
    /// then three for each digit.
    fn link(name: &str) -> u8 {
        let digit = |d: usize, k: usize| (4 + 3 * d + k) as u8;
        if name.contains("humerus") { return 1; }
        if name == "right radius" || name == "right ulna" { return 2; }
        if name == "right first metacarpal bone" { return digit(0, 0); }
        // "Middle" is a row of bones as well as a finger, so read the digit
        // only from the end of the name.
        if let Some(d) = name.split_once("phalanx of right ").and_then(|(_, of)| DIGITS.iter().position(|d| of.starts_with(d))) {
            let k = if name.starts_with("proximal") { 0 } else if name.starts_with("middle") { 1 } else { 2 };
            return digit(d, if d == 0 && k == 0 { 1 } else { k });
        }
        if ["metacarpal bone", "capitate", "hamate", "lunate", "pisiform", "scaphoid", "trapezium", "trapezoid", "triquetral"].iter().any(|n| name.contains(n)) { return 3; }
        0
    }
    fn chain(link: usize) -> ([bool; 3], usize, usize) {
        if link < 4 { ([link > 0, link > 1, link > 2], 0, 0) } else { ([true; 3], (link - 4) / 3, (link - 4) % 3 + 1) }
    }
    fn rigid(link: usize) -> Bends {
        let (arm, digit, n) = Self::chain(link);
        Bends { arm: arm.map(|b| b as u8 as f32), digit, finger: std::array::from_fn(|k| (k < n) as u8 as f32) }
    }
    /// The digit a point belongs to, and how clearly. The web between two
    /// digits, and the palm, follow neither.
    fn digit(&self, p: V3) -> (usize, f32) {
        let wrist = self.joints[WRIST].at;
        let line = |d: usize| -> f32 {
            let j = &self.joints[3 + 3 * d..];
            min(min(to_segment(p, j[0].at, j[1].at), to_segment(p, j[1].at, j[2].at)), to_segment(p, j[2].at, self.tips[d]))
        };
        let reach: [f32; 5] = std::array::from_fn(line);
        let d = (0..5).min_by(|&a, &b| reach[a].total_cmp(&reach[b])).unwrap();
        let mut other = f32::MAX;
        for e in (0..5).filter(|&e| e != d) {
            other = min(other, reach[e]);
            if e != 0 { other = min(other, to_segment(p, wrist, self.joints[3 + 3 * e].at)); }
        }
        (d, saturate((other - reach[d]) / 0.007))
    }
    fn bends(&self, p: V3) -> Bends {
        let mut b = Bends::default();
        let past = |j: usize, fold: f32| { let j = &self.joints[j]; smooth(-fold, fold, dot(p - j.at, j.normal)) };
        // The side of the chest hangs beside the arm, below the shoulder, but
        // does not belong to it.
        let (s, down) = (self.joints[SHOULDER].at, self.joints[SHOULDER].normal);
        let inner = -(p - s - down * dot(p - s, down)).x;
        b.arm[0] = past(0, FOLD[0]) * (1. - smooth(0.056, 0.080, inner));
        if b.arm[0] == 0. { return b; }
        b.arm[1] = b.arm[0] * past(1, FOLD[1]);
        b.arm[2] = b.arm[1] * past(2, FOLD[2]);
        if b.arm[2] < 0.5 { return b; }
        let (d, share) = self.digit(p);
        b.digit = d;
        let mut w = share * b.arm[2];
        for k in 0..3 {
            w *= past(3 + 3 * d + k, FOLD[3 + k]);
            b.finger[k] = w;
        }
        b
    }
    fn apply(&self, p: V3, b: &Bends, pose: &[f32; JOINTS]) -> V3 {
        let mut q = p;
        for k in (0..3).rev() {
            let j = 3 + 3 * b.digit + k;
            q = turn(q, self.joints[j].at, self.joints[j].axis, pose[j] * b.finger[k]);
        }
        for j in (0..3).rev() { q = turn(q, self.joints[j].at, self.joints[j].axis, pose[j] * b.arm[j]); }
        q
    }
    fn undo(&self, x: V3, b: &Bends, pose: &[f32; JOINTS]) -> V3 {
        let mut q = x;
        for j in 0..3 { q = turn(q, self.joints[j].at, self.joints[j].axis, -pose[j] * b.arm[j]); }
        for k in 0..3 {
            let j = 3 + 3 * b.digit + k;
            q = turn(q, self.joints[j].at, self.joints[j].axis, -pose[j] * b.finger[k]);
        }
        q
    }
    /// Where a point of the resting flesh goes in a pose. Skin and hits both
    /// use this and nothing else.
    pub fn bend(&self, p: V3, pose: &[f32; JOINTS]) -> V3 { self.apply(p, &self.bends(p), pose) }

    /// Where a cell goes in a pose. Bone keeps its shape.
    pub fn carry(&self, id: u32, pose: &[f32; JOINTS]) -> V3 {
        let p = self.site(id);
        if self.kind(id) == BONE { self.apply(p, &Self::rigid(self.parts[self.owner(id)].link as usize), pose) } else { self.bend(p, pose) }
    }
    pub fn site(&self, id: u32) -> V3 {
        let id = id as usize;
        let (x, r) = (id / (self.size[1] * self.size[2]), id % (self.size[1] * self.size[2]));
        self.low + v3(x as f32 + 0.5, (r / self.size[2]) as f32 + 0.5, (r % self.size[2]) as f32 + 0.5) * self.cell
    }
    pub fn address(&self, p: V3) -> Option<u32> {
        let q = (p - self.low) / self.cell;
        if q.x < 0. || q.y < 0. || q.z < 0. { return None; }
        let (x, y, z) = (q.x as usize, q.y as usize, q.z as usize);
        if x >= self.size[0] || y >= self.size[1] || z >= self.size[2] { return None; }
        let id = (x * self.size[1] + y) * self.size[2] + z;
        (self.kind[id] != NONE).then_some(id as u32)
    }
    pub fn kind(&self, id: u32) -> u8 { self.kind[id as usize] }
    pub fn owner(&self, id: u32) -> usize { self.owner[id as usize] as usize }
    pub fn find(&self, name: &str) -> Option<usize> { self.parts.iter().position(|p| p.name == name) }
    /// The cells of one structure.
    pub fn cells(&self, part: usize) -> impl Iterator<Item = u32> + '_ {
        (0..self.owner.len() as u32).filter(move |&i| self.owner[i as usize] as usize == part)
    }
    fn slice(&self, id: u32) -> (u8, i32) {
        let p = self.site(id);
        let (s, e, w) = (self.joints[0].at, self.joints[1].at, self.joints[2].at);
        let (upper, fore) = (distance(s, e), distance(e, w));
        let bins = |s: f32| (s / SLICE).floor() as i32;
        if dot(p - w, self.joints[2].normal) > 0.012 {
            let (d, share) = self.digit(p);
            if share > 0.5 && dot(p - self.joints[3 + 3 * d].at, self.joints[3 + 3 * d].normal) > 0. {
                let base = self.joints[3 + 3 * d].at;
                return (d as u8, bins(upper + fore + 0.2 + dot(p - base, unit(self.tips[d] - base))));
            }
            return (TRUNK, bins(upper + fore + dot(p - w, unit(self.joints[9].at - w))));
        }
        if dot(p - e, self.joints[1].normal) > 0. { (TRUNK, bins(upper + dot(p - e, unit(w - e)))) } else { (TRUNK, bins(dot(p - s, unit(e - s)))) }
    }
    fn section(&self, part: usize, key: (u8, i32)) -> &Section { &self.slices[&(part as u8, key.0)][&key.1] }
    /// Which fibre of its bundle a cell belongs to: three rings of equal area,
    /// eight to a ring.
    fn fibre(&self, id: u32) -> usize {
        let p = self.site(id);
        let s = self.section(self.owner(id), self.slice(id));
        let j = |i: usize| self.joints[i].at;
        let axis = if dot(p - j(ELBOW), self.joints[ELBOW].normal) < 0. { unit(j(ELBOW) - j(SHOULDER)) } else { unit(j(WRIST) - j(ELBOW)) };
        let side = unit(Z - axis * axis.z);
        let v = p - s.center;
        let (x, y) = (dot(v, side), dot(v, cross(axis, side)));
        let ring = min((1.5 * (x * x + y * y) / max(1e-9, s.spread)) as usize, 2);
        ring * 8 + (((y.atan2(x) / TAU + 1.) * 8.) as usize) % 8
    }
    /// The tissue at a point of the posed arm. Bone is rigid, so it is sought
    /// first, along each link. Flesh runs the bend backwards.
    pub fn probe(&self, x: V3, pose: &[f32; JOINTS]) -> Option<Found> {
        let mut found: Option<Found> = None;
        for link in 0..=JOINTS {
            let b = Self::rigid(link);
            let start = self.undo(x, &b, pose);
            if let Some(id) = self.address(start) {
                if self.kind(id) == BONE && self.parts[self.owner(id)].link as usize == link { return Some(Found::Cell(id)); }
            }
            if found.is_some() || !self.beside(start, link) { continue; }
            let mut q = start;
            for _ in 0..14 {
                let b = self.bends(q);
                let miss = x - self.apply(q, &b, pose);
                if length_squared(miss) < sq(0.00015) {
                    found = self.address(q).map(|id| if self.kind(id) == BONE { Found::Capsule } else { Found::Cell(id) });
                    break;
                }
                let next = self.undo(x, &b, pose);
                q = blend(q, next, 0.8);
            }
        }
        found
    }
    fn beside(&self, p: V3, link: usize) -> bool {
        let j = |i: usize| self.joints[i].at;
        match link {
            0 => distance(p, j(0)) < 0.26,
            1 => to_segment(p, j(0), j(1)) < 0.11,
            2 => to_segment(p, j(1), j(2)) < 0.09,
            3 => to_segment(p, j(2), j(9)) < 0.08,
            _ => {
                let (d, k) = ((link - 4) / 3, (link - 4) % 3);
                to_segment(p, j(3 + 3 * d + k), if k == 2 { self.tips[d] } else { j(4 + 3 * d + k) }) < 0.024
            }
        }
    }
    /// Resting skin colour. Blood lies closer to the surface at the knuckles,
    /// elbow and fingertips, and shallow veins show faintly.
    fn complexion(&self, p: V3) -> C {
        let mut c = rgb(0xc58f73);
        c *= 0.97 + 0.06 * noise(p.x * 90. + p.y * 37., p.z * 90. - p.y * 53., 11);
        let warm = |at: V3, r: f32| (-distance_squared(p, at) / (r * r)).exp();
        let mut red = 0.5 * warm(self.joints[ELBOW].at - self.joints[ELBOW].normal * 0.01 + v3(0., 0., 0.035), 0.03);
        for d in 0..5 {
            red += 0.55 * warm(self.tips[d], 0.012);
            for k in 0..3 { red += 0.22 * warm(self.joints[3 + 3 * d + k].at, 0.012); }
        }
        c = blend(c, rgb(0xb8604c), saturate(red) * 0.5);
        if distance(p, self.joints[0].at) < 0.75 {
            let mut near = 0f32;
            for o in [V3::ZERO, X, -X, Y, -Y, Z, -Z] {
                for r in [0.003, 0.0055] { if let Some(id) = self.address(p + o * r) { if self.kind(id) == VEIN { near += 0.012 / r / 4.; } } }
            }
            c = blend(c, rgb(0x7f8078), saturate(near) * 0.22);
        }
        hex(c)
    }
}

/// What lies at a point of the posed arm. Around a bent joint the bone stays
/// rigid while the flesh folds, and the gap that opens is its soft capsule. It
/// resists like fat but is no cell of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Found { Cell(u32), Capsule }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause { Arrow, Blade }
/// One injury. It stays on the record for life, long after it has closed.
#[derive(Clone, Debug, PartialEq)]
pub struct Wound {
    pub cause: Cause,
    /// Seconds of life when it happened and when it closed.
    pub born: f64, pub closed: Option<f64>,
    pub depth: f32,
    /// Share of its healing spent under a dressing.
    pub care: f64,
    pub dressed: bool,
    /// Every cell it opened, deepest first, and how many have grown back.
    pub cells: Vec<u32>, pub healed: u32,
    /// Small steps add up over an hour, so these need the longer numbers.
    pub progress: f64, pub clot: f64,
}
impl Wound {
    /// Cells grown back at this point of its healing.
    fn grown(&self) -> u32 { (self.progress * self.cells.len() as f64) as u32 }
    fn sound(&self, age: f64) -> bool {
        let share = |f: f64| (0. ..=1.).contains(&f);
        let mut seen: Vec<u32> = self.cells.clone();
        seen.sort_unstable();
        seen.dedup();
        !self.cells.is_empty() && seen.len() == self.cells.len()
            && share(self.progress) && share(self.clot) && (0. ..=1.001).contains(&self.care) && (0. ..10.).contains(&self.depth)
            && self.healed == self.grown() && self.closed.is_some() == (self.progress == 1.)
            && (0. ..=age).contains(&self.born) && self.closed.is_none_or(|t| (self.born..=age).contains(&t))
    }
}
/// What an edge met on its way through.
#[derive(Clone, Debug, Default)]
pub struct Path { pub energy: f32, pub met: Vec<u8>, pub parts: Vec<usize>, pub opened: usize }

#[derive(Clone, Debug, PartialEq)]
pub struct Arm {
    /// What the owner asks of each joint, in radians.
    pub wish: [f32; JOINTS],
    pub age: f64,
    pub blood: f64,
    pub wounds: Vec<Wound>,
    open: BTreeMap<u32, u16>,
}
impl Default for Arm {
    fn default() -> Arm { Arm { wish: [0.; JOINTS], age: 0., blood: Arm::BLOOD, wounds: Vec::new(), open: BTreeMap::new() } }
}

impl Arm {
    /// Millilitres.
    pub const BLOOD: f64 = 5000.;
    pub fn open(&self, id: u32) -> bool { self.open.contains_key(&id) }
    pub fn missing(&self) -> usize { self.open.len() }

    /// How much of a structure still runs unbroken from the shoulder to the
    /// given digit. A fibre cut anywhere has lost its pull along its whole
    /// length, so a slanted cut severs as surely as a square one, and a
    /// second cut through the same fibres costs nothing more.
    pub fn strength(&self, plan: &Plan, part: usize, digit: Option<usize>) -> f32 {
        let mut lost: BTreeMap<(u8, i32), (u32, [u16; FIBRES])> = BTreeMap::new();
        for &id in self.open.keys() {
            if plan.owner(id) != part { continue; }
            let l = lost.entry(plan.slice(id)).or_insert((0, [0; FIBRES]));
            l.0 += 1;
            l.1[plan.fibre(id)] += 1;
        }
        let (mut least, mut broken) = (1f32, [0f32; FIBRES]);
        for (key, (n, fibres)) in lost {
            if key.0 != TRUNK && digit.is_some_and(|d| d != key.0 as usize) { continue; }
            let whole = plan.section(part, key);
            // A sliver at the end of a belly is no measure of the whole.
            if key.0 == TRUNK && whole.cells < 3 { continue; }
            least = min(least, 1. - n as f32 / whole.cells as f32);
            for f in 0..FIBRES { if whole.fibres[f] > 0 { broken[f] = max(broken[f], fibres[f] as f32 / whole.fibres[f] as f32); } }
        }
        min(least, 1. - broken.iter().sum::<f32>() / FIBRES as f32)
    }
    fn named(&self, plan: &Plan, name: &str, digit: Option<usize>) -> f32 { plan.find(name).map_or(1., |p| self.strength(plan, p, digit)) }
    fn carried(&self, plan: &Plan, bone: &str) -> f32 { let s = self.named(plan, bone, None); smooth(0.2, 0.7, s) }
    /// Power to bend the elbow, shared by physiological cross-section
    /// (Holzbaur, Murray and Delp 2005).
    pub fn lift(&self, plan: &Plan) -> f32 {
        const PULL: [(&str, f32); 4] = [("long head of right biceps brachii", 4.5), ("short head of right biceps brachii", 3.1),
            ("right brachialis", 7.1), ("right brachioradialis", 1.9)];
        let mut sum = 0.;
        for (n, a) in PULL { sum += a * self.named(plan, n, None) * if a == 1.9 { self.named(plan, "right radial nerve", None) } else { 1. }; }
        sum / 16.6 * self.carried(plan, "right humerus") * self.carried(plan, "right ulna")
    }
    /// Power to close one digit. The median and ulnar nerves share the fingers.
    pub fn close(&self, plan: &Plan, digit: usize) -> f32 {
        let (median, ulnar) = (self.named(plan, "right median nerve", None), self.named(plan, "right ulnar nerve", None));
        if digit == 0 { return self.named(plan, "right flexor pollicis longus", Some(0)) * median; }
        let deep = self.named(plan, "right flexor digitorum profundus", Some(digit)) * if digit < 3 { median } else { ulnar };
        let shallow = self.named(plan, "right flexor digitorum superficialis", Some(digit)) * median;
        0.55 * deep + 0.45 * shallow
    }
    pub fn grip(&self, plan: &Plan) -> f32 { (0..5).map(|d| self.close(plan, d)).sum::<f32>() / 5. }
    /// The pose the arm can actually reach. A joint without power hangs.
    pub fn pose(&self, plan: &Plan) -> [f32; JOINTS] {
        let mut pose = self.wish;
        let able = |power: f32| smooth(0.05, 0.45, power);
        pose[ELBOW] *= able(self.lift(plan));
        for d in 0..5 {
            let power = able(self.close(plan, d));
            for k in 0..3 { pose[3 + 3 * d + k] *= power; }
        }
        pose
    }
    /// Blood each wound loses in a second, in millilitres, before clots and
    /// dressings. A vessel bleeds once however many wounds cross it. They
    /// share its loss by the cells each one opened.
    fn flows(&self, plan: &Plan) -> Vec<f64> {
        let mut out = vec![0f64; self.wounds.len()];
        let mut vessels: BTreeMap<usize, BTreeMap<u16, u32>> = BTreeMap::new();
        for (&id, &w) in &self.open {
            match plan.kind(id) {
                ARTERY | VEIN => *vessels.entry(plan.owner(id)).or_default().entry(w).or_insert(0) += 1,
                MUSCLE => out[w as usize] += 0.00035,
                SKIN => out[w as usize] += 0.00020,
                _ => {}
            }
        }
        for (part, by) in vessels {
            // Mean speed in cm/s. A cut artery narrows itself as it recoils.
            let speed = if plan.parts[part].kind == ARTERY { 22. } else { 5. };
            let loss = ((1. - self.strength(plan, part, None)) * plan.bore[part] * speed) as f64;
            let all: u32 = by.values().sum();
            for (w, n) in by { out[w as usize] += loss * n as f64 / all as f64; }
        }
        out
    }
    fn pressed(w: &Wound) -> f64 { if w.dressed { 0.18 } else { 1. } }
    pub fn leak(&self, plan: &Plan) -> f64 {
        self.wounds.iter().zip(self.flows(plan)).filter(|(w, _)| w.closed.is_none()).map(|(w, f)| f * (1. - 0.97 * w.clot) * Self::pressed(w)).sum()
    }
    /// Drive an edge through the posed arm. `radius` is half its width along
    /// `across`, and half of `thick` lies either side. Every cell is paid for
    /// once, however many samples touch it.
    pub fn strike(&mut self, plan: &Plan, from: V3, to: V3, across: V3, radius: f32, thick: f32, energy: f32, cause: Cause) -> Path {
        let pose = self.pose(plan);
        let along = unit(to - from);
        let across = unit(across - along * dot(across, along));
        let up = cross(along, across);
        let step = 0.001;
        let mut path = Path { energy, ..Default::default() };
        let (mut cells, mut taken) = (Vec::new(), BTreeSet::new());
        // Depth counts the slices of whole tissue the edge parted. Air between
        // two fingers, or an older wound, adds nothing.
        let (mut depth, mut last) = (0f32, -1);
        let (wide, high) = ((radius / step).ceil() as i32, (thick * 0.5 / step).ceil() as i32);
        let length = distance(from, to);
        'travel: for i in 0..=(length / step).ceil() as i32 {
            let at = min(i as f32 * step, length);
            for a in -wide..=wide {
                for b in -high..=high {
                    if sq(a as f32 * step / radius) + sq(b as f32 * step / (thick * 0.5)) > 1. { continue; }
                    let x = from + along * at + across * (a as f32 * step) + up * (b as f32 * step);
                    let Some(found) = plan.probe(x, &pose) else { continue };
                    let Found::Cell(id) = found else {
                        // One sample stands for a cubic millimetre of a cell.
                        path.energy -= WORK[FAT as usize] * (step / plan.cell).powi(3);
                        if path.energy <= 0. { path.energy = 0.; break 'travel; }
                        if last != i { last = i; depth += step; }
                        continue;
                    };
                    if self.open(id) { continue; }
                    let k = plan.kind(id);
                    let fresh = !taken.contains(&id);
                    if fresh && path.energy < WORK[k as usize] { break 'travel; }
                    if last != i { last = i; depth += step; }
                    if !fresh { continue; }
                    taken.insert(id);
                    path.energy -= WORK[k as usize];
                    if path.met.last() != Some(&k) && !path.met.contains(&k) { path.met.push(k); }
                    let o = plan.owner(id);
                    if o != 0 && !path.parts.contains(&o) { path.parts.push(o); }
                    cells.push(id);
                }
            }
        }
        path.opened = cells.len();
        if cells.is_empty() { return path; }
        cells.reverse();
        self.forget();
        let wound = self.wounds.len() as u16;
        for &id in &cells { self.open.insert(id, wound); }
        self.wounds.push(Wound { cause, born: self.age, closed: None, depth, care: 0., dressed: false, cells, healed: 0, progress: 0., clot: 0. });
        path
    }
    /// Make room for one more wound. The slightest healed one goes first, and
    /// failing that the two newest open ones become one.
    fn forget(&mut self) {
        if self.wounds.len() < WOUNDS { return; }
        let old = (0..self.wounds.len()).filter(|&i| self.wounds[i].closed.is_some()).min_by(|&a, &b| self.wounds[a].depth.total_cmp(&self.wounds[b].depth));
        if let Some(old) = old {
            self.wounds.remove(old);
            for w in self.open.values_mut() { if *w as usize > old { *w -= 1; } }
            return;
        }
        let (b, a) = (self.wounds.pop().unwrap(), self.wounds.last_mut().unwrap());
        a.cells.drain(..a.healed as usize);
        a.cells.extend(&b.cells[b.healed as usize..]);
        (a.healed, a.progress, a.clot, a.care) = (0, 0., min(a.clot, b.clot), 0.);
        (a.depth, a.dressed) = (max(a.depth, b.depth), a.dressed && b.dressed);
        let to = self.wounds.len() as u16 - 1;
        for w in self.open.values_mut() { if *w > to { *w = to; } }
    }
    pub fn dress(&mut self) { for w in &mut self.wounds { if w.closed.is_none() { w.dressed = true; } } }

    /// Seconds for a wound to close with good care. Starting points to tune:
    /// minutes for a shallow cut, most of an hour for bone and tendon.
    fn term(plan: &Plan, w: &Wound) -> f64 {
        let slow = w.cells.iter().any(|&c| matches!(plan.kind(c), BONE | TENDON | NERVE));
        let term = 300. + 26_000. * w.depth;
        (if slow { clamp(term * 1.7, 2700., 3600.) } else { min(term, 1800.) }) as f64
    }
    /// Clotting, then repair from the bottom up. Neglect slows a wound and
    /// marks it, but a survivable one always closes.
    pub fn advance(&mut self, plan: &Plan, dt: f32) {
        // Long waits run in short steps, so that waiting an hour and playing
        // an hour come to the same.
        let steps = max(1., dt.ceil()) as u32;
        for _ in 0..steps { self.tick(plan, dt as f64 / steps as f64); }
    }
    fn tick(&mut self, plan: &Plan, dt: f64) {
        const FIRM: f64 = 0.9;
        let flows = self.flows(plan);
        let (begin, mut lost, mut wet) = (self.age, 0., 0f64);
        for (w, spill) in self.wounds.iter_mut().zip(flows) {
            if w.closed.is_some() { continue; }
            // A strong flow washes the clot away, unless pressure slows it.
            let pour = spill * Self::pressed(w);
            let (rate, before) = (1. / (70. + 260. * pour), w.clot);
            w.clot = (before + dt * rate).min(1.);
            lost += pour * (1. - 0.97 * 0.5 * (before + w.clot)) * dt;
            // Repair starts at the moment the clot holds, within this step.
            let wait = ((FIRM - before) / rate).clamp(0., dt);
            wet = wet.max(wait);
            if w.clot < FIRM { continue; }
            let rate = if w.dressed { 1. } else { 0.55 } / Self::term(plan, w);
            let spent = (dt - wait).min((1. - w.progress) / rate);
            if w.dressed { w.care += spent * rate; }
            w.progress = (w.progress + spent * rate).min(1.);
            if w.progress > 1. - 1e-9 { w.progress = 1.; }
            let healed = w.grown();
            for &id in &w.cells[w.healed as usize..healed as usize] { self.open.remove(&id); }
            w.healed = healed;
            if w.progress == 1. { w.closed = Some(begin + wait + spent); w.dressed = false; }
        }
        self.age += dt;
        // New blood is made only while nothing runs.
        self.blood = (self.blood - lost).max(0.);
        self.blood = (self.blood + 0.8 * (dt - wet)).min(Self::BLOOD);
    }
    pub fn save(&self, plan: &Plan) -> Vec<u8> {
        let mut o = b"HARM\x02".to_vec();
        o.extend(plan.id.to_le_bytes());
        for f in self.wish { o.extend(f.to_le_bytes()); }
        o.extend(self.age.to_le_bytes());
        o.extend(self.blood.to_le_bytes());
        o.extend((self.wounds.len() as u32).to_le_bytes());
        for w in &self.wounds {
            o.extend([matches!(w.cause, Cause::Blade) as u8, w.dressed as u8, w.closed.is_some() as u8]);
            o.extend(w.born.to_le_bytes());
            o.extend(w.closed.unwrap_or(0.).to_le_bytes());
            o.extend(w.depth.to_le_bytes());
            for f in [w.care, w.progress, w.clot] { o.extend(f.to_le_bytes()); }
            o.extend((w.cells.len() as u32).to_le_bytes());
            o.extend(w.healed.to_le_bytes());
            for c in &w.cells { o.extend(c.to_le_bytes()); }
        }
        o
    }
    pub fn restore(plan: &Plan, bytes: &[u8]) -> Res<Arm> {
        let mut r = Reader(bytes);
        if r.take(5)? != b"HARM\x02" { fail!("Not a saved arm"); }
        if r.u64()? != plan.id { fail!("These wounds belong to another body"); }
        let mut a = Arm::default();
        for f in &mut a.wish { *f = r.f32()?; }
        a.age = f64::from_bits(r.u64()?);
        a.blood = f64::from_bits(r.u64()?);
        if !(a.age >= 0. && a.age < 1e12 && (0. ..=Self::BLOOD).contains(&a.blood)) { fail!("The saved arm is damaged"); }
        for i in 0..r.count(WOUNDS)? {
            let (cause, dressed, closed) = (r.u8()?, r.u8()? != 0, r.u8()? != 0);
            let (born, end) = (f64::from_bits(r.u64()?), f64::from_bits(r.u64()?));
            let (depth, care, progress, clot) = (r.f32()?, f64::from_bits(r.u64()?), f64::from_bits(r.u64()?), f64::from_bits(r.u64()?));
            let (n, healed) = (r.count(1 << 20)?, r.u32()?);
            let mut cells = Vec::new();
            for _ in 0..n {
                let id = r.u32()?;
                if id as usize >= plan.kind.len() || plan.kind(id) == NONE { fail!("A wound lies outside the body"); }
                cells.push(id);
            }
            let w = Wound { cause: if cause == 1 { Cause::Blade } else { Cause::Arrow }, born, closed: closed.then_some(end), depth, care, dressed, cells, healed, progress, clot };
            if !w.sound(a.age) { fail!("A wound is damaged"); }
            for &id in &w.cells[healed as usize..] { if a.open.insert(id, i as u16).is_some() { fail!("Two wounds share a cell"); } }
            a.wounds.push(w);
        }
        if !r.0.is_empty() { fail!("The saved arm has extra data"); }
        Ok(a)
    }
}

/// The skin with its wounds, in the rest pose. Rebuilt only when a wound
/// changes. Posing it is a separate, cheap step.
#[derive(Default)]
pub struct Surface { pub points: Vec<V3>, bends: Vec<Bends>, colors: Vec<C>, wet: Vec<u8>, pub tris: Vec<[u32; 3]>, pub rim: Vec<u32>, pub inner: usize,
    /// Edges of the torn skin.
    pub seam: Vec<[u32; 2]>,
    /// Rings of torn skin or wound that found no partner. Should be none.
    pub loose: usize }

/// Grid of the wound field, and the share of missing tissue it is cut at.
const GRID: f32 = 0.002;
const BLUR: f32 = 0.0036;
const LEVEL: f32 = 0.42;
type Key = [i32; 3];
struct Field<'a> { plan: &'a Plan, arm: &'a Arm, share: FastMap<Key, f32> }
impl Field<'_> {
    fn at(k: Key) -> V3 { v3(k[0] as f32, k[1] as f32, k[2] as f32) * GRID }
    fn node(&mut self, k: Key) -> f32 {
        if let Some(&f) = self.share.get(&k) { return f; }
        let (p, n) = (Self::at(k), (BLUR / self.plan.cell).ceil() as i32);
        let (mut gone, mut all) = (0., 0.);
        // Reach a little farther when a corner lies outside the skin.
        for reach in [1., 1.7] {
            let n = (n as f32 * reach) as i32 + 1;
            for x in -n..=n { for y in -n..=n { for z in -n..=n {
                let Some(id) = self.plan.address(p + v3(x as f32, y as f32, z as f32) * self.plan.cell) else { continue };
                let w = max(0., 1. - distance_squared(self.plan.site(id), p) / sq(BLUR * reach));
                all += w;
                if self.arm.open(id) { gone += w; }
            } } }
            if all > 0.8 { break; }
        }
        let f = if all > 0. { gone / all } else { 0. } - LEVEL;
        self.share.insert(k, f);
        f
    }
    /// Linear inside each of six tetrahedra per cube, like the cavity itself.
    fn sample(&mut self, p: V3) -> f32 {
        let q = p / GRID;
        let k = [q.x.floor() as i32, q.y.floor() as i32, q.z.floor() as i32];
        let f = [q.x - k[0] as f32, q.y - k[1] as f32, q.z - k[2] as f32];
        let mut order = [0, 1, 2];
        order.sort_by(|&a, &b| f[b].total_cmp(&f[a]));
        let mut c = k;
        let mut value = self.node(c) * (1. - f[order[0]]);
        for i in 0..3 {
            c[order[i]] += 1;
            value += self.node(c) * (f[order[i]] - if i < 2 { f[order[i + 1]] } else { 0. });
        }
        value
    }
}

impl Surface {
    pub fn build(plan: &Plan, arm: &Arm) -> Surface {
        let mut s = Surface::default();
        let mut field = Field { plan, arm, share: FastMap::default() };
        let bin = |p: V3| [(p.x / 0.008).floor() as i32, (p.y / 0.008).floor() as i32, (p.z / 0.008).floor() as i32];
        let mut zone: FastMap<Key, bool> = FastMap::default();
        for w in &arm.wounds {
            for &c in &w.cells {
                let (b, open) = (bin(plan.site(c)), arm.open(c));
                for x in -1..=1 { for y in -1..=1 { for z in -1..=1 { *zone.entry([b[0] + x, b[1] + y, b[2] + z]).or_insert(false) |= open; } } }
            }
        }
        let marks: Vec<Mark> = arm.wounds.iter().map(|w| Mark::new(plan, arm, w)).collect();
        let mut points = plan.skin.clone();
        let mut tints = plan.tint.clone();
        let mut split: FastMap<(u32, u32), u32> = FastMap::default();
        // Edges that may be split: those of every face near a wound, and all
        // that come of splitting them. A near face may split any of its sides,
        // so it always halves its longest. A far one only follows its
        // neighbour's edge. Either way the lengths fall and the work ends.
        let mut soft: std::collections::HashSet<(u32, u32)> = Default::default();
        let key = |a: u32, b: u32| (a.min(b), a.max(b));
        let mut work: Vec<([u32; 3], bool)> = Vec::with_capacity(plan.tris.len());
        for &t in &plan.tris {
            let v = t.map(|i| plan.skin[i as usize]);
            let (lo, hi) = (bin(vmin(vmin(v[0], v[1]), v[2])), bin(vmax(vmax(v[0], v[1]), v[2])));
            let near = !zone.is_empty() && (lo[0]..=hi[0]).any(|x| (lo[1]..=hi[1]).any(|y| (lo[2]..=hi[2]).any(|z| zone.contains_key(&[x, y, z]))));
            if near { for i in 0..3 { soft.insert(key(t[i], t[(i + 1) % 3])); } }
            work.push((t, near));
        }
        let mut fine = Vec::new();
        // Split long edges near a wound. The choice belongs to the edge, so
        // the two triangles that share it always agree.
        while let Some((t, near)) = work.pop() {
            let cut = |points: &[V3], a: u32, b: u32| distance_squared(points[a as usize], points[b as usize]) > sq(0.0022) && soft.contains(&key(a, b));
            let long = (0..3).filter(|&i| cut(&points, t[i], t[(i + 1) % 3]))
                .max_by(|&i, &j| {
                    let l = |i: usize| distance_squared(points[t[i] as usize], points[t[(i + 1) % 3] as usize]);
                    l(i).total_cmp(&l(j)).then((t[i] + t[(i + 1) % 3]).cmp(&(t[j] + t[(j + 1) % 3])))
                });
            let Some(i) = long else { fine.push(t); continue };
            let (a, b, c) = (t[i], t[(i + 1) % 3], t[(i + 2) % 3]);
            let m = *split.entry((a.min(b), a.max(b))).or_insert_with(|| {
                points.push((points[a as usize] + points[b as usize]) * 0.5);
                tints.push(mix_color(tints[a as usize], tints[b as usize], 0.5));
                points.len() as u32 - 1
            });
            soft.insert(key(a, m));
            soft.insert(key(m, b));
            if near { soft.insert(key(m, c)); }
            work.push(([a, m, c], near));
            work.push(([m, b, c], near));
        }
        let mut value: FastMap<u32, f32> = FastMap::default();
        let mut torn: FastMap<(u32, u32), u32> = FastMap::default();
        for t in fine {
            let near = t.iter().any(|&i| zone.get(&bin(points[i as usize])) == Some(&true));
            if !near { s.tris.push(t); continue; }
            let f = t.map(|i| *value.entry(i).or_insert_with(|| field.sample(points[i as usize])));
            if f.iter().all(|&f| f <= 0.) { s.tris.push(t); continue; }
            let mut ring = Vec::with_capacity(4);
            let mut across = Vec::with_capacity(2);
            for i in 0..3 {
                let j = (i + 1) % 3;
                if f[i] <= 0. { ring.push(t[i]); }
                if (f[i] <= 0.) != (f[j] <= 0.) {
                    let (a, b, fa, fb) = if t[i] < t[j] { (t[i], t[j], f[i], f[j]) } else { (t[j], t[i], f[j], f[i]) };
                    let id = *torn.entry((a, b)).or_insert_with(|| {
                        let u = clamp(fa / (fa - fb), 0.02, 0.98);
                        points.push(blend(points[a as usize], points[b as usize], u));
                        tints.push(mix_color(tints[a as usize], tints[b as usize], u));
                        points.len() as u32 - 1
                    });
                    ring.push(id);
                    across.push(id);
                }
            }
            if let [a, b] = across[..] { s.seam.push([a, b]); }
            for i in 2..ring.len() { s.tris.push([ring[0], ring[i - 1], ring[i]]); }
        }
        s.rim = torn.into_values().collect();
        s.rim.sort_unstable();
        let mut wet = vec![40u8; points.len()];
        for (i, &p) in points.iter().enumerate() {
            if marks.is_empty() || !zone.contains_key(&bin(p)) { continue; }
            for m in &marks { m.paint(p, &mut tints[i], &mut wet[i]); }
        }
        s.points = points;
        s.colors = tints;
        s.wet = wet;
        s.inner = s.tris.len();
        s.cavity(plan, arm, &mut field, &zone);
        s.bends = s.points.iter().map(|&p| plan.bends(p)).collect();
        s
    }
    /// The faces inside a wound, cut from the same field as the skin's edge.
    fn cavity(&mut self, plan: &Plan, arm: &Arm, field: &mut Field, zone: &FastMap<Key, bool>) {
        if arm.open.is_empty() { return; }
        let bin = |p: V3| [(p.x / 0.008).floor() as i32, (p.y / 0.008).floor() as i32, (p.z / 0.008).floor() as i32];
        let shell = Shell::new(plan, zone);
        let mut cubes: BTreeSet<Key> = BTreeSet::new();
        for &c in arm.open.keys() {
            let q = plan.site(c) / GRID;
            for x in -3..=2 { for y in -3..=2 { for z in -3..=2 { cubes.insert([q.x.floor() as i32 + x, q.y.floor() as i32 + y, q.z.floor() as i32 + z]); } } }
        }
        let mut depth: FastMap<Key, f32> = FastMap::default();
        let mut corner: FastMap<(Key, Key), u32> = FastMap::default();
        let mut trim: FastMap<[(Key, Key); 2], u32> = FastMap::default();
        let mut lips: Vec<[u32; 2]> = Vec::new();
        const ORDERS: [[usize; 3]; 6] = [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]];
        for cube in cubes {
            for order in ORDERS {
                let mut k = [cube; 4];
                for i in 0..3 { k[i + 1] = k[i]; k[i + 1][order[i]] += 1; }
                let f = k.map(|k| field.node(k));
                let inside = f.iter().filter(|&&f| f > 0.).count();
                if inside == 0 || inside == 4 { continue; }
                let d = k.map(|k| *depth.entry(k).or_insert_with(|| shell.depth(Field::at(k))));
                // Corners of the cut, each with its depth below the skin.
                let (mut void, mut solid): (Vec<usize>, Vec<usize>) = (Vec::new(), Vec::new());
                for i in 0..4 { if f[i] > 0. { void.push(i) } else { solid.push(i) } }
                let mut ring: Vec<(V3, f32, (Key, Key))> = Vec::new();
                let mut edge = |a: usize, b: usize| {
                    let (a, b) = if k[a] < k[b] { (a, b) } else { (b, a) };
                    let u = f[a] / (f[a] - f[b]);
                    ring.push((blend(Field::at(k[a]), Field::at(k[b]), u), blend(d[a], d[b], u), (k[a], k[b])));
                };
                match void.len() {
                    1 => for &b in &solid { edge(void[0], b); },
                    3 => for &a in &void { edge(a, solid[0]); },
                    _ => { edge(void[0], solid[0]); edge(void[0], solid[1]); edge(void[1], solid[1]); edge(void[1], solid[0]); }
                }
                let toward = Field::at(k[void[0]]) - Field::at(k[solid[0]]);
                if dot(cross(ring[1].0 - ring[0].0, ring[2].0 - ring[0].0), toward) < 0. { ring.reverse(); }
                // Trim what would stand out of the skin.
                let (mut face, mut lip): (Vec<u32>, Vec<u32>) = (Vec::new(), Vec::new());
                for i in 0..ring.len() {
                    let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
                    if a.1 >= 0. { face.push(*corner.entry(a.2).or_insert_with(|| { self.points.push(a.0); self.points.len() as u32 - 1 })); }
                    if (a.1 >= 0.) != (b.1 >= 0.) {
                        // The neighbour across this face finds the same point.
                        let id = *trim.entry(if a.2 < b.2 { [a.2, b.2] } else { [b.2, a.2] }).or_insert_with(|| {
                            self.points.push(blend(a.0, b.0, a.1 / (a.1 - b.1)));
                            self.points.len() as u32 - 1
                        });
                        face.push(id);
                        lip.push(id);
                    }
                }
                if let [a, b] = lip[..] { if a != b { lips.push([a, b]); } }
                for i in 2..face.len() { self.tris.push([face[0], face[i - 1], face[i]]); }
            }
        }
        self.weld(lips);
        let first = self.colors.len();
        for i in first..self.points.len() {
            let p = self.points[i];
            // Look away from the void for the tissue this face belongs to.
            let g = v3(field.sample(p + X * 0.001) - field.sample(p - X * 0.001), field.sample(p + Y * 0.001) - field.sample(p - Y * 0.001), field.sample(p + Z * 0.001) - field.sample(p - Z * 0.001));
            let into = -unit(g);
            let id = [0.0012, 0.002, 0.003, 0.0045].iter().find_map(|&r| plan.address(p + into * r).filter(|&id| !arm.open(id)));
            let kind = id.map_or(NONE, |id| plan.kind(id));
            let wound = [0.001, 0.002, 0.003, 0.004].iter().find_map(|&r| plan.address(p - into * r).and_then(|id| arm.open.get(&id))).map(|&w| &arm.wounds[w as usize]);
            let mut c = mix_color(COLORS[kind as usize], 0x7a1512, if kind == BONE || kind == TENDON { 0.16 } else { 0.30 } + 0.25 * noise(p.x * 420. + p.y * 230., p.z * 420. - p.y * 310., 5));
            let mut wet = 225.;
            if let Some(w) = wound {
                // It dries and clots, then fills with new red tissue.
                c = mix_color(c, 0x4a100e, 0.55 * w.clot as f32);
                c = mix_color(c, 0xa8443c, 0.6 * smooth(0.05, 0.6, w.progress as f32));
                wet -= 120. * w.clot as f32;
            }
            self.colors.push(c);
            self.wet.push(wet as u8);
        }
        debug_assert!(self.points.iter().skip(first).all(|&p| zone.contains_key(&bin(p))));
    }
    /// Join the wound to the torn skin with faces that use the points of both,
    /// so the two are one surface and no pose can part them.
    fn weld(&mut self, lips: Vec<[u32; 2]>) {
        let (skin, wound) = (loops(&self.seam), loops(&lips));
        let mut taken = vec![false; wound.len()];
        for a in &skin {
            let gap = |b: &[u32]| a.iter().map(|&i| b.iter().map(|&j| distance(self.points[i as usize], self.points[j as usize])).fold(1., min)).sum::<f32>() / a.len() as f32;
            let Some((g, k)) = (0..wound.len()).filter(|&k| !taken[k]).map(|k| (gap(&wound[k]), k)).min_by(|a, b| a.0.total_cmp(&b.0)) else { self.cap(a); continue };
            if g > 0.003 { self.cap(a); continue; }
            taken[k] = true;
            self.zip(a, &wound[k]);
        }
        for (ring, taken) in wound.iter().zip(taken) { if !taken { self.cap(ring); } }
    }
    /// Close a speck that only one of the two surfaces shows. Anything larger
    /// is a mistake and stays open to be counted.
    fn cap(&mut self, ring: &[u32]) {
        let at = |i: u32| self.points[i as usize];
        if ring.iter().any(|&i| distance(at(i), at(ring[0])) > 0.004) { self.loose += 1; return; }
        let along = |a: u32, b: u32| self.tris.iter().any(|t| (0..3).any(|k| t[k] == a && t[(k + 1) % 3] == b));
        let same = along(ring[0], ring[1]);
        for i in 2..ring.len() { self.tris.push(if same { [ring[0], ring[i], ring[i - 1]] } else { [ring[0], ring[i - 1], ring[i]] }); }
    }
    fn zip(&mut self, a: &[u32], b: &[u32]) {
        let at = |i: u32| self.points[i as usize];
        // Start both rings side by side and run them the same way around.
        let start = (0..b.len()).min_by(|&i, &j| distance(at(b[i]), at(a[0])).total_cmp(&distance(at(b[j]), at(a[0])))).unwrap();
        let area = |l: &[u32]| (0..l.len()).fold(V3::ZERO, |n, i| n + cross(at(l[i]) - at(l[0]), at(l[(i + 1) % l.len()]) - at(l[0])));
        let way = if dot(area(a), area(b)) < 0. { b.len() - 1 } else { 1 };
        let b: Vec<u32> = (0..b.len()).map(|i| b[(start + i * way) % b.len()]).collect();
        // The cheapest strip between the rings, by the length of its rungs.
        let (n, m) = (a.len(), b.len());
        let rung = |i: usize, j: usize| distance(at(a[i % n]), at(b[j % m]));
        let mut cost = vec![f32::MAX; (n + 1) * (m + 1)];
        cost[0] = 0.;
        for i in 0..=n { for j in 0..=m {
            if i + j == 0 { continue; }
            let from = min(if i > 0 { cost[(i - 1) * (m + 1) + j] } else { f32::MAX }, if j > 0 { cost[i * (m + 1) + j - 1] } else { f32::MAX });
            cost[i * (m + 1) + j] = from + rung(i, j);
        } }
        let (mut i, mut j, mut strip) = (n, m, Vec::new());
        while i + j > 0 {
            let back = i > 0 && (j == 0 || cost[(i - 1) * (m + 1) + j] <= cost[i * (m + 1) + j - 1]);
            if back { strip.push([a[i % n], a[i - 1], b[j % m]]); i -= 1; } else { strip.push([b[j - 1], b[j % m], a[i % n]]); j -= 1; }
        }
        // Face the same way as the skin, whose own faces run along `a`.
        let along = |t: &[u32; 3]| (0..3).any(|k| t[k] == a[0] && t[(k + 1) % 3] == a[1 % n]);
        if self.tris[..self.inner].iter().any(along) == strip.iter().any(along) { for t in &mut strip { t.swap(0, 1); } }
        self.tris.extend(strip);
    }
    /// Points of the surface in a pose, before anything is placed in the world.
    pub fn posed(&self, plan: &Plan, pose: &[f32; JOINTS]) -> Vec<V3> {
        self.points.iter().zip(&self.bends).map(|(&p, b)| if b.arm[0] == 0. { p } else { plan.apply(p, b, pose) }).collect()
    }
    pub fn draw(&self, plan: &Plan, arm: &Arm, place: impl Fn(V3) -> V3, out: &mut Mesh) {
        let at: Vec<V3> = self.posed(plan, &arm.pose(plan)).into_iter().map(&place).collect();
        let mut normal = vec![V3::ZERO; at.len()];
        for t in &self.tris {
            let [a, b, c] = t.map(|i| i as usize);
            let n = cross(at[b] - at[a], at[c] - at[a]);
            for i in [a, b, c] { normal[i] += n; }
        }
        // Loss of blood shows as pallor.
        let pale = saturate((0.92 - (arm.blood / Arm::BLOOD) as f32) / 0.35);
        for t in &self.tris {
            for &i in t {
                let i = i as usize;
                let c = if pale > 0. { mix_color(self.colors[i], 0xcdb9a6, 0.6 * pale) } else { self.colors[i] };
                out.v.push(Vertex::new(at[i], unit(normal[i]), c, FLESH | (self.wet[i] as u32) << 8));
            }
        }
    }
}

/// Follow edges from end to end into closed rings.
fn loops(edges: &[[u32; 2]]) -> Vec<Vec<u32>> {
    let mut next: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for &[a, b] in edges { next.entry(a).or_default().push(b); next.entry(b).or_default().push(a); }
    let mut out = Vec::new();
    while let Some(&first) = next.keys().next() {
        let (mut ring, mut at) = (vec![first], first);
        while let Some(to) = next.get_mut(&at).and_then(|n| n.pop()) {
            if next[&at].is_empty() { next.remove(&at); }
            if let Some(n) = next.get_mut(&to) {
                if let Some(k) = n.iter().position(|&x| x == at) { n.swap_remove(k); }
                if n.is_empty() { next.remove(&to); }
            }
            if to == first { break; }
            ring.push(to);
            at = to;
        }
        next.remove(&first).filter(|n| !n.is_empty()).map(|n| next.insert(first, n));
        if ring.len() > 2 { out.push(ring); }
    }
    out
}

/// Signed depth below the resting skin, near a wound.
struct Shell { tris: Vec<[V3; 3]>, bins: FastMap<Key, Vec<u32>> }
impl Shell {
    const BIN: f32 = 0.008;
    fn bin(p: V3) -> Key { [(p.x / Self::BIN).floor() as i32, (p.y / Self::BIN).floor() as i32, (p.z / Self::BIN).floor() as i32] }
    fn new(plan: &Plan, zone: &FastMap<Key, bool>) -> Shell {
        let mut s = Shell { tris: Vec::new(), bins: FastMap::default() };
        for t in &plan.tris {
            let v = t.map(|i| plan.skin[i as usize]);
            let (a, b) = (Self::bin(vmin(vmin(v[0], v[1]), v[2])), Self::bin(vmax(vmax(v[0], v[1]), v[2])));
            let mut keys = Vec::new();
            for x in a[0]..=b[0] { for y in a[1]..=b[1] { for z in a[2]..=b[2] { if zone.contains_key(&[x, y, z]) { keys.push([x, y, z]); } } } }
            if keys.is_empty() { continue; }
            for k in keys { s.bins.entry(k).or_default().push(s.tris.len() as u32); }
            s.tris.push(v);
        }
        s
    }
    fn depth(&self, p: V3) -> f32 {
        let (k, mut best, mut side) = (Self::bin(p), f32::MAX, 1.);
        for x in -1..=1 { for y in -1..=1 { for z in -1..=1 {
            for &t in self.bins.get(&[k[0] + x, k[1] + y, k[2] + z]).into_iter().flatten() {
                let [a, b, c] = self.tris[t as usize];
                let q = nearest(p, a, b, c);
                let (d, s) = (distance(p, q), dot(p - q, face(a, b, c)));
                // At a shared edge, trust the face that looks at the point.
                if d < best - 1e-6 || (d < best + 1e-6 && s.abs() > f32::abs(side)) { best = d; side = s; }
            }
        } } }
        if best == f32::MAX { Self::BIN } else if side > 0. { -best } else { best }
    }
}
fn nearest(p: V3, a: V3, b: V3, c: V3) -> V3 {
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (dot(ab, ap), dot(ac, ap));
    if d1 <= 0. && d2 <= 0. { return a; }
    let bp = p - b;
    let (d3, d4) = (dot(ab, bp), dot(ac, bp));
    if d3 >= 0. && d4 <= d3 { return b; }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0. && d1 >= 0. && d3 <= 0. { return a + ab * (d1 / (d1 - d3)); }
    let cp = p - c;
    let (d5, d6) = (dot(ab, cp), dot(ac, cp));
    if d6 >= 0. && d5 <= d6 { return c; }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0. && d2 >= 0. && d6 <= 0. { return a + ac * (d2 / (d2 - d6)); }
    let va = d3 * d6 - d5 * d4;
    if va <= 0. && d4 - d3 >= 0. && d5 - d6 >= 0. { return b + (c - b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6))); }
    let n = 1. / (va + vb + vc);
    a + ab * (vb * n) + ac * (vc * n)
}

/// What a wound leaves on the skin around it: a flush, then a scar.
struct Mark { skin: BTreeMap<Key, Vec<V3>>, scar: f32, flush: f32, stain: f32, closed: f32 }
impl Mark {
    const BIN: f32 = 0.006;
    fn bin(p: V3) -> Key { [(p.x / Self::BIN).floor() as i32, (p.y / Self::BIN).floor() as i32, (p.z / Self::BIN).floor() as i32] }
    fn new(plan: &Plan, arm: &Arm, w: &Wound) -> Mark {
        let mut skin: BTreeMap<Key, Vec<V3>> = BTreeMap::new();
        for &c in &w.cells { if plan.kind(c) == SKIN { let p = plan.site(c); skin.entry(Self::bin(p)).or_default().push(p); } }
        let old = w.closed.map_or(0., |t| (arm.age - t) as f32);
        Mark {
            skin,
            // Deep and neglected wounds leave more. None fades out entirely.
            scar: saturate(0.45 + 9. * w.depth) * (1. - 0.35 * saturate(w.care as f32)),
            flush: if w.closed.is_none() { 1. - 0.5 * w.progress as f32 } else { (-old / 1800.).exp() * 0.5 },
            stain: if w.closed.is_none() { (1. - w.progress as f32) * if w.dressed { 0.25 } else { 1. } } else { 0. },
            closed: if w.closed.is_some() { smooth(0., 1., old / 7200.) } else { -1. },
        }
    }
    fn paint(&self, p: V3, c: &mut C, wet: &mut u8) {
        let (k, mut d) = (Self::bin(p), 1f32);
        for x in -2..=2 { for y in -2..=2 { for z in -2..=2 {
            for &q in self.skin.get(&[k[0] + x, k[1] + y, k[2] + z]).into_iter().flatten() { d = min(d, distance(p, q)); }
        } } }
        if d > 0.012 { return; }
        *c = mix_color(*c, 0xa3372c, 0.42 * self.flush * (1. - smooth(0.002, 0.012, d)));
        let smear = self.stain * (1. - smooth(0.001, 0.0065 * (0.6 + 0.8 * noise(p.x * 700. + p.y * 410., p.z * 700. - p.y * 380., 3)), d));
        *c = mix_color(*c, 0x6e0f0c, 0.85 * smear);
        *wet = max(*wet, (40. + 170. * smear) as u8);
        if self.closed >= 0. {
            // Red and raised at first, pale and flat with time.
            let tone = mix_color(0xb0564a, 0xdcb9a4, self.closed);
            *c = mix_color(*c, tone, self.scar * (1. - smooth(0.0012, 0.0034, d)));
            *wet = max(*wet, (40. + 60. * self.scar * (1. - smooth(0.0012, 0.0034, d))) as u8);
        }
    }
}

/// A person standing for the prototype's own film: bend, cut, bleed, dress,
/// heal, scar. Every moment is a pure function of `t`.
pub struct Sitter { pub plan: Plan, pub arm: Arm, surface: Surface, origin: V3, yaw: f32, chapter: i32, target: V3 }
impl Sitter {
    pub fn new(path: &str, origin: V3, yaw: f32) -> Res<Sitter> {
        let plan = Plan::load(path)?;
        let arm = Arm::default();
        let surface = Surface::build(&plan, &arm);
        let target = plan.joints[ELBOW].at;
        Ok(Sitter { plan, arm, surface, origin, yaw, chapter: 0, target })
    }
    fn place(&self, p: V3) -> V3 {
        let (s, c) = self.yaw.sin_cos();
        self.origin + v3(p.x * c - p.z * s, p.y, p.x * s + p.z * c)
    }
    /// The middle of the outer forearm, where the blade falls.
    fn mark(&self) -> V3 { blend(self.plan.joints[ELBOW].at, self.plan.joints[WRIST].at, 0.42) + X * 0.03 }
    pub fn stage(&mut self, t: f32) {
        // Seconds of life at each chapter: whole, cut, clotted, healing, scars.
        const CHAPTERS: [(f32, f64); 7] = [(0., 0.), (0.30, 0.), (0.42, 90.), (0.54, 900.), (0.66, 2000.), (0.80, 5200.), (0.92, 20000.)];
        let chapter = CHAPTERS.iter().rposition(|c| t >= c.0).unwrap_or(0) as i32;
        if chapter != self.chapter {
            self.arm = Arm::default();
            self.arm.wish = Self::wish(0.30);
            if chapter > 0 {
                let along = unit(self.plan.joints[WRIST].at - self.plan.joints[ELBOW].at);
                let pose = self.arm.pose(&self.plan);
                let p = self.plan.bend(self.mark(), &pose);
                let ahead = self.plan.bend(self.mark() + along * 0.02, &pose);
                let slant = unit(cross(X, unit(ahead - p)) + unit(ahead - p) * 0.45);
                self.arm.strike(&self.plan, p + X * 0.08, p - X * 0.03, slant, 0.024, 0.007, 60., Cause::Blade);
                for _ in 0..(CHAPTERS[chapter as usize].1 / 2.) as i32 {
                    self.arm.advance(&self.plan, 2.);
                    if self.arm.age > 100. { self.arm.dress(); }
                }
            }
            self.surface = Surface::build(&self.plan, &self.arm);
            self.chapter = chapter;
        }
        self.arm.wish = Self::wish(t);
        self.target = self.plan.bend(if t < 0.3 { self.plan.joints[ELBOW].at } else { self.mark() }, &self.arm.pose(&self.plan));
    }
    fn wish(t: f32) -> [f32; JOINTS] {
        let bend = smooth(0.02, 0.18, t);
        let fist = smooth(0.10, 0.22, t) * (1. - 0.75 * smooth(0.22, 0.29, t));
        let mut p = [0.; JOINTS];
        (p[SHOULDER], p[ELBOW], p[WRIST]) = (0.25 * bend, 1.45 * bend, 0.1 * bend);
        for d in 0..5 { for k in 0..3 { p[3 + 3 * d + k] = fist * if d == 0 { [0.35, 0.5, 0.6][k] } else { [1.2, 1.45, 0.85][k] }; } }
        p
    }
    pub fn focus(&self) -> V3 { self.place(self.target) }
    pub fn view(&self, t: f32) -> (V3, f32) {
        let close = smooth(0.24, 0.32, t);
        let from = blend(v3(1.35, 0.20, -1.05), v3(0.44, 0.10, -0.16), close);
        (self.place(self.target + from), blend(38f32, 32., close))
    }
    pub fn draw(&self, out: &mut Mesh) { self.surface.draw(&self.plan, &self.arm, |p| self.place(p), out); }
}
