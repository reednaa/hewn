pub use crate::connections::*;
pub use crate::storage::*;
use crate::actions::Actions;
use crate::world::World;
use std::ops::{Deref, DerefMut};
use std::sync::Arc;

unsafe extern "C" { fn remainderf(x: f32, y: f32) -> f32; }
/// IEEE remainder, in -y/2 to y/2.
#[inline] pub fn remainder(x: f32, y: f32) -> f32 {
    // SAFETY: a pure function of its two arguments.
    unsafe { remainderf(x, y) }
}
fn same(a: &Option<ArtifactRef>, b: &Option<ArtifactRef>) -> bool {
    match (a, b) { (Some(a), Some(b)) => Arc::ptr_eq(a, b), (None, None) => true, _ => false }
}

/// A work site owns the components installed there, including incomplete builds.
/// Its origin is fixed by the first piece. Loose cargo is separate from the frame.
#[derive(Clone, Default)]
pub struct ProjectSite { pub p: V3, pub yaw: f32, pub parts: Stock }
impl ProjectSite {
    pub fn near(&self, eye: Eye) -> bool { distance(eye.p, self.p + Y * 0.32) < 2.85 }
    pub fn distance(&self, eye: Eye) -> f32 { distance(eye.p.xz(), self.p.xz()) }
    /// Where a new frame would stand, clear of the `other` project.
    fn seat(w: &World, eye: Eye, other: &ProjectSite) -> Option<(V3, f32)> {
        let at = Storage::site(eye);
        if !w.bed.contains(at) || (!other.parts.is_empty() && distance(at, other.p.xz()) < 1.1) { return None; }
        let q = up(at, w.ground(at.x, at.y));
        if !forage::clear_sight(w, eye.p, q + Y * 0.25) || w.water_depth(at) > 0.01 || (w.floor(at) - q.y).abs() > 0.1 { return None; }
        if w.storage.baskets.iter().any(|b| distance(at, b.p.xz()) < 0.8) { return None; }
        for k in 0..8 {
            let v = at + radial(k as f32 * PI / 4.).xz() * 0.32;
            if (w.ground(v.x, v.y) - q.y).abs() > 0.14 { return None; }
        }
        Some((q, eye.yaw))
    }
    pub fn reclaim(&mut self, bag: &mut Inventory) -> bool {
        if self.parts.is_empty() || !bag.put_stock(&self.parts) { return false; }
        self.parts.clear();
        true
    }
}

/// A hot head goes on cooling after it is bound to a handle.
fn warm(a: &Artifact) -> bool { a.matter.temperature > 20. || a.parts.iter().any(|p| warm(p)) }
fn cooled(a: &ArtifactRef, degrees: f32) -> ArtifactRef {
    if !warm(a) { return a.clone(); }
    let mut cold = (**a).clone();
    cold.matter.temperature = max(20., a.matter.temperature - degrees);
    for p in &mut cold.parts { *p = cooled(p, degrees); }
    Arc::new(cold)
}

#[derive(Clone)]
pub struct Bloomery {
    pub site: ProjectSite,
    pub charge: Stock,
    pub fuel: i64, pub exhaust: i64,
    pub heat: f32, pub air: f32, pub soak: f32, pub elapsed: f32,
    pub lit: bool,
}
impl Deref for Bloomery { type Target = ProjectSite; fn deref(&self) -> &ProjectSite { &self.site } }
impl DerefMut for Bloomery { fn deref_mut(&mut self) -> &mut ProjectSite { &mut self.site } }
impl Default for Bloomery {
    fn default() -> Self {
        Bloomery { site: ProjectSite::default(), charge: Stock::new(), fuel: 0, exhaust: 0, heat: 20., air: 0., soak: 0., elapsed: 0., lit: false }
    }
}
impl Bloomery {
    pub const BILL: [Item; 5] = [Item::Stone, Item::Stone, Item::Stone, Item::Stick, Item::Cord];
    pub fn complete(&self) -> bool { self.parts.len() == Self::BILL.len() }
    pub fn accepts(i: usize, a: &Artifact) -> bool {
        i < Self::BILL.len() && a.item == Self::BILL[i] && a.milligrams() >= 1000
            && (a.item != Item::Stone || (a.grams >= 100 && a.matter.iron == 0 && a.matter.slag == 0))
    }
    pub fn reheating(&self) -> bool { self.charge.first().is_some_and(|a| a.matter.iron != 0) }
    pub fn ready(&self) -> bool {
        if self.reheating() { self.heat >= 850. } else { !self.charge.is_empty() && self.soak >= 3. }
    }
    pub fn feed(&mut self, bag: &mut Inventory, obj: Option<ArtifactRef>) -> bool {
        let hauled = same(&obj, &bag.hauled());
        let Some(obj) = obj else { return false };
        if self.charge.len() >= 128 || self.reheating() || hauled { return false; }
        if obj.matter.iron != 0 {
            if !self.charge.is_empty() { return false; }
        } else if obj.matter.ore == 0 || stock_milligrams(&self.charge) + obj.milligrams() > 8000000 { return false; }
        let Some(input) = bag.take_id(obj.id) else { return false };
        // Fresh ore has had none of the heat which the rest has taken up.
        let before = stock_milligrams(&self.charge) as f32;
        self.soak *= before / (before + input.milligrams() as f32);
        self.charge.push(input);
        true
    }
    pub fn char_wood(&mut self, bag: &mut Inventory, obj: Option<ArtifactRef>) -> bool {
        let hauled = same(&obj, &bag.hauled());
        let Some(obj) = obj else { return false };
        if !crate::handcraft::wood(&obj) || obj.grams < 4 || hauled || self.fuel > 5000000 { return false; }
        let Some(wood) = bag.take_id(obj.id) else { return false };
        let carbon = wood.milligrams() / 4;
        self.fuel += carbon;
        self.exhaust += wood.milligrams() - carbon;
        true
    }
    /// Integrate the same burn in the world and when pumping the bellows.
    pub fn advance(&mut self, dt: f32) {
        if dt <= 0. || (!self.lit && self.heat == 20.) { return; }
        self.elapsed += dt;
        while self.elapsed >= 0.05 {
            self.elapsed -= 0.05;
            let burn = if self.lit { min(self.fuel, 20 + (80. * self.air) as i64) } else { 0 };
            self.fuel -= burn;
            self.exhaust += burn;
            if self.fuel == 0 { self.lit = false; }
            let load = 1. + stock_milligrams(&self.charge) as f32 * 0.00000032;
            self.heat = clamp(self.heat + (burn as f32 * 0.094 - (self.heat - 20.) * 0.0029) / load, 20., 1310.);
            if self.heat < 20.1 { self.heat = 20.; }
            self.air = max(0., self.air - 0.007);
            if !self.charge.is_empty() && !self.reheating() && self.heat >= 1020. { self.soak = min(3., self.soak + 0.05); }
        }
    }
    pub fn pump(&mut self) -> bool {
        if self.fuel == 0 { return false; }
        self.lit = true;
        self.air = 1.;
        self.advance(1.);
        true
    }
    pub fn lump(source: u64, mg: i64, temp: f32, iron: bool) -> ArtifactRef {
        let mut a = Artifact::default();
        a.id = specimen_id(source, if iron { 0xb100 } else { 0x51a9 });
        a.seed = a.id as u32;
        a.item = Item::Stone;
        a.set_mass(mg);
        if iron { a.matter.iron = mg } else { a.matter.slag = mg }
        a.matter.temperature = temp;
        let mut rng = RNG::new(a.seed);
        a.shape.stone_as(&mut rng, V3::ZERO, v3(0.88, 1.25, 1.), if iron { 0x889099 } else { 0x413c3b }, 12, 0.06, if iron { STEEL } else { STONE });
        let density = if iron { 7850. } else { 3100. };
        let scale = ((mg as f64 * 1.0e-6 / (density * shaping::volume_estimate(&a.shape))) as f32).cbrt();
        for v in &mut a.shape.v { v.x *= scale; v.y *= scale; v.z *= scale; }
        let area = shaping::bounds(&a.shape);
        shaping::center(&mut a.shape, area.mid());
        a.length = area.size().y;
        a.diameter = max(area.size().x, area.size().z);
        Arc::new(a)
    }
    pub fn tap(&mut self, bag: &mut Inventory) -> bool {
        if !self.ready() { return false; }
        let mut result = Stock::new();
        if self.reheating() {
            let mut hot = (*self.charge[0]).clone();
            hot.matter.temperature = self.heat;
            result.push(Arc::new(hot));
        } else {
            let ore: i64 = self.charge.iter().map(|a| a.matter.ore).sum();
            let metal = ore * 63 / 100;
            if metal <= 0 { return false; }
            let id = self.charge[0].id;
            result.push(Self::lump(id, metal, self.heat, true));
            result.push(Self::lump(id, stock_milligrams(&self.charge) - metal, self.heat, false));
        }
        if !bag.put_stock(&result) { return false; }
        bag.prefer(result[0].id);
        self.charge.clear();
        self.soak = 0.;
        self.lit = false;
        self.air = 0.;
        true
    }
    pub fn draw(&self, m: &mut Mesh) {
        if self.parts.is_empty() { return; }
        let p = self.p;
        let f = crate::material_work::work::rotation(-Y * self.yaw, p);
        for (i, a) in self.parts.iter().take(3).enumerate() {
            let r = clamp(a.diameter * 0.5, 0.041, 0.10);
            shaping::rigid(m, &a.shape, &shaping::along(p + radial(TAU * i as f32 / 3.) * 0.073 + Y * r, Y));
        }
        if self.parts.len() >= 4 {
            m.rod(f.point(v3(0., 0.08, 0.044)), f.point(v3(0., 0.11, 0.34)), 0.026, 0.041, 9, 0x795036, TIMBER);
            m.rod(p + Y * 0.09, p + Y * 0.31, 0.118, 0.073, 12, 0x895438, STONE);
        }
        if self.complete() {
            for h in [0.125f32, 0.165, 0.225] {
                m.rod(p + Y * h, p + Y * (h + 0.011), 0.145 - h * 0.20, 0.144 - h * 0.20, 14, 0xcfaa7a, HANDLE);
            }
            m.rod(p + Y * 0.311, p + Y * 0.314, 0.063, 0.063, 12, mix_color(0x241c17, 0xff7331, self.heat / 1310.),
                if self.heat > 620. { LAMP } else { STONE });
            for i in 0..4 {
                let i = i as f32;
                m.rod(f.point(v3(0., 0.108 + i * 0.014, 0.345)), f.point(v3(0., 0.12 + i * 0.014, 0.345)), 0.083, 0.068, 8, 0x653921, TIMBER);
            }
        }
    }
}

/// The cart has two rails and two rotating wooden rollers. Each axle advances
/// by the distance of its own contact, with radius measured on the fitted part.
#[derive(Clone, Default)]
pub struct Cart { pub site: ProjectSite, pub cargo: Stock, pub hitched: bool, pub spin: [f32; 2] }
impl Deref for Cart { type Target = ProjectSite; fn deref(&self) -> &ProjectSite { &self.site } }
impl DerefMut for Cart { fn deref_mut(&mut self) -> &mut ProjectSite { &mut self.site } }
impl Cart {
    pub const BILL: [Item; 6] = [Item::Stick, Item::Stick, Item::Stick, Item::Stick, Item::Cord, Item::Cord];
    pub fn accepts(i: usize, a: &Artifact) -> bool {
        i < Self::BILL.len() && a.item == Self::BILL[i] && if i >= 4 { a.length >= 0.25 } else { a.length > 0.38 && a.diameter >= 0.012 }
    }
    pub fn complete(&self) -> bool { self.parts.len() == Self::BILL.len() }
    pub fn radius(&self, axle: usize) -> f32 { max(0.006, self.parts[2 + axle].diameter * 0.5) }
    pub fn width(&self) -> f32 { min(self.parts[2].length, self.parts[3].length) * 0.60 }
    pub fn span(&self) -> f32 { min(self.parts[0].length, self.parts[1].length) * 0.66 }
    pub fn limit(&self) -> i32 {
        if !self.complete() { return 0; }
        let tension = min(crate::connections::work::strength(&self.parts[4], self.radius(0)), crate::connections::work::strength(&self.parts[5], self.radius(1)));
        min(45000., 1000. * tension / 9.81) as i32
    }
    pub fn load(&mut self, bag: &mut Inventory, obj: Option<ArtifactRef>) -> bool {
        let hauled = same(&obj, &bag.hauled());
        let Some(obj) = obj else { return false };
        if hauled || stock_milligrams(&self.cargo) + obj.milligrams() > 1000 * self.limit() as i64 || self.cargo.len() >= 64 { return false; }
        let Some(removed) = bag.take_id(obj.id) else { return false };
        self.cargo.push(removed);
        true
    }
    /// Follow the player while hitched.
    pub fn shift(w: &mut World, eye: Eye, dt: f32) {
        let cart = &w.industry.cart;
        if !cart.hitched || !cart.complete() || dt <= 0. { return; }
        let p = cart.p;
        let d = eye.p.xz() - p.xz();
        let len = length(d);
        if len > 3. { w.industry.cart.hitched = false; return; }
        if len < 1.12 { return; }
        let q = p.xz() + d / len * min(len - 1.12, dt * 4.);
        let next = up(q, w.floor(q));
        if !w.bed.contains(q) || (next.y - p.y).abs() > 0.115 || distance(w.constrain(q, p.xz(), 0.), q) > 0.025 { return; }
        let angle = d.x.atan2(-d.y);
        let mut spin = cart.spin;
        for (i, spin) in spin.iter_mut().enumerate() {
            let offset = (i as f32 - 0.5) * cart.span();
            let old = crate::material_work::work::rotation(-Y * cart.yaw, p).point(Z * offset);
            let now = crate::material_work::work::rotation(-Y * angle, next).point(Z * offset);
            *spin = remainder(*spin - distance(old, now) / cart.radius(i), TAU);
        }
        let cart = &mut w.industry.cart;
        cart.spin = spin;
        cart.p = next;
        cart.yaw = angle;
    }
    pub fn draw(&self, m: &mut Mesh) {
        let parts = &self.parts;
        if parts.is_empty() { return; }
        let f = crate::material_work::work::rotation(-Y * self.yaw, self.p);
        let spacing = if parts.len() >= 4 { self.width() } else { 0.30 };
        let deck = if parts.len() >= 4 { 2. * max(self.radius(0), self.radius(1)) + 0.02 } else { 0.062 };
        for (i, part) in parts.iter().take(2).enumerate() {
            let g = shaping::along(v3((i as f32 - 0.5) * spacing, deck, 0.), Z);
            shaping::rigid(m, &part.shape, &shaping::combined(&f, &g));
        }
        for i in 0..min(2, parts.len().saturating_sub(2)) {
            // The span needs both rails, which always precede the rollers.
            let pin = v3(0., self.radius(i), (i as f32 - 0.5) * self.span());
            let g = shaping::along_ref(pin, X, self.spin[i].cos() * Y + self.spin[i].sin() * Z);
            shaping::rigid(m, &parts[i + 2].shape, &shaping::combined(&f, &g));
            if i + 4 < parts.len() {
                for s in [-1f32, 1.] {
                    let at = f.point(v3(s * spacing * 0.5, deck, pin.z));
                    m.rod(at - Y * 0.012, at + Y * 0.012, 0.033, 0.032, 7, 0xcb9562, HANDLE);
                }
            }
        }
        let mut h = deck + 0.025;
        for a in &self.cargo {
            let area = shaping::bounds(&a.shape);
            let g = shaping::along(Y * (h + area.size().z * 0.5), Z);
            shaping::rigid(m, &a.shape, &shaping::combined(&f, &g));
            h += area.size().z;
        }
    }
}

#[derive(Clone, Default)]
pub struct Industry { pub hearth: Bloomery, pub cart: Cart, pub cooling: f32 }
impl Industry {
    pub fn advance(w: &mut World, eye: Eye, dt: f32) {
        w.industry.hearth.advance(dt);
        let hitch=w.party.hitch;
        let driver=if hitch==0 {Some(eye)} else {w.party.players.iter().find(|p|p.id==hitch && p.present()).map(|p|p.eye)};
        if let Some(e)=driver {Cart::shift(w,e,dt);}
        if dt > 0. {
            w.industry.cooling += dt;
            if w.industry.cooling >= 1. {
                let seconds = w.industry.cooling as i32;
                w.industry.cooling -= seconds as f32;
                let cool = |a: &ArtifactRef| cooled(a, (seconds * 8) as f32);
                let hot: Stock = w.survival.inv.stock().iter().filter(|a| warm(a)).cloned().collect();
                for a in hot { let cold = cool(&a); w.survival.inv.update_tool(&a, &cold); }
                let stored = |stock: &mut Stock| for a in stock { if warm(a) { *a = cool(a); } };
                for p in &mut w.party.players {if p.present(){stored(&mut p.inv.carried);}}
                stored(&mut w.industry.cart.cargo);
                for basket in &mut w.storage.baskets { stored(&mut basket.contents); }
                for node in &mut w.survival.nodes { if node.dropped { stored(&mut node.objects); } }
            }
        }
        w.industry.cart.draw(&mut w.moving);
        w.industry.hearth.draw(&mut w.moving);
    }
    pub fn act(w: &mut World, eye: Eye, wagon: bool, action: i32, obj: Option<ArtifactRef>) -> String {
        let site = if wagon { &w.industry.cart.site } else { &w.industry.hearth.site };
        if !site.parts.is_empty() && !site.near(eye) { return "Move closer to the site".into(); }
        if w.actions.swing > 0. || w.tool.busy() || w.tool.load.volume() != 0 { return "Finish the current motion first".into(); }
        if obj.is_some() && same(&w.survival.inv.find(w.actions.held), &obj) { Actions::equip(w, Item::Count); }
        if action == 0 {
            let (hearth, cart) = (&w.industry.hearth, &w.industry.cart);
            let i = if wagon { cart.parts.len() } else { hearth.parts.len() };
            let suitable = |a: &ArtifactRef| if wagon { Cart::accepts(i, a) } else { Bloomery::accepts(i, a) };
            let part = match &obj {
                Some(a) if !same(&obj, &w.survival.inv.hauled()) && suitable(a) => a.id,
                _ => return "Select a suitable piece for the highlighted step".into(),
            };
            if i == 0 {
                let other = if wagon { &hearth.site } else { &cart.site };
                let Some((p, yaw)) = ProjectSite::seat(w, eye, other) else { return "Face clear, level ground within reach".into() };
                let site = if wagon { &mut w.industry.cart.site } else { &mut w.industry.hearth.site };
                site.p = p;
                site.yaw = yaw;
            }
            let Some(part) = w.survival.inv.take_id(part) else { return "Set the piece down first".into() };
            let name = specimen_name(&part);
            let site = if wagon { &mut w.industry.cart.site } else { &mut w.industry.hearth.site };
            site.parts.push(part);
            return format!("Fitted {name}");
        }
        let inv = &mut w.survival.inv;
        let (hearth, cart) = (&mut w.industry.hearth, &mut w.industry.cart);
        if action == 5 {
            if wagon && (!cart.cargo.is_empty() || cart.hitched) { return "Unload and unhitch first".into(); }
            if !wagon && (hearth.lit || !hearth.charge.is_empty()) { return "Bank the fire and empty the chamber first".into(); }
            if !(if wagon { cart.site.reclaim(inv) } else { hearth.site.reclaim(inv) }) { return "Make room for the components".into(); }
            if wagon { *cart = Cart::default(); } else {
                hearth.exhaust += hearth.fuel;
                hearth.fuel = 0;
                hearth.heat = 20.;
            }
            return "Recovered the components".into();
        }
        let either = |ok: bool, yes: &str, no: &str| if ok { yes.to_string() } else { no.to_string() };
        if wagon && cart.complete() {
            if action == 1 {
                if cart.hitched && w.party.hitch!=w.party.active {return "Already being pulled".into();}
                cart.hitched = !cart.hitched;
                w.party.hitch=if cart.hitched {w.party.active}else{0}; return either(cart.hitched, "Walk to pull the cart", "Cart parked"); }
            if action == 2 { return either(cart.load(inv, obj), "Stowed on cart", "Choose a lighter load"); }
            if action == 3 && cart.cargo.last().is_some_and(|a| inv.put(a.clone())) { cart.cargo.pop(); return "Unloaded".into(); }
            return "Check your carrying space".into();
        }
        if !wagon && hearth.complete() {
            match action {
                1 => return either(hearth.char_wood(inv, obj), "Wood charred for fuel", "Select wood to char"),
                2 => return either(hearth.feed(inv, obj), "Loaded", "Select ore or one iron piece"),
                3 => return either(if w.party.hosting && hearth.fuel>0 {hearth.air=1.;hearth.lit=true;true} else {hearth.pump()}, "Bellows pumped", "Char a stick first"),
                4 => return either(hearth.tap(inv), "Iron ready   ·   Drop a hammer stone onto it to forge a head", "Check the heat and pack space"),
                6 => {
                    hearth.lit = false;
                    hearth.air = 0.;
                    if !hearth.charge.is_empty() && inv.put_stock(&hearth.charge) { hearth.charge.clear(); hearth.soak = 0.; }
                    return either(hearth.charge.is_empty(), "Fire banked", "Make space to unload");
                }
                _ => {}
            }
        }
        "Finish fitting the frame".into()
    }
}
