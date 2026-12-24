pub use crate::contact::*;
pub use crate::gear::*;
pub use crate::human::*;
pub use crate::survival::*;
use crate::world::{World, anatomy, gear, shaping, work, workshop};

#[derive(Clone)]
pub struct Shaft {
    pub point: V3, pub velocity: V3,
    /// A resting shaft keeps its incoming vector.
    pub impact: Impact,
    pub time: f32, pub object: ArtifactRef, pub drag: f32,
    /// Arm-local tip and orientation while lodged.
    pub patient:u64, pub anchor: V3, pub axis: V3, pub part: i32,
}
impl Default for Shaft { fn default() -> Shaft { Shaft::new(V3::ZERO, V3::ZERO, Default::default()) } }
impl Shaft {
    pub fn new(point: V3, velocity: V3, object: ArtifactRef) -> Shaft {
        Shaft { patient:0, point, velocity, impact: Impact::Flight, time: 0., object, drag: 0.0038, anchor: V3::ZERO, axis: V3::ZERO, part: -1 }
    }
    #[inline] pub fn kilograms(&self) -> f32 { self.object.milligrams() as f32 * 1.0e-6 }
    #[inline] fn energy(&self) -> f32 { 0.5 * self.kilograms() * length_squared(self.velocity) }
    pub fn lodge(&mut self, pose: &shaping::Frame, local: V3, kind: Impact) {
        self.impact = kind;
        self.anchor = local;
        self.axis = unit(v3(dot(pose.x, self.velocity), dot(pose.y, self.velocity), dot(pose.z, self.velocity)));
        self.follow(pose);
    }
    /// What held it is gone, or never did.
    pub fn slip(&mut self) {
        self.impact = Impact::Flight;
        self.velocity = unit(self.velocity) * -0.27 - Y * 0.24;
        self.time = 0.;
    }
    pub fn follow(&mut self, pose: &shaping::Frame) {
        self.point = pose.point(self.anchor);
        self.velocity = pose.direction(self.axis);
    }
}
#[derive(Clone)]
pub struct Archery {
    pub shafts: Vec<Shaft>, pub outside: Stock, pub shots: i32,
    pub bed: i32, pub structure: i32, pub trees: i32, pub nodes: i32, pub baskets: i32,
    pub fragments: i32,
    pub drawing: bool, pub draw: f32, pub recoil: f32,
}
impl Default for Archery {
    fn default() -> Archery {
        Archery { shafts: Vec::new(), outside: Stock::new(), shots: 0, bed: -1, structure: -1, trees: -1, nodes: -1, baskets: -1, fragments: -1, drawing: false, draw: 0., recoil: 0. }
    }
}
impl Archery {
    pub fn can_shoot(a: &Artifact) -> bool {
        a.item == Item::Arrow || (matches!(a.item, Item::Stick | Item::Assembly) && a.length > 0.32 && a.diameter < 0.04
            && a.grams > 2 && a.grams < 200 && work::measure(a).tip < 0.009)
    }
    pub fn projectile(inv: &Inventory) -> Option<ArtifactRef> {
        inv.find(Item::Arrow).or_else(|| inv.stock().iter().find(|a| Self::can_shoot(a)).cloned())
    }
    pub fn start(&mut self, inv: &Inventory, held: Item) -> bool {
        let ready = self.recoil <= 0.44 && inv.find(held).is_some_and(|weapon| workshop::profile(&weapon.parts).span > 0.) && Self::projectile(inv).is_some();
        self.drawing |= ready;
        ready
    }
    pub fn cancel(&mut self) { self.drawing = false; self.draw = 0.; }
    /// Run both release clearance and ordinary flight through the same
    /// segment. A nearer solid clips the path before any tissue can change.
    pub fn trace(w: &mut World, s: &mut Shaft, end: V3, previous: &shaping::Frame, release: bool) {
        Self::trace_with(w, s, end, previous, release, |w, s, a, b| w.arrow_impact(s, a, b));
    }
    /// `trace` with a replacement for `World::arrow_impact`.
    pub fn trace_with(w: &mut World, s: &mut Shaft, end: V3, previous: &shaping::Frame, release: bool, mut on_impact: impl FnMut(&mut World, &mut Shaft, V3, V3)) {
        let start = s.point;
        let mut hit = V3::ZERO;
        let impact = sweep_contact(w, start, end, &mut hit);
        let stop = if impact == Impact::Flight { end } else { hit };
        let mut brushed = start;
        // The nocked shaft already occupies the space between the hands.
        // Check release clearance against scenery, then trace the flying tip.
        if w.arm.active || (w.body.active && !release) || w.party.players.iter().any(|p|p.present()) {
            let fraction = distance(stop, start) / max(0.000001, distance(end, start));
            let edge = clamp(s.object.diameter * 0.14, 0.001, 0.003);
            // No foliage beyond a lodged arrow may be disturbed.
            let mut entry = |w: &mut World, s: &mut Shaft, t: f32| {
                brushed = blend(start, stop, t);
                w.shaft_plants(s, start, brushed);
                s.energy()
            };
            // The limb leaves the world while it is cut. Foliage does not read it.
            let (initial, energy, lodged);
            if w.arm.active {
                let mut arm = std::mem::take(&mut w.arm);
                let (a, b) = (shaping::inverse_point(previous, start), shaping::inverse_point(&arm.pose, end));
                let pass = arm.sweep(a, blend(a, b, fraction), edge, |t| entry(w, s, t));
                (initial, energy) = (pass.initial, pass.energy);
                lodged = pass.stopped.then_some((arm.pose, pass.anchor, Impact::Arm));
                w.arm = arm;
            } else {
                let mut crossings=Vec::new();
                let shooter=w.party.active;
                w.each_body(|id,b|{
                    if release && id==shooter{return}
                    b.sweep(start,end,fraction,edge,|t|{crossings.push((t,id));0.});
                });
                crossings.sort_by(|a,b|a.0.total_cmp(&b.0));
                for (t,id) in crossings {
                    let point=blend(start,stop,t);
                    w.shaft_plants(s,brushed,point);brushed=point;
                    let body=w.person_mut(id).unwrap();
                    let (drift,closing)=(body.drift,s.velocity-body.drift);
                    let pass=body.sweep(start,end,fraction,edge,|_|0.5*s.kilograms()*length_squared(closing));
                    body.transfer(&pass,closing,s.kilograms());
                    if pass.part>=0{
                        s.part=pass.part;s.patient=id;
                        s.lodge(&body.carried().frame(s.part as usize,pass.anchor),pass.anchor,Impact::Person);
                        return
                    }
                    if pass.initial>0.{s.velocity=drift+closing*(pass.energy/pass.initial).sqrt();}
                }
                (initial,energy,lodged)=(0.,0.,None);
            }
            if let Some((pose, anchor, kind)) = lodged { s.lodge(&pose, anchor, kind); return; }
            if initial > 0. { s.velocity *= (energy / initial).sqrt(); }
        }
        w.shaft_plants(s, brushed, stop);
        s.impact = impact;
        s.point = stop;
        let part = if impact == Impact::Machine { w.trace_machine(start, end) } else { None };
        if impact != Impact::Flight { on_impact(w, s, start, end); }
        // It goes along with the part it stuck in, or drops off hard metal.
        if s.impact == Impact::Machine {
            match part.and_then(|(i, t)| Some((i, t.part, w.machines.holds(i, t.part)?))) {
                Some((i, part, pose)) => {
                    (s.patient, s.part) = (i as u64, part as i32);
                    s.lodge(&pose, shaping::inverse_point(&pose, s.point), Impact::Machine);
                }
                None => { s.point -= unit(s.velocity) * 0.002; s.slip(); }
            }
        }
    }
    /// Fire one of the player's actual arrows from a practice rest in
    /// front of the player. Motion and cover still affect the flight.
    pub fn incoming(w: &mut World) -> bool { Self::incoming_from(w, None) }
    pub fn incoming_at(w: &mut World, custom_aim: V3, custom_direction: V3) -> bool { Self::incoming_from(w, Some((custom_aim, unit(custom_direction)))) }
    fn incoming_from(w: &mut World, custom: Option<(V3, V3)>) -> bool {
        let (arm, body, inv) = (&w.arm, &mut w.body, &mut w.survival.inv);
        let (Some(weapon), Some(arrow)) = (inv.find(Item::Bow), inv.find(Item::Arrow)) else { return false };
        if (!arm.active && !body.practice) || w.actions.bow.drawing || arm.reach > 0. || arm.turn > 0. || arm.inspecting { return false; }
        let speed = workshop::profile(&weapon.parts).speed(&arrow, if arm.active { 0.65 } else { 0.86 });
        if speed < 1. { return false; }
        let (mut target, mut dir) = (arm.pose.point(v3(0., 0., Forearm::LANES[arm.lane as usize].z)), arm.pose.x);
        if body.practice {
            body.priority = -1;
            let t = &anatomy::TARGETS[body.target as usize];
            target = body.mark();
            dir = body.carried().direction(t.part, Z) * if t.behind { -1. } else { 1. };
            if t.part >= anatomy::L_FOOT { dir = unit(dir - Y * 0.35); }
            if let Some(custom) = custom { (target, dir) = custom; }
        }
        let distance = 1.35;
        let Some(object) = inv.take_id(arrow.id) else { return false };
        let shaft = Shaft::new(target - dir * distance, dir * speed + Y * (4.905 * (distance / speed + 1. / 120.)), object);
        w.actions.bow.shafts.push(shaft);
        w.actions.bow.shots += 1;
        true
    }
    pub fn fire(w: &mut World, eye: Eye, held: Item) -> bool {
        let shot = Self::release(w, eye, held);
        let own = &mut w.actions.bow;
        own.cancel();
        let Some(shaft) = shot else { return false };
        own.shafts.push(shaft);
        own.recoil = 1.;
        own.shots += 1;
        true
    }
    /// The shaft after it cleared the bow, if everything needed was at hand.
    fn release(w: &mut World, eye: Eye, held: Item) -> Option<Shaft> {
        let own = &mut w.actions.bow;
        if !own.drawing { return None; }
        let (bow, arrow) = (w.survival.inv.find(held)?, Self::projectile(&w.survival.inv)?);
        let handled = w.arm.active || w.body.active;
        if handled {
            let limit = if w.arm.active { w.arm.limit() } else { w.body.draw() };
            if limit <= 0. { return None; }
            own.draw = min(own.draw, limit);
        }
        let (draw, recoil) = (own.draw, own.recoil);
        let profile = workshop::profile(&bow.parts);
        let speed = profile.speed(&arrow, draw);
        if speed <= 0. { return None; }
        let mut offset = profile.drift + clamp(arrow.curve * 0.23, -0.012, 0.012);
        if w.body.active { offset += (1. - w.body.vision()) * 0.045 * (w.meadow.clock * 3.7).sin(); }
        let dir = unit(eye.forward() + eye.right() * offset);
        let (mut start, mut end) = (eye.p, eye.p + dir * 0.64);
        if handled {
            let hold = gear::bow_hold(eye, &bow, draw, recoil, w.meadow.clock, Some(&arrow), true, None, w.body.active);
            start = hold.nock;
            end = start + hold.aim * arrow.length;
        }
        let mut shaft = Shaft::new(start, dir * speed, w.survival.inv.take_id(arrow.id)?);
        shaft.drag = clamp(0.0038 * sq(arrow.diameter / 0.020) * 110. / arrow.grams as f32, 0.0006, 0.026);
        let pose = w.arm.pose;
        Self::trace(w, &mut shaft, end, &pose, true);
        Some(shaft)
    }
    pub fn target(&self, eye: Eye, inspecting: bool) -> i32 {
        let mut best = (0.24, -1);
        for (i, s) in (0..).zip(&self.shafts) {
            if s.impact == Impact::Flight { continue; }
            if inspecting && matches!(s.impact, Impact::Arm | Impact::Person) { return i; }
            let offset = s.point - unit(s.velocity) * (0.47 * s.object.length) - eye.p;
            let d = length(offset);
            if d > 2.43 { continue; }
            let score = 1. - dot(eye.forward(), offset) / max(0.001, d) + d * 0.013;
            if score < best.0 { best = (score, i); }
        }
        best.1
    }
    pub fn recover(&mut self, id: i32, inv: &mut Inventory) -> bool {
        let Some(s) = usize::try_from(id).ok().and_then(|i| self.shafts.get(i)) else { return false };
        if s.impact == Impact::Flight || !inv.put(s.object.clone()) { return false; }
        self.shafts.remove(id as usize);
        true
    }
    pub fn recheck(w: &mut World) {
        let now = [w.bed.revision, w.housing.revision.wrapping_add(w.ordnance.plates.iter().fold(0, |n, p| n.wrapping_add(p.shell.revision as i32))), w.forest.revision, w.survival.revision, w.storage.revision, w.forest.debris.solid_revision()];
        let own = &mut w.actions.bow;
        if now == [own.bed, own.structure, own.trees, own.nodes, own.baskets, own.fragments] { return; }
        [own.bed, own.structure, own.trees, own.nodes, own.baskets, own.fragments] = now;
        let mut shafts = std::mem::take(&mut own.shafts);
        for s in &mut shafts {
            if matches!(s.impact, Impact::Flight | Impact::Arm | Impact::Person | Impact::Machine) { continue; }
            let axis = unit(s.velocity);
            let mut hit = V3::ZERO;
            let mut impact = sweep_contact(w, s.point - axis * 0.088, s.point + axis * 0.088, &mut hit);
            if impact == Impact::Flight && s.impact != Impact::Soil {
                // A fresh hole may clear the centreline and still catch
                // the shoulders of this exact point. Probe its leading
                // skin in the same frame used to draw the shaft.
                let half = s.object.length * 0.5;
                let frame = shaping::along_ref(s.point - axis * half, axis, X);
                let mut best = 0.088;
                for vertex in s.object.shape.v.iter().filter(|v| v.y >= half - 0.054) {
                    let q = frame.point(vertex.pos());
                    let mut contact = V3::ZERO;
                    if sweep_contact(w, q - axis * 0.005, q + axis * best, &mut contact) != s.impact { continue; }
                    best = max(0., dot(contact - q, axis));
                    hit = s.point + axis * best;
                    impact = s.impact;
                }
            }
            s.impact = impact;
            if impact == Impact::Flight {
                // Removing a wall or a log releases embedded arrows.
                s.slip();
            } else { s.point = hit; }
        }
        w.actions.bow.shafts = shafts;
    }
    /// Pose the practice arm, and bleed it.
    fn step_arm(w: &mut World, dt: f32, eye: Eye, previous: &shaping::Frame) {
        let weapon = w.survival.inv.find(w.actions.held);
        let holding = weapon.is_some() && w.actions.drawing_tool();
        let striking = w.actions.striking();
        let (arm, own) = (&mut w.arm, &mut w.actions.bow);
        arm.advance(dt);
        arm.view = eye;
        own.draw = min(own.draw, arm.limit());
        arm.reach = saturate(arm.reach + dt * if own.drawing && weapon.is_some() { 8. } else { -6. });
        let mut nock = V3::ZERO;
        if arm.reach > 0. && holding && let Some(weapon) = &weapon {
            nock = gear::bow_hold(eye, weapon, own.draw, own.recoil, w.meadow.clock, Self::projectile(&w.survival.inv).as_ref(), true, None, false).nock;
        }
        if own.drawing || striking { arm.inspecting = false; }
        arm.turn = saturate(arm.turn + dt * if arm.inspecting { 3. } else { -4. });
        arm.pose = Forearm::position(eye, nock, if holding { arm.reach } else { 0. }, smooth(0., 1., arm.turn));
        let pose = arm.pose;
        let mut fluid = std::mem::take(&mut arm.fluid);
        fluid.step(w, dt, |_, _, old| if old { *previous } else { pose }, |_, d| d.film = false);
        w.arm.fluid = fluid;
    }
    /// Pose the whole body, or let it fall, and bleed it.
    fn step_body(w: &mut World, dt: f32, eye: Eye) {
        let thin = 1. - w.medium(w.body.pose[anatomy::HEAD].origin).pressure / engine::medium::Medium::EARTH.pressure;
        let mut body = std::mem::take(&mut w.body);
        body.thin = thin;
        let weapon = if w.actions.drawing_tool() { w.survival.inv.find(w.actions.held) } else { None };
        let own = &mut w.actions.bow;
        body.advance(dt, own.drawing);
        own.draw = min(own.draw, body.draw());
        body.reach = saturate(body.reach + dt * if own.drawing { 7. } else { -6. });
        if !body.practice && body.physics.falling && body.motor()>0.2 && body.pace()>0.1 && body.care.stable>=5. {
            body.physics=Default::default();
            body.place(eye,V3::ZERO,V3::ZERO,0.);
            body.previous=body.pose;
        }
        let limp = body.motor() == 0. || body.physics.falling;
        if limp {
            body.previous = body.pose;
            body.view = eye;
        } else if let Some((left, right)) = w.carving.hands(&w.survival.inv, w.carving.view(eye)) {
            let seated = w.carving.view(eye);
            let previous = body.crouch;
            body.crouch = previous + (eye.p.y - seated.p.y);
            body.place(seated, left, right, smooth(0., 0.55, w.carving.elapsed));
            body.crouch = previous;
        } else if let Some(weapon) = weapon {
            let hold = gear::bow_hold(eye, &weapon, own.draw, own.recoil, w.meadow.clock, Self::projectile(&w.survival.inv).as_ref(), true, None, true);
            let lift = if body.inspect { body.reach } else { 1. };
            body.place(eye, hold.frame.origin, hold.nock + eye.right() * 0.030, lift);
        } else { body.place(eye, V3::ZERO, V3::ZERO, 0.); }
        // A tool moves the arm that holds it, and the arm falls from there.
        body.build.skin().raise(&mut body);
        body.physics.step(w, &mut body.pose, dt, limp);
        body.follow(dt);
        if !body.fluid.drops.is_empty() {
            let mut fluid = std::mem::take(&mut body.fluid);
            let flesh = [body.came(), body.carried()];
            fluid.step(w, dt, |i, p, old| flesh[!old as usize].frame(i as usize, p), |p, d| body.contact(&flesh, p, d, dt));
            body.fluid = fluid;
        }
        w.body = body;
    }
    pub(crate) fn animate_player(w: &mut World, dt: f32, eye: Eye) {
        let own = &mut w.actions.bow;
        if own.drawing { own.draw = saturate(own.draw + dt * 1.37); }
        own.recoil = max(0., own.recoil - 4. * dt);
        let previous = w.arm.pose;
        if w.arm.active { Self::step_arm(w, dt, eye, &previous); }
        if w.body.active { Self::step_body(w, dt, eye); }
    }
    pub fn step(w: &mut World, dt: f32, eye: Eye) {
        let previous=w.arm.pose;
        Self::animate_player(w,dt,eye);
        let mut shafts = std::mem::take(&mut w.actions.bow.shafts);
        shafts.retain_mut(|s| {
            match s.impact {
                Impact::Arm => s.follow(&w.arm.pose),
                Impact::Person => if let Some(b)=w.person(s.patient) {s.follow(&b.carried().frame(s.part as usize,s.anchor))},
                Impact::Machine => match w.machines.holds(s.patient as usize, s.part as usize) { Some(pose) => s.follow(&pose), None => s.slip() },
                _ => {}
            }
            if s.impact != Impact::Flight { return true; }
            s.velocity.y -= 9.81 * dt;
            s.velocity *= 1. - s.drag * length(s.velocity) * dt;
            s.time += dt;
            let next = s.point + s.velocity * dt;
            Self::trace(w, s, next, &previous, false);
            let p = s.point;
            let gone = || s.time > 8. || if w.bed.terrain.is_some() { !w.bed.contains(p.xz()) } else { p.x.abs() > 20. || p.z < -3.4 || p.z > 24. || p.y < -0.6 };
            if matches!(s.impact, Impact::Arm | Impact::Person) || !gone() { return true; }
            w.actions.bow.outside.push(std::mem::take(&mut s.object));
            false
        });
        let own = &mut w.actions.bow;
        own.shafts = shafts;
        for limit in [w.body.active.then(|| w.body.draw()), w.arm.active.then(|| w.arm.limit())].into_iter().flatten() {
            if !own.drawing { break; }
            own.draw = min(own.draw, limit);
            if limit <= 0. { own.cancel(); }
        }
    }
    pub fn render(&self, mesh: &mut Mesh) { for s in &self.shafts { gear::arrow(mesh, &s.object, s.point, unit(s.velocity)); } }
}
