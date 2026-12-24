//! A bench of worked samples, smoke, steam and a drum cut open around a
//! flame. Everything follows from the time, so any still can be drawn alone.
pub use crate::world::*;
use crate::cloud::{self, Cloud, Form, Glow};
use crate::impact_study::watching;
use engine::frames::Frame;

/// A solid of revolution between two angles, from flat faces and arcs.
struct Lathe<'a> { m: &'a mut Mesh, f: Frame, part: u8 }
impl Lathe<'_> {
    const STEPS: i32 = 72;
    fn face(&mut self, p: [V3; 4], n: [V3; 4], color: C, look: u32) {
        let v: [Vertex; 4] = std::array::from_fn(|i| Vertex::new(self.f.point(p[i]), self.f.direction(n[i]), color, look).on_part(self.part));
        let turned = dot(cross(p[1] - p[0], p[2] - p[0]) + cross(p[2] - p[0], p[3] - p[0]), n[0] + n[2]) < 0.;
        self.m.v.extend(if turned { [v[0], v[2], v[1], v[0], v[3], v[2]] } else { [v[0], v[1], v[2], v[0], v[2], v[3]] });
    }
    /// Turn a profile of radius and height. Neighbouring sides that meet at
    /// a blunt angle are shaded as one curve.
    fn turn(&mut self, profile: &[V2], from: f32, to: f32, color: C, look: u32) {
        let side = |i: usize| { let d = profile[i + 1] - profile[i]; normalize(v2(d.y, -d.x)) };
        let sides = profile.len() - 1;
        let steps = max(1, (Self::STEPS as f32 * (to - from) / TAU).round() as i32);
        for i in 0..sides {
            let n = side(i);
            let blend = |j: usize| if dot(side(j), n) > 0.8 { normalize(side(j) + n) } else { n };
            let (low, high) = (if i > 0 { blend(i - 1) } else { n }, if i + 1 < sides { blend(i + 1) } else { n });
            for k in 0..steps {
                let at = |k: i32| radial(from + (to - from) * k as f32 / steps as f32);
                let (a, b) = (at(k), at(k + 1));
                let (p, q) = (profile[i], profile[i + 1]);
                let place = |r: V3, p: V2| r * p.x + Y * p.y;
                self.face([place(a, p), place(b, p), place(b, q), place(a, q)], [place(a, low), place(b, low), place(b, high), place(a, high)], color, look);
            }
        }
    }
    /// Part of a ring, with the faces of the cut in their own colour.
    #[allow(clippy::too_many_arguments)]
    fn ring(&mut self, r: V2, y: V2, from: f32, to: f32, outside: (C, u32), inside: (C, u32), cut: (C, u32)) {
        self.turn(&[v2(r.y, y.x), v2(r.y, y.y)], from, to, outside.0, outside.1);
        self.turn(&[v2(r.y, y.y), v2(r.x, y.y)], from, to, inside.0, inside.1);
        self.turn(&[v2(r.x, y.x), v2(r.y, y.x)], from, to, inside.0, inside.1);
        if r.x > 0. { self.turn(&[v2(r.x, y.y), v2(r.x, y.x)], from, to, inside.0, inside.1); }
        if to - from > TAU - 0.01 { return; }
        for (angle, sign) in [(from, 1.), (to, -1.)] {
            let (d, n) = (radial(angle), radial(angle - sign * FRAC_PI_2));
            self.face([d * r.x + Y * y.x, d * r.y + Y * y.x, d * r.y + Y * y.y, d * r.x + Y * y.y], [n; 4], cut.0, cut.1);
        }
    }
}
use std::f32::consts::FRAC_PI_2;

#[derive(Clone, Copy, Debug)]
pub struct GasExhibit { stage: Frame }
impl GasExhibit {
    pub fn has(shot: &str) -> bool { matches!(shot, "gas" | "gasflame" | "gasmetal" | "gassmoke" | "gassteam" | "gasnone" | "gasone" | "gasmany" | "gasinside") }
    pub fn new(w: &World) -> GasExhibit {
        // The sun comes over the shoulder, so that round things show their form.
        let sun = unit(v3(w.sun.x, 0., w.sun.z));
        let toward = unit(sun * 0.75 + cross(Y, sun) * 0.66);
        let p = v2(w.path(6.4), 6.4);
        GasExhibit { stage: Frame::new(up(p, w.floor(p)), cross(Y, toward), Y, toward) }
    }
    pub fn animate(&self, w: &mut World, shot: &str, t: f32, dt: f32) -> Eye {
        let s = self.stage;
        let eye = match shot {
            "gasflame" => watching(s.point(v3(0.1, 1.22, 1.15)), 34., s.point(v3(0.02, 1.0, 0.))),
            "gasmetal" => watching(s.point(v3(-0.1, 1.2, 1.5)), 38., s.point(v3(0., 0.87, 0.24))),
            "gassmoke" => watching(s.point(v3(-1.2, 1.5, 3.4)), 50., s.point(v3(-1.0, 1.75, 0.))),
            "gasinside" => watching(s.point(v3(-0.5, 1.7, 1.4)), 60., s.point(v3(-6., -0.4, 3.6))),
            "gassteam" => watching(s.point(v3(1.2, 1.35, 2.3)), 46., s.point(v3(1.25, 1.2, 0.))),
            _ => watching(s.point(v3(0.25, 1.62, 3.25)), 52., s.point(v3(0.06, 1.16, 0.))),
        };
        w.step(eye, dt as f64);
        match shot {
            // The same view without gas, in one large cloud and with sixty
            // small ones, to measure what the gas costs. Then from inside a
            // cloud, towards the water.
            "gasnone" => return eye,
            "gasone" | "gasinside" => {
                let mut c = Cloud::ball(s.point(if shot == "gasone" { v3(0., 1.4, 0.6) } else { v3(-1.7, 1.5, 1.7) }), 1.6);
                (c.body, c.x.w, c.y.w, c.z.w) = (cloud::STEAM * v4(1., 1., 1., 0.06), 0.7, 0.8, 1.6);
                c.drift = v4(0.3 * t, 0.2 * t, 0., 1.);
                w.clouds.push(c);
                return eye;
            }
            "gasmany" => {
                for i in 0..60 {
                    let at = v3(-1.35 + 0.3 * (i % 10) as f32, 0.45 + 0.3 * (i / 10) as f32, 0.1 * ((i * 7) % 5) as f32);
                    let mut c = Cloud::ball(s.point(at), 0.16);
                    (c.body, c.x.w, c.y.w, c.z.w) = (cloud::STEAM, 0.8, 0.85, 8.);
                    c.drift = v4(0., 0.2 * t, 0., i as f32);
                    w.clouds.push(c);
                }
                return eye;
            }
            _ => {}
        }
        self.bench(w);
        self.wheel(w, t);
        self.drum(w, t);
        self.smoke(w, t);
        self.steam(w, t);
        w.focus = Some((s.point(v3(0., 0.95, 0.1)), 1.25));
        eye
    }
    fn bench(&self, w: &mut World) {
        let s = self.stage;
        let wood = worked(0.72, 0., 0.);
        let m = &mut w.moving;
        for i in 0..4 {
            let z = -0.27 + 0.18 * i as f32;
            m.cuboid(s.point(v3(0., 0.72, z)), s.x * 1.12, s.y * 0.022, s.z * 0.087, [0x8a6a48, 0x7d5f41, 0x91704d, 0x84664a][i], wood);
        }
        for x in [-0.95, 0.95] { m.cuboid(s.point(v3(x, 0.34, 0.)), s.x * 0.05, s.y * 0.36, s.z * 0.3, 0x745739, wood); }
        let samples = [(0x8b8c90, worked(0.62, 1., 0.)), (0xcdd0d4, worked(0.2, 1., 0.)), (0xdfa662, worked(0.27, 1., 0.)),
            (0x1d5b40, worked(0.14, 0., 0.)), (0xece6da, worked(0.3, 0., 0.)), (0x4a3a36, worked(0.7, 1., 0.36))];
        // A ball on a turned foot shows curves, flats and edges at once.
        let mut profile = vec![v2(0., 0.), v2(0.062, 0.), v2(0.066, 0.004), v2(0.066, 0.022), v2(0.062, 0.026), v2(0.036, 0.026), v2(0.03, 0.034)];
        profile.extend((0..=22).map(|k| { let a = -1.06 + (FRAC_PI_2 + 1.06) * k as f32 / 22.; v2(0.066 * a.cos().max(0.), 0.092 + 0.066 * a.sin()) }));
        for (i, (color, look)) in samples.into_iter().enumerate() {
            let at = s.point(v3(-0.78 + 0.31 * i as f32, 0.742, 0.235));
            Lathe { m: &mut w.moving, f: Frame { origin: at, ..s }, part: 0 }.turn(&profile, 0., TAU, color, look);
            if look >> 24 != 0 { w.glows.push(Glow { at: at + Y * 0.092, radius: 0.066, color: v3(0.034, 0.011, 0.002), toward: V3::ZERO }); }
        }
    }
    /// A spoked wheel between the sun and the samples.
    fn wheel(&self, w: &mut World, t: f32) {
        let s = self.stage;
        let hub = s.point(v3(-0.45, 1.3, 0.02));
        let axis = unit(s.z * 0.9 + s.x * 0.44);
        let level = unit(cross(Y, axis));
        let (c, k) = ((t * TAU * 1.5).cos(), (t * TAU * 1.5).sin());
        let rise = cross(axis, level);
        let f = Frame::new(hub, level * c + rise * k, axis, cross(level * c + rise * k, axis));
        w.parts.push(f);
        let (iron, steel) = ((0x7b2a20, worked(0.24, 0., 0.)), (0xaeb2b7, worked(0.24, 1., 0.)));
        let mut l = Lathe { m: &mut w.moving, f, part: 1 };
        l.ring(v2(0.178, 0.212), v2(-0.022, 0.022), 0., TAU, steel, iron, iron);
        l.ring(v2(0., 0.032), v2(-0.032, 0.032), 0., TAU, iron, steel, iron);
        for i in 0..5 {
            let d = f.direction(radial(TAU * i as f32 / 5.));
            let first = w.moving.v.len();
            w.moving.rod(hub + d * 0.026, hub + d * 0.182, 0.0125, 0.0095, 12, iron.0, iron.1);
            for v in &mut w.moving.v[first..] { *v = v.on_part(1); }
        }
        w.moving.rod(hub - axis * 0.2, hub + axis * 0.05, 0.011, 0.011, 20, steel.0, steel.1);
        let foot = hub - axis * 0.17;
        w.moving.rod(up(foot.xz(), s.origin.y + 0.742), foot, 0.016, 0.013, 16, 0x8b8c90, worked(0.6, 1., 0.));
    }
    /// A drum with its front cut away. A spark at the top lights the mixture.
    fn drum(&self, w: &mut World, t: f32) {
        let s = self.stage;
        let (r, wall, half) = (0.15, 0.014, 0.13);
        let middle = s.point(v3(0.2, 0.742 + 0.02 + half, -0.1));
        let f = Frame { origin: middle, ..s };
        let mut l = Lathe { m: &mut w.moving, f, part: 0 };
        // Angles run from the right through the camera, so this is the far half.
        let (from, to) = (PI, TAU);
        let (coat, bare, cut) = ((0x2f4d63, worked(0.2, 0., 0.)), (0xb4b6b9, worked(0.42, 1., 0.)), (0xc23a26, worked(0.4, 0., 0.)));
        l.ring(v2(r, r + wall), v2(-half, half), from, to, coat, bare, cut);
        l.ring(v2(0., r + wall + 0.012), v2(-half - 0.02, -half), from, to, coat, bare, cut);
        l.ring(v2(0., r + wall + 0.012), v2(half, half + 0.02), from, to, coat, bare, cut);
        let plug = middle + Y * half;
        w.moving.rod(plug + Y * 0.02, plug + Y * 0.075, 0.012, 0.008, 18, 0xeee9de, worked(0.2, 0., 0.));
        w.moving.rod(plug + Y * 0.075, plug + Y * 0.092, 0.005, 0.005, 12, 0xc9ccd0, worked(0.25, 1., 0.));
        w.moving.rod(plug - Y * 0.012, plug, 0.003, 0.003, 8, 0xc9ccd0, worked(0.25, 1., 0.));
        let mut gas = Cloud::new(Form::Drum, middle, s.x * r, Y * half, s.z * r);
        let ball = 0.012 + 0.27 * smooth(0., 1., t);
        gas.body = cloud::MIST;
        gas.y.w = 0.75;
        gas.z.w = 26.;
        gas.drift = v4(0.02 * t, 0.16 * t, 0.05 * t, 3.);
        gas.flame = v4(plug.x, plug.y - 0.014, plug.z, ball);
        // Slightly too little air, so that some soot glows behind the front.
        gas.burnt = cloud::BURNT * 0.65 + cloud::RICH * 0.35;
        gas.front = cloud::FRONT;
        let n = s.z;
        gas.cut = v4(n.x, n.y, n.z, dot(n, middle));
        w.clouds.push(gas);
        let bright = min(1., sq(ball / 0.12));
        w.glows.push(Glow { at: plug - Y * min(0.55 * ball, half), radius: max(0.02, 0.5 * ball), color: v3(0.010, 0.014, 0.030) * bright, toward: V3::ZERO });
    }
    fn smoke(&self, w: &mut World, t: f32) {
        let s = self.stage;
        let mouth = s.point(v3(-1.45, 1.05, -0.25));
        let foot = up(mouth.xz(), w.floor(mouth.xz()));
        let iron = worked(0.62, 1., 0.);
        w.moving.rod(foot, mouth, 0.055, 0.05, 32, 0x8b8c90, iron);
        w.moving.rod(mouth - Y * 0.03, mouth, 0.062, 0.062, 32, 0x97989c, iron);
        w.moving.rod(mouth, mouth + Y * 0.0005, 0.045, 0.045, 32, 0x0c0b0b, worked(0.95, 0., 0.));
        let wind = s.x * 0.33 - s.z * 0.1;
        let time = 9. * t;
        let rate = 9.;
        let first = (time * rate).floor();
        for i in 0..42 {
            let born = first - i as f32;
            let age = time - born / rate;
            let mut r = RNG::new((born as i32 + 4096) as u32);
            let aside = v3(r.range(-1., 1.), r.range(-0.5, 0.5), r.range(-1., 1.)) * (0.055 * age);
            let gone = Y * (0.62 * age.powf(0.82)) + wind * (age * age / (age + 0.9)) + aside;
            let size = 0.052 + 0.115 * age.powf(0.8);
            let mut c = Cloud::ball(mouth + gone + Y * 0.02, size * r.range(0.9, 1.15));
            let mut body = cloud::SMOKE;
            // The same soot in a growing ball.
            body.w *= (0.11 / size).powf(1.5) * 1.9 * smooth(4.7, 2.4, age);
            c.body = body;
            (c.x.w, c.y.w, c.z.w) = (0.8, 0.85, 1.1 / size);
            let rolled = gone * 0.3;
            c.drift = v4(rolled.x, rolled.y, rolled.z, 0.37 * (born + 4096.));
            w.clouds.push(c);
        }
    }
    fn steam(&self, w: &mut World, t: f32) {
        let s = self.stage;
        let mouth = s.point(v3(1.02, 1.02, -0.12));
        let axis = unit(s.x * 0.95 + Y * 0.34 + s.z * 0.12);
        let bronze = worked(0.25, 1., 0.);
        w.moving.rod(s.point(v3(1.0, 0.742, -0.12)), s.point(v3(1.0, 1.0, -0.12)), 0.02, 0.02, 24, 0xd69a58, bronze);
        w.moving.rod(s.point(v3(1.0, 1.0, -0.12)) - axis * 0.03, mouth + axis * 0.05, 0.024, 0.014, 24, 0xdfa662, bronze);
        let time = 3. * t;
        let rate = 56.;
        let first = (time * rate).floor();
        for i in 0..58 {
            let born = first - i as f32;
            let age = time - born / rate;
            let mut r = RNG::new((born as i32 + 9000) as u32);
            // A jet slows as it takes up the air around it.
            let run = 1.35 * (1. - (-age * 2.6).exp());
            let size = 0.02 + 0.17 * run + 0.05 * age;
            let aside = v3(r.range(-1., 1.), r.range(-1., 1.), r.range(-1., 1.)) * (0.045 * run);
            let gone = axis * run + Y * (0.22 * age * age) + aside;
            // As long as the gap to the next puff, so that the jet is whole.
            let long = max(size, 2.2 * 1.35 * 2.6 * (-age * 2.6).exp() / rate);
            let mut c = Cloud::new(Form::Ball, mouth + axis * 0.05 + gone, axis * long, cross(s.z, axis) * size, cross(axis, cross(s.z, axis)) * size);
            let mut body = cloud::STEAM;
            body.w *= (0.07 / size).powf(1.3) * smooth(1.05, 0.4, age);
            c.body = body;
            (c.x.w, c.y.w, c.z.w) = (0.85, 0.9, 1.2 / size);
            let rolled = gone * 0.3;
            c.drift = v4(rolled.x, rolled.y, rolled.z, 0.29 * (born + 9000.));
            w.clouds.push(c);
        }
    }
}
