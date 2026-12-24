pub use crate::world::*;
pub mod work {
    use super::*;
    pub use crate::forging::work::*;
    
    use std::sync::Arc;
    use crate::housing_stock::with_bag;
    #[derive(Clone, Debug, Default)]
    pub struct Attempt { pub changed: bool, pub complete: bool, pub id: u64, pub message: String }
    fn fail(message: impl Into<String>) -> Attempt { Attempt { message: message.into(), ..Default::default() } }
    pub fn site_at(w: &World, eye: Eye) -> V3 {
        let p = eye.p.xz() + cross(Y, eye.right()).xz() * 1.42;
        up(p, w.ground(p.x, p.y))
    }
    /// The preview and the physical fracture start from the same guide.
    pub fn cut_offset(a: &Artifact, s: &Step, n: V3) -> f32 {
        let area = shaping::bounds(&a.shape);
        let d = dot(n, area.mid() + area.size() * s.at);
        if !matches!(s.op, Op::Scrape | Op::Grind) { return d; }
        let extreme = a.shape.v.iter().fold(f32::NEG_INFINITY, |e, v| e.max(dot(v.pos(), n)));
        d.max(extreme - min(a.diameter * 0.19, s.effort * if s.op == Op::Scrape { 0.00052 } else { 0.00007 }))
    }
    pub fn shape(a: &ArtifactRef, b: Option<&ArtifactRef>, s: &Step) -> Result {
        let fail = |why: &str| Result { why: why.into(), ..Default::default() };
        if a.matter.iron != 0 && s.op <= Op::Grind { return Forging::new(a, b.map(|b| &**b), s).strike(a, b, s); }
        if s.op == Op::Bend {
            if material(a).kind != cells::Kind::Wood || a.length <= 0.01 { return fail("Choose flexible wood"); }
            let change = (2. * s.effort / max(1., measure(a).stiffness)).sqrt();
            if change > a.length * (0.025 + 0.11 * a.flex) { return fail("Bend exceeds the elastic limit"); }
            let mut after = (**a).clone();
            // Retain a small permanent set after elastic springback.
            let set = change * 0.22 * if s.side != 0 { -1. } else { 1. };
            after.curve += set;
            let axis = rotation(s.angles, V3::ZERO).x;
            let map = |p: V3| p + axis * (set * max(0., 1. - sq(2. * p.y / a.length)));
            for v in &mut after.shape.v { v.set_pos(map(v.pos())); }
            for l in &mut after.shape.limbs { l.a = map(l.a); l.b = map(l.b); }
            return Result { pieces: vec![Arc::new(after)], spent: s.effort, ..Default::default() };
        }
        let n = rotation(s.angles, V3::ZERO).x;
        let d = cut_offset(a, s, n);
        let shave = s.op == Op::Scrape;
        let Some(tool) = b else { return fail("Select a separate striking tool") };
        if s.op == Op::Grind && material(tool).hardness < material(a).hardness { return fail("Use a harder abrasive"); }
        let energy = min(s.effort, 75. * tool.milligrams() as f32 * 1.0e-6 + if shave { 3. } else { 0. });
        separate(Some(a), b, n, d, energy, shave)
    }
    /// Record the work and release the hand for the next step.
    fn finish(w: &mut World, step: Step, a: u64, b: u64, id: u64, following: bool, ok: bool, message: String) -> Attempt {
        let mut supplies = Vec::new();
        if matches!(step.op, Op::Bind | Op::String | Op::Weave | Op::Guide) {
            if let Some(obj) = w.survival.inv.find_id(id) {
                supplies = obj.parts.iter().map(|p| p.id).filter(|&p| p != a && p != b).collect();
            }
        }
        let cue = if step.op == Op::Strike { Cue::Stone } else { Cue::Knock };
        w.notebook.log(Record { step, a, b, out: id, supplies });
        let job = &mut w.notebook.job;
        if following && ok {
            job.done.push(id);
            job.target = 0;
            job.tool = 0;
        }
        let message = if !ok || !message.is_empty() { message }
            else if following && job.active() { "Step complete / inspect next fit".into() } else { "Work complete".into() };
        if valid_item(w.actions.held) { Actions::equip(w, Item::Count); }
        w.actions.sound(cue);
        Attempt { changed: true, complete: ok, id, message }
    }
    /// `target` and `tool` are identities, or 0 to choose automatically.
    pub fn perform(w: &mut World, eye: Eye, s: &Step, target: u64, tool: u64, following: bool, selected: &[Option<ArtifactRef>]) -> Attempt {
        let mut s = s.clone();
        let job = &w.notebook.job;
        if (following && !job.active()) || !s.valid(if following { job.done.len() as i32 } else { 0 }) { return fail("Invalid step link"); }
        if w.actions.swing > 0. || w.actions.bow.drawing || w.tool.load.volume() != 0 || w.tool.busy() { return fail("Finish the current motion first"); }
        let bag = &w.survival.inv;
        if matches!(s.op, Op::Guide | Op::Basket) {
            let mut trial = bag.clone();
            for part in selected.iter().rev() {
                let Some(part) = part.as_ref().filter(|p| bag.find_id(p.id).is_some_and(|q| Arc::ptr_eq(p, &q))) else {
                    return fail("Replace the missing material");
                };
                trial.prefer(part.id);
            }
            let mut id = 0;
            if s.op == Op::Guide {
                let manual = !selected.is_empty();
                let kind = s.target.kind;
                let why = trial.reason(kind, manual);
                if !why.is_empty() { return fail(why); }
                if manual && !trial.supplies(kind, true).iter().map(|a| trial.source(a)).eq(selected.iter().flatten().map(|a| a.id)) {
                    return fail("Check the selected materials");
                }
                let Some(rest) = trial.craft_cut(kind, manual) else { return fail("Choose stock that fits") };
                id = trial.find(kind).map_or(0, |a| a.id);
                w.survival.inv = trial;
                let heap = rest.locate(w);
                rest.lay(w, heap);
            } else {
                let old = std::mem::replace(&mut w.survival.inv, trial);
                if !Storage::create(w, eye) {
                    w.survival.inv = old;
                    return fail(w.storage.feedback.clone());
                }
            }
            return finish(w, s, 0, 0, id, following, true, String::new());
        }
        // Wood of the wrong length is cut to the length of the role first.
        let pinned = |role: &Role, id: u64| if role.from >= 0 { job.done.get(role.from as usize).copied().unwrap_or(0) } else { id };
        let first = job.choose(bag, &s.target, target, 0).map_or(0, |a| a.id);
        let taken = [first];
        for (k, role, id, needed) in [(0, &s.target, target, true), (1, &s.tool, tool, s.needs_tool())] {
            if !needed || !matches!(role.kind, Item::Stick | Item::Log) || job.choose(bag, role, id, if k == 1 { first } else { 0 }).is_some() { continue; }
            let only = Some(pinned(role, id)).filter(|&id| id != 0);
            match crate::cutting::outfit(bag, &[], &[(crate::cutting::Purpose::Role(*role), 1)], if k == 1 { &taken } else { &[] }, only) {
                Ok(cut) => {
                    let piece = cut.pieces[0].id;
                    let (mut s, mut pins) = (s.clone(), [if k == 1 { first } else { target }, tool]);
                    pins[k] = piece;
                    if k == 0 { s.target.from = -1; } else { s.tool.from = -1; }
                    let mut done = Attempt::default();
                    crate::cutting::work_with(w, cut, |w| {
                        done = perform(w, eye, &s, pins[0], pins[1], following, selected);
                        done.changed
                    });
                    return done;
                }
                Err(why) if !why.is_empty() => return fail(why),
                Err(_) => {}
            }
        }
        let Some(a) = job.choose(bag, &s.target, target, 0) else { return fail(format!("Choose a suitable {}", item_name(s.target.kind))) };
        let b = if s.needs_tool() { job.choose(bag, &s.tool, tool, a.id) } else { None };
        if s.needs_tool() && b.is_none() {
            return if s.tool.sharp { fail("Select a sharper edge") } else { fail(format!("Choose a second {}", item_name(s.tool.kind))) };
        }
        if !following {
            s.target = Role::observed(&a);
            if let Some(b) = &b {
                s.tool = Role::observed(b);
                s.tool.sharp = s.op == Op::Scrape && a.matter.iron == 0;
            }
        }
        let bid = b.as_ref().map_or(0, |b| b.id);
        if s.placed() { return place(w, eye, s, a, following); }
        let mut used = vec![a.clone()];
        used.extend(b.clone());
        // The selected pieces come first, then the nearest suitable binding.
        let others = |kind: Item| bag.of(kind).into_iter().filter(|c| c.id != a.id && c.id != bid);
        let (mut ok, mut message) = (true, String::new());
        let mut made: Stock;
        match s.op {
            Op::Bind => {
                used.extend(others(Item::Cord).take(1));
                match tied(&used, &s) { Ok(joint) => made = vec![joint], Err(why) => return fail(why.0) }
            }
            Op::Weave => {
                used.extend(others(Item::Fibre).take(s.strands as usize));
                match woven(&used, &s) { Ok(panel) => made = vec![panel], Err(why) => return fail(why.0) }
            }
            Op::Unbind => {
                if a.parts.len() < 2 || a.item == Item::Cord { return fail("Choose a reusable joint"); }
                made = a.parts.clone();
            }
            Op::String => {
                let b = b.as_ref().unwrap();
                if a.item != Item::Stick || b.item != Item::Stick || min(a.length, b.length) < 0.18 { return fail("Choose two flexible limbs"); }
                used.extend(bag.of(Item::Cord).into_iter().take(2));
                if used.len() < 4 { return fail("Need a binding and a string"); }
                let fit = workshop::profile(&used);
                if used[3].length < fit.span * 0.78 || fit.stiffness <= 0. { return fail("String too short for this span"); }
                made = vec![workshop::bow(&used)];
            }
            Op::Twist => {
                if used.iter().any(|a| a.item != Item::Fibre) { return fail("Select two fibres"); }
                made = vec![workshop::twist(&used)];
            }
            op if op <= Op::Bend => {
                let r = shape(&a, b.as_ref(), &s);
                if !r.ok() { return fail(r.why); }
                made = r.pieces;
                if made.len() > 1 && s.side != 0 { made.swap(0, 1); }
                made.extend(r.tool);
                message = r.why;
                ok = message.is_empty();
                if ok && s.goal > 0. && measure(&made[0]).tip > s.goal {
                    ok = false;
                    message = "Point still too wide / adjust and repeat".into();
                }
            }
            _ => return fail("Open the referenced plan first"),
        }
        let sibling = if s.op <= Op::Grind && made.len() > 2 { made[1].id } else { 0 };
        if !w.survival.inv.exchange(&used, &made) {
            // Keep tool and intended result. A secondary fragment can land at the
            // player's feet only if the complete transfer is possible.
            if sibling == 0 || made.len() != 3 || stock_milligrams(&made) != stock_milligrams(&used) { return fail("Make room for the result"); }
            let mut trial = w.survival.inv.clone();
            if used.iter().any(|item| !trial.take_id(item.id).is_some_and(|x| Arc::ptr_eq(&x, item))) { return fail("Selection changed"); }
            if !trial.put_stock(&[made[0].clone(), made[2].clone()]) { return fail("Make room for the result"); }
            std::mem::swap(&mut trial, &mut w.survival.inv);
            if w.survival.drop(eye.p, made[1].clone(), eye.forward().xz()) < 0 {
                w.survival.inv = trial;
                return fail("No room for offcuts");
            }
            message = "Offcut placed at your feet".into();
        }
        if sibling != 0 {
            let step = Step { side: 1 - s.side, ..s.clone() };
            w.notebook.log(Record { step, a: a.id, b: bid, out: sibling, supplies: Vec::new() });
        }
        let id = made[0].id;
        w.survival.inv.prefer(id);
        if !ok && following { w.notebook.job.target = id; }
        finish(w, s, a.id, bid, id, following, ok, message)
    }
    fn place(w: &mut World, eye: Eye, s: Step, a: ArtifactRef, following: bool) -> Attempt {
        if !w.notebook.job.anchored {
            w.notebook.job.site = site_at(w, eye);
            w.notebook.job.anchored = true;
        }
        let foot = s.op == Op::Place && s.side != 0;
        let mut j = Joint { member: Some(a.clone()), pose: rotation(s.angles, w.notebook.job.site + s.at), hinge: s.op == Op::Hinge, ..Default::default() };
        if foot {
            if !w.bed.contains(j.pose.origin.xz()) { return fail("Choose a site within the valley"); }
            j.pose.origin.y -= w.housing.structure.clearance(w, &j, None);
        }
        let previous = w.housing.fit;
        if w.housing.expanded {
            // Placed feet in a guide are explicitly embedded. Elevated
            // components still need a parent and a physical fastening.
            w.housing.fit = if foot { Fit::Embed } else { Fit::Join };
            if foot { j.pose.origin.y -= clamp(a.length * 0.08, 0.045, 0.19); }
        }
        let fitted = with_bag(w, |w, bag| Housing::install(w, eye, j, bag));
        w.housing.fit = previous;
        if !fitted {
            let why = w.housing.feedback.clone();
            if w.survival.inv.find_id(a.id).is_none() { return finish(w, s, a.id, 0, a.id, following, false, why); }
            return fail(why);
        }
        let mut haul = std::mem::take(&mut w.actions.haul);
        haul.follow(w, eye);
        w.actions.haul = haul;
        w.update_cover();
        finish(w, s, a.id, 0, a.id, following, true, String::new())
    }
}
