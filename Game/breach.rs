//! A person behind a thin hull, and something explosive outside. The menu, a
//! still from the command line and the tests all stage it here.
use crate::error::Res;
use crate::ordnance::*;
use crate::world::*;
use engine::ballistics::Origin;
use engine::shell::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drill {
    /// Hull thickness and distance of the burst, in metres. Charge in kilograms.
    pub thickness: f32, pub charge: f32, pub distance: f32,
    pub grenade: bool, pub balls: bool,
    pub fired: bool,
    pub seed: u32,
}
impl Default for Drill { fn default() -> Drill { Drill { thickness: 0.006, charge: 0.5, distance: 0.05, grenade: false, balls: false, fired: false, seed: 5 } } }
const THICK: [f32; 6] = [0.003, 0.006, 0.009, 0.012, 0.018, 0.025];
const CHARGE: [f32; 6] = [0.05, 0.1, 0.2, 0.5, 0.8, 1.2];
const REACH: [f32; 6] = [0.035, 0.05, 0.07, 0.15, 0.3, 0.6];
fn turn(value: &mut f32, list: &[f32], step: i32) {
    let i = list.iter().enumerate().min_by(|a, b| (a.1 - *value).abs().total_cmp(&(b.1 - *value).abs())).unwrap().0 as i32;
    *value = list[clamp(i + step, 0, list.len() as i32 - 1) as usize];
}
/// The hull is the wall in front, at the smallest z.
pub const DECK: V3 = v3(0., 60., 12.2);
const HALF: V3 = v3(1.5, 3., 2.2);
pub const HULL: f32 = DECK.z - HALF.z;
impl Drill {
    pub fn stage(self, w: &mut World) -> Eye {
        let drill = Drill { fired: false, ..self };
        let pace = w.ordnance.pace;
        w.ordnance = Ordnance::default();
        w.ordnance.pace = pace;
        w.room = Some(Room { deck: DECK, size: HALF, air: 1. });
        let (hx, hy, hz) = (HALF.x, HALF.y, HALF.z);
        let wall = |origin: V3, u: V3, v: V3, size: V2, thickness: f32, pitch: f32, color: C| {
            Plate::new(Shell::new(ShellMaterial::STEEL, Chart::Plane { origin: DECK + origin, u, v }, size, thickness, pitch, drill.seed, false, true), color)
        };
        w.ordnance.plates = vec![
            wall(v3(-hx, 0., -hz), X, Y, v2(2. * hx, hy), drill.thickness, 0.08, 0x9aa6ad),
            wall(v3(hx, 0., hz), -X, Y, v2(2. * hx, hy), 0.025, 0.3, 0x7d8790),
            wall(v3(-hx, 0., hz), -Z, Y, v2(2. * hz, hy), 0.025, 0.3, 0x87919a),
            wall(v3(hx, 0., -hz), Z, Y, v2(2. * hz, hy), 0.025, 0.3, 0x87919a),
            wall(v3(-hx, 0., hz), X, -Z, v2(2. * hx, 2. * hz), 0.025, 0.3, 0x5b646c),
            wall(v3(-hx, hy, -hz), X, Z, v2(2. * hx, 2. * hz), 0.025, 0.3, 0x9aa3aa),
        ];
        let (inspect, inside, orbit, zoom) = (w.body.inspect, w.body.inside, w.body.orbit, w.body.zoom);
        let eye = Eye::new(v3(0., DECK.y + 1.58, HULL + 1.5), 0., 0.);
        w.body = Default::default();
        w.body.start(eye, true);
        // Over the shoulder, with the hull in view.
        w.body.orbit = 2.62;
        w.body.zoom = 0.8;
        if w.drill.is_some() { (w.body.inspect, w.body.inside, w.body.orbit, w.body.zoom) = (inspect, inside, orbit, zoom); }
        w.drill = Some(drill);
        eye
    }
    /// Launch from outside. The munition bursts at `distance` from the plate,
    /// level with the chest.
    pub fn fire(&mut self, w: &mut World) {
        self.fired = true;
        let middle = v3(0.08, DECK.y + 1.25, HULL);
        let m = if self.grenade {
            // It drifts for a second and a half before the fuse runs out.
            let fuse = 1.5;
            let v = v3(0.4, 0.1, 6.);
            let mut m = Munition::grenade(self.charge, V3::ZERO, v, fuse, if self.balls { 600 } else { 0 }, self.seed);
            // Clear of the hull whichever way it has turned.
            m.pose.origin = middle - Z * (self.distance + v2(m.radius, 0.5 * m.length).len()) - v * fuse;
            m
        } else {
            let v = v3(0., 0., 70.);
            Munition::rocket(self.charge, middle - v * 1.6, v, self.distance, self.seed)
        };
        Ordnance::launch(w, m);
        w.drill = Some(*self);
    }
}
pub fn cause(o: Origin) -> &'static str {
    match o { Origin::Blast => "Blast", Origin::Hull => "Hull", Origin::Flake => "Flakes and plugs", Origin::Casing => "Casing", Origin::Preformed => "Steel balls", Origin::Chip => "Chips" }
}
/// Virtual key codes of the controls. Returns the new view after a reset.
pub fn key(w: &mut World, code: u16) -> Option<Option<Eye>> {
    let mut d = w.drill?;
    const PACES: [f32; 4] = [1., 0.1, 0.01, 0.002];
    let old = d;
    match code {
        38 => turn(&mut d.thickness, &THICK, -1),
        40 => turn(&mut d.thickness, &THICK, 1),
        6 => turn(&mut d.charge, &CHARGE, -1),
        7 => turn(&mut d.charge, &CHARGE, 1),
        11 => turn(&mut d.distance, &REACH, -1),
        45 => turn(&mut d.distance, &REACH, 1),
        5 => (d.grenade, d.balls) = match (d.grenade, d.balls) { (false, _) => (true, false), (true, false) => (true, true), _ => (false, false) },
        3 => {
            let i = PACES.iter().position(|&p| p == w.ordnance.pace).unwrap_or(0);
            w.ordnance.pace = PACES[(i + 1) % PACES.len()];
            return Some(None);
        }
        15 => {
            if d.fired { d.seed += 1; let eye = d.stage(w); return Some(Some(eye)); }
            d.fire(w);
            return Some(None);
        }
        _ => return None,
    }
    if d != old {
        let eye = d.stage(w);
        return Some(Some(eye));
    }
    Some(None)
}
pub fn practice(w: &mut World) -> Res<Eye> {
    let eye = Drill::default().stage(w);
    w.step(eye, 0.);
    Ok(eye)
}
pub fn archive(w: &mut World, ar: &mut crate::archive::Archive) -> Res {
    use crate::archive::check;
    use crate::fields;
    let mut on = w.drill.is_some();
    fields!(ar; on);
    if !on { return Ok(()); }
    let mut d = w.drill.unwrap_or_default();
    fields!(ar; d.thickness, d.charge, d.distance, d.grenade, d.balls, d.fired, d.seed);
    check(w.room.is_some() && d.thickness > 0. && d.charge > 0. && d.distance > 0.)?;
    w.drill = Some(d);
    Ok(())
}
