pub use crate::forearm::*;
pub mod anatomy {
use super::*;
// Local +X is the player's right, +Y points up a limb, -Z is anterior.
// Each section keeps its own material coordinates as the joints move.
pub type Part = usize;
macro_rules! indices { ($($n:ident)*) => { indices!(@ 0usize; $($n)*); }; (@ $i:expr; $n:ident $($r:ident)*) => { pub const $n: usize = $i; indices!(@ $i + 1; $($r)*); }; (@ $i:expr;) => {}; }
indices!(HEAD NECK CHEST BELLY HIPS L_ARM R_ARM L_FORE R_FORE L_HAND R_HAND L_THIGH R_THIGH L_CALF R_CALF L_FOOT R_FOOT PARTS);
pub type Tissue = usize;
indices!(AIR SKIN FAT MUSCLE TENDON VESSEL BONE NERVE SPINAL BRAIN LEFT_EYE RIGHT_EYE THROAT HEART LEFT_LUNG RIGHT_LUNG LIVER STOMACH
    SPLEEN LEFT_KIDNEY RIGHT_KIDNEY BOWEL BLADDER VEIN TISSUES);
pub const NAMES: [&str; PARTS] = ["Head", "Neck", "Chest", "Abdomen", "Pelvis", "Left arm", "Right arm",
    "Left forearm", "Right forearm", "Left hand", "Right hand", "Left thigh", "Right thigh",
    "Left shin", "Right shin", "Left foot", "Right foot"];
/// Fracture work per site is a gameplay parameter, in joules.
#[derive(Clone, Copy, Debug)]
pub struct Material { pub name: &'static str, pub color: C, pub work: f32 }
pub const MATERIALS: [Material; TISSUES] = {
    const fn m(name: &'static str, color: C, work: f32) -> Material { Material { name, color, work } }
    [m("Air", 0, 0.), m("Skin", 0xd99168, 0.20), m("Fat", 0xf5c77e, 0.037), m("Muscle", 0xa94a44, 0.082),
    m("Tendon", 0x88dcbd, 0.21), m("Artery", 0xf63543, 0.046), m("Bone", 0xffedbd, 1.16), m("Nerve", 0xffc631, 0.08),
    m("Spinal cord", 0xffd354, 0.097), m("Brain", 0xe6968a, 0.058), m("Left eye", 0x71dad9, 0.032),
    m("Right eye", 0x71dad9, 0.032), m("Airway", 0x96caba, 0.089), m("Heart", 0xdf3039, 0.105),
    m("Left lung", 0xdc7777, 0.043), m("Right lung", 0xe38b80, 0.043), m("Liver", 0x8f3830, 0.075),
    m("Stomach", 0xf3ac83, 0.048), m("Spleen", 0x924561, 0.065), m("Left kidney", 0xc8434c, 0.074),
    m("Right kidney", 0xc8434c, 0.074), m("Intestine", 0xd48664, 0.053), m("Bladder", 0xdbac68, 0.052), m("Vein", 0x684bc9, 0.041)]
};
#[derive(Clone, Copy, Debug, Default)]
pub struct Ring { pub y: f32, pub x: f32, pub z: f32, pub back: f32 }
#[derive(Clone, Copy, Debug)]
pub struct Organ { pub kind: Tissue, pub center: V3, pub radii: V3 }
#[derive(Clone, Copy, Debug)]
pub struct Tract { pub kind: Tissue, pub a: V3, pub b: V3, pub radius: f32 }
#[derive(Clone, Debug, Default)]
pub struct Section { pub rings: Vec<Ring>, pub organs: Vec<Organ>, pub paths: Vec<Tract>, pub veins: Vec<Tract>, pub bounds: V3 }
impl Section {
    pub fn slice(&self, y: f32) -> Ring { todo!() }
    pub fn at(&self, p: V3) -> Tissue { todo!() }
}
pub fn sections() -> &'static [Section; PARTS] { todo!() }
}
