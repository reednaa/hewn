//! Hand work uses references to carried specimens. A preview owns no stock.
//! Each completed cut is a save point, including both sides of the fracture.
use crate::world::*;
use std::sync::Arc;

pub fn wood(a: &Artifact) -> bool {
    matches!(a.item, Item::Stick | Item::Log) && a.matter.carbon == 0
}

pub fn handle(a: &Artifact) -> bool {
    wood(a) && (0.23..=1.15).contains(&a.length) && (0.012..=0.073).contains(&a.diameter)
}

pub fn head(a: &Artifact) -> bool {
    a.item == Item::Stone
        && a.passes == 0
        && (Form::HEADS.contains(&a.form) || (!a.ancestors.is_empty() && a.length >= 0.025 && work::measure(a).sharp()))
}

pub fn bind(wood: &ArtifactRef, stone: &ArtifactRef, rope: &ArtifactRef) -> Result<ArtifactRef, String> {
    if !handle(wood) {
        return Err("Choose a hand-sized length of wood".into());
    }
    if !head(stone) {
        return Err("Carve a head first".into());
    }
    if stone.form == Form::Point {
        return Ok(workshop::arrow(wood, stone, rope));
    }
    let knife = stone.form == Form::Knife;
    let angles = if knife { V3::ZERO } else { -Z * (0.5 * PI) };
    let mount = work::rotation(angles, V3::ZERO);
    let pin = work::nearest(wood, if knife { Y * wood.length } else { Y * (wood.length * 0.37) + X * (wood.diameter * 0.66) });
    let seat = work::nearest(stone, -Y * stone.length);
    let step = work::Step { op: work::Op::Bind, angles, at: pin - mount.direction(seat), grip: -Y * (wood.length * 0.37), ..Default::default() };
    let mut out = work::tied(&[wood.clone(), stone.clone(), rope.clone()], &step).map_err(|e| e.0)?;
    let a = Arc::make_mut(&mut out);
    a.form = stone.form;
    Ok(out)
}

pub const PASSES: u8 = 6;
const BEAT: f32 = 1.48;
const SIT: f32 = 0.72;

/// Iron yields to a hammer above this temperature.
pub const FORGE: f32 = 640.;
pub fn iron(a: &Artifact) -> bool {
    a.item == Item::Stone && a.matter.iron != 0
}

pub fn fits(a: &Artifact, form: Form) -> bool {
    if a.item != Item::Stone || a.matter.slag != 0 || !Form::HEADS.contains(&form) {
        return false;
    }
    if a.passes != 0 && !iron(a) {
        return a.form == form;
    }
    if iron(a) {
        // Metal flows to its shape, so only the amount matters.
        let grams = match form {
            Form::Axe | Form::Hammer => 180,
            Form::Pick => 220,
            Form::Knife => 45,
            _ => 8,
        };
        return a.form == (if a.passes != 0 { form } else { Form::Raw }) && a.grams >= grams;
    }
    let (length, width) = match form {
        Form::Axe => (0.078, 0.033),
        Form::Hammer => (0.065, 0.038),
        Form::Pick => (0.089, 0.027),
        Form::Knife => (0.042, 0.014),
        _ => (0.023, 0.010),
    };
    a.form == Form::Raw && a.length >= length && a.diameter >= width && a.grams >= 3
}

/// Plane directions follow the long axis of this particular stone. The last
/// opposed cuts meet at the bit, or leave a broad poll for the hammer.
fn plane(shape: &Mesh, i: u8, form: Form) -> (V3, f32) {
    let (axis, depth) = match (form, i) {
        (_, 0) => (-Y, if form == Form::Point { 0.28 } else { 0.09 }),
        (Form::Hammer, 1) => (Y, 0.16),
        (_, 1) => (Y, 0.10),
        (Form::Axe, 2 | 3) => (X - Y * 0.19, 0.11),
        (Form::Hammer, 2 | 3) => (X, 0.08),
        (Form::Knife, 2) => (X + Y * 0.31, 0.21),
        (Form::Knife, 3) => (X, 0.05),
        (Form::Point, 2 | 3) => (X + Y * 0.49, 0.28),
        (_, 2 | 3) => (X + Y * 0.34, 0.22),
        (Form::Hammer, _) => (Z, 0.065),
        (Form::Knife, _) => (Z + X * 0.5, 0.29),
        (Form::Point, _) => (Z + Y * 0.33, 0.30),
        _ => (Z + Y * 0.31, 0.22),
    };
    let mut normal = unit(axis);
    if i == 3 {
        normal.x *= -1.;
    }
    if i == 5 {
        normal.z *= -1.;
    }
    let mut lo = f32::INFINITY;
    let mut hi = f32::NEG_INFINITY;
    for v in &shape.v {
        let d = dot(v.pos(), normal);
        lo = min(lo, d);
        hi = max(hi, d);
    }
    let mut offset = blend(hi, lo, depth);
    if form == Form::Axe && i >= 4 {
        // Run both bevels to the poll's opposite end. Sight the second
        // bevel from the lip left by the first, leaving a 1.4 mm bit.
        let bounds = shaping::bounds(shape);
        let lip = if i == 4 {
            bounds.mid().z + 0.0007
        } else {
            shape.v.iter().filter(|v| v.y > bounds.hi.y - 0.00001).map(|v| v.z).fold(bounds.lo.z, f32::max) - 0.0014
        };
        offset = clamp(dot(v3(0., bounds.hi.y, lip), normal), blend(hi, lo, 0.44), blend(hi, lo, 0.06));
    }
    (normal, offset)
}

/// Draw hot iron out to the proportions of a head, then hammer in the faces
/// that a knapper would strike off. Every gram stays in the workpiece.
fn forge(a: &ArtifactRef, form: Form) -> Option<ArtifactRef> {
    if a.ancestors.len() >= 256 {
        return None;
    }
    let mut out = (**a).clone();
    let volume = shaping::volume_estimate(&a.shape);
    if a.passes == 0 {
        // Width and thickness of the drawn bar over its length.
        let (w, t) = match form {
            Form::Axe => (0.62, 0.24),
            Form::Hammer => (0.55, 0.5),
            Form::Pick => (0.24, 0.17),
            Form::Knife => (0.24, 0.07),
            _ => (0.5, 0.14),
        };
        let shape = std::mem::take(&mut out.shape);
        shaping::rigid(&mut out.shape, &shape, &shaping::lengthwise(&shape));
        let mid = shaping::bounds(&out.shape).mid();
        let size = shaping::bounds(&out.shape).size();
        let length = (size.x * size.y * size.z / (w * t)).cbrt();
        let scale = v3(w * length / size.x, length / size.y, t * length / size.z);
        for v in &mut out.shape.v {
            v.set_pos((v.pos() - mid) * scale);
        }
    }
    let (normal, offset) = plane(&out.shape, a.passes, form);
    let split = shaping::cleave(&out.shape, normal, offset, None);
    if !split.ok() {
        return None;
    }
    out.shape = split.left;
    let mid = shaping::bounds(&out.shape).mid();
    let scale = ((volume / shaping::volume_estimate(&out.shape)) as f32).cbrt();
    if !scale.is_finite() || scale <= 0. {
        return None;
    }
    for v in &mut out.shape.v {
        v.set_pos((v.pos() - mid) * scale);
    }
    for t in out.shape.v.chunks_exact_mut(3) {
        let n = cross(t[1].pos() - t[0].pos(), t[2].pos() - t[0].pos());
        if length_squared(n) > 1.0e-21 {
            let normal = Vertex::encode(unit(n));
            t.iter_mut().for_each(|v| v.normal = normal);
        }
    }
    let size = shaping::bounds(&out.shape).size();
    (out.length, out.diameter) = (size.y, max(size.x, size.z));
    out.ancestors.push(a.id);
    out.id = specimen_id(a.id, 0xf100 + form as u32);
    // The metal has flowed. Old cracks are welded and old wear is gone.
    out.cell_seed = cells::seed(a);
    out.mineral_state = None;
    out.fracture = Default::default();
    out.wear = 0.;
    out.form = form;
    out.passes = (a.passes + 1) % PASSES;
    Some(Arc::new(out))
}

/// The worked piece and the flake struck from it. Iron leaves no flake.
fn cut(a: &ArtifactRef, form: Form) -> Option<(ArtifactRef, Option<ArtifactRef>)> {
    if !fits(a, form) {
        return None;
    }
    if iron(a) {
        return Some((forge(a, form)?, None));
    }
    let i = a.passes;
    let (normal, offset) = plane(&a.shape, i, form);
    let split = shaping::cleave(&a.shape, normal, offset, None);
    let [mut kept, flake]: [_; 2] = work::divide(a, split).try_into().ok()?;
    let next = Arc::make_mut(&mut kept);
    // Each template yields a distinct preview, including in the inspection cache.
    if i == 0 {
        next.id = specimen_id(next.id, form as u32);
    }
    next.form = form;
    next.passes = (i + 1) % PASSES;
    Some((kept, Some(flake)))
}

pub fn preview(a: &ArtifactRef, form: Form) -> Option<ArtifactRef> {
    let mut stone = a.clone();
    for _ in a.passes..PASSES {
        stone = cut(&stone, form)?.0;
    }
    Some(stone)
}

#[derive(Default)]
pub struct Carving {
    pub stone: u64,
    pub hammer: u64,
    pub form: Form,
    pub elapsed: f32,
    pub passes: u8,
}

impl Carving {
    pub fn active(&self) -> bool {
        self.stone != 0
    }
    pub fn progress(&self) -> f32 {
        (self.passes as f32 + saturate((self.elapsed - SIT) / BEAT)) / PASSES as f32
    }
    pub fn start(w: &mut World, stone: u64, hammer: u64, form: Form) -> bool {
        let inv = &w.survival.inv;
        let (Some(a), Some(b)) = (inv.find_id(stone), inv.find_id(hammer)) else { return false };
        if stone == hammer || b.item != Item::Stone || b.grams < 8 || b.matter.temperature > 60. {
            w.actions.flash("Pick a heavier, cool striking stone");
            return false;
        }
        if iron(&a) && a.matter.temperature < FORGE {
            w.actions.flash("Heat the iron in a bloomery until it glows");
            return false;
        }
        if iron(&a) && (b.matter.slag != 0 || b.matter.carbon != 0) {
            w.actions.flash("Use a stone or iron face to hammer iron");
            return false;
        }
        if iron(&a) && b.grams < 150 {
            w.actions.flash("Bring a hammer stone of at least 150 g");
            return false;
        }
        if preview(&a, form).is_none() {
            w.actions.flash(if iron(&a) { "That shape needs more iron" } else { "That shape won’t fit this stone" });
            return false;
        }
        if inv.hauled().is_some() {
            w.actions.flash("Release the wood first");
            return false;
        }
        if !Actions::equip(w, Item::Count) {
            return false;
        }
        w.body.inspect = false;
        w.carving = Self { stone, hammer, form, elapsed: 0., passes: a.passes };
        true
    }
    pub fn stop(w: &mut World) {
        if w.carving.active() {
            w.actions.flash("Paused   ·   Pair the stones to continue");
        }
        w.carving = Self::default();
    }
    pub fn advance(w: &mut World, eye: Eye, dt: f32) {
        if !w.carving.active() || dt <= 0. {
            return;
        }
        if w.body.active && (w.body.physics.falling || w.body.handless()) {
            return Self::stop(w);
        }
        w.carving.elapsed += dt;
        if w.carving.passes == PASSES {
            if w.carving.elapsed >= SIT + 1.32 {
                w.carving = Self::default();
            }
            return;
        }
        if w.carving.elapsed < SIT + BEAT {
            return;
        }
        let c = &w.carving;
        let inv = &mut w.survival.inv;
        let (Some(a), Some(hammer)) = (inv.find_id(c.stone), inv.find_id(c.hammer)) else { return Self::stop(w) };
        if iron(&a) && a.matter.temperature < FORGE {
            Self::stop(w);
            return w.actions.flash("The iron has cooled   ·   Reheat it to continue");
        }
        let Some((mut kept, flake)) = cut(&a, c.form) else { return Self::stop(w) };
        let mut worn = (*hammer).clone();
        if iron(&a) {
            // The cold stone below and the one that strikes both draw heat.
            let patch = PI as f64 * (0.13 * hammer.diameter as f64).powi(2);
            crate::heat::hammered(Arc::make_mut(&mut kept), &mut worn, patch, false);
        }
        let before = inv.clone();
        if inv.take_id(a.id).is_none() || !inv.put(kept.clone()) {
            *inv = before;
            return Self::stop(w);
        }
        if iron(&a) {
            worn.wear = min(PI, worn.wear + 0.006);
            inv.update_tool(&hammer, &Arc::new(worn));
        }
        let view = c.view(eye);
        if let Some(flake) = flake {
            let left = view.p + view.forward() * 0.49 - view.right() * 0.055 - view.top() * 0.065;
            let pose = shaping::along_ref(left, view.top(), view.right());
            let offset = flake.cell_origin - a.cell_origin;
            let release = shaping::Frame { origin: pose.point(offset), ..pose };
            let launch = pose.direction(unit(offset)) * 0.52 + view.forward() * 0.25;
            w.housing.toss(flake, release, launch, view.right() * 4., Mesh::default());
        }
        w.actions.sound(Cue::Stone);
        w.carving.elapsed -= BEAT;
        w.carving.passes = kept.passes;
        w.carving.stone = kept.id;
        if kept.passes == 0 {
            w.carving.passes = PASSES;
            w.actions.flash(format!("{} ready   ·   Drag onto wood and add cord", specimen_name(&kept)));
        }
    }
    pub fn view(&self, mut e: Eye) -> Eye {
        if self.active() {
            let t = if self.passes == PASSES { 1. - smooth(SIT + 0.60, SIT + 1.32, self.elapsed) } else { smooth(0., SIT, self.elapsed) };
            e.p.y -= 0.69 * t;
            e.pitch = blend(e.pitch, -0.75, t);
        }
        e
    }
    pub fn hands(&self, inv: &Inventory, e: Eye) -> Option<(V3, V3)> {
        let (a, b) = (inv.find_id(self.stone)?, inv.find_id(self.hammer)?);
        if self.passes == PASSES {
            let t = smooth(SIT, SIT + 0.54, self.elapsed);
            return Some((
                e.p + e.forward() * 0.45 - e.top() * (0.065 * (1. - t)),
                e.p + e.forward() * 0.32 + e.right() * 0.33 - e.top() * 0.27,
            ));
        }
        let t = saturate((self.elapsed - SIT) / BEAT);
        let lift = smooth(0., 0.68, t) * (1. - smooth(0.68, 1., t));
        let left = e.p + e.forward() * 0.49 - e.right() * 0.055 - e.top() * (0.065 + 0.035 * lift);
        let right = left + e.top() * (0.5 * (a.length + b.length) + lift * 0.18) + e.right() * (0.012 + lift * 0.16);
        Some((left, right))
    }
    pub fn draw(&self, mesh: &mut Mesh, inv: &Inventory, e: Eye) -> [Option<crate::skin::Hold>; 2] {
        let Some((left, right)) = self.hands(inv, e) else { return [None; 2] };
        [(left, self.stone), (right, self.hammer)].map(|(p, id)| {
            let tip = if id == self.stone && self.passes == PASSES { unit(e.top() + e.right() * 0.53) } else { e.top() };
            let pose = shaping::along_ref(p, tip, e.right());
            shaping::rigid(mesh, &inv.find_id(id).unwrap().shape, &pose);
            let along = if id == self.stone { tip } else { -tip };
            Some(gear::hold(e, p - along * 0.033, tip, id == self.stone))
        })
    }
}
