//! Machines modelled as real parts on joints. `Art/Machines` writes the files
//! and describes them. A machine knows its shape and how each joint moves.
//! Whoever runs it says how far every joint has turned or slid.
use crate::error::{Error, Res, fail};
use crate::frames::{Frame, combined};
use crate::math::*;
use crate::mesh::{Mesh, Vertex};
use crate::slicing::{self, Fill, Inside, Look, Plane};
use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Motion {
    Fixed,
    /// Turns about `axis` through `at`.
    Turn,
    /// Moves along `axis`.
    Slide,
    /// Joins `at` on one joint to `end` on another.
    Link { from: usize, to: usize },
    /// The same, and it stretches with the distance.
    Stretch { from: usize, to: usize },
    /// Placed from outside.
    Free,
}
#[derive(Clone, Debug)]
pub struct Joint { pub name: String, pub motion: Motion, pub parent: Option<usize>, pub at: V3, pub axis: V3, pub end: V3 }
#[derive(Clone, Debug)]
pub struct Part {
    pub name: String, pub material: String, pub joint: usize,
    /// Stays whole when someone looks inside.
    pub whole: bool,
    /// Has no weight of its own.
    pub drawn: bool,
    /// Paint, or zero for the bare material.
    pub color: C,
    /// Outside, in the rest pose of the machine.
    pub shape: Mesh,
    /// What a cut through it shows.
    pub inside: Fill,
    pub volume: f64, pub centre: V3, pub low: V3, pub high: V3,
}
impl Part {
    pub fn kg(&self, density: f64) -> f64 { if self.drawn { 0. } else { self.volume * density } }
}
/// Shape of a machine, shared by all that are built alike.
#[derive(Clone, Debug, Default)]
pub struct Model { pub name: String, pub sizes: BTreeMap<String, f64>, pub joints: Vec<Joint>, pub parts: Vec<Part> }

struct Reader<'a>(&'a [u8]);
impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Res<&'a [u8]> {
        if self.0.len() < n { fail!("The file ends early"); }
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        Ok(a)
    }
    fn byte(&mut self) -> Res<u8> { Ok(self.take(1)?[0]) }
    fn u32(&mut self) -> Res<u32> { Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap())) }
    fn count(&mut self, most: u32) -> Res<usize> { let n = self.u32()?; if n > most { fail!("A list is too long"); } Ok(n as usize) }
    fn f32(&mut self) -> Res<f32> { let v = f32::from_bits(self.u32()?); if !v.is_finite() { fail!("A number is damaged"); } Ok(v) }
    fn v3(&mut self) -> Res<V3> { Ok(v3(self.f32()?, self.f32()?, self.f32()?)) }
    fn text(&mut self) -> Res<String> {
        let n = self.byte()? as usize;
        Ok(std::str::from_utf8(self.take(n)?).map_err(|_| Error::new("A name is damaged"))?.to_string())
    }
}

impl Model {
    pub fn load(name: &str) -> Res<Model> {
        let path = crate::metal::resource("Assets").join("Machines").join(format!("{name}.machine"));
        let bytes = std::fs::read(&path).map_err(|e| Error::new(format!("Could not read {}. {e}", path.display())))?;
        Self::read(name, &bytes).map_err(|e| Error::new(format!("{}. {}", path.display(), e.0)))
    }
    pub fn read(name: &str, bytes: &[u8]) -> Res<Model> {
        let mut r = Reader(bytes);
        if r.take(4)? != b"HMCH" || r.u32()? != 1 { fail!("Not a machine this build can read"); }
        let mut m = Model { name: name.into(), ..Model::default() };
        for _ in 0..r.count(4096)? { let k = r.text()?; m.sizes.insert(k, r.f32()? as f64); }
        let count = r.count(254)?;
        for _ in 0..count {
            let name = r.text()?;
            let [kind, parent, from, to] = [r.byte()?, r.byte()?, r.byte()?, r.byte()?];
            let (at, axis, end) = (r.v3()?, r.v3()?, r.v3()?);
            // A joint only builds on those before it, so one pass places them all.
            let earlier = |i: u8| if (i as usize) < m.joints.len() { Ok(i as usize) } else { Err(Error::new(format!("The joint {name} builds on a later one"))) };
            let motion = match kind {
                0 => Motion::Fixed, 1 => Motion::Turn, 2 => Motion::Slide,
                3 => Motion::Link { from: earlier(from)?, to: earlier(to)? },
                4 => Motion::Stretch { from: earlier(from)?, to: earlier(to)? },
                5 => Motion::Free,
                _ => fail!("The joint {name} moves in an unknown way"),
            };
            if matches!(motion, Motion::Turn | Motion::Slide) && (length(axis) - 1.).abs() > 1e-4 { fail!("The joint {name} has no direction"); }
            let parent = if parent == 255 { None } else { Some(earlier(parent)?) };
            m.joints.push(Joint { name, motion, parent, at, axis, end });
        }
        for _ in 0..r.count(4096)? {
            let (name, material) = (r.text()?, r.text()?);
            let (joint, flags, color) = (r.byte()? as usize, r.byte()?, r.u32()?);
            if joint >= m.joints.len() { fail!("The part {name} hangs on nothing"); }
            let (points, faces) = (r.count(1 << 22)?, r.count(1 << 22)?);
            let at = (0..points).map(|_| r.v3()).collect::<Res<Vec<V3>>>()?;
            let mut shape = Mesh::default();
            shape.v.reserve(faces * 3);
            for _ in 0..faces {
                let (p, n) = ([r.u32()?, r.u32()?, r.u32()?], [r.u32()?, r.u32()?, r.u32()?]);
                for (p, n) in p.into_iter().zip(n) {
                    let Some(p) = at.get(p as usize) else { fail!("The part {name} is damaged") };
                    shape.v.push(Vertex { x: p.x, y: p.y, z: p.z, albedo: color, normal: n & 0xffffff, attrs: 0 });
                }
            }
            let (volume, centre) = moments(&shape);
            if volume <= 0. { fail!("The part {name} has no inside"); }
            let (low, high) = at.iter().fold((V3::splat(f32::INFINITY), V3::splat(f32::NEG_INFINITY)), |(a, b), &p| (vmin(a, p), vmax(b, p)));
            m.parts.push(Part { name, material, joint, whole: flags & 1 != 0, drawn: flags & 2 != 0, color, shape, inside: Fill { color, attrs: 0 }, volume, centre, low, high });
        }
        if !r.0.is_empty() { fail!("The machine has extra data"); }
        Ok(m)
    }
    pub fn size(&self, name: &str) -> Res<f64> { self.sizes.get(name).copied().ok_or_else(|| Error::new(format!("The {} has no size named {name}", self.name))) }
    pub fn joint(&self, name: &str) -> Res<usize> { self.joints.iter().position(|j| j.name == name).ok_or_else(|| Error::new(format!("The {} has no joint named {name}", self.name))) }
    /// Say how each part looks outside and inside.
    pub fn dress(&mut self, look: impl Fn(&Part) -> (Fill, Fill)) {
        for p in &mut self.parts {
            let (skin, inside) = look(p);
            for v in &mut p.shape.v { v.albedo = skin.color; v.attrs = skin.attrs; }
            p.inside = inside;
        }
    }
    /// Mass on a joint and, for a joint that turns, its inertia about the axis.
    /// `gone` marks the parts that broke off. It may be empty.
    pub fn weigh(&self, joint: usize, gone: &[bool], density: impl Fn(&str) -> f64) -> (f64, f64) {
        let j = &self.joints[joint];
        self.parts.iter().enumerate().filter(|(i, p)| p.joint == joint && !p.drawn && gone.get(*i) != Some(&true)).map(|p| p.1).fold((0., 0.), |(m, i), p| {
            let d = density(&p.material);
            (m + p.volume * d, i + if j.motion == Motion::Turn { about(&p.shape, j.at, j.axis) * d } else { 0. })
        })
    }
    /// Where every joint has taken its parts, from the rest pose to the world.
    /// `q` holds an angle or a distance for each joint, `free` places the rest.
    pub fn pose(&self, place: &Frame, q: &[f64], free: &[(usize, Frame)]) -> Vec<Frame> {
        let mut out: Vec<Frame> = Vec::with_capacity(self.joints.len());
        for (i, j) in self.joints.iter().enumerate() {
            let base = j.parent.map_or(*place, |p| out[p]);
            let own = match j.motion {
                Motion::Fixed => Frame::default(),
                Motion::Turn => turned(j.at, j.axis, q[i]),
                Motion::Slide => Frame { origin: j.axis * q[i] as f32, ..Frame::default() },
                Motion::Free => { out.push(free.iter().find(|f| f.0 == i).map_or(base, |f| f.1)); continue; }
                Motion::Link { from, to } | Motion::Stretch { from, to } => {
                    let (a, b) = (out[from].point(j.at), out[to].point(j.end));
                    let mut f = bridge(j.at, j.end, place, a, b);
                    if matches!(j.motion, Motion::Stretch { .. }) {
                        let (d, k) = (unit(j.end - j.at), distance(a, b) / max(1e-6, distance(j.at, j.end)) - 1.);
                        // Stretch along the line before turning it.
                        let along = f.direction(d) * k;
                        (f.x, f.y, f.z) = (f.x + along * d.x, f.y + along * d.y, f.z + along * d.z);
                        f.origin = a - f.direction(j.at);
                    }
                    out.push(f);
                    continue;
                }
            };
            out.push(combined(&base, &own));
        }
        out
    }
}
/// A turn about a line. An axis along X, Y or Z keeps its own coordinate exactly.
pub fn turned(at: V3, axis: V3, angle: f64) -> Frame {
    let (s, c) = angle.rem_euclid(std::f64::consts::TAU).sin_cos();
    let (s, c) = (s as f32, c as f32);
    let turn = |v: V3| { let along = axis * dot(axis, v); along + (v - along) * c + cross(axis, v) * s };
    Frame { origin: at - turn(at), x: turn(X), y: turn(Y), z: turn(Z) }
}
/// The shortest turn that lays a line of the rest pose between two points.
fn bridge(a0: V3, b0: V3, place: &Frame, a: V3, b: V3) -> Frame {
    let (from, to) = (unit(place.direction(b0 - a0)), unit(b - a));
    let (axis, c) = (cross(from, to), dot(from, to));
    let k = 1. / max(1e-6, 1. + c);
    let turn = |v: V3| { let v = place.direction(v); v * c + cross(axis, v) + axis * (dot(axis, v) * k) };
    let mut f = Frame { origin: V3::ZERO, x: turn(X), y: turn(Y), z: turn(Z) };
    f.origin = a - f.direction(a0);
    f
}
/// Volume and centre of a closed solid.
fn moments(m: &Mesh) -> (f64, V3) {
    let Some(first) = m.v.first() else { return (0., V3::ZERO) };
    let o = first.pos();
    let (mut volume, mut sum) = (0f64, [0f64; 3]);
    for t in m.v.chunks_exact(3) {
        let [a, b, c] = [t[0], t[1], t[2]].map(|v| { let p = v.pos() - o; [p.x as f64, p.y as f64, p.z as f64] });
        let v = (a[0] * (b[1] * c[2] - b[2] * c[1]) + a[1] * (b[2] * c[0] - b[0] * c[2]) + a[2] * (b[0] * c[1] - b[1] * c[0])) / 6.;
        volume += v;
        for i in 0..3 { sum[i] += v * (a[i] + b[i] + c[i]) / 4.; }
    }
    if volume == 0. { return (0., o); }
    (volume, o + v3((sum[0] / volume) as f32, (sum[1] / volume) as f32, (sum[2] / volume) as f32))
}
/// Second moment of the volume about a line, exact for a closed solid.
fn about(m: &Mesh, at: V3, axis: V3) -> f64 {
    m.v.chunks_exact(3).map(|t| {
        // Distances from the axis, along two directions across it.
        let u = unit(cross(axis, if axis.x.abs() < 0.8 { X } else { Y }));
        let w = cross(axis, u);
        let p = [t[0], t[1], t[2]].map(|v| { let d = v.pos() - at; [dot(d, u) as f64, dot(d, w) as f64, dot(d, axis) as f64] });
        let [a, b, c] = p;
        let v = (a[0] * (b[1] * c[2] - b[2] * c[1]) + a[1] * (b[2] * c[0] - b[0] * c[2]) + a[2] * (b[0] * c[1] - b[1] * c[0])) / 6.;
        let square = |i: usize| a[i] * a[i] + b[i] * b[i] + c[i] * c[i] + a[i] * b[i] + b[i] * c[i] + c[i] * a[i];
        v * (square(0) + square(1)) / 10.
    }).sum()
}

/// Slices of the parts that were looked into, kept while the plane stays where
/// it is on each part. A piston that slides along the plane is cut only once.
#[derive(Clone, Default)]
pub struct Opened { kept: BTreeMap<usize, ([i32; 4], Arc<Mesh>)> }
impl Opened {
    /// What is left of a part behind the plane. None when nothing is cut away.
    fn part(&mut self, i: usize, p: &Part, f: &Frame, look: &Look) -> Option<Arc<Mesh>> {
        let n = v3(dot(f.x, look.plane.n), dot(f.y, look.plane.n), dot(f.z, look.plane.n));
        let long = length(n);
        let plane = Plane { n: n / long, d: (look.plane.d - dot(look.plane.n, f.origin)) / long };
        let key = [plane.n.x, plane.n.y, plane.n.z, plane.d].map(|v| (v * 2e5).round() as i32);
        // Corners of its box nearest to and farthest from the plane.
        let (mid, half) = ((p.low + p.high) * 0.5, (p.high - p.low) * 0.5);
        let reach = dot(vabs(plane.n), half);
        let d = plane.above(mid);
        if d + reach <= 0. { return None; }
        if d - reach > 0. { return Some(Arc::new(Mesh::default())); }
        if let Some((k, m)) = self.kept.get(&i) && *k == key { return Some(m.clone()); }
        // What can't be opened stays whole.
        let m = Arc::new(slicing::behind(&p.shape, plane, &p.inside as &dyn Inside).unwrap_or_else(|_| p.shape.clone()));
        self.kept.insert(i, (key, m.clone()));
        Some(m)
    }
}
/// Append a machine to a mesh of the world, opened along the plane of `look`.
/// Parts that are `gone` stay out. The frames of the joints go to `parts`, so
/// that tool marks and grain turn with the part that carries them.
pub fn draw(out: &mut Mesh, parts: &mut Vec<Frame>, model: &Model, pose: &[Frame], gone: &[bool], look: Option<&Look>, opened: &mut Opened) {
    let first = parts.len() + 1;
    // A picture can tell 255 of them apart. Marks on any more stay in the world.
    if first + pose.len() <= 256 { parts.extend_from_slice(pose); }
    for (i, p) in model.parts.iter().enumerate().filter(|(i, _)| gone.get(*i) != Some(&true)) {
        let f = &pose[p.joint];
        let cut = look.filter(|_| !p.whole).and_then(|l| opened.part(i, p, f, l));
        let src = cut.as_deref().unwrap_or(&p.shape);
        let stretched = matches!(model.joints[p.joint].motion, Motion::Stretch { .. });
        out.v.reserve(src.v.len());
        let carrier = if first + pose.len() <= 256 { (first + p.joint) as u8 } else { 0 };
        let mut last = (u32::MAX, 0);
        for v in &src.v {
            if v.normal != last.0 {
                let n = f.direction(v.normal_vector());
                last = (v.normal, Vertex::encode(if stretched { unit(n) } else { n }));
            }
            let q = f.point(v.pos());
            out.v.push(Vertex { x: q.x, y: q.y, z: q.z, normal: last.1, ..*v }.on_part(carrier));
        }
    }
}
