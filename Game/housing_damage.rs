pub use crate::forest::*;
use crate::archive::{check, fields, Archive};
use crate::error::Res;
use crate::world::World;
use shaping::Frame;

/// A loose article on its way to the ground. `fitted` if it left its place in
/// a shape of its own, like a cord that was wound round a joint. `perched`
/// counts how often it stopped on top of a log or a roof.
#[derive(Clone, Default)]
pub struct Dropped { pub body: Downwood, pub fitted: bool, pub perched: i32 }
/// A whole article dislodged from the frame remains available to collect. It
/// moves as any other rigid body, then its record goes to the ground.
#[derive(Clone, Default)]
pub struct HouseRelease {
    /// One body for each entry of `loose`.
    pub falling: Vec<Dropped>,
    pub loose: Stock,
}
impl HouseRelease {
    /// After this many slides it is let down to the ground where it is.
    const TRIES: i32 = 12;
    fn limp(a: &Artifact) -> bool { matches!(a.item, Item::Fibre | Item::Cord) }
    fn body(a: &Artifact, shape: Mesh) -> Downwood {
        let mut b = Downwood { id: a.id, grams: a.grams, shape, ..Default::default() };
        b.motion.fit_mass(&b.shape, a.milligrams() as f64 * 1.0e-6);
        b
    }
    /// `fitted` replaces the article's own shape unless it is empty.
    pub fn toss(&mut self, a: ArtifactRef, pose: Frame, velocity: V3, omega: V3, fitted: Mesh) {
        let own = fitted.v.is_empty();
        let mut body = Self::body(&a, if own { a.shape.clone() } else { fitted });
        (body.pose, body.motion.velocity, body.motion.omega) = (pose, velocity, omega);
        self.falling.push(Dropped { body, fitted: !own, perched: 0 });
        self.loose.push(a);
    }
    /// The wind on a limp thing, and the loss in its fibres where it touches the ground.
    fn slacken(w: &World, p: &mut Downwood, coil: bool, dt: f32) {
        let b = shaping::bounds(&p.shape);
        let square = b.size() * b.size();
        let inverse = V3::splat(12.) / vmax(v3(square.y + square.z, square.x + square.z, square.x + square.y), V3::splat(1.0e-9));
        let (radius, center) = (0.5 * length(b.size()), p.motion.center(&p.pose));
        let wind = plant_wind(center, w.meadow.clock, center.y - w.ground(center.x, center.z) - radius);
        let m = &mut p.motion;
        crate::wood_debris::sail(&p.shape, &p.pose, m.local_center, radius, inverse, m.mass, wind, &mut m.velocity, &mut m.omega, dt);
        if !coil || center.y > w.ground(center.x, center.z) + 0.91 { return; }
        // A coil is compliant. Where its skin touches the ground it
        // dissipates rolling energy in the fibres, unlike a hard rim.
        let bears = p.shape.v.iter().any(|v| { let q = p.pose.point(v.pos()); q.y <= wood_support(w, q.x, q.z) + 0.0025 });
        if !bears { return; }
        let damping = (-16. * dt).exp();
        m.omega *= damping;
        m.velocity = v3(m.velocity.x * damping, m.velocity.y, m.velocity.z * damping);
    }
    /// The caller has taken `self` out of the world's housing.
    pub fn advance(&mut self, w: &mut World, dt: f32) {
        if self.loose.is_empty() || !(dt > 0.) { return; }
        let loose = &mut self.loose;
        let mut k = 0;
        let mut earth = false;
        let boxes: Vec<_> = w.forest.wood.iter().map(Forest::body_bounds).collect();
        let mut woken = false;
        self.falling.retain_mut(|d| {
            let p = &mut d.body;
            let mut settled = !p.motion.fitted();
            if !settled {
                if Self::limp(&loose[k]) { Self::slacken(w, p, d.fitted, dt); }
                settled = Forest::step_among(w, p, dt, &boxes, &mut woken);
                let m = &p.motion;
                if m.house_face >= 0 { w.timber_house(&m.house_hit, m.house_face); }
                for contact in &m.strikes { w.timber_contact(&contact.hit, contact.stone); }
                if m.soil_hit.joules > 0. && press_soil(&mut w.bed, &m.soil_hit, 0., V2::ZERO) != 0 { earth = true; settled = false; }
            }
            if settled {
                let mut at = p.pose.origin;
                at.y = w.housing.floor(at.xz(), w.ground(at.x, at.z));
                // The ground can only keep what lies on it. Anything else rolls off.
                let low = |p: &Downwood| p.shape.v.iter().map(|v| p.pose.point(v.pos()).y).fold(f32::INFINITY, f32::min);
                if p.motion.fitted() && !p.motion.grounded() {
                    let gap = low(p) - at.y;
                    if gap > 0.05 && d.perched < Self::TRIES {
                        d.perched += 1;
                        p.motion.velocity = radial(TAU * (hash32(p.id as u32) >> 8) as f32 / (1 << 24) as f32) * 1.2;
                        k += 1;
                        return true;
                    }
                    // Nothing may hang where its support can be taken away.
                    if gap > 0.05 { p.pose.origin.y -= gap; }
                }
                let mut dir = p.pose.y.xz();
                if length_squared(dir) > 0.00001 { dir = normalize(dir); }
                let node = if w.terrain.is_some() && !d.fitted { w.survival.landed(at, &loose[k], &p.pose, dir) }
                    else { w.survival.drop(at, loose[k].clone(), dir) };
                if node >= 0 { loose.remove(k); return false; }
            }
            k += 1;
            true
        });
        if woken { w.forest.rebuild(false); }
        if earth { w.bed.update_meshes(); }
    }
    pub fn draw(&self, moving: &mut Mesh, look: Option<crate::slicing::Look>) {
        for (i, Dropped { body: b, .. }) in self.falling.iter().enumerate() {
            if look.is_none() { shaping::rigid(moving, &b.shape, &b.pose); }
            else { crate::opened::moving(look, moving, &b.pose, hash32(i as u32), |g| shaping::rigid(g, &b.shape, &b.pose)); }
        }
    }
    pub fn archive(&mut self, ar: &mut Archive) -> Res {
        ar.stock(&mut self.loose, 8192)?;
        if ar.reading { self.falling = self.loose.iter().map(|_| Dropped::default()).collect(); }
        check(self.loose.len() == self.falling.len())?;
        for (item, d) in self.loose.iter().zip(&mut self.falling) {
            let mut fitted = d.fitted;
            fields!(ar; fitted);
            if ar.reading || fitted {
                let mut shape = if ar.reading { item.shape.clone() } else { std::mem::take(&mut d.body.shape) };
                if fitted { ar.geometry(&mut shape)?; }
                if ar.reading { *d = Dropped { body: Self::body(item, shape), fitted, perched: 0 }; } else { d.body.shape = shape; }
            }
            fields!(ar; d.perched);
            check((0..=Self::TRIES).contains(&d.perched))?;
            ar.pose(&mut d.body.pose)?;
            let m = &mut d.body.motion;
            fields!(ar; m.velocity, m.omega, m.quiet, m.rest.center, m.rest.tip, m.rest.time);
            check(m.quiet >= 0. && (0. ..1.).contains(&m.rest.time) && length(m.velocity) <= 500. && length(m.omega) <= 10000.)?;
        }
        Ok(())
    }
}
