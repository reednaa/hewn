pub use crate::forest::*;
use crate::archive::{check, fields, Archive};
use crate::error::Res;
use crate::world::World;
use shaping::Frame;

/// A whole article dislodged from the frame remains available to collect.
/// Use the debris solver for its flight and contact, then move the same
/// record to the ground inventory. A wrapped cord starts in its fitted pose.
#[derive(Clone, Default, Debug)]
pub struct HouseRelease {
    /// One body for each entry of `loose`. Its `uid` is 1 for a fitted shape.
    pub falling: WoodDebris,
    pub loose: Stock,
}
impl HouseRelease {
    fn body(a: &Artifact) -> WoodChip {
        WoodChip { origin: a.id, milligrams: a.milligrams().min(i32::MAX as i64) as i32,
            foliage: matches!(a.item, Item::Fibre | Item::Cord), mineral: a.item == Item::Stone, ..Default::default() }
    }
    /// `fitted` replaces the article's own shape unless it is empty.
    pub fn toss(&mut self, a: ArtifactRef, pose: Frame, velocity: V3, omega: V3, fitted: Mesh) {
        let uid = !fitted.v.is_empty() as u32;
        let shape = if uid != 0 { fitted } else { a.shape.clone() };
        self.falling.launch(WoodChip { shape, uid, pose, velocity, omega, ..Self::body(&a) });
        self.loose.push(a);
    }
    /// The caller has taken `self` out of the world's housing.
    pub fn advance(&mut self, w: &mut World, dt: f32) {
        if self.loose.is_empty() { return; }
        // A coil is compliant. Where its skin touches the ground it
        // dissipates rolling energy in the fibres, unlike a hard rim.
        for c in self.falling.chips.iter_mut().filter(|c| c.uid != 0 && c.foliage) {
            let f = c.pose;
            if f.origin.y > w.ground(f.origin.x, f.origin.z) + 0.91 { continue; }
            let bears = c.shape.v.iter().any(|v| { let q = f.point(v.pos()); q.y <= wood_support(w, q.x, q.z) + 0.0025 });
            if !bears { continue; }
            let damping = (-16. * max(0., dt)).exp();
            c.omega *= damping;
            c.velocity = v3(c.velocity.x * damping, c.velocity.y, c.velocity.z * damping);
        }
        self.falling.tick(w, dt);
        if self.falling.active() == self.falling.chips.len() { return; }
        let loose = &mut self.loose;
        let mut k = 0;
        self.falling.chips.retain_mut(|body| {
            if body.settled {
                let mut p = body.pose.origin;
                p.y = w.housing.floor(p.xz(), w.ground(p.x, p.z));
                let mut d = body.pose.y.xz();
                if length_squared(d) > 0.00001 { d = normalize(d); }
                let node = if w.terrain.is_some() && body.uid == 0 { w.survival.landed(p, &loose[k], &body.pose, d) }
                    else { w.survival.drop(p, loose[k].clone(), d) };
                if node >= 0 { loose.remove(k); return false; }
                body.settled = false;
            }
            k += 1;
            true
        });
        self.falling.rebuild();
    }
    pub fn archive(&mut self, ar: &mut Archive) -> Res {
        ar.stock(&mut self.loose, 8192)?;
        if ar.reading { self.falling.chips = self.loose.iter().map(|a| Self::body(a)).collect(); }
        check(self.loose.len() == self.falling.chips.len())?;
        for (item, c) in self.loose.iter().zip(&mut self.falling.chips) {
            ar.pose(&mut c.pose)?;
            fields!(ar; c.velocity, c.omega, c.age, c.uid);
            check(c.uid <= 1 && c.age >= 0. && length(c.velocity) <= 500. && length(c.omega) <= 10000.)?;
            if c.uid != 0 { ar.geometry(&mut c.shape)?; } else if ar.reading { c.shape = item.shape.clone(); }
        }
        if ar.reading { self.falling.rebuild(); }
        Ok(())
    }
}
