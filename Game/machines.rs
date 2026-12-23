//! Machines in the world. A machine is a body of real parts, each with a mass
//! and a material, and whatever drives it. Its parts block people, tools and
//! thrown things, strike whoever reaches in, and break into real pieces.
use crate::artifact::{Artifact, ArtifactRef, Item};
use crate::cloud::{self, Cloud, Form, Glow};
use crate::error::Res;
use crate::gas;
use crate::machine::{self, Model, Motion, Opened, Part};
use crate::materials::{self, Substance};
use crate::motor::Motor;
use crate::rotation::Shaft;
use crate::shaping::shaping;
use crate::slicing::{self, Fill, Look, Plane};
use crate::winch::{Load, Reach, Winch};
use crate::world::{WoodImpact, World};
use engine::ballistics::{Fragment, Origin};
use engine::contact::ContactTriangle;
use engine::frames::Frame;
use engine::math::*;
use engine::mesh::*;
use std::cell::{Ref, RefCell};
use std::f64::consts::PI as PI64;
use std::sync::Arc;

pub fn substance(name: &str) -> &'static Substance { materials::named(name).unwrap_or(&materials::STEEL_BAR) }

/// All faces of a machine where they are now, with the end of each part.
#[derive(Clone, Default)]
struct Skin { mesh: Mesh, ends: Vec<(i32, usize)> }

/// The parts of a machine and where its joints have taken them.
#[derive(Clone)]
pub struct Body {
    pub model: Arc<Model>,
    pub place: Frame,
    /// Angle or distance of each joint, and frames for those that hang free.
    pub q: Vec<f64>, pub free: Vec<(usize, Frame)>,
    pub pose: Vec<Frame>, was: Vec<Frame>,
    /// Parts that broke off.
    pub gone: Vec<bool>,
    /// Everything it can reach, in the world.
    low: V3, high: V3,
    opened: Opened,
    skin: RefCell<Option<Skin>>,
}
/// Where a line meets a machine.
#[derive(Clone, Copy, Debug)]
pub struct Touch { pub t: f32, pub point: V3, pub normal: V3, pub part: usize }

impl Body {
    pub fn new(name: &str, place: Frame) -> Res<Body> {
        let mut model = Model::load(name)?;
        model.dress(|p| {
            let s = substance(&p.material);
            // Paint covers the metal. Bare metal has a skin of its own.
            let outside = if p.color != 0 { Fill { color: p.color, attrs: worked(0.38, 0., 0.) } } else { s.fill(293.) };
            (outside, s.cut())
        });
        let n = model.joints.len();
        let q = vec![0.; n];
        let free: Vec<_> = model.joints.iter().enumerate().filter(|(_, j)| j.motion == Motion::Free).map(|(i, _)| (i, place)).collect();
        let pose = model.pose(&place, &q, &free);
        let mut b = Body { gone: vec![false; model.parts.len()], model: Arc::new(model), place, q, free, was: pose.clone(), pose, low: V3::ZERO, high: V3::ZERO, opened: Opened::default(), skin: RefCell::new(None) };
        b.measure();
        Ok(b)
    }
    pub fn set(&mut self, joint: &str, value: f64) { if let Ok(j) = self.model.joint(joint) { self.q[j] = value; } }
    pub fn hang(&mut self, joint: &str, at: Frame) { if let Ok(j) = self.model.joint(joint) && let Some(f) = self.free.iter_mut().find(|f| f.0 == j) { f.1 = at; } }
    /// Take the parts to where the joints say.
    pub fn settle(&mut self) {
        self.was = std::mem::replace(&mut self.pose, self.model.pose(&self.place, &self.q, &self.free));
        *self.skin.get_mut() = None;
        self.measure();
    }
    fn measure(&mut self) {
        let mut e = shaping::Extents::default();
        for (_, p) in self.present() {
            let f = &self.pose[p.joint];
            let (mid, half) = (f.point((p.low + p.high) * 0.5), (p.high - p.low) * 0.5);
            let reach = vabs(f.x) * half.x + vabs(f.y) * half.y + vabs(f.z) * half.z;
            e.add(mid - reach);
            e.add(mid + reach);
        }
        (self.low, self.high) = (e.lo, e.hi);
    }
    /// The parts that are still on it.
    pub fn present(&self) -> impl Iterator<Item = (usize, &Part)> { self.model.parts.iter().enumerate().filter(|(i, _)| !self.gone[*i]) }
    pub fn has(&self, name: &str) -> bool { self.model.parts.iter().zip(&self.gone).all(|(p, gone)| p.name != name || !gone) }
    pub fn near(&self, lo: V3, hi: V3) -> bool { !(self.low.gt(hi).any() || self.high.lt(lo).any()) }
    pub fn kg(&self, part: usize) -> f64 { let p = &self.model.parts[part]; p.kg(substance(&p.material).density as f64) }
    /// How fast a point that rides on a part moves.
    pub fn velocity(&self, part: usize, p: V3, dt: f32) -> V3 {
        let j = self.model.parts[part].joint;
        if dt <= 0. { return V3::ZERO; }
        (p - self.was[j].point(shaping::inverse_point(&self.pose[j], p))) / dt
    }
    pub fn trace(&self, from: V3, to: V3) -> Option<Touch> {
        if !self.near(vmin(from, to), vmax(from, to)) { return None; }
        let mut best: Option<Touch> = None;
        for (i, p) in self.present() {
            if p.drawn { continue; }
            let f = &self.pose[p.joint];
            let (a, b) = (shaping::inverse_point(f, from), shaping::inverse_point(f, to));
            if vmin(a, b).gt(p.high).any() || vmax(a, b).lt(p.low).any() { continue; }
            let ray = b - a;
            let mut limit = best.map_or(1.00001, |t| t.t);
            for t in p.shape.v.chunks_exact(3) {
                let before = limit;
                ContactTriangle::new(t[0].pos(), t[1].pos(), t[2].pos(), 0).trace(a, ray, &mut limit);
                if limit < before {
                    let n = f.direction(unit(cross(t[1].pos() - t[0].pos(), t[2].pos() - t[0].pos())));
                    best = Some(Touch { t: limit, point: from + (to - from) * limit, normal: n, part: i });
                }
            }
        }
        best
    }
    fn skin(&self) -> Ref<'_, Skin> {
        if self.skin.borrow().is_none() {
            let mut s = Skin::default();
            for (i, p) in self.present().filter(|(_, p)| !p.drawn) {
                shaping::rigid(&mut s.mesh, &p.shape, &self.pose[p.joint]);
                s.ends.push((s.mesh.v.len() as i32, i));
            }
            *self.skin.borrow_mut() = Some(s);
        }
        Ref::map(self.skin.borrow(), |s| s.as_ref().unwrap())
    }
    /// The part that owns a face of `faces`.
    pub fn owner(&self, face: i32) -> Option<usize> { let s = self.skin(); s.ends.get(s.ends.partition_point(|e| e.0 <= face)).map(|e| e.1) }
    pub fn faces(&self, lo: V3, hi: V3, add: &mut dyn FnMut(&Mesh, i32, i32)) {
        if !self.near(lo, hi) { return; }
        let s = self.skin();
        let mut first = 0;
        for &(end, i) in &s.ends {
            let p = &self.model.parts[i];
            let f = &self.pose[p.joint];
            let (mid, half) = (f.point((p.low + p.high) * 0.5), (p.high - p.low) * 0.5);
            let reach = vabs(f.x) * half.x + vabs(f.y) * half.y + vabs(f.z) * half.z;
            if !((mid - reach).gt(hi).any() || (mid + reach).lt(lo).any()) { add(&s.mesh, first, end); }
            first = end;
        }
    }
    /// Take a part off and break it along planes through a point of it, each
    /// in the rest pose of the machine. Returns the pieces, still in place.
    pub fn shatter(&mut self, part: usize, planes: &[Plane]) -> Vec<(Mesh, f64)> {
        self.gone[part] = true;
        *self.skin.get_mut() = None;
        let p = &self.model.parts[part];
        let mut pieces = vec![p.shape.clone()];
        for plane in planes {
            pieces = pieces.into_iter().flat_map(|m| match slicing::slice(&m, *plane, &p.inside) {
                Ok(h) => [h.back, h.front].into_iter().filter(|m| !m.v.is_empty()).collect(),
                Err(_) => vec![m],
            }).collect();
        }
        let density = substance(&p.material).density as f64;
        pieces.into_iter().map(|m| { let kg = slicing::volume(&m) * density; (m, kg) }).filter(|m| m.1 > 1e-5).collect()
    }
    pub fn draw(&mut self, out: &mut Mesh, parts: &mut Vec<Frame>, look: Option<&Look>) { machine::draw(out, parts, &self.model, &self.pose, &self.gone, look, &mut self.opened); }
}

/// Smoke that left a pipe. It slows, spreads, cools and rises.
#[derive(Clone, Copy, Debug)]
struct Puff { from: V3, at: V3, v: V3, radius: f32, kelvin: f32, oil: f32, seed: f32 }

/// A dressed block of stone on a hook.
#[derive(Clone)]
pub struct Cargo { pub object: ArtifactRef, pub pose: Frame, was: Frame, half: V3 }

#[derive(Clone)]
pub struct Engine { pub body: Body, pub motor: Motor, puffs: Vec<Puff>, owed: f32, count: u32, burst: bool }
#[derive(Clone)]
pub struct Hoist { pub body: Body, pub winch: Winch, pub cargo: Option<Cargo>, owed: f64, crooked: f32 }
#[derive(Clone)]
pub enum Machine { Engine(Box<Engine>), Hoist(Box<Hoist>) }
impl Machine {
    pub fn body(&self) -> &Body { match self { Machine::Engine(e) => &e.body, Machine::Hoist(h) => &h.body } }
    pub fn body_mut(&mut self) -> &mut Body { match self { Machine::Engine(e) => &mut e.body, Machine::Hoist(h) => &mut h.body } }
}

#[derive(Clone, Default)]
pub struct Machines {
    pub all: Vec<Machine>,
    /// Which engine turns which winch.
    pub shafts: Vec<(usize, usize)>,
    clock: f32,
    step: f32,
}

impl Engine {
    pub fn new(w: &World, place: Frame, angle: f64) -> Res<Engine> {
        let body = Body::new("engine", place)?;
        let motor = Motor::new(&body.model, w.medium(place.origin), angle, 1.6)?;
        let mut e = Engine { body, motor, puffs: vec![], owed: 0., count: 0, burst: false };
        e.pose(0., 0.);
        e.body.settle();
        Ok(e)
    }
    /// Put every part where the crank says. `out` and `lever` place the clutch.
    fn pose(&mut self, output: f64, clutch: f64) {
        let (m, b) = (&self.motor, &mut self.body);
        let a = m.angle();
        let z = |n: &str| b.model.size(n).unwrap_or(0.);
        let (px, arm) = (z("rocker shaft x"), z("rocker arm").max(0.02));
        let (tappet, valve) = ([z("intake tappet lift"), z("exhaust tappet lift")], [z("intake valve x"), z("exhaust valve x")]);
        let full = m.build.intake.lift;
        b.set("crank", a);
        b.set("piston", m.build.crank.slide(a).0 - m.build.crank.top());
        b.set("cam", 0.5 * a);
        for (k, name) in ["intake", "exhaust"].into_iter().enumerate() {
            let lift = if k == 0 { &m.build.intake } else { &m.build.exhaust }.at(0.5 * a);
            b.set(&format!("{name} valve"), lift);
            b.set(&format!("{name} tappet"), if tappet[k] > 0. { lift * tappet[k] / full } else { lift });
            b.set(&format!("{name} rocker"), (lift / (valve[k] - px).max(arm)).asin());
        }
        b.set("throttle", (1. - m.governor.open.min(m.levers.throttle)) * 1.3);
        // The dog of the handle stays in while it drives, then springs clear.
        b.set("handle", m.handle.angle);
        b.set("output", output);
        b.set("clutch plate", output);
        b.set("clutch reach", -0.006 * (1. - clutch));
        b.set("clutch lever", 0.12 * (1. - clutch));
    }
    fn name(&self, n: &str) -> Option<usize> { self.body.model.parts.iter().position(|p| p.name == n) }
    /// Smoke at the mouth of the pipe.
    fn smoke(&mut self, w: &World, dt: f32) {
        let m = &self.motor;
        let Some(tail) = self.name("exhaust pipe").map(|i| &self.body.model.parts[i]) else { return };
        let top = self.body.model.size("exhaust mouth y").unwrap_or(tail.high.y as f64) as f32;
        let mouth = v3(0.5 * (tail.low.x + tail.high.x), top, 0.5 * (tail.low.z + tail.high.z));
        let medium = w.medium(self.body.place.origin);
        // Rings let a little oil through, and it burns badly. Against cold iron
        // some of the petrol does too, so an engine smokes until it is warm.
        let cold = saturate((380. - m.wall as f32) / 80.);
        if m.puff.kg > 1e-5 && self.body.has("exhaust pipe") {
            self.owed += dt;
            while self.owed > 0.012 {
                self.owed -= 0.012;
                self.count += 1;
                let area = PI64 * m.build.pipe * m.build.pipe;
                let s = m.pipe.state_near(700.);
                let speed = (m.puff.kg / (area * s.density.max(0.05))).min((s.gamma * s.pressure / s.density.max(1e-6)).sqrt()) as f32;
                let r = |k: i32| random2(self.count as i32, k, 11) - 0.5;
                let kg = m.puff.kg as f32 * 0.012;
                self.puffs.push(Puff { from: self.body.place.point(mouth), at: self.body.place.point(mouth), v: self.body.place.direction(v3(0.10 * r(1), 1., 0.10 * r(2))) * (0.55 * speed), radius: 0.9 * m.build.pipe as f32,
                    kelvin: s.temperature as f32, oil: kg * 0.0035 * (1. + 3. * cold), seed: 7. * r(3) });
            }
        }
        // Air that is swept along spreads and cools it. Without air it only flies apart.
        let air = medium.density / engine::medium::Medium::STANDARD_AIR;
        for p in &mut self.puffs {
            let speed = length(p.v);
            let before = p.radius;
            p.radius += (0.16 * speed + 0.06) * dt;
            let kept = (before / p.radius).powi(3);
            p.kelvin = 293. + (p.kelvin - 293.) * kept;
            p.v = p.v * (1. - air * (1. - kept)) - medium.gravity * (air * (p.kelvin / 293. - 1.).min(1.5) * dt) + w.draught(p.at) * (air * (1. - kept));
            p.at += p.v * dt;
        }
        self.puffs.retain(|p| p.radius < 1.1);
    }
    /// What there is to see of the gas in the cylinder and behind the pipe.
    fn gas(&self, look: Option<&Look>, clouds: &mut Vec<Cloud>, glows: &mut Vec<Glow>) {
        let (m, f) = (&self.motor, &self.body.place);
        for p in &self.puffs {
            let mut c = Cloud::ball(p.at, p.radius);
            // Four square metres of shade for each gram of oil smoke.
            let shade = p.oil * 4000. / (4.18879 * p.radius.powi(3));
            c.body = V4 { w: shade, ..cloud::SMOKE };
            c.x.w = 0.8;
            c.y.w = 0.75;
            c.z.w = 1.1 / p.radius.max(0.03);
            // Smoke churns as it flies.
            let way = (p.at - p.from) * 0.3;
            c.drift = v4(way.x + p.seed, way.y, way.z + p.seed * 1.7, p.seed);
            clouds.push(c);
        }
        if !self.body.has("barrel") { return; }
        let room = m.room();
        let (mid, half) = (0.5 * (room.low + room.high) as f32, 0.5 * (room.high - room.low) as f32);
        let r = room.radius as f32 * 0.997;
        let mut c = Cloud::new(Form::Drum, f.point(Y * mid), f.x * r, f.y * half, f.z * r);
        let s = m.gas();
        let zones = m.zones();
        let dense = (s.density / 1.2) as f32;
        let vapour = (gas::richness(&s.mix) as f32).min(2.) * (1. - gas::spent(&s.mix) as f32);
        c.x.w = 0.;
        c.y.w = 0.55;
        c.z.w = 34.;
        // The charge tumbles about as fast as the piston moves.
        c.drift = v4(0., 0.10 * m.shaft.angle as f32, 0.06 * m.shaft.angle as f32, 3.);
        c.body = V4 { w: cloud::MIST.w * dense * vapour, ..cloud::MIST };
        if let Some(l) = look { c.cut = v4(l.plane.n.x, l.plane.n.y, l.plane.n.z, l.plane.d); }
        // Gas shines by its heat. Below some 1300 K there is nothing left to see.
        let hot = if m.flame.lit { zones.burnt } else { s.temperature };
        let warm = saturate((hot as f32 - 1250.) / 1350.).powi(2);
        let rich = saturate(2.2 * (gas::richness(&s.mix) as f32 - 0.85));
        let light = mix(cloud::BURNT, cloud::RICH, 0.35 + 0.5 * rich);
        // Squeezed gas holds more that shines.
        let packed = 1.7 * dense.sqrt().min(2.6);
        c.burnt = v4(light.x * warm * packed, light.y * warm * packed, light.z * warm * packed, light.w);
        let at = f.point(m.flame.at);
        let burnt = m.burnt() as f32;
        c.flame = if m.flame.lit { v4(at.x, at.y, at.z, m.flame.radius as f32) } else { v4(at.x, at.y, at.z, if warm > 0. { 1. } else { 0. }) };
        if m.flame.lit { c.front = cloud::FRONT * v4(packed, packed, packed, 1.); }
        clouds.push(c);
        // Its light falls on whatever it can reach: out through the cut, or
        // nowhere while the wall is still whole.
        let way = look.map_or(0., |l| smooth(-r, 0., dot(l.plane.n, f.point(Y * mid)) - l.plane.d));
        if let Some(l) = look && way > 0. && (warm > 0. || m.flame.lit) {
            let volume = m.cylinder.volume as f32 * 1e3;
            let power = 0.9 * way * warm * packed * volume.sqrt() * if m.flame.lit { burnt.max(0.06) } else { 1. };
            let p = f.point(Y * mid);
            glows.push(Glow { at: p, radius: r, color: v3(light.x, light.y, light.z) * (0.06 * power), toward: l.plane.n });
        }
        // The spark itself.
        if m.since < 0.0012 {
            let p = f.point(m.build.spark);
            let mut c = Cloud::ball(p, 0.0032);
            c.x.w = 0.7;
            c.glow = v4(240., 260., 520., 0.);
            if let Some(l) = look { c.cut = v4(l.plane.n.x, l.plane.n.y, l.plane.n.z, l.plane.d); }
            clouds.push(c);
            if way > 0. { glows.push(Glow { at: p, radius: 0.006, color: v3(0.0007, 0.0009, 0.0021) * way, toward: V3::ZERO }); }
        }
    }
}
fn mix(a: V4, b: V4, t: f32) -> V4 { a * (1. - t) + b * t }

impl Hoist {
    pub fn new(w: &World, place: Frame, object: Option<ArtifactRef>, ground: f32) -> Res<Hoist> {
        let body = Body::new("winch", place)?;
        let z = |n: &str| body.model.size(n).unwrap_or(0.);
        let round = z("sheave radius") + z("rope radius");
        let reach = Reach { lead: z("sheave height") - z("input height") + PI64 * round + z("far sheave x") - z("near sheave x"), top: z("sheave height") };
        let size = object.as_ref().map_or(V3::ZERO, |o| shaping::bounds(&o.shape).size());
        let rest = (ground - place.origin.y) as f64 + size.y as f64 + Self::SLING as f64;
        let load = Load { kg: object.as_ref().map_or(8., |o| o.milligrams() as f64 * 1e-6) + Self::hook(&body), rest, height: rest, ..Load::default() };
        let winch = Winch::new(&body.model, reach, load, -w.medium(place.origin).gravity.y as f64)?;
        let cargo = object.map(|object| Cargo { object, pose: place, was: place, half: size * 0.5 });
        let mut h = Hoist { body, winch, cargo, owed: 0., crooked: 0.11 };
        h.pose();
        h.body.settle();
        h.pose();
        Ok(h)
    }
    /// From the hook down to the top of the load.
    pub const SLING: f32 = 0.26;
    fn hook(b: &Body) -> f64 { b.model.joint("hook").map_or(0., |j| b.model.weigh(j, |n| substance(n).density as f64).0) }
    fn pose(&mut self) {
        let (w, b) = (&self.winch, &mut self.body);
        b.set("input", w.shaft.angle);
        b.set("counter", w.counter());
        b.set("drum", w.drum());
        b.set("brake", -0.004 * (1. - w.brake));
        let turned = -w.wound() / w.gearing.sheave;
        b.set("near sheave", turned);
        b.set("far sheave", -turned);
        let z = |n: &str| b.model.size(n).unwrap_or(0.) as f32;
        let x = z("far sheave x") + w.gearing.sheave as f32;
        let hang = v3(x, w.reach.top as f32, z("drum z"));
        let at = v3(x + w.load.sway.x, w.load.height as f32, z("drum z") + w.load.sway.y);
        // It hangs along the rope.
        let up = unit(hang - at);
        let side = unit(cross(up, Z));
        let f = shaping::combined(&b.place, &Frame { origin: at, x: side, y: up, z: cross(side, up) });
        // The rest pose of the hook is where the model has it.
        if let Ok(j) = b.model.joint("hook") { let rest = b.model.joints[j].at; let mut g = f; g.origin = f.origin - f.direction(rest); b.hang("hook", g); }
        if let Some(c) = &mut self.cargo {
            let (s, k) = self.crooked.sin_cos();
            c.was = c.pose;
            c.pose = shaping::combined(&f, &Frame { origin: -Y * (Self::SLING + c.half.y), x: v3(k, 0., -s), y: Y, z: v3(s, 0., k) });
        }
    }
    /// Where the rope runs, from its end on the drum to the hook.
    fn way(&self) -> Vec<V3> {
        let (w, b) = (&self.winch, &self.body);
        let z = |n: &str| b.model.size(n).unwrap_or(0.) as f32;
        let (r, rs, y0, y1, zd) = (w.gearing.drum as f32, w.gearing.sheave as f32, z("input height"), z("sheave height"), z("drum z"));
        let (xd, xa, xb) = (z("drum x"), z("near sheave x"), z("far sheave x"));
        let pitch = 2.12 * z("rope radius");
        let wound = w.wound() as f32;
        let turns = wound / (TAU * r);
        let lay = zd - 0.055 + pitch * (turns - 3.);
        let mut out = vec![];
        let n = (turns * 40.).ceil().max(1.) as i32;
        for i in 0..n {
            let a = turns * TAU * (1. - i as f32 / n as f32);
            out.push(v3(xd + r * a.cos(), y0 - r * a.sin(), lay - pitch * a / TAU));
        }
        out.push(v3(xd + r, y0, lay));
        for i in 0..=12 { let a = PI - i as f32 / 12. * 0.5 * PI; out.push(v3(xa + rs * a.cos(), y1 + rs * a.sin(), zd)); }
        for i in 0..=12 { let a = 0.5 * PI * (1. - i as f32 / 12.); out.push(v3(xb + rs * a.cos(), y1 + rs * a.sin(), zd)); }
        out.push(v3(xb + rs + w.load.sway.x, w.load.height as f32, zd + w.load.sway.y));
        out.iter().map(|&p| b.place.point(p)).collect()
    }
    fn draw_rope(&self, out: &mut Mesh) {
        let radius = self.body.model.size("rope radius").unwrap_or(0.008) as f32;
        let way = self.way();
        if !self.winch.rope.parted { twist(out, &way, radius, -self.winch.wound() as f32); }
        else {
            // The end that stayed on the drum has whipped back over it.
            let keep = way.iter().position(|p| self.body.place.origin.y + 0.8 < p.y).unwrap_or(way.len());
            twist(out, &way[..keep.max(2)], radius, -self.winch.wound() as f32);
        }
        let Some(c) = &self.cargo else { return };
        // Two slings pass under the load and meet at the hook.
        let hook = c.pose.point(Y * (c.half.y + Self::SLING - 0.02));
        for s in [-1., 1.] {
            let (x, y, r) = (0.52 * c.half.x * s, c.half.y, 0.8 * radius);
            let e = v3(0., r, r);
            let p = |a: f32, b: f32| c.pose.point(v3(x, y * a + e.y * a, c.half.z * b + e.z * b));
            twist(out, &[hook, p(1., 1.), p(-1., 1.), p(-1., -1.), p(1., -1.), hook], r, 0.);
        }
    }
}

/// A rope of three strands along a line. `along` slides its twist.
pub fn twist(out: &mut Mesh, way: &[V3], radius: f32, along: f32) {
    const SIDES: usize = 12;
    let pitch = 7. * radius;
    let step = 1.1 * radius;
    let (mut ring, mut last): ([V3; SIDES], Option<[Vertex; SIDES]>) = ([V3::ZERO; SIDES], None);
    let mut side = V3::ZERO;
    let mut s = 0.;
    for (k, w) in way.windows(2).enumerate() {
        let span = distance(w[0], w[1]);
        if span < 1e-5 { continue; }
        let d = (w[1] - w[0]) / span;
        side = if side == V3::ZERO { unit(cross(d, if d.y.abs() < 0.9 { Y } else { X })) } else { unit(side - d * dot(side, d)) };
        let up = cross(d, side);
        let n = (span / step).ceil() as usize;
        for i in if k == 0 || last.is_none() { 0 } else { 1 }..=n {
            let t = i as f32 / n as f32;
            let c = blend(w[0], w[1], t);
            let turn = TAU * (s + t * span - along) / pitch;
            let now = std::array::from_fn(|j| {
                let a = j as f32 * TAU / SIDES as f32;
                let ridge = (1.5 * (a - turn)).cos().abs();
                let round = side * a.cos() + up * a.sin();
                let tilt = (side * -a.sin() + up * a.cos()) * (0.55 * (3. * (a - turn)).sin());
                ring[j] = c + round * (radius * (0.80 + 0.20 * ridge));
                Vertex::new(ring[j], unit(round + tilt), shade(materials::CORD.color, 0.45 + 0.6 * ridge), worked(0.95, 0., 0.))
            });
            if let Some(was) = last { for j in 0..SIDES { let e = (j + 1) % SIDES; out.v.extend([was[j], was[e], now[e], was[j], now[e], now[j]]); } }
            last = Some(now);
        }
        s += span;
    }
}

/// A block of stone with six worked faces and worn edges, centred. `n` is the
/// number of facets along each edge.
pub fn stone_block(size: V3, n: i32, seed: u32, color: C) -> Mesh {
    let h = size * 0.5;
    let grit = |p: V3, f: f32, k: i32| {
        let q = p * f;
        let (c, t) = (v3(q.x.floor(), q.y.floor(), q.z.floor()), v3(q.x - q.x.floor(), q.y - q.y.floor(), q.z - q.z.floor()));
        let u = t * t * (V3::splat(3.) - t * 2.);
        let at = |x: f32, y: f32, z: f32| random2((c.x + x) as i32 * 73 + (c.z + z) as i32 * 19349, (c.y + y) as i32 + k * 131, seed);
        let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
        let row = |y: f32, z: f32| lerp(at(0., y, z), at(1., y, z), u.x);
        lerp(lerp(row(0., 0.), row(1., 0.), u.y), lerp(row(0., 1.), row(1., 1.), u.y), u.z) - 0.5
    };
    let worn = min(0.030, 0.35 * reduce_min(h));
    let place = |p: V3| {
        // Corners wear most, then edges. The faces keep the marks of the chisel.
        let core = vmax(vmin(p, h - worn), V3::splat(worn) - h);
        let d = p - core;
        let near = [h.x - p.x.abs(), h.y - p.y.abs(), h.z - p.z.abs()].into_iter().filter(|d| *d < worn).count();
        let base = if near > 1 && length_squared(d) > 0. { core + unit(d) * (worn * (0.85 + 0.5 * grit(p, 21., 1))) } else { p };
        base + unit(p) * (0.008 * grit(p, 9., 2) + 0.004 * grit(p, 38., 3))
    };
    // Points crowd near the edges, where the shape changes.
    let along = |i: i32, half: f32| match i { 0 => -half, i if i == n => half, i => { let inner = half - worn * 1.02; -inner + 2. * inner * (i - 1) as f32 / (n - 2) as f32 } };
    let mut m = Mesh::default();
    for (k, (a, b, c)) in [(X, Y, Z), (-X, Z, Y), (Y, Z, X), (-Y, X, Z), (Z, X, Y), (-Z, Y, X)].into_iter().enumerate() {
        let (hb, hc) = (dot(vabs(b), h), dot(vabs(c), h));
        let at = |i: i32, j: i32| place(a * dot(vabs(a), h) + b * along(i, hb) + c * along(j, hc));
        for i in 0..n { for j in 0..n {
            let tone = 0.93 + 0.14 * random2(i * 7 + k as i32 * 41, j, seed + 5);
            m.quad(at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1), shade(color, tone), STONE);
        } }
    }
    m
}
/// A dressed stone as an object, as heavy as its volume says.
pub fn dressed_stone(size: V3, seed: u32, id: u64) -> ArtifactRef {
    let m = stone_block(size, 16, seed, 0xa39c8f);
    let kg = slicing::volume(&m).abs() * materials::ROCK.density as f64;
    let mut a = Artifact { item: Item::Stone, id, name: "Dressed stone".into(), seed, length: size.y, diameter: size.x, shape: m, ..Default::default() };
    a.set_mass((kg * 1e6) as i64);
    Arc::new(a)
}

impl World {
    /// How the air moves at a place, in metres per second.
    pub fn draught(&self, p: V3) -> V3 {
        if self.medium(p).density <= 0. { return V3::ZERO; }
        let t = self.meadow.clock;
        v3(0.42 + 0.22 * (0.37 * t + 0.3 * p.x).sin(), 0., 0.16 + 0.14 * (0.51 * t + 0.4 * p.z).sin())
    }
    pub(crate) fn trace_machine(&self, from: V3, to: V3) -> Option<(usize, Touch)> {
        self.machines.all.iter().enumerate().filter_map(|(i, m)| m.body().trace(from, to).map(|t| (i, t))).min_by(|a, b| a.1.t.total_cmp(&b.1.t))
    }
}

impl Machines {
    /// An engine with a hoist on its shaft, and a load standing at `ground`.
    pub fn install(w: &World, place: Frame, load: Option<ArtifactRef>, ground: f32) -> Res<Machines> {
        // It comes to rest where the next compression begins to push back.
        let engine = Engine::new(w, place, std::f64::consts::TAU + 0.35)?;
        let hoist = Hoist::new(w, place, load, ground)?;
        Ok(Machines { all: vec![Machine::Engine(Box::new(engine)), Machine::Hoist(Box::new(hoist))], shafts: vec![(0, 1)], ..Machines::default() })
    }
    pub fn engine(&mut self, i: usize) -> Option<&mut Engine> { if let Some(Machine::Engine(e)) = self.all.get_mut(i) { Some(e) } else { None } }
    pub fn hoist(&mut self, i: usize) -> Option<&mut Hoist> { if let Some(Machine::Hoist(h)) = self.all.get_mut(i) { Some(h) } else { None } }
    pub fn advance(w: &mut World, dt: f32) {
        if w.machines.all.is_empty() || dt <= 0. { return; }
        let mut all = std::mem::take(&mut w.machines);
        all.clock += dt;
        all.step = dt;
        for m in &mut all.all {
            let medium = w.medium(m.body().place.origin);
            match m { Machine::Engine(e) => e.motor.surround(medium), Machine::Hoist(h) => h.winch.surround(-medium.gravity.y as f64) }
        }
        let outputs = all.turn(dt as f64);
        let mut broken = vec![];
        for (i, m) in all.all.iter_mut().enumerate() {
            match m {
                Machine::Engine(e) => {
                    e.pose(outputs[i].0, outputs[i].1);
                    e.smoke(w, dt);
                    if e.motor.burst && !e.burst { e.burst = true; broken.push(i); }
                }
                Machine::Hoist(h) => {
                    h.pose();
                    if h.winch.dropped && let Some(c) = h.cargo.take() {
                        // From here on it falls like any other stone.
                        let v = h.body.place.direction(v3(h.winch.load.drift.x, h.winch.load.speed as f32, h.winch.load.drift.y));
                        w.housing.toss(c.object, c.pose, v, v3(0.1, 0., 0.07), Mesh::default());
                        h.winch.load.kg = Hoist::hook(&h.body);
                    }
                }
            }
            m.body_mut().settle();
        }
        for i in broken { all.explode(w, i); }
        w.machines = all;
    }
    /// Run the works of every machine, engines together with what they drive.
    /// Returns the angle of each output and how far its clutch is in.
    pub fn turn(&mut self, dt: f64) -> Vec<(f64, f64)> {
        let (mut outputs, mut driven) = (vec![(0., 0.); self.all.len()], vec![false; self.all.len()]);
        for i in 0..self.all.len() {
            if !matches!(self.all[i], Machine::Engine(_)) { continue; }
            let other = self.shafts.iter().find(|s| s.0 == i).map(|s| s.1);
            let mut hoist = other.and_then(|j| if let Machine::Hoist(h) = &self.all[j] { driven[j] = true; Some((h.winch.clone(), j)) } else { None });
            let Machine::Engine(e) = &mut self.all[i] else { continue };
            e.motor.advance(dt, |s, t| hoist.as_mut().map_or(0., |h| h.0.step(s, t)));
            if let Some((winch, j)) = hoist {
                outputs[i] = (winch.shaft.angle, winch.clutch);
                if let Machine::Hoist(h) = &mut self.all[j] { h.winch = winch; }
            }
        }
        for (m, _) in self.all.iter_mut().zip(driven).filter(|(_, driven)| !driven) {
            let Machine::Hoist(h) = m else { continue };
            // Nothing turns it, so its clutch finds a shaft at rest.
            h.owed += dt;
            let mut still = Shaft::new(1e9);
            while h.owed >= crate::motor::TICK { h.owed -= crate::motor::TICK; h.winch.step(&mut still, crate::motor::TICK); }
        }
        outputs
    }
    /// The gas tears the barrel open. What it had left above the air outside
    /// goes into the pieces, and the rest rushes out behind them.
    fn explode(&mut self, w: &mut World, i: usize) {
        let Machine::Engine(e) = &mut self.all[i] else { return };
        let (s, out) = (e.motor.gas(), *e.motor.outside());
        let excess = (s.pressure - out.pressure).max(0.);
        // Work of the gas while it spreads to twice its room.
        let joules = excess * e.motor.cylinder.volume * 0.7;
        let axis = Y * 0.6;
        let planes: Vec<Plane> = [0.3f32, 1.35, 2.4].iter().map(|a| Plane::through(axis, v3(a.cos(), 0.12 * (3. * a).sin(), a.sin()))).chain([Plane::through(axis, v3(0.08, 1., 0.05))]).collect();
        let mut pieces = vec![];
        for name in ["barrel", "liner"] {
            let Some(p) = e.name(name) else { continue };
            pieces.extend(e.body.shatter(p, &planes).into_iter().map(|(m, kg)| (m, kg, p)));
        }
        let all: f64 = pieces.iter().map(|p| p.1).sum();
        let speed = (2. * joules / all.max(0.1)).sqrt() as f32;
        e.motor.breach = e.motor.build.area;
        for (m, kg, part) in pieces { launch(w, &e.body, part, m, kg, |out| unit(v3(out.x, 0.15 * out.y, out.z)) * speed); }
        w.actions.sound(crate::world::Cue::Impact);
    }
    /// A blow against a machine. The part takes the push, and breaks if it is
    /// hit harder than its section can bear. Returns the energy it took.
    pub fn struck(w: &mut World, hit: &WoodImpact) -> f32 {
        let i = hit.source as usize;
        let mut all = std::mem::take(&mut w.machines);
        let spent = all.all.get_mut(i).and_then(|m| {
            let part = m.body().owner(hit.face)?;
            let d = unit(hit.motion);
            m.push(part, hit.point, d * hit.momentum, all.step);
            let b = m.body_mut();
            let p = &b.model.parts[part];
            let s = substance(&p.material);
            let normal = hit.energy * sq(dot(d, hit.normal));
            // The crack takes the shortest way through the part.
            let size = p.high - p.low;
            let long = reduce_max(size).max(1e-3);
            let section = (p.volume as f32 / long).max(1e-6);
            if normal <= s.fracture_energy * section { return Some(0.4 * normal); }
            let local = shaping::inverse_point(&b.pose[p.joint], hit.point);
            let across = if size.x >= size.y && size.x >= size.z { X } else if size.y >= size.z { Y } else { Z };
            let pieces = b.shatter(part, &[Plane::through(local, across)]);
            let left = (normal - s.fracture_energy * section).max(0.);
            let kg: f64 = pieces.iter().map(|p| p.1).sum();
            let v = d * (0.5 * left / kg.max(1e-3) as f32).sqrt();
            for (mesh, kg) in pieces { launch(w, b, part, mesh, kg, |_| v); }
            m.maimed();
            Some(normal)
        });
        w.machines = all;
        spent.unwrap_or(0.)
    }
    pub fn draw(w: &mut World, eye: V3) {
        if w.machines.all.is_empty() { return; }
        let mut all = std::mem::take(&mut w.machines);
        w.focus = all.focus(eye);
        for m in &mut all.all {
            let look = w.look.filter(|l| l.near(m.body().low, m.body().high));
            m.body_mut().draw(&mut w.moving, &mut w.parts, look.as_ref());
            match m {
                Machine::Engine(e) => e.gas(look.as_ref(), &mut w.clouds, &mut w.glows),
                Machine::Hoist(h) => {
                    h.draw_rope(&mut w.moving);
                    if let Some(c) = &h.cargo { shaping::rigid(&mut w.moving, &c.object.shape, &c.pose); }
                }
            }
        }
        w.machines = all;
    }
    /// Where shadows have to be sharp: the machine that looks the largest, and
    /// those beside it when all of them are seen from far enough away.
    fn focus(&self, eye: V3) -> Option<(V3, f32)> {
        let ball = |lo: V3, hi: V3| ((lo + hi) * 0.5, 0.5 * distance(lo, hi) + 0.02);
        let size = |b: (V3, f32)| b.1 / max(distance(b.0, eye), 0.05);
        let near = self.all.iter().map(|m| { let b = m.body(); (b.low, b.high) }).max_by(|a, b| size(ball(a.0, a.1)).total_cmp(&size(ball(b.0, b.1))))?;
        let every = self.all.iter().fold(near, |e, m| (vmin(e.0, m.body().low), vmax(e.1, m.body().high)));
        let (one, every) = (ball(near.0, near.1), ball(every.0, every.1));
        Some(if size(every) < 0.7 { every } else { one })
    }
    /// Points of moving parts near somebody: place, velocity, mass, and which.
    pub fn sweeps(&self, near: V3, reach: f32) -> Vec<(V3, V3, f32, usize, usize)> {
        let mut out = vec![];
        for (i, m) in self.all.iter().enumerate() {
            let b = m.body();
            if !b.near(near - reach, near + reach) { continue; }
            for (k, p) in b.present().filter(|(_, p)| !p.drawn && p.volume > 1e-6) {
                let kg = m.weight(k) as f32;
                for v in p.shape.v.iter().step_by(p.shape.v.len().div_ceil(90).max(1)) {
                    let q = b.pose[p.joint].point(v.pos());
                    let speed = b.velocity(k, q, self.step);
                    if length_squared(speed) > 0.5 && distance_squared(q, near) < reach * reach { out.push((q, speed, kg, i, k)); }
                }
            }
            if let Machine::Hoist(h) = m && let Some(c) = &h.cargo && self.step > 0. {
                for v in c.object.shape.v.iter().step_by(c.object.shape.v.len().div_ceil(90).max(1)) {
                    let q = c.pose.point(v.pos());
                    let speed = (q - c.was.point(v.pos())) / self.step;
                    if length_squared(speed) > 0.01 { out.push((q, speed, h.winch.load.kg as f32, i, usize::MAX)); }
                }
            }
        }
        out
    }
    pub fn recoil(&mut self, i: usize, part: usize, p: V3, j: V3) { let dt = self.step; if let Some(m) = self.all.get_mut(i) { m.push(part, p, j, dt); } }
}
impl Machine {
    /// How heavy a part feels where it moves: a wheel carries all of its shaft.
    fn weight(&self, part: usize) -> f64 {
        let own = self.body().kg(part);
        match self { Machine::Engine(e) if self.turns(part) => own.max(e.motor.build.turns / 0.09), _ => own }
    }
    fn turns(&self, part: usize) -> bool { let b = self.body(); b.model.joints[b.model.parts[part].joint].motion != Motion::Fixed }
    /// A push at a point changes the speed of the shaft as far as the point
    /// moves with it.
    fn push(&mut self, part: usize, p: V3, j: V3, dt: f32) {
        if part == usize::MAX {
            if let Machine::Hoist(h) = self { let d = shaping::inverse_point(&Frame { origin: V3::ZERO, ..h.body.place }, j); h.winch.shove(v2(d.x, d.z)); }
            return;
        }
        if !self.turns(part) { return; }
        let v = self.body().velocity(part, p, dt);
        let shaft = match self { Machine::Engine(e) => &mut e.motor.shaft, Machine::Hoist(h) => &mut h.winch.shaft };
        if shaft.speed.abs() > 0.1 { shaft.speed += dot(j, v) as f64 / shaft.speed / shaft.inertia; }
    }
    /// An engine that lost a part of its works stops working by itself.
    fn maimed(&mut self) {
        if let Machine::Engine(e) = self {
            if !(e.body.has("barrel") && e.body.has("liner") && e.body.has("head") && e.body.has("piston")) { e.motor.breach = e.motor.build.area; }
            if !(e.body.has("spark plug shell") && e.body.has("ignition lead") && e.body.has("magnets")) { e.motor.levers.spark = false; }
            if !(e.body.has("tank") && e.body.has("petrol pipe") && e.body.has("carburettor")) { e.motor.petrol = 0.; }
        }
    }
}
/// Send a piece of a part on its way. `push` gives it a velocity from where it
/// was, seen from the middle of the part.
fn launch(w: &mut World, b: &Body, part: usize, mut mesh: Mesh, kg: f64, push: impl Fn(V3) -> V3) {
    let p = &b.model.parts[part];
    let f = b.pose[p.joint];
    let mid = shaping::bounds(&mesh).mid();
    for v in &mut mesh.v { v.set_pos(v.pos() - mid); }
    let out = f.direction(mid - (p.low + p.high) * 0.5);
    let v = push(out);
    let pose = Frame { origin: f.point(mid), ..f };
    let spin = cross(unit(out + Y * 0.01), Y) * (0.8 * length(v) / reduce_max(p.high - p.low).max(0.05));
    w.ordnance.release(Fragment::new(0, Origin::Casing, kg as f32, mesh, vec![], pose, v, spin));
}

/// How strongly a machine resists something that wants to go through it.
pub(crate) fn resistance(w: &World, hit: &WoodImpact) -> f32 {
    w.machines.all.get(hit.source as usize).and_then(|m| Some(5. * substance(&m.body().model.parts[m.body().owner(hit.face)?].material).strength)).unwrap_or(6e7)
}
