//! Treatments live on moving body sections. A dressing owns the same article
//! that left the pack. Only flow through openings under its footprint changes.
use crate::{
    error::{Error, Res, fail},
    walker::Walker,
    world::*,
};
use anatomy::*;
use std::sync::Arc;
#[derive(Clone, Default)]
pub struct Dressing {
    pub part: usize,
    pub at: V3,
    pub item: ArtifactRef,
}
#[derive(Clone, Default)]
pub struct Care {
    pub worn: Vec<Dressing>,
    pub pressure: Vec<(usize, V3, f32)>,
    pub stable: f32,
    pub healing: f32,
    pub refill: f32,
}
#[derive(Clone, Copy, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Aid {
    Pressure,
    Bandage,
    Splint,
    Remove,
}
#[derive(Clone, Copy)]
pub struct Treatment {
    pub kind: Aid,
    pub patient: u64,
    pub part: usize,
    pub at: V3,
    pub item: u64,
    pub elapsed: f32,
}
pub fn craft(w: &mut World, form: Form) -> Res<u64> {
    use crate::cutting::{missing, work_with, Purpose};
    if form == Form::Splint {
        match missing(&w.survival.inv, &[], &[(Purpose::Splint, 2)]) {
            Ok(cut) if cut.cuts() => {
                let mut made = Err(crate::error::Error::new("Need two suitable lengths of wood"));
                work_with(w, cut, |w| {
                    made = dress(w, form);
                    made.is_ok()
                });
                return made;
            }
            Err(why) if !why.is_empty() => fail!("{why}"),
            _ => {}
        }
    }
    dress(w, form)
}
fn dress(w: &mut World, form: Form) -> Res<u64> {
    let (kind, ties) = match form {
        Form::Bandage => (Item::Fibre, 1),
        Form::Splint => (Item::Stick, 2),
        _ => fail!("Choose a dressing"),
    };
    let bag = &mut w.survival.inv;
    let mut parts: Stock =
        bag.stock().iter().filter(|a| a.item == kind && (kind != Item::Stick || crate::handcraft::handle(a))).take(2).cloned().collect();
    if parts.len() != 2 {
        fail!("Need two suitable lengths of {}", item_name(kind));
    }
    parts.extend(bag.stock().iter().filter(|a| a.item == Item::Cord).take(ties).cloned());
    if parts.len() != ties + 2 {
        fail!("Need {ties} cord");
    }
    let mut a = workshop::join(Item::Assembly, &parts);
    a.form = form;
    a.wear = parts.iter().fold(0f32, |n, p| n.max(p.wear));
    if form == Form::Bandage {
        a.length = 0.085;
        a.diameter = 0.047;
        a.shape.rod(-Y * 0.0425, Y * 0.0425, 0.0235, 0.0235, 12, 0xe5d8ad, HANDLE);
    } else {
        a.length = parts[0].length.min(parts[1].length);
        a.diameter = 0.055;
        for d in [-0.014, 0.014] {
            a.shape.rod(X * d - Y * a.length * 0.5, X * d + Y * a.length * 0.5, 0.012, 0.012, 8, 0xa47c4b, HANDLE);
        }
        for d in [-0.3, 0.3] {
            a.shape.rod(Y * (d * a.length - 0.01), Y * (d * a.length + 0.01), 0.029, 0.029, 12, 0xe5d8ad, HANDLE);
        }
    }
    let id = a.id;
    if !bag.exchange(&parts, &[Arc::new(a)]) {
        fail!("Make room for the finished piece");
    }
    w.actions.flash(format!("Made {}", form.label()));
    Ok(id)
}
fn reachable(w: &World, e: Eye, b: &Human, part: usize, at: V3, own: bool) -> bool {
    if part >= PARTS
        || !b.active
        || !w.body.active
        || w.body.motor() == 0.
        || w.body.physics.falling
        || valid_item(w.actions.held)
        || w.survival.inv.hauled().is_some()
        || w.tool.busy()
        || w.carving.active()
    {
        return false;
    }
    if !(0..2).any(|k| w.body.clasp(k) > 0.1 && !(own && (part == L_HAND + k || part == L_FORE + k || part == L_ARM + k))) {
        return false;
    }
    let p = b.carried().point(part, at);
    own || (distance(p, e.p) <= 2.05 && Actions::visible(w, e, p) && dot(unit(p - e.p), e.forward()) > 0.70)
}
pub fn start(w: &mut World, e: Eye, kind: Aid, patient: u64, part: usize) -> Res {
    if part >= PARTS {
        fail!("Unknown body section");
    }
    let b = w.person(patient).ok_or_else(|| Error::new("No patient in reach"))?;
    if patient != w.party.active && !reachable(w, e, b, part, V3::ZERO, false) {
        fail!("Free a hand and move within reach");
    }
    let mut item = 0;
    let at = match kind {
        Aid::Remove => {
            let d = b.care.worn.iter().rev().find(|d| d.part == part).ok_or_else(|| Error::new("Nothing fitted"))?;
            item = d.item.id;
            d.at
        }
        Aid::Splint => {
            if part < L_ARM || b.care.splinted(part) {
                fail!("Choose an unsupported limb");
            }
            V3::ZERO
        }
        _ => {
            let hole = b
                .fluid
                .holes
                .iter()
                .filter(|h| h.part == part as i32)
                .filter(|h| kind == Aid::Pressure || !b.care.worn.iter().any(|d| d.covers(h)))
                .max_by(|a, b| a.weight.total_cmp(&b.weight))
                .ok_or_else(|| Error::new("No exposed wound there"))?;
            hole.p
        }
    };
    if !reachable(w, e, b, part, at, patient == w.party.active) {
        fail!("Free a hand and move within reach");
    }
    if matches!(kind, Aid::Bandage | Aid::Splint) {
        let form = if kind == Aid::Bandage { Form::Bandage } else { Form::Splint };
        item = w
            .survival
            .inv
            .stock()
            .iter()
            .find(|a| a.form == form && a.wear < 1.)
            .ok_or_else(|| Error::new(format!("Make a {} first", form.label())))?
            .id;
    }
    w.party.treatment = Some(Treatment { kind, patient, part, at, item, elapsed: 0. });
    w.actions.flash(format!("{kind:?} · {}", NAMES[part]));
    Ok(())
}
pub fn advance(w: &mut World, e: Eye, dt: f32) {
    if dt <= 0. {
        return;
    }
    let Some(mut t) = w.party.treatment.take() else { return };
    let Some(b) = w.person(t.patient) else { return };
    if !reachable(w, e, b, t.part, t.at, t.patient == w.party.active) {
        w.actions.flash("Treatment interrupted");
        return;
    }
    t.elapsed += dt;
    if t.kind == Aid::Pressure {
        let pressure = &mut w.person_mut(t.patient).unwrap().care.pressure;
        if let Some(p) = pressure.iter_mut().find(|p| p.0 == t.part && p.1 == t.at) {
            p.2 = 0.025;
        } else {
            pressure.push((t.part, t.at, 0.025));
        }
        if t.elapsed < 15. {
            w.party.treatment = Some(t);
        }
        return;
    }
    if t.elapsed
        < match t.kind {
            Aid::Remove => 0.7,
            Aid::Bandage => 2.,
            _ => 3.,
        }
    {
        w.party.treatment = Some(t);
        return;
    }
    if t.kind == Aid::Remove {
        let Some(i) = b.care.worn.iter().position(|d| d.item.id == t.item) else { return };
        let obj = b.care.worn[i].item.clone();
        if !w.survival.inv.put(obj) {
            w.actions.flash("Make room in your pack");
            return;
        }
        w.person_mut(t.patient).unwrap().care.worn.remove(i);
    } else {
        if t.kind == Aid::Bandage
            && !b
                .fluid
                .holes
                .iter()
                .any(|h| h.part == t.part as i32 && distance(h.p, t.at) < 0.04 && !b.care.worn.iter().any(|d| d.covers(h)))
        {
            return;
        }
        if t.kind == Aid::Splint && b.care.splinted(t.part) {
            return;
        }
        let Some(item) = w.survival.inv.take_id(t.item) else { return };
        w.person_mut(t.patient).unwrap().care.worn.push(Dressing { part: t.part, at: t.at, item });
    }
    w.actions.flash("Treatment complete");
}
impl Dressing {
    fn covers(&self, h: &BloodOpening) -> bool {
        self.item.form == Form::Bandage && self.part == h.part as usize && distance_squared(self.at, h.p) < sq(self.item.length * 0.55)
    }
}
impl Care {
    pub fn splinted(&self, part: usize) -> bool {
        self.worn.iter().any(|d| d.part == part && d.item.form == Form::Splint)
    }
    pub fn flow(&self, h: &BloodOpening) -> f32 {
        if self.pressure.iter().any(|p| p.0 == h.part as usize && distance_squared(p.1, h.p) < sq(0.05)) {
            return 0.;
        }
        self.worn.iter().find(|d| d.covers(h)).map_or(1., |d| saturate(d.item.wear * 0.8 + h.area * 0.003 - 0.14))
    }
    pub fn absorb(&mut self, h: &BloodOpening) -> bool {
        let Some(d) = self.worn.iter_mut().find(|d| d.covers(h) && d.item.wear < 1.) else { return false };
        let a = Arc::make_mut(&mut d.item);
        a.wear = saturate(a.wear + 1. / 100.);
        for v in &mut a.shape.v {
            v.albedo = mix_color(0xe5d8ad, 0x6e1716, a.wear);
        }
        true
    }
}
impl Human {
    pub fn convalesce(&mut self, dt: f32) {
        self.care.pressure.retain_mut(|p| {
            p.2 -= dt;
            p.2 > 0.
        });
        if dt <= 0. || self.practice || (self.wounds.is_empty() && self.blood >= 1.) {
            return;
        }
        let controlled = self.fluid.holes.iter().all(|h| self.care.flow(h) <= 0.01);
        if !controlled || self.leak(true) > 0. || self.pump() < 0.9 {
            self.care.stable = 0.;
            return;
        }
        self.care.stable += dt;
        if self.care.stable < 5. {
            return;
        }
        let credit = dt * if self.effort < 0.05 { 2. } else { 1. };
        self.care.healing += credit;
        if self.care.healing >= 1. {
            self.care.healing -= 1.;
            let mut wounds = std::mem::take(&mut self.wounds);
            self.recount();
            for (id, n) in &mut wounds {
                let i = (*id >> 24) as usize;
                let tissue = self.plan().at(i, Self::site(*id));
                if matches!(tissue, SKIN | FAT) || (tissue == MUSCLE && *n < 1.) {
                    *n -= 1. / 240.;
                }
                if *n > 0. {
                    self.damage(*id, tissue, *n);
                }
            }
            self.openings();
        }
        let f = &mut self.fluid;
        let n = f.state.len();
        if n == 0 || f.remaining + f.inside >= n as i32 {
            return;
        }
        self.care.refill += credit * n as f32 / 600.;
        while self.care.refill >= 1. {
            let Some(k) = f.state.iter().position(|&v| v == Blood::RELEASED) else { break };
            f.state[k] = Blood::WET;
            f.remaining += 1;
            f.regenerated += 1;
            let part = circulation().cells[k].part as usize;
            self.circuit.channels[Circulation::node(part, Circulation::CAPILLARY)].packets.push(k as u16);
            self.care.refill -= 1.;
        }
        self.blood = f.remaining as f32 / n as f32;
    }
    pub fn draw_care(&self, mesh: &mut Mesh) {
        for d in &self.care.worn {
            let color = mix_color(0xe5d8ad, 0x6e1716, d.item.wear);
            self.build.skin().wrap(mesh, self, d.part, d.at.y, color, d.item.form == Form::Splint);
        }
    }
}
pub fn respawn(w: &mut World, eye: &mut Eye, walker: &mut Walker) -> Res {
    if !w.body.active || (w.body.motor() > 0. && w.body.pace() > 0. && !w.body.physics.falling) {
        fail!("You can still move");
    }
    let start = w.party.start.unwrap_or_else(|| w.camera(0.));
    let next = w.spawn_near(start, w.body.view, w.party.active)?;
    let p = w.body.pose[HIPS].origin;
    if w.survival.inv.hauled().is_some() {
        Actions::follow_haul(w, *eye);
        Actions::set_down(w, *eye);
    }
    let mut stock = std::mem::take(&mut w.survival.inv.carried);
    if let Some(a) = w.survival.inv.external.take() {
        stock.push(a);
    }
    stock.extend(w.body.care.worn.drain(..).map(|d| d.item));
    w.actions.bow.shafts.retain(|s| {
        if s.impact == Impact::Person && s.patient == w.party.active {
            stock.push(s.object.clone());
            false
        } else {
            true
        }
    });
    for obj in stock {
        w.housing.toss(obj, shaping::Frame { origin: p, ..Default::default() }, V3::ZERO, V3::ZERO, Mesh::default());
    }
    if w.tool.load.volume() > 0 {
        w.bed.impact(p.xz(), 0.2, std::mem::take(&mut w.tool.load));
    }
    if w.industry.cart.hitched && w.party.hitch == w.party.active {
        w.industry.cart.hitched = false;
        w.party.hitch = 0;
    }
    crate::limbing::Limbing::cancel(w);
    crate::handcraft::Carving::stop(w);
    w.housing.active = false;
    w.notebook.job = Default::default();
    w.tool.equipped = false;
    w.tool.primitive = false;
    w.tool.progress = -1.;
    w.tool.tipping = false;
    w.actions.clear_swing();
    w.actions.held = Item::Count;
    w.actions.motion = Motion::Standard;
    w.actions.haul = Default::default();
    w.survival.inv = Default::default();
    w.party.treatment = None;
    w.body = Human::default();
    w.body.start(next, false);
    *eye = next;
    *walker = Walker::default();
    Ok(())
}
