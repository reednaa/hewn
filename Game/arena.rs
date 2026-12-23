//! Ground for a battle. Somewhere in a generated land a stretch has been
//! levelled and cleared, and the hills around it are left as they were. The
//! soil, the grass and the weather on it are those of any valley.
use crate::error::Res;
use crate::world::*;
use crate::yard::beam;
use engine::frames::Frame;

/// What has been done to the land before anyone arrives.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Ground { #[default] Wild, Range }

/// A levelled rectangle with rounded edges, and how far the slope runs out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Levelled { pub half: V2, pub height: f32, pub fade: f32 }
impl Levelled {
    /// Metres outside the edge, below zero on the level part.
    pub fn outside(&self, p: V2) -> f32 {
        let d = v2(p.x.abs(), p.y.abs()) - self.half;
        length(v2(max(d.x, 0.), max(d.y, 0.))) + min(max(d.x, d.y), 0.)
    }
}

/// The range lies along z. People shoot from `LINE` towards smaller z.
pub const LINE: f32 = 100.;
/// Metres from the line to each row of targets.
pub const DISTANCES: [f32; 5] = [10., 25., 50., 100., 200.];
/// Middle of each lane.
pub const LANES: [f32; 5] = [-8., -4., 0., 4., 8.];
/// Where the bank of earth that stops every shot is highest.
const BANK: f32 = -112.;

impl Ground {
    pub fn levelled(self) -> Option<Levelled> {
        match self { Ground::Wild => None, Ground::Range => Some(Levelled { half: v2(16., 108.), height: 4., fade: 26. }) }
    }
    /// The height of the land at `p`, where nature left it at `h`. `fine` is
    /// its small unevenness, which no roller takes away entirely.
    pub fn shape(self, p: V2, h: f32, fine: f32) -> f32 {
        let Some(level) = self.levelled() else { return h };
        let flat = level.height + 0.22 * fine;
        let land = blend(flat, h, smooth(0., level.fade, level.outside(p)));
        // Four metres of earth, steep enough that nothing skips over it.
        land + if self == Ground::Range { 5.5 * smooth(9., 0., (p.y - BANK).abs()) * smooth(26., 17., p.x.abs()) } else { 0. }
    }
    /// Whether trees, boulders and loose things were carted away from `p`.
    pub fn cleared(self, p: V2) -> bool { self.levelled().is_some_and(|l| l.outside(p) < 3.) }
}

impl World {
    /// Generate land with a cleared stretch, and put up what belongs on it.
    pub fn prepare_ground(&mut self, seed: u64, ground: Ground) -> Res {
        self.generate_on(seed, ground);
        self.build(None)?;
        if ground == Ground::Range { self.furnish_range()?; }
        Ok(())
    }
    /// A paved line under a rail to rest on, and boards at measured distances.
    fn furnish_range(&mut self) -> Res {
        let y = self.ground(0., LINE);
        self.pave(&Frame { origin: v3(0., y + 0.03, LINE + 1.6), ..Frame::default() }, v2(-11., -1.5), v2(11., 1.7), (14, 2), 71);
        let floor = self.floor(v2(0., LINE + 1.6));
        let m = &mut self.props;
        for (i, x) in (-5..=5).map(|i| (i, i as f32 * 2.1)) {
            beam(m, v3(x, floor, LINE + 0.35), v3(x, floor + 0.98, LINE + 0.35), 0.11, 0.11, (900 + i) as u32);
        }
        beam(m, v3(-10.9, floor + 1.04, LINE + 0.35), v3(10.9, floor + 1.04, LINE + 0.35), 0.19, 0.08, 940);
        for (k, d) in DISTANCES.into_iter().enumerate() {
            for (i, x) in LANES.into_iter().enumerate() {
                // Rows stand clear of each other when seen from the line.
                let p = v2(x + (k as f32 - 2.) * 0.55, LINE - d);
                self.board(p, (k * 8 + i) as u32);
            }
        }
        self.scenery_changed();
        self.spawn = Eye::new(v3(0., self.floor(v2(0., LINE + 1.3)) + 1.58, LINE + 1.3), 0., 0.);
        self.spawn.look_at(v3(0., y + 1.3, LINE - 50.));
        Ok(())
    }
    /// A board as wide as a chest and as tall as a person, held by two posts.
    fn board(&mut self, p: V2, seed: u32) {
        let y = self.ground(p.x, p.y);
        let m = &mut self.props;
        for s in [-1., 1.] { beam(m, v3(p.x + 0.31 * s, y - 0.3, p.y - 0.05), v3(p.x + 0.31 * s, y + 1.86, p.y - 0.05), 0.055, 0.055, 1000 + 2 * seed + (s > 0.) as u32); }
        for i in 0..5 {
            let h = y + 0.62 + 0.262 * i as f32;
            beam(m, v3(p.x - 0.36, h, p.y), v3(p.x + 0.36, h, p.y), 0.022, 0.25, 2000 + 8 * seed + i);
        }
        // Red marks the middle of the chest, where a heart would be.
        m.block(v3(p.x, y + 1.30, p.y + 0.0135), v3(0.055, 0.055, 0.002), 0xb23a2a, HANDLE);
        self.solid(p, 0.34, 0.06);
    }
}
