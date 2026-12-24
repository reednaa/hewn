//! One mutable world. While executing an action, the existing gameplay systems
//! borrow the acting player's fields. Other bodies remain present for contact.
use crate::{
    error::{Error, Res, fail},
    interface::Interface,
    walker::Walker,
    world::*,
};
use std::{collections::VecDeque, mem::swap, sync::Arc};

pub const CAPACITY: usize = 8;
pub const GRACE: u32 = 30 * 120;
pub const HOST: u64 = 0;

#[derive(Default)]
pub struct Player {
    pub id: u64,
    pub name: String,
    pub agent: bool,
    pub online: bool,
    pub grace: u32,
    pub eye: Eye,
    pub walker: Walker,
    pub ui: Interface,
    pub inv: Inventory,
    pub actions: Actions,
    pub body: anatomy::Human,
    pub tool: Shovel,
    pub aim: AimCache,
    pub notebook: work::Notebook,
    pub carving: crate::handcraft::Carving,
    pub limbing: Option<crate::limbing::Limbing>,
    pub breaking: Option<crate::breaking::Breaking>,
    pub building: Box<Housing>,
    pub finding: bool,
    pub treatment: Option<crate::aid::Treatment>,
    pub keys: Option<Box<[bool; 256]>>,
    pub unlocked: bool,
    pub resume: bool,
    pub control: crate::control::Control,
}
impl Player {
    pub fn present(&self) -> bool {
        self.online || self.grace != 0
    }
}
#[derive(Default)]
pub struct Party {
    pub players: Vec<Player>,
    pub active: u64,
    pub hitch: u64,
    pub tick: u64,
    pub chat: VecDeque<String>,
    pub marks: Vec<(u64, V3, u64)>,
    pub treatment: Option<crate::aid::Treatment>,
    pub hosting: bool,
    pub aspect: f32,
    pub start: Option<Eye>,
}
/// Squared distance from the hips within which wood can touch a person.
const REACH: f32 = 2.25;
/// A point of falling material that could meet a person. Only a round of
/// wood has a radius. Anything else may land on a corner, and spares no skin.
#[derive(Clone, Copy)]
struct Bump {
    p: V3, v: V3, mass: f32, radius: f32, limb: i32,
    /// Who could meet it, and how fast they move themselves.
    person: u64, drift: V3,
}

impl World {
    pub fn join_player(&mut self, host: Eye, id: u64, name: &str, agent: bool) -> Res<usize> {
        if self.study || !self.body.active || self.body.practice || self.arm.active {
            fail!("Open a survival world first")
        }
        let name = name.trim();
        if id == HOST || name.is_empty() || name.len() > 32 || name.chars().any(char::is_control) {
            fail!("Invalid player identity");
        }
        let n = self.party.players.iter().filter(|p| p.present()).count();
        if let Some(i) = self.party.players.iter().position(|p| p.id == id) {
            let p = &self.party.players[i];
            if p.online || agent != p.agent {
                fail!("Already connected");
            }
            if n >= CAPACITY - 1 && !p.present() {
                fail!("World is full");
            }
            let mut e = p.eye;
            if !p.present() && !p.body.physics.falling && (!self.free_spawn(e.p.xz(), id) || distance(e.p.xz(), host.p.xz()) < 0.5) {
                e = self.spawn_near(e, host, id)?;
            }
            let p = &mut self.party.players[i];
            p.eye = e;
            p.online = true;
            p.ui.survival = true;
            if p.ui.bench.book.is_none() {
                p.ui.bench.book = Some(Arc::new(work::starters()));
            }
            p.grace = 0;
            p.name = name.into();
            return Ok(i);
        }
        if n >= CAPACITY - 1 || self.party.players.len() >= 64 {
            fail!("World is full");
        }
        let eye = self.spawn_near(host, host, id)?;
        let mut p = Player { id, name: name.into(), agent, online: true, eye, ..Default::default() };
        p.body.start(eye, false);
        let mut book = crate::logbook::initial();
        Arc::make_mut(&mut book).id = specimen_id(id, 226);
        if !p.inv.put(book) {
            fail!("Cannot equip logbook");
        }
        p.ui.survival = true;
        p.ui.bench.book = Some(Arc::new(work::starters()));
        self.party.players.push(p);
        Ok(self.party.players.len() - 1)
    }
    fn free_spawn(&self, q: V2, id: u64) -> bool {
        self.bed.contains(q)
            && self.water_depth(q) < 0.08
            && distance(self.constrain(q, q, 0.), q) < 0.02
            && !self.occupied(up(q, self.floor(q)), 0.25)
            && !self.party.players.iter().any(|p| p.id != id && p.present() && distance(p.body.view.p.xz(), q) < 0.55)
    }
    pub fn spawn_near(&self, origin: Eye, host: Eye, id: u64) -> Res<Eye> {
        // Stand clear of canes and boughs if there is such a place.
        for (free, ring) in [true, false].into_iter().flat_map(|free| (0..50).map(move |ring| (free, ring))) {
            for k in 0..24 {
                let q = origin.p.xz() + radial(k as f32 * TAU / 24.).xz() * (ring as f32 * 0.45);
                if (id != HOST && distance(q, host.p.xz()) < 0.8) || !self.free_spawn(q, id) {
                    continue;
                }
                let p = up(q, self.floor(q) + 1.58);
                if !Actions::clear(self, p - Y * 1.42, p + Y * 0.17) || free && self.tangle(q) > 0.05 {
                    continue;
                }
                let mut e = origin;
                e.p = p;
                if distance(p, host.p) > 0.3 {
                    e.look_at(host.p);
                }
                return Ok(e);
            }
        }
        Err(Error::new("No clear spawn nearby"))
    }
    /// Swap only personal state. Launched objects, impacts, house geometry,
    /// project stock, and the soil already in flight stay in the world.
    pub fn build_of(&self, id: u64) -> crate::skin::Build { if id == HOST { self.chosen } else { self.chosen.of_guest(id) } }
    pub(crate) fn switch_actor(&mut self, i: usize) {
        let p = &mut self.party.players[i];
        swap(&mut self.party.active, &mut p.id);
        swap(&mut self.party.treatment, &mut p.treatment);
        swap(&mut self.survival.inv, &mut p.inv);
        swap(&mut self.home.finding, &mut p.finding);
        self.housing.swap_view(&mut p.building);
        macro_rules! personal { ($($field:ident)*)=>{$(swap(&mut self.$field,&mut p.$field);)*}; }
        personal!(body tool actions notebook carving limbing breaking aim);
        swap(&mut self.actions.airborne, &mut p.actions.airborne);
        let (a, b) = (&mut self.actions.bow, &mut p.actions.bow);
        swap(&mut a.shafts, &mut b.shafts);
        swap(&mut a.outside, &mut b.outside);
        swap(&mut a.shots, &mut b.shots);
        swap(&mut self.tool.parcels, &mut p.tool.parcels);
        swap(&mut self.tool.escaped, &mut p.tool.escaped);
    }
    pub fn as_player<T>(&mut self, i: usize, run: impl FnOnce(&mut World, &mut Eye) -> T) -> T {
        debug_assert_eq!(self.party.active, HOST);
        let mut eye = self.party.players[i].eye;
        self.switch_actor(i);
        let result = run(self, &mut eye);
        self.switch_actor(i);
        self.party.players[i].eye = eye;
        result
    }
    pub fn disconnect(&mut self, i: usize, grace: bool) {
        self.as_player(i, |w, e| {
            w.actions.clear_swing();
            w.tool.tipping = false;
            crate::limbing::Limbing::cancel(w);
            crate::handcraft::Carving::stop(w);
            w.party.treatment = None;
            if w.industry.cart.hitched && w.party.hitch == w.party.active {
                w.industry.cart.hitched = false;
                w.party.hitch = HOST;
            }
            if w.industry.hearth.tends(w.party.active) { w.industry.hearth.crew = None; }
            if w.survival.inv.hauled().is_some()
                && !Actions::set_down(w, *e)
                && let Some(obj) = w.survival.inv.external.take()
            {
                w.housing.toss(obj, w.actions.haul.pose, V3::ZERO, V3::ZERO, Mesh::default());
                w.actions.haul = Default::default();
            }
            w.housing.active = false;
        });
        let p = &mut self.party.players[i];
        p.control = Default::default();
        p.keys = None;
        p.unlocked = false;
        p.resume = false;
        p.online = false;
        p.grace = if grace { GRACE } else { 0 };
        p.ui.close();
    }
    pub fn person(&self, id: u64) -> Option<&anatomy::Human> {
        if self.party.active == id {
            Some(&self.body)
        } else {
            self.party.players.iter().find(|p| p.id == id && p.present()).map(|p| &p.body)
        }
    }
    pub fn person_mut(&mut self, id: u64) -> Option<&mut anatomy::Human> {
        if self.party.active == id {
            Some(&mut self.body)
        } else {
            self.party.players.iter_mut().find(|p| p.id == id && p.present()).map(|p| &mut p.body)
        }
    }
    pub fn say(&mut self, name: &str, message: &str) {
        let line = format!("{name}  ·  {}", message.chars().filter(|c| !c.is_control()).take(160).collect::<String>());
        if self.party.chat.len() >= 48 {
            self.party.chat.pop_front();
        }
        self.party.chat.push_back(line.clone());
        self.actions.flash_for(line.clone(), 5.);
        for p in &mut self.party.players {
            if p.present() {
                p.actions.flash_for(line.clone(), 5.);
            }
        }
    }
    pub fn point(&mut self, eye: Eye) -> Res<V3> {
        if self.body.active && (self.body.inspect || self.body.vision() <= 0.) {
            fail!("Look at a surface first");
        }
        let end = eye.p + eye.forward() * 40.;
        let mut p = end;
        if sweep_contact(self, eye.p, end, &mut p) == Impact::Flight {
            fail!("Point at a surface");
        }
        self.party.marks.retain(|m| m.0 != self.party.active);
        self.party.marks.push((self.party.active, p, self.party.tick + 8 * 120));
        Ok(p)
    }
    pub(crate) fn guest_steps(&mut self, dt: f64, publish: bool) {
        if dt > 0. {
            self.party.tick += 1;
            self.party.marks.retain(|m| m.2 > self.party.tick);
        }
        for i in 0..self.party.players.len() {
            if !self.party.players[i].present() {
                continue;
            }
            self.as_player(i, |w, e| {
                let p = &mut w.party.players[i];
                let mut walk = p.walker;
                let mut control = std::mem::take(&mut p.control);
                let open = p.ui.open || p.ui.notes;
                if dt > 0. && p.agent && control.timeout > 0 {
                    control.timeout -= 1;
                    if control.timeout == 0 {
                        p.keys = None;
                        w.actions.release();
                        w.tool.tipping = false;
                    }
                }
                if !open && let Some(keys) = &p.keys {
                    let held = |code: usize| keys[code] as i32 as f32;
                    e.yaw += 1.7 * dt as f32 * (held(124) - held(123));
                    e.pitch = clamp(e.pitch + 1.5 * dt as f32 * (held(126) - held(125)), -1.54, 1.54);
                    if !p.agent {
                        let axes = v2(held(2) - held(0), held(13) - held(1));
                        if axes != V2::ZERO {
                            control.axes = axes;
                            control.ticks = 2;
                        }
                    }
                }
                if dt > 0. && control.using > 0 {
                    control.using -= 1;
                    if control.using == 0 {
                        Actions::release_use(w, *e);
                        control.status = "complete".into();
                    }
                }
                if dt > 0. && (w.body.physics.falling || w.body.motor() == 0.) {
                    control.ticks = 0;
                    control.using = 0;
                    control.status = "incapacitated".into();
                    w.actions.release();
                    w.tool.tipping = false;
                }
                if open {
                    w.body.effort = 0.;
                    w.body.moving = 0.;
                }
                if dt > 0. && !open && !w.carving.active() && !w.body.physics.falling {
                    control.walk(w, e, &mut walk, dt as f32);
                }
                Bloomery::exert(w);
                w.party.players[i].walker = walk;
                w.party.players[i].control = control;
                if w.party.players[i].grace > 0 {
                    w.actions.release();
                }
                crate::handcraft::Carving::advance(w, *e, dt as f32);
                crate::aid::advance(w, *e, dt as f32);
                if w.tool.primitive
                    && let Some(s) = w.survival.inv.find(w.actions.held)
                    && s.id != w.tool.implement
                {
                    w.tool.fit(Some(&s));
                }
                w.tool.personal(&mut w.bed, *e, dt);
                Actions::update(w, *e, dt);
                Housing::update(w, *e);
                if publish {
                    AimCache::draw(w, *e, dt as f32);
                }
            });
            let p = &mut self.party.players[i];
            if dt > 0. && p.grace > 0 {
                p.grace -= 1;
            }
        }
    }
    pub(crate) fn draw_party(&mut self) {
        for i in 0..self.party.players.len() {
            if !self.party.players[i].present() {
                continue;
            }
            self.switch_actor(i);
            // Sitting down to carve lowers the view, and drawing does that itself.
            let e = if self.carving.active() { self.party.players[i].eye } else { self.body.view };
            let flags = (self.body.inspect, self.body.inside);
            self.body.inspect = false;
            self.body.inside = false;
            Actions::draw(self, e);
            let item = self.survival.inv.find(self.actions.held);
            tool_mesh(&mut self.moving, &self.tool, item.as_ref());
            (self.body.inspect, self.body.inside) = flags;
            self.switch_actor(i);
        }
        for &(_, p, _) in &self.party.marks {
            self.moving.rod(p, p + Y * 0.45, 0.009, 0.009, 6, 0xffcd69, HANDLE);
            self.moving.rod(p + Y * 0.34, p + Y * 0.45, 0.055, 0.005, 8, 0xffcc44, HANDLE);
        }
    }
}

impl World {
    pub(crate) fn each_body(&mut self, mut f: impl FnMut(u64, &mut anatomy::Human)) {
        if self.body.active {
            f(self.party.active, &mut self.body);
        }
        for p in &mut self.party.players {
            if p.present() && p.body.active {
                f(p.id, &mut p.body);
            }
        }
    }
    /// The plane that opens the picture of someone. The player looks out of
    /// their own head and is opened only when seen from outside.
    pub fn opens(&self, body: &anatomy::Human, player: bool) -> Option<crate::slicing::Plane> {
        let near = |l: &crate::slicing::Look| {
            let (lo, hi) = body.pose.iter().fold((body.pose[0].origin, body.pose[0].origin), |(lo, hi), f| (vmin(lo, f.origin), vmax(hi, f.origin)));
            l.near(lo - 0.1, hi + 0.1)
        };
        self.look.filter(|l| (!player || body.inspect) && near(l)).map(|l| l.plane).filter(|&p| crate::open_body::meets(body, p))
    }
    /// Probe exactly the tissue sweep with zero work. The first contact wins
    /// against scenery. Only the winning contact can spend the tool's energy.
    pub(crate) fn sweep_people(&mut self, blade: &StoneEdge, a: &StrikePose, b: &StrikePose, dt: f32, driven: bool, hit: &mut WoodImpact) {
        if dt <= 0. || blade.samples.is_empty() {
            return;
        }
        let mut first = if hit.valid() { hit.fraction } else { 1. };
        let edge = clamp(blade.thickness * 0.5, 0.001, 0.016);
        let owner = self.party.active;
        self.each_body(|id, body| {
            if driven && id == owner {
                return;
            }
            if distance_squared(b.frame.point(blade.center), body.pose[anatomy::HIPS].origin) > 16. {
                return;
            }
            for (k, &sample) in blade.samples.iter().enumerate().step_by(blade.samples.len().div_ceil(96)) {
                let (p, q) = (a.frame.point(sample), b.frame.point(sample));
                let velocity = (q - p) / dt - body.drift;
                let speed = length(velocity).min(if driven { 14. } else { 150. });
                if speed < 0.21 {
                    continue;
                }
                let mut t = 1.;
                body.sweep(p, q, first, edge, |u| {
                    t = u;
                    0.
                });
                if t >= 1. {
                    continue;
                }
                first *= t;
                let point = blend(p, q, first);
                let mut pose = b.frame;
                pose.origin = point - pose.direction(sample);
                let kg = blade.kg;
                *hit = WoodImpact {
                    surface: Impact::Person,
                    point,
                    source: 0,
                    face: 0,
                    patient: id,
                    energy: 0.5 * kg * speed * speed,
                    momentum: kg * speed,
                    motion: unit(velocity) * speed,
                    normal: -unit(velocity),
                    fraction: first,
                    tool_point: sample,
                    tool_pose: pose,
                    edge: pose.y,
                    blade: pose.x,
                    span: blade.width,
                    flake: blade.flakes.get(k).copied().unwrap_or(-1),
                    thickness: blade.thickness,
                    contacts: vec![point],
                    ..Default::default()
                };
            }
        });
    }
    pub(crate) fn injure(&mut self, h: &WoodImpact) -> f32 {
        let Some(body) = self.person_mut(h.patient) else { return 0. };
        let d = unit(h.motion);
        let pass = body.sweep(h.point - d * 0.02, h.point + d * 0.12, 1., clamp(h.thickness * 0.5, 0.001, 0.016), |_| h.energy);
        body.transfer(&pass, h.motion, h.momentum / length(h.motion).max(0.001));
        pass.initial - pass.energy
    }
    pub(crate) fn falling_contact(&mut self, dt: f32) {
        if !self.body.active {
            return;
        }
        let mut people = vec![];
        self.each_body(|id, body| people.push((id, body.pose[anatomy::HIPS].origin, body.drift)));
        for i in 0..self.forest.wood.len() {
            let tree = &self.forest.wood[i];
            if !tree.moving() || tree.motion.mass <= 0. {
                continue;
            }
            let mut contacts = vec![];
            for (k, l) in tree.shape.limbs.iter().enumerate() {
                if matches!(l.role, TreeRole::Root | TreeRole::Foliage) {
                    continue;
                }
                let n = (distance(l.a, l.b) / 0.075).ceil().clamp(1., 180.) as usize;
                for j in 0..=n {
                    let u = j as f32 / n as f32;
                    let local = blend(l.a, l.b, u);
                    let v = tree.velocity_at(k as i32, local);
                    let radius = blend(l.r0, l.r1, u);
                    let center = tree.point(k as i32, local);
                    for &(person, hips, drift) in &people {
                        let closing = v - drift;
                        if length_squared(closing) < 0.5 {
                            continue;
                        }
                        let n = unit(closing);
                        let p = center + n * radius;
                        if distance_squared(p, hips) <= REACH {
                            let mass = tree.motion.felt_mass(&tree.pose, k as i32, p, n);
                            contacts.push(Bump { p, v, mass, radius, limb: k as i32, person, drift });
                        }
                    }
                }
            }
            self.debris_hits(dt, &contacts, |w, bump, j| {
                let tree = &mut w.forest.wood[i];
                tree.motion.yield_to(&tree.pose, bump.limb, bump.p, j, bump.drift);
            });
        }
        for i in 0..self.housing.release.falling.len() {
            let chip = &self.housing.release.falling[i].body;
            let mass = chip.motion.mass;
            if mass <= 0. {
                continue;
            }
            let contacts: Vec<_> = chip
                .shape
                .v
                .iter()
                .step_by(chip.shape.v.len().div_ceil(128).max(1))
                .flat_map(|a| {
                    let p = chip.pose.point(a.pos());
                    let v = chip.motion.velocity_at(&chip.pose, p);
                    people.iter().map(move |&(person, _, drift)| Bump { p, v, mass, radius: 0., limb: -1, person, drift })
                })
                .collect();
            self.debris_hits(dt, &contacts, |w, bump, j| {
                let chip = &mut w.housing.release.falling[i].body;
                chip.motion.impulse(&chip.pose, bump.p, j);
            });
        }
    }
    /// A wheel, a rod or a load on a rope hits whoever is in its way.
    pub fn machine_contact(&mut self, dt: f32) {
        if self.machines.all.is_empty() || !self.body.active { return; }
        let mut people = vec![];
        self.each_body(|id, body| people.push((id, body.pose[anatomy::HIPS].origin, body.drift)));
        for (person, hips, drift) in people {
            let sweeps = self.machines.sweeps(hips, REACH.sqrt());
            let contacts: Vec<_> = sweeps.iter().enumerate().map(|(k, &(p, v, mass, _, _))| Bump { p, v, mass, radius: 0., limb: k as i32, person, drift }).collect();
            self.debris_hits(dt, &contacts, |w, bump, j| {
                let (_, _, _, machine, part) = sweeps[bump.limb as usize];
                w.machines.recoil(machine, part, bump.p, j);
            });
        }
    }
    /// A splinter of wood or stone in the air is as real as a falling tree.
    pub(crate) fn chip_contact(&mut self, dt: f32) {
        if self.forest.debris.airborne().is_empty() { return; }
        let mut near = vec![];
        self.each_body(|_, b| near.push((b.pose[anatomy::HIPS].origin, b.drift)));
        if near.is_empty() { return; }
        let mut hits = vec![];
        for &i in self.forest.debris.airborne() {
            let c = &self.forest.debris.chips[i];
            let kg = c.milligrams as f32 * 1e-6;
            if c.foliage || c.settled || c.shape.v.is_empty() { continue; }
            // Many chips keep the coordinates of the solid they came from, so
            // the frame says nothing about where they are.
            let p = c.pose.point(shaping::bounds(&c.shape).mid());
            let reach = 1.5 + length(c.velocity) * dt;
            // Too light to mark the skin.
            let marks = |drift| 0.5 * kg * length_squared(c.velocity - drift) >= 0.05;
            if near.iter().any(|&(q, drift)| marks(drift) && distance_squared(p, q) < reach * reach) { hits.push((i, p, kg, c.velocity)); }
        }
        for (i, p, kg, v) in hits {
            // Whoever stands first in its way takes the blow.
            let mut first: Option<(f32, u64)> = None;
            self.each_body(|id, body| { body.sweep(p, p + v * dt, 1., 0.015, |t| { if first.is_none_or(|f| t < f.0) { first = Some((t, id)); } 0. }); });
            let Some(body) = first.and_then(|(_, id)| self.person_mut(id)) else { continue };
            let (drift, closing) = (body.drift, v - body.drift);
            let energy = 0.5 * kg * length_squared(closing);
            if energy < 0.05 { continue; }
            let path = body.sweep(p, p + v * dt, 1., 0.015, |_| energy);
            if path.initial <= 0. { continue; }
            body.transfer(&path, closing, kg);
            self.forest.debris.chips[i].velocity = drift + closing * (path.energy / path.initial).sqrt();
        }
    }
    fn debris_hits(&mut self, dt: f32, contacts: &[Bump], mut recoil: impl FnMut(&mut World, Bump, V3)) {
        let mut reactions = vec![];
        self.each_body(|id, body| {
            for &bump in contacts.iter().filter(|b| b.person == id) {
                let Bump { p, v, mass, radius, drift, .. } = bump;
                let closing = v - drift;
                if distance_squared(body.pose[anatomy::HIPS].origin, p) > REACH || length_squared(closing) < 0.5 {
                    continue;
                }
                let kg = mass * 6. / (mass + 6.);
                let path = body.blow(p, p + v * dt, radius, 0.5 * kg * length_squared(closing));
                if path.initial <= 0. {
                    continue;
                }
                body.transfer(&path, closing, kg);
                reactions.push((bump, -closing * kg * (1. - (path.energy / path.initial).sqrt())));
                break;
            }
        });
        for (bump, j) in reactions {
            recoil(self, bump, j);
        }
    }
}
