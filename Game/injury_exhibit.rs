//! Wounds from close by. Two arrows from a real bow hit someone in the thigh,
//! as in the practice with the living body. The first opens the skin of
//! the outer side and flies on. The second stops at the bone, and the view then opens
//! the thigh along its track.
use crate::error::{fail, Res};
use crate::impact_study::watching;
use crate::practice::practice_target;
use crate::shaping::shaping::Frame;
use crate::slicing::{Look, Plane};
use crate::world::anatomy::{L_THIGH, TARGETS};
use crate::world::*;

#[derive(Clone, Debug, Default)]
pub struct Injury { stand: Eye, elapsed: f32, shots: usize }
impl Injury {
    /// Seconds that the film shows.
    const LENGTH: f32 = 8.;
    const TICK: f32 = 1. / 120.;
    /// So far out the plane meets nothing yet, not even the hand.
    const ASIDE: f32 = 0.42;
    /// When each arrow leaves the bow, and where it goes from the middle of the
    /// bone: outwards, up and against its flight.
    const SHOTS: [(f32, V3); 2] = [(0.5, v3(0.076, 0.055, 0.)), (3.6, V3::ZERO)];
    pub fn new(w: &mut World) -> Res<Injury> {
        // They look along -X of this place, their left side to the viewer.
        let scene: Vec<(V3, V3)> = (0..6).map(|i| (v3(-0.04, 0.5 + 0.1 * i as f32, 0.12), v3(-0.5, 1., 1.4))).collect();
        let place = crate::slice_exhibit::clearing(w, 0.75, &scene, v2(-0.8, -0.5), v2(0.5, 1.4));
        let mut e = Eye { p: place.point(Y * 1.58), ..Default::default() };
        e.look_at(e.p - place.x);
        let stand = practice_target(w, e)?;
        w.body.target = TARGETS.iter().position(|t| t.label == "Left thigh").unwrap() as i32;
        Ok(Injury { stand, elapsed: 0., shots: 0 })
    }
    /// The middle of the thigh bone. X points to the outer side of the leg and
    /// Z to the front.
    fn place(w: &World) -> Frame {
        let leg = w.body.carried().frame(L_THIGH, V3::ZERO);
        Frame::new(w.body.mark(), -leg.x, leg.y, -leg.z)
    }
    /// Let the world run up to a moment of the film, and look at it.
    pub fn film(&mut self, w: &mut World, t: f32) -> Res<Eye> {
        let (view, focus, wide, depth) = Self::shot(t);
        let at = Self::place(w);
        w.look = (depth < Self::ASIDE).then(|| Look { plane: Plane::through(at.point(X * depth), at.x), at: at.origin, reach: 0.3 });
        while self.elapsed < t * Self::LENGTH {
            if let Some(&(at, aim)) = Self::SHOTS.get(self.shots) && self.elapsed >= at {
                let place = Self::place(w);
                if !Archery::incoming_at(w, place.point(aim), -place.z) { fail!("No arrow to shoot"); }
                self.shots += 1;
            }
            w.step(self.stand, Self::TICK as f64);
            self.elapsed += Self::TICK;
        }
        let at = Self::place(w);
        w.film = Some(watching(at.point(view), wide, at.point(focus)));
        Ok(self.stand)
    }
    /// Where the camera is and what it looks at, its angle of view, and how far
    /// outside the bone the thigh is opened.
    fn shot(t: f32) -> (V3, V3, f32, f32) {
        let (close, back, open) = (smooth(0.08, 0.24, t), smooth(0.36, 0.46, t), smooth(0.48, 0.80, t));
        let wound = v3(0.075, 0.052, 0.005);
        let view = blend(blend(v3(0.85, 0.30, 1.10), wound + v3(0.21, 0.075, 0.12), close), blend(v3(0.46, 0.12, 0.40), v3(0.36, 0.05, 0.11), open), back);
        let focus = blend(blend(v3(0.02, 0.06, 0.), wound, close), v3(0., 0.012, 0.028), back);
        (view, focus, blend(36., 27., close * (1. - back)), blend(Self::ASIDE, 0., open))
    }
}
