//! Work that needs a surface, and the first surface itself.
use crate::cutting::{self, Cut, Outfit, Purpose};
use crate::field_ui::station_button;
use crate::handcraft::{handle, wood};
use crate::panel_art::*;
use crate::world::{shaping, work, workshop};
use Face::Book;
use palette::{CREAM, GOLD, MUTED, NIGHT, SLATE};
use std::sync::Arc;

pub fn station(w: &World, e: Eye) -> bool {
    let frame = &w.housing.structure;
    frame.nodes.get(frame.aim(e) as usize).is_some_and(|j| j.article().form == Form::Bench)
}
pub fn nearby(w: &World, e: Eye) -> bool {
    w.housing.structure.nodes.iter().any(|j| j.article().form == Form::Bench && distance(j.pose.origin, e.p) < 3.)
}
pub fn panel(form: Form) -> bool {
    matches!(form, Form::Board | Form::Door | Form::Wattle | Form::Thatch)
}
pub fn portable(a: &Artifact) -> bool {
    a.form == Form::Bench || panel(a.form) || wood(a)
}

pub fn axe(inv: &Inventory) -> bool {
    inv.stock().iter().any(|a| is_axe(a))
}
pub fn is_axe(a: &Artifact) -> bool {
    a.item == Item::Axe
        || (a.item == Item::Assembly
            && a.parts.len() == 3
            && a.parts[1].item == Item::Stone
            && (a.form == Form::Axe || (a.form == Form::Raw && work::measure(&a.parts[1]).sharp())))
}
type Build<T> = Result<T, &'static str>;
fn divide(a: &ArtifactRef, axis: V3, offset: f32) -> Build<[ArtifactRef; 2]> {
    work::divide(a, shaping::cleave(&a.shape, axis, offset, None)).try_into().map_err(|_| "Choose a thicker, straighter section")
}
/// Raw wood in the order in which a big job uses it.
fn timbers(inv: &Inventory, first: u64) -> Stock {
    let mut all: Stock = inv.hauled().into_iter().chain(inv.find_id(first)).chain(inv.stock().iter().cloned()).filter(|a| wood(a)).collect();
    let mut seen = vec![];
    all.retain(|a| !seen.contains(&a.id) && { seen.push(a.id); true });
    all
}
type Rest = Vec<(ArtifactRef, shaping::Frame)>;

// Trunk segments are open at the buried end and at collars. Close each
// ring on the milling copy so the first rip has a continuous cut surface.
fn close_ends(section: &mut ArtifactRef) {
    let mut caps = Vec::new();
    for limb in &section.shape.limbs {
        let centre = limb.a;
        let axis = unit(limb.b - centre);
        let start = caps.len();
        for triangle in section.shape.v[limb.first as usize..(limb.first + limb.count) as usize].chunks_exact(3) {
            let end = |i: usize| dot(triangle[i].pos() - centre, axis).abs() < 0.00001;
            if end(0) && end(1) && end(2) {
                caps.truncate(start);
                break;
            }
            for i in 0..3 {
                let j = (i + 1) % 3;
                if end(i) && end(j) {
                    caps.push((centre, triangle[j].pos(), triangle[i].pos(), -axis));
                }
            }
        }
    }
    let m = &mut Arc::make_mut(section).shape;
    for (centre, a, b, normal) in caps {
        m.tri_n(centre, a, b, 0xc49862, HANDLE, normal);
    }
}

fn bench(section: &ArtifactRef, cords: &Stock) -> Build<ArtifactRef> {
    let [slab, supports] = divide(section, Z, 0.)?;
    let [back, front] = divide(&slab, Z, 0.)?;
    let [left, right] = divide(&supports, Y, 0.)?;
    let mut out =
        workshop::join(Item::Assembly, &[back.clone(), front.clone(), left.clone(), right.clone(), cords[0].clone(), cords[1].clone()]);
    out.form = Form::Bench;
    let half = slab.length * 0.32;
    let rise = min(left.length, right.length);
    let depth = min(shaping::bounds(&back.shape).size().x, shaping::bounds(&front.shape).size().x);
    let thick = min(shaping::bounds(&back.shape).size().z, shaping::bounds(&front.shape).size().z);
    // Align the two flat cuts to the same plane. Keep the waney sides on
    // the outside and inset the ties from the end grain.
    for (plank, sign) in [(&back, -1.), (&front, 1.)] {
        let height = rise + thick * 0.85 - shaping::bounds(&plank.shape).hi.z;
        shaping::rigid(&mut out.shape, &plank.shape, &shaping::Frame::new(Y * height + Z * (sign * depth * 0.42), Z, X, Y));
        out.mounted(plank, shaping::Frame::new(Y * height + Z * (sign * depth * 0.42), Z, X, Y), false);
    }
    for (post, x, rope) in [(&left, -half, &cords[0]), (&right, half, &cords[1])] {
        let start = X * x;
        shaping::rigid(&mut out.shape, &post.shape, &shaping::along_ref(start + Y * (rise - 0.5 * post.length), Y, Z));
        out.mounted(post, shaping::along_ref(start + Y * (rise - 0.5 * post.length), Y, Z), false);
        workshop::binding(&mut out.shape, rope, &shaping::along(start + Y * (rise - 0.025), Y), section.diameter * 0.52, 0.046);
        out.mounted(rope, shaping::along(start + Y * (rise - 0.025), Y), true);
    }
    let ext = shaping::bounds(&out.shape);
    shaping::center(&mut out.shape, ext.mid());
    for m in &mut out.mounts { m.pose.origin -= ext.mid(); }
    out.diameter = section.diameter;
    out.length = ext.size().y;
    Ok(Arc::new(out))
}

/// Split with the grain, then hew the edges. Every slab and offcut keeps its
/// own surface, ancestry and mass. The player can unlash the whole course.
/// Planks run right through the log. The outer ones are narrower. `held` is
/// how much of the breadth at each plank's outer face survives the hewing.
fn rive(section: &ArtifactRef, held: f32, wide: f32, parts: &mut Vec<(ArtifactRef, f32)>, waste: &mut Stock) -> Build<()> {
    // A log that was ripped before is only as round as its thinner side.
    let round = if section.shape.limbs.is_empty() {
        let size = shaping::bounds(&section.shape).size();
        min(size.x, size.z)
    } else { section.diameter };
    let depth = round * 0.82;
    let count = clamp((depth / 0.026).round() as i32, 2, 8);
    let step = min(depth / count as f32, 0.034);
    let trim = |piece: &ArtifactRef, normal: V3, at: f32| divide(piece, normal, at - dot(piece.cell_origin - section.cell_origin, normal));
    let half = step * count as f32 * 0.5;
    let [core, outer] = trim(section, -Z, half)?;
    waste.push(outer);
    let [mut core, outer] = trim(&core, Z, half)?;
    waste.push(outer);
    let mut laid = 0.;
    for i in 1..=count {
        // Leave the rest of a thick log whole for the next job.
        if laid > 0. && wide - laid < SLAT {
            waste.push(core);
            break;
        }
        let mut board = core.clone();
        if i < count {
            let [slice, rest] = trim(&core, Z, step * i as f32 - half)?;
            (board, core) = (slice, rest);
        }
        let z = max((step * i as f32 - half).abs(), (step * (i - 1) as f32 - half).abs());
        // The last plank is hewn down to what the cords can still span.
        let width = min(2. * held * (sq(round * 0.5) - z * z).max(0.).sqrt(), wide - laid);
        laid += width;
        for normal in [X, -X] {
            let [inside, outer] = trim(&board, normal, width * 0.5)?;
            board = inside;
            waste.push(outer);
        }
        Arc::make_mut(&mut board).form = Form::Board;
        parts.push((board, width));
    }
    Ok(())
}
/// Lay the boards edge to edge and lash them into one panel.
fn course(boards: Vec<(ArtifactRef, f32)>, cords: &Stock, form: Form) -> Build<ArtifactRef> {
    let total: f32 = boards.iter().map(|b| b.1).sum();
    let count = boards.len();
    let length = boards.iter().map(|b| b.0.length).fold(0., max);
    let depth = boards.iter().map(|b| shaping::bounds(&b.0.shape).size().z).fold(0., max);
    let mut parts: Stock = boards.iter().map(|b| b.0.clone()).collect();
    parts.extend_from_slice(cords);
    let mut out = workshop::join(Item::Assembly, &parts);
    out.form = form;
    out.diameter = depth;
    out.length = length;
    let mut edge = -total * 0.5;
    for i in 0..count {
        let (board, width) = (&parts[i], boards[i].1);
        let x = edge + width * 0.5;
        edge += width;
        let tint = 0.83 + (hash32(board.seed ^ (i as u32)) % 31) as f32 * 0.01;
        let start = out.shape.v.len();
        shaping::rigid(&mut out.shape, &board.shape, &shaping::along(X * x, Y));
        for v in &mut out.shape.v[start..] {
            v.tint(shade(v.albedo, tint));
        }
        // Narrow dark arrises mark the seams without opening a gap.
        for face in [-1., 1.] {
            let edge = v3(x - width * 0.5 + 0.0015, 0., face * out.diameter * 0.5);
            let half = board.length * 0.5;
            out.shape.rod(edge - Y * half, edge + Y * half, 0.0015, 0.0015, 4, 0x705038, HANDLE);
            let mut r = RNG::new(board.seed ^ hash32(i as u32));
            for _ in 0..12 {
                let from = edge + v3(r.range(0.04, 0.92) * width, r.range(-0.96, 0.78) * half, 0.);
                let to = from + v3(r.range(-0.003, 0.003), r.range(0.08, 0.18) * half, 0.);
                out.shape.rod(from, to, 0.0008, 0., 3, 0x82502c, HANDLE);
            }
        }
        out.mounted(board, shaping::along(X * x, Y), false);
    }
    for (rope, sign) in cords.iter().zip([-1., 1.]) {
        let centre = Y * (sign * out.length * 0.37);
        workshop::flex_mesh(&mut out.shape, &rope.shape, 0.03, |p| {
            // One pass across the course, under and over the outer boards.
            let along = p.y / rope.length;
            centre + v3(along * total, p.x, (out.diameter * 0.5 + 0.006 + p.z) * if along.abs() < 0.25 { 1. } else { -1. })
        });
        out.mounted(rope, shaping::along(centre, X), true);
    }
    Ok(Arc::new(out))
}
fn weave(inv: &Inventory, form: Form) -> Build<ArtifactRef> {
    let rails: Stock = inv.stock().iter().filter(|a| handle(a) && a.length >= 0.42).take(2).cloned().collect();
    if rails.len() != 2 {
        return Err("Bring two lengths of wood for the rails");
    }
    let mut parts = rails;
    let fibres = inv.of(Item::Fibre);
    if fibres.len() < 8 {
        return Err("Gather eight flax stems");
    }
    parts.extend_from_slice(&fibres[..8]);
    let mut out = workshop::join(Item::Assembly, &parts);
    let span = parts[2..].iter().fold(0.68f32, |s, a| min(s, a.length * 0.85));
    let height = min(parts[0].length, parts[1].length);
    let roof = form == Form::Thatch;
    out.form = form;
    out.length = height;
    out.diameter = 0.048;
    for (rail, offset) in parts.iter().zip([-0.47, 0.47]) {
        shaping::rigid(&mut out.shape, &rail.shape, &shaping::along(X * (offset * span), Y));
        out.mounted(rail, shaping::along(X * (offset * span), Y), false);
    }
    // Overlapping courses with a different fold and tint for each bundle.
    for (i, fibre) in parts[2..].iter().enumerate() {
        let step = height / 8.;
        let y = (i as f32 - 3.5) * step;
        let tint = mix_color(0x86603a, if roof { 0xe2b764 } else { 0xb69360 }, (fibre.seed % 127) as f32 / 127.);
        let z = if roof { step * 0.18 } else { 0.002 };
        out.shape.cuboid(v3(0., y, 0.03), X * (0.5 * span), v3(0., 0.54 * step, z), Z * 0.006, tint, HANDLE);
        for k in 0..5 {
            let h = y + (k as f32 - 2.) * step / 5.;
            let c = v3(0., h, 0.037 + (h - y) * z / (0.54 * step));
            out.shape.rod(c - X * (span * 0.5), c + X * (span * 0.5), 0.003, 0.004, 4, shade(tint, 0.78), HANDLE);
        }
        out.mounted(fibre, shaping::along(v3(0., y, 0.03), X), true);
    }
    Ok(Arc::new(out))
}

/// Panels stop at the width of a person, or where their cords run out.
const WIDE: f32 = 0.75;
/// No plank is narrower than this.
const SLAT: f32 = 0.04;
fn reach(cords: &Stock) -> f32 {
    cords.iter().map(|c| c.length - 0.18).fold(WIDE, min).max(0.1)
}
struct Milled { out: ArtifactRef, waste: Stock, rest: Rest }
/// Rip one section of a log and join the parts. Boards go on up the log until
/// the panel is as wide as a person.
fn mill(a: &ArtifactRef, cut: Cut, cords: &Stock, form: Form, held: f32) -> Build<Milled> {
    let Cut { mut piece, offcuts: mut rest } = cut;
    close_ends(&mut piece);
    let mut waste = Stock::new();
    let out = if form == Form::Bench { bench(&piece, cords)? } else {
        let (mut boards, wide) = (Vec::new(), reach(cords));
        rive(&piece, held, wide, &mut boards, &mut waste)?;
        loop {
            let left = wide - boards.iter().map(|b| b.1).sum::<f32>();
            if left < SLAT { break; }
            let Some((k, cut)) = rest.iter().enumerate().find_map(|(k, r)| Some((k, cutting::first(&r.0, &Purpose::Board)?))) else { break };
            let (mut piece, mut more, mut chips) = (cut.piece, Vec::new(), Stock::new());
            close_ends(&mut piece);
            if rive(&piece, held, left, &mut more, &mut chips).is_err()
                || stock_milligrams(&chips) + more.iter().map(|b| b.0.milligrams()).sum::<i64>() != piece.milligrams() { break; }
            let place = rest.remove(k).1;
            rest.extend(cut.offcuts.into_iter().map(|(a, p)| (a, shaping::combined(&place, &p))));
            boards.extend(more);
            waste.extend(chips);
        }
        course(boards, cords, form)?
    };
    let left: i64 = rest.iter().map(|r| r.0.milligrams()).sum();
    if stock_milligrams(&waste) + out.milligrams() + left != a.milligrams() + stock_milligrams(cords) { return Err("Choose a thicker, straighter section"); }
    Ok(Milled { out, waste, rest })
}

fn fabricate(w: &mut World, e: Eye, first: u64, form: Form) -> Build<ArtifactRef> {
    let inv = &w.survival.inv;
    let purpose = if form == Form::Bench { Purpose::Bench } else { Purpose::Board };
    let logs = timbers(inv, first);
    // Split wood makes the sturdier door. Without an axe or a log, weave one.
    let woven = form == Form::Door && (!axe(inv) || !logs.iter().any(|a| cutting::first(a, &purpose).is_some()));
    let mut waste = Stock::new();
    let (mut next, out, mut rest);
    if woven || matches!(form, Form::Wattle | Form::Thatch) {
        rest = cutting::missing(inv, &[], &[(Purpose::Rail, 2)]).map_err(|why| if why.is_empty() { "Bring two lengths of wood for the rails" } else { why })?;
        next = std::mem::take(&mut rest.inv);
        out = weave(&next, form)?;
        for a in &out.parts { next.take_id(a.id).ok_or("Missing a component")?; }
    } else {
        if !axe(inv) { return Err("Carve and bind an axe first"); }
        if !logs.iter().any(|a| cutting::first(a, &purpose).is_some()) {
            return Err("Haul wood with E   ·   1.7 m long and 6 cm thick for boards, 1.1 m and 8 cm for a bench");
        }
        let count = if form == Form::Board { 1 } else { 2 };
        let mut cords = inv.of(Item::Cord);
        if cords.len() < count {
            return Err("Twist two fibres per cord. Bring two cords for a bench or door, one for boards");
        }
        cords.truncate(count);
        // A bench holds the log still, so less of it is hewn away.
        let held = if nearby(w, e) { 0.94 } else { 0.8 };
        let mut why = "Choose a thicker, straighter section";
        let Some((a, milled)) = logs.iter().find_map(|a| {
            cutting::find(a, &purpose, |cut| mill(a, cut, &cords, form, held).map_err(|e| why = e).ok()).map(|m| (a, m))
        }) else { return Err(why) };
        next = inv.clone();
        next.take_id(a.id).ok_or("Bring the wood closer")?;
        for c in &cords { next.take_id(c.id).ok_or("Bring cord")?; }
        rest = Outfit::rest(inv, a, milled.rest);
        waste = milled.waste;
        out = milled.out;
    }
    if !next.haul(out.clone()) && !next.put(out.clone()) {
        return Err("Set down what you’re hauling first");
    }
    if !Actions::equip(w, Item::Count) {
        return Err("Free your hands first");
    }
    let saved = std::mem::replace(&mut w.survival.inv, next);
    let pose = if saved.hauled().is_some() { w.actions.haul.pose } else { shaping::along_ref(e.p - Y * 1.4, e.right(), Y) };
    // One heap lies for each kind of offcut.
    let mut heaps: Vec<Stock> = Vec::new();
    for piece in waste {
        match heaps.iter_mut().find(|h| h[0].item == piece.item) {
            Some(heap) => heap.push(piece),
            None => heaps.push(vec![piece]),
        }
    }
    let place = |k: usize| pose.origin - pose.x * (0.3 * k as f32);
    if (0..heaps.len()).any(|k| !w.survival.admits(place(k), &heaps[k], pose.y.xz(), &w.survival.inv)) {
        w.survival.inv = saved;
        return Err("Leave space for the offcuts");
    }
    for (k, heap) in heaps.iter().enumerate() {
        w.survival.drop_stock(place(k), heap, pose.y.xz());
    }
    let mut inv = std::mem::take(&mut w.survival.inv);
    rest.settle(&mut inv);
    w.survival.inv = inv;
    let heap = rest.locate(w);
    rest.lay(w, heap);
    Actions::follow_haul(w, e);
    w.actions.sound(Cue::Build);
    Ok(out)
}
fn backpack(w: &mut World) -> Build<()> {
    match cutting::missing(&w.survival.inv, &[], &[(Purpose::Handle, 2)]) {
        Ok(cut) if cut.cuts() => {
            let mut done = Ok(());
            cutting::work_with(w, cut, |w| {
                done = frame_pack(w);
                done.is_ok()
            });
            done
        }
        Err(why) if !why.is_empty() => Err(why),
        _ => frame_pack(w),
    }
}
fn frame_pack(w: &mut World) -> Build<()> {
    let inv = &mut w.survival.inv;
    if inv.has(Item::Pack, 1) {
        return Err("Already wearing a frame pack");
    }
    let mut parts: Stock = inv.stock().iter().filter(|a| handle(a)).take(2).cloned().collect();
    if parts.len() != 2 {
        return Err("Choose two handle-sized lengths of wood");
    }
    for (kind, n) in [(Item::Fibre, 6), (Item::Cord, 2)] {
        let mut supply = inv.of(kind);
        if supply.len() < n {
            return Err("Bring six fibres and two cords");
        }
        parts.extend(supply.drain(..n));
    }
    if !inv.exchange(&parts, &[workshop::frame_pack(&parts)]) {
        return Err("Make room for the frame pack");
    }
    w.actions.flash("Frame pack fitted");
    w.actions.sound(Cue::Twist);
    Ok(())
}

pub const BIND_BOOK: Rect = rect(852., 152., 300., 41.);
const TASKS: [(&str, &str); 8] = [
    ("Frame backpack", "2 wood, 6 fibres, 2 cords"),
    ("Split boards", "Axe, 1.7 m log, 1 cord + 1 to join"),
    ("Door", "Log + 2 cords, or 2 wood + 8 fibres"),
    ("Wattle screen", "2 wood, 8 fibres"),
    ("Thatch", "2 wood, 8 fibres"),
    ("Woven basket", "Choose the site and materials"),
    ("Designs", "Browse or sketch a recipe"),
    ("Projects", "Bloomery and cart"),
];
impl Interface {
    pub fn make_site(&mut self, w: &mut World, e: Eye, form: Form) {
        match fabricate(w, e, self.focus, form) {
            Ok(out) => {
                let wide = shaping::bounds(&out.shape).size().x;
                if form == Form::Door && wide < 0.5 && out.parts.iter().any(|a| a.form == Form::Board) {
                    w.actions.flash(format!("Door {:.0} cm wide   ·   A thicker log makes a wider one", wide * 100.));
                }
                self.place(w, Some(out));
                w.housing.fit = match form {
                    Form::Bench => Fit::Rest,
                    Form::Board | Form::Wattle if !w.housing.structure.nodes.iter().any(|n| panel(n.article().form) || wood(n.article())) => {
                        Fit::Embed
                    }
                    _ => Fit::Join,
                };
                w.housing.hinged = form == Form::Door;
                if form == Form::Thatch {
                    w.housing.tilt.x = PI * 0.35;
                }
            }
            Err(why) => w.actions.flash(why),
        }
    }
    pub fn station_action(&mut self, w: &mut World, e: Eye, i: usize) {
        if (5..7).contains(&i) && !nearby(w, e) {
            w.actions.flash("Set up a crafting bench for this   ·   N");
            return;
        }
        match i {
            0 => {
                if let Err(why) = backpack(w) {
                    w.actions.flash(why);
                }
                self.sync(w);
            }
            1 => self.make_site(w, e, Form::Board),
            2 => self.make_site(w, e, Form::Door),
            3 => self.make_site(w, e, Form::Wattle),
            4 => self.make_site(w, e, Form::Thatch),
            5 => {
                self.bench.guide(w, "basket");
                self.work_view(w);
            }
            6 => self.library(w),
            _ => {
                self.inventory(w);
                self.projects = true;
            }
        }
    }
}
impl Ink {
    pub fn station_view(&mut self, _w: &World, ui: &Interface) {
        let ground = ui.hands.ground;
        self.label_in(489., 175., if ground { "Work on the ground" } else { "Crafting bench" }, 28., CREAM, Book, 0.);
        if ground { self.label_in(489., 205., "A bench wastes less of each log and holds finer work.", 16., MUTED, Face::Body, 0.); }
        else { self.button(ui, (BIND_BOOK, "Bind logbook   /   4 fibre + 1 cord", true, false)); }
        for (i, (name, needs)) in TASKS.iter().enumerate() {
            let r = station_button(i);
            self.bevel(r, 5., if r.contains(ui.pointer) { GOLD } else { SLATE });
            self.bevel(r.inset(2.), 4., NIGHT);
            let far = ground && (5..7).contains(&i);
            self.label(r.x + 16., r.y + 36., name, 20., if far { MUTED } else { CREAM });
            self.label(r.x + 16., r.y + 64., if far { "Needs a crafting bench" } else { needs }, 15., MUTED);
        }
    }
}
