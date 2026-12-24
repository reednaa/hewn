//! A film of an engine at work. It moves only what a film crew and an operator
//! would: the camera, the pace of the picture, the slice, and the levers. The
//! motion of every part comes out of the simulation.
use crate::error::Res;
use crate::gas;
use crate::impact_study::watching;
use crate::machines::{Machines, dressed_stone};
use crate::motor::Ledger;
use crate::slicing::Look;
use crate::world::World;
use engine::frames::Frame;
use engine::math::*;

/// Seconds of film.
pub const LENGTH: f64 = 45.;
/// Where the pace changes: when, for how long, and how much slower it is after.
const PACES: [(f64, f64, f64); 3] = [(7.3, 1.2, 0.1), (19.6, 0.8, 0.02), (26.4, 1.2, 1.)];

/// Numbers change ten times a second. Every moment of a frame shows the same.
fn beat(film: f64) -> i64 { (film * 10. - 1e-6).ceil() as i64 }

/// What the film writes over the picture.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Caption {
    /// Opacity of the strokes, which one it is and how far through.
    pub strokes: f32, pub stroke: usize, pub through: f32,
    /// How many times slower than life. One says nothing.
    pub slower: f32,
    /// Lines of name and value, and their opacity.
    pub lines: Vec<(String, String)>, pub panel: f32,
    /// A place in the world with a name, and its opacity.
    pub marks: Vec<(V3, String, f32)>,
}
#[derive(Clone, Copy, Debug)]
pub struct EngineExhibit {
    stage: Frame,
    /// Seconds of film and of the world.
    film: f64, pub world: f64, rolling: bool,
    /// When the operator takes the handle, so that the slowest part of the
    /// film meets a spark.
    begin: f64,
    cranked: bool, done: bool,
    first: Ledger, lifted: f64,
}

fn ease(x: f64) -> f64 { let x = x.clamp(0., 1.); x * x * x * (x * (6. * x - 15.) + 10.) }
/// Seconds of the world for a second of film.
pub fn pace(film: f64) -> f64 {
    let mut slow = 0f64;
    for (at, over, to) in PACES { slow += (to.ln() - slow) * ease((film - at) / over); }
    slow.exp()
}
/// What the levers do at a moment, from when the operator took the handle.
fn operate(m: &mut Machines, since: f64, cranked: &mut bool, done: &mut bool, rise: f64) {
    if let Some(e) = m.engine(0) {
        *cranked |= e.motor.shaft.speed > 13.;
        e.motor.levers.handle = if since > 0. && !*cranked { 95. * (since / 0.5).min(1.) } else { 0. };
    }
    if let Some(h) = m.hoist(1) {
        let up = h.winch.load.height - h.winch.load.rest;
        *done |= up >= rise;
        let on = ((since - LOADED) / 1.1).clamp(0., 1.);
        // At the top the operator lets the clutch out and the brake falls in.
        if *done { h.winch.clutch = (h.winch.clutch - 0.02).max(0.); h.winch.brake = 1.; }
        else { h.winch.clutch = on; h.winch.brake = if on > 0. { 0. } else { 1. }; }
    }
}
/// Seconds after the start at which the load comes on, and metres it goes up.
const LOADED: f64 = 5.7;
const RISE: f64 = 3.1;
/// Seconds of film at which the casing closes and the counting begins.
const CLOSED: f64 = 27.4;

impl EngineExhibit {
    pub fn has(shot: &str) -> bool { matches!(shot, "engine" | "yard") }
    pub fn new(w: &mut World) -> Res<EngineExhibit> {
        let sun = unit(v3(w.sun.x, 0., w.sun.z));
        // The open side looks towards the sun, a little to one side of it.
        let toward = unit(sun * 0.90 + cross(Y, sun) * 0.44);
        let site = v2(-1.3, 6.3);
        let mut stage = Frame::new(up(site, 0.), cross(Y, toward), Y, toward);
        let (low, high) = (v2(-1.95, -1.55), v2(2.45, 0.75));
        // Level with the highest ground under it.
        let mut top = f32::NEG_INFINITY;
        for i in 0..=12 { for j in 0..=8 { let p = stage.point(v3(blend(low.x, high.x, i as f32 / 12.), 0., blend(low.y, high.y, j as f32 / 8.))); top = max(top, w.ground(p.x, p.z)); } }
        stage.origin.y = top + 0.03;
        w.pave(&stage, low, high, (6, 4), 40);
        let stone = dressed_stone(V3::splat(0.4665), 7, 0x7e57);
        w.machines = Machines::install(w, stage, Some(stone), stage.origin.y)?;
        let size = |n: &str| w.machines.all[1].body().model.size(n).unwrap_or(0.) as f32;
        let (z, beam) = (size("drum z"), size("sheave height") + size("eye bolt seat"));
        w.gallows(&stage, v2(-1.60, 2.10), z, beam, 3);
        let mut e = EngineExhibit { stage, film: 0., world: 0., rolling: false, begin: 0.35, cranked: false, done: false, first: Ledger::default(), lifted: 0. };
        e.begin += e.rehearse(w);
        Ok(e)
    }
    /// Run the engine once without a picture and see how long to wait, so that
    /// a spark falls right after the pace has dropped to its slowest.
    fn rehearse(&self, w: &World) -> f64 {
        let step = 1. / 240.;
        let reach = |film: f64| { let n = (film / step) as usize; (0..n).map(|i| pace((i as f64 + 0.5) * step) * step).sum::<f64>() };
        let slow = reach(PACES[1].0 + PACES[1].1 + 0.25) - self.begin;
        let mut m = w.machines.clone();
        let (mut cranked, mut done, mut t) = (false, false, 0.);
        let mut last = (0, 0.);
        let mut fires = vec![];
        while t < slow + 0.1 {
            operate(&mut m, t, &mut cranked, &mut done, RISE);
            m.turn(1. / 240.);
            t += 1. / 240.;
            if let Some(e) = m.engine(0) { if e.motor.sparks > last.0 { fires.push(t - e.motor.since); } last = (e.motor.sparks, t); }
        }
        // Wait until the spark that comes last before the moment falls on it.
        fires.iter().rev().find(|&&f| f <= slow).map_or(0., |f| slow - f)
    }
    pub fn animate(&mut self, w: &mut World, shot: &str, t: f32, dt: f32) -> Res<Eye> {
        if shot == "yard" {
            let a = TAU * t + 0.3;
            let eye = watching(self.stage.point(v3(0.6 + 5.4 * a.sin(), 2.1, -0.5 + 5.4 * a.cos())), 52., self.stage.point(v3(0.6, 1.5, -0.5)));
            w.step(eye, dt as f64);
            self.world += dt as f64;
            return Ok(eye);
        }
        // A film can start anywhere. It runs up to that moment unseen.
        let to = if self.rolling { self.film } else { t as f64 * LENGTH } + dt as f64;
        let same = self.rolling && beat(self.film) == beat(to);
        self.rolling = true;
        while self.film < to - 1e-9 {
            let step = (to - self.film).min(1. / 60.);
            let passed = pace(self.film + 0.5 * step) * step;
            let eye = self.camera(self.film);
            operate(&mut w.machines, self.world - self.begin, &mut self.cranked, &mut self.done, RISE);
            w.look = self.look(self.film);
            w.step(eye, passed);
            self.film += step;
            self.world += passed;
            if self.film < CLOSED && let Some(e) = w.machines.engine(0) { self.first = e.motor.ledger; }
            if self.film < CLOSED && let Some(h) = w.machines.hoist(1) { self.lifted = h.winch.load.height - h.winch.load.rest; }
        }
        w.look = self.look(self.film);
        let (said, mut caption) = (w.caption.take(), self.caption(w));
        if same && let Some(said) = said { (caption.lines, caption.slower) = (said.lines, said.slower); }
        w.caption = Some(caption);
        Ok(self.camera(self.film))
    }
    pub fn shutter(&self, most: i32) -> i32 { ((most as f64 * pace(self.film) * 1.4).ceil() as i32).clamp(1, most) }
    /// The plane that opens the casing. It comes in from the front.
    fn look(&self, film: f64) -> Option<Look> {
        let away = 0.50f64;
        let z = if film < 8.2 { return None } else if film < 20. { away * (1. - ease((film - 8.2) / 2.6)) } else { away * ease((film - 27.2) / 2.4) };
        (z < away - 1e-6).then(|| Look::at(self.stage.point(Y * 0.7), 0.25, self.stage.z, z as f32))
    }
    /// One turn around the engine in 45 seconds, slower while it is open.
    fn camera(&self, film: f64) -> Eye {
        const KEYS: [(f64, [f64; 8]); 8] = [
            // Angle, distance, height of the eye, what it looks at, field of view.
            (0., [-84., 2.9, 1.20, 0.10, 0.62, -0.05, 42., 0.]),
            (8., [-48., 2.05, 1.02, 0.03, 0.60, 0., 38., 0.]),
            (13., [-22., 1.34, 0.86, 0.01, 0.585, 0., 38., 0.]),
            (20., [14., 0.78, 0.86, 0., 0.660, 0., 36., 0.]),
            (26.6, [47., 0.62, 0.88, -0.002, 0.672, 0., 35., 0.]),
            // Far enough out that the posts of the gallows pass quickly.
            (30.6, [80., 4.1, 1.42, 0.45, 1.05, -0.30, 46., 0.]),
            (36., [166., 4.5, 1.65, 0.60, 1.45, -0.45, 50., 0.]),
            (45., [303., 4.9, 1.50, 0.45, 1.72, -0.50, 54., 0.]),
        ];
        let i = KEYS.iter().rposition(|k| k.0 <= film).unwrap_or(0).min(KEYS.len() - 2);
        // Smooth through every key, without overshoot.
        let slope = |i: usize, c: usize| {
            if i == 0 || i == KEYS.len() - 1 { let (a, b) = if i == 0 { (0, 1) } else { (i - 1, i) }; return (KEYS[b].1[c] - KEYS[a].1[c]) / (KEYS[b].0 - KEYS[a].0); }
            let (h0, h1) = (KEYS[i].0 - KEYS[i - 1].0, KEYS[i + 1].0 - KEYS[i].0);
            let (d0, d1) = ((KEYS[i].1[c] - KEYS[i - 1].1[c]) / h0, (KEYS[i + 1].1[c] - KEYS[i].1[c]) / h1);
            if d0 * d1 <= 0. { 0. } else { 3. * (h0 + h1) / ((2. * h1 + h0) / d0 + (h1 + 2. * h0) / d1) }
        };
        let h = KEYS[i + 1].0 - KEYS[i].0;
        let u = ((film - KEYS[i].0) / h).clamp(0., 1.);
        let k: [f64; 8] = std::array::from_fn(|c| {
            let (a, b, m, n) = (KEYS[i].1[c], KEYS[i + 1].1[c], slope(i, c) * h, slope(i + 1, c) * h);
            let (u2, u3) = (u * u, u * u * u);
            (2. * u3 - 3. * u2 + 1.) * a + (u3 - 2. * u2 + u) * m + (3. * u2 - 2. * u3) * b + (u3 - u2) * n
        });
        let (s, c) = k[0].to_radians().sin_cos();
        let look = v3(k[3] as f32, k[4] as f32, k[5] as f32);
        watching(self.stage.point(look + v3((s * k[1]) as f32, (k[2] - k[4]) as f32, (c * k[1]) as f32)), k[6] as f32, self.stage.point(look))
    }
    fn caption(&self, w: &mut World) -> Caption {
        let film = self.film;
        let fade = |from: f64, to: f64| (ease((film - from) / 0.5) * (1. - ease((film - to + 0.5) / 0.5))) as f32;
        let mut c = Caption { slower: (1. / pace(film)) as f32, ..Caption::default() };
        let lift = w.machines.hoist(1).map_or((0., 0.), |h| (h.winch.load.height - h.winch.load.rest, h.cargo.as_ref().map_or(0., |c| c.object.milligrams() as f64 * 1e-6)));
        let Some(e) = w.machines.engine(0) else { return c };
        let m = &e.motor;
        c.strokes = fade(9.6, 27.2);
        c.stroke = m.stroke() as usize;
        c.through = (m.phase() / std::f64::consts::PI).fract() as f32;
        let row = |a: &str, b: String| (a.to_string(), b);
        let s = m.gas();
        if film < 27.6 {
            c.panel = fade(10.2, 27.2);
            // Right after the spark there is no flame worth the name yet.
            let burning = m.flame.lit && m.zones().burnt > 1200.;
            let kelvin = if burning { m.zones().burnt } else { s.temperature };
            c.lines = vec![row("Engine", format!("{:.0} rpm", m.rpm())), row("Pressure", format!("{:.1} bar", s.pressure / 1e5)), row(if burning { "Flame" } else { "Gas" }, format!("{:.0} °C", kelvin - 273.15))];
            if film > PACES[1].0 { c.lines.push(row("Burnt", format!("{:.0} %", 100. * gas::spent(&m.cylinder.kg).max(m.burnt()).min(1.)))); }
        } else {
            c.panel = fade(29.6, LENGTH + 1.);
            let (l, f) = (&m.ledger, &self.first);
            let height = lift.0 - self.lifted;
            c.lines = vec![row("Engine", format!("{:.0} rpm", m.rpm())), row("Fuel burnt", format!("{:.0} J", l.burned - f.burned)), row("Work done", format!("{:.0} J", l.work - f.work)),
                row(&format!("{:.0} kg raised", lift.1), format!("{:.2} m", height)), row("Height gained", format!("{:.0} J", lift.1 * 9.81 * height))];
        }
        c
    }
}
