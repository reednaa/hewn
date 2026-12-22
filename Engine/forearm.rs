pub use crate::blood::*;
use crate::world::shaping;
use std::collections::BTreeMap;
pub struct ArmLane { pub title: &'static str, pub z: f32 }
#[derive(Clone, Copy, Debug, Default)]
pub struct ArmPassage { pub initial: f32, pub energy: f32, pub stopped: bool, pub anchor: V3 }
/// The local Y axis runs from elbow to wrist. Only sites with broken
/// bonds need records. Other sites are reconstructed in the rest frame.
#[derive(Clone, Debug)]
pub struct Forearm {
    pub lane: i32, pub active: bool, pub inspecting: bool, pub view: Eye, pub pose: shaping::Frame,
    pub cuts: BTreeMap<i32, f32>, pub fibres: BTreeMap<i32, f32>, pub lost: [f64; Forearm::COUNT],
    pub blood: f32, pub reach: f32, pub turn: f32, pub fluid: Blood,
}
impl Default for Forearm { fn default() -> Forearm { todo!() } }
impl Forearm {
    pub const AIR: usize = 0;
    pub const SKIN: usize = 1;
    pub const FAT: usize = 2;
    pub const MUSCLE: usize = 3;
    pub const FLEXOR: usize = 4;
    pub const TENDON: usize = 5;
    pub const VESSEL: usize = 6;
    pub const RADIUS: usize = 7;
    pub const ULNA: usize = 8;
    pub const NERVE: usize = 9;
    pub const COUNT: usize = 10;
    pub const COLORS: [C; Self::COUNT] = [0; Self::COUNT];
    pub const PITCH: f32 = 0.002;
    pub const LENGTH: f32 = 0.30;
    pub const WIDTH: i32 = 64;
    pub const ROWS: i32 = 150;
    pub const LANES: [ArmLane; 6] = [ArmLane { title: "Graze", z: -0.048 }, ArmLane { title: "Muscle", z: -0.034 }, ArmLane { title: "Tendon", z: -0.021 },
        ArmLane { title: "Vessel", z: -0.008 }, ArmLane { title: "Bone", z: 0.009 }, ArmLane { title: "Nerve", z: 0.031 }];
    pub const LANE_COUNT: i32 = 6;
    pub fn grid() -> &'static BloodGrid { todo!() }
    pub fn radius(y: f32) -> f32 { todo!() }
    pub fn tissue(p: V3) -> usize { todo!() }
    pub fn address(p: V3) -> i32 { todo!() }
    pub fn site(id: i32) -> V3 { todo!() }
    pub fn damage(&mut self, id: i32, t: usize, fraction: f32) { todo!() }
    pub fn limit(&self) -> f32 { todo!() }
    pub fn leak(&self) -> f32 { todo!() }
    pub fn openings(&mut self) { todo!() }
    pub fn advance(&mut self, tick: f32) { todo!() }
    pub fn condition(&self) -> &'static str { todo!() }
    pub fn position(e: Eye, nock: V3, reach: f32, turn: f32) -> shaping::Frame { todo!() }
    pub fn sweep(&mut self, from: V3, to: V3, half_edge: f32, enter: impl FnMut(f32) -> f32) -> ArmPassage { todo!() }
}
