pub use crate::forearm::*;
/// Names, materials and the old rounded shape of a body. `body_plan` holds the
/// real one. The rounded shape still lays out the packets of blood, gives the
/// ragdoll its bulk, and reads wounds from saves older than version 26.
pub mod anatomy {
use std::sync::LazyLock;
use super::*;
// Local +X is the player's right, +Y points up a limb, -Z is anterior.
// Each section keeps its own material coordinates as the joints move.
pub type Part = usize;
macro_rules! indices { ($($n:ident)*) => { indices!(@ 0usize; $($n)*); }; (@ $i:expr; $n:ident $($r:ident)*) => { pub const $n: usize = $i; indices!(@ $i + 1; $($r)*); }; (@ $i:expr;) => {}; }
indices!(HEAD NECK CHEST BELLY HIPS L_ARM R_ARM L_FORE R_FORE L_HAND R_HAND L_THIGH R_THIGH L_CALF R_CALF L_FOOT R_FOOT PARTS);
pub type Tissue = usize;
indices!(AIR SKIN FAT MUSCLE TENDON VESSEL BONE NERVE SPINAL BRAIN LEFT_EYE RIGHT_EYE THROAT HEART LEFT_LUNG RIGHT_LUNG LIVER STOMACH
    SPLEEN LEFT_KIDNEY RIGHT_KIDNEY BOWEL BLADDER VEIN WOMB TISSUES);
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
    m("Right kidney", 0xc8434c, 0.074), m("Intestine", 0xd48664, 0.053), m("Bladder", 0xdbac68, 0.052), m("Vein", 0x684bc9, 0.041),
    m("Womb", 0xc9697c, 0.070)]
};
#[derive(Clone, Copy, Debug, Default)]
pub struct Ring { pub y: f32, pub x: f32, pub z: f32, pub back: f32 }
#[derive(Clone, Copy, Debug)]
pub struct Organ { pub kind: Tissue, pub center: V3, pub radii: V3 }
#[derive(Clone, Copy, Debug)]
pub struct Tract { pub kind: Tissue, pub a: V3, pub b: V3, pub radius: f32 }
#[derive(Clone, Debug, Default)]
pub struct Section { pub rings: Vec<Ring>, pub organs: Vec<Organ>, pub paths: Vec<Tract>, pub veins: Vec<Tract>, pub bounds: V3 }
impl Tract {
    /// Squared distance from `p` to the centre line.
    #[inline] fn distance_squared(&self, p: V3) -> f32 {
        let d = self.b - self.a;
        distance_squared(p, self.a + saturate(dot(p - self.a, d) / length_squared(d)) * d)
    }
}
impl Section {
    fn organ(&mut self, kind: Tissue, center: V3, radii: V3) { self.organs.push(Organ { kind, center, radii }); }
    fn tube(&mut self, kind: Tissue, a: V3, b: V3, radius: f32) { self.paths.push(Tract { kind, a, b, radius }); }
    fn spine(&mut self, bottom: f32, top: f32, back: f32) {
        self.tube(SPINAL, v3(0., bottom, back), v3(0., top, back), 0.007);
        self.tube(BONE, v3(0., bottom, back - 0.006), v3(0., top, back - 0.006), 0.016);
    }
    #[inline] pub fn front(&self) -> Ring { self.rings[0] }
    #[inline] pub fn back(&self) -> Ring { self.rings[self.rings.len() - 1] }
    pub fn slice(&self, y: f32) -> Ring {
        for pair in self.rings.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            if y <= b.y {
                let d = saturate((y - a.y) / (b.y - a.y));
                return Ring { y, x: blend(a.x, b.x, d), z: blend(a.z, b.z, d), back: blend(a.back, b.back, d) };
            }
        }
        self.back()
    }
    pub fn at(&self, p: V3) -> Tissue {
        if vabs(p).gt(self.bounds).any() { return AIR; }
        let r = self.slice(p.y);
        let depth = min(min((1. - (sq(p.x / r.x) + sq((p.z - r.back) / r.z)).sqrt()) * min(r.x, r.z), p.y - self.front().y), self.back().y - p.y);
        // The digits extend past the palm. Their curved outer surfaces
        // are included even where the palm has no cross-section.
        if depth < 0.003 {
            for t in self.paths.iter().filter(|t| t.kind == SKIN) {
                let radius = t.distance_squared(p).sqrt() / t.radius;
                if radius < 1. { return if radius < 0.45 { BONE } else if radius < 0.8 { TENDON } else { SKIN }; }
            }
            return if depth < 0. { AIR } else { SKIN };
        }
        let within = |t: &&Tract| t.distance_squared(p) < sq(t.radius);
        if let Some(t) = self.paths.iter().filter(|t| t.kind != SKIN).find(within) { return t.kind; }
        if let Some(o) = self.organs.iter().find(|o| length_squared((p - o.center) / o.radii) < 1.) { return o.kind; }
        if self.veins.iter().find(within).is_some() { return VEIN; }
        if depth < 0.008 { FAT } else { MUSCLE }
    }
}
fn rings(rows: &[[f32; 4]]) -> Vec<Ring> { rows.iter().map(|&[y, x, z, back]| Ring { y, x, z, back }).collect() }
pub fn rounded() -> &'static [Section; PARTS] {
    static DATA: LazyLock<[Section; PARTS]> = LazyLock::new(build);
    &DATA
}
fn build() -> [Section; PARTS] {
    let mut s: [Section; PARTS] = Default::default();
    let h = &mut s[HEAD];
    h.rings = rings(&[[-0.113, 0.036, 0.046, -0.034], [-0.081, 0.065, 0.079, -0.012], [-0.017, 0.080, 0.096, 0.],
        [0.041, 0.082, 0.096, 0.004], [0.087, 0.061, 0.076, 0.008], [0.109, 0.026, 0.035, 0.010]]);
    h.organ(LEFT_EYE, v3(-0.032, 0., -0.077), v3(0.013, 0.013, 0.014));
    h.organ(RIGHT_EYE, v3(0.032, 0., -0.077), v3(0.013, 0.013, 0.014));
    h.organ(BRAIN, v3(0., 0.041, 0.014), v3(0.065, 0.054, 0.073));
    h.organ(BONE, v3(0., 0.024, 0.005), v3(0.078, 0.082, 0.089));
    h.organ(BONE, v3(0., -0.066, -0.041), v3(0.058, 0.031, 0.044));
    let n = &mut s[NECK];
    n.rings = rings(&[[-0.081, 0.076, 0.069, 0.], [0.008, 0.051, 0.054, 0.], [0.080, 0.058, 0.059, 0.]]);
    n.spine(-0.075, 0.076, 0.027);
    n.tube(THROAT, v3(0., -0.070, -0.030), v3(0., 0.075, -0.030), 0.013);
    let c = &mut s[CHEST];
    c.rings = rings(&[[-0.137, 0.136, 0.097, 0.], [-0.072, 0.159, 0.112, 0.], [0.056, 0.182, 0.119, 0.],
        [0.116, 0.186, 0.099, 0.], [0.152, 0.084, 0.071, 0.]]);
    c.spine(-0.147, 0.143, 0.075);
    c.tube(BONE, v3(0., -0.058, -0.096), v3(0., 0.098, -0.092), 0.009);
    c.tube(VESSEL, v3(-0.016, -0.142, 0.035), v3(-0.016, 0.094, 0.035), 0.008);
    c.tube(THROAT, v3(0., 0.036, -0.008), v3(0., 0.149, -0.008), 0.013);
    c.organ(HEART, v3(-0.033, -0.037, -0.047), v3(0.045, 0.057, 0.043));
    let b = &mut s[BELLY];
    b.rings = rings(&[[-0.119, 0.145, 0.101, 0.], [-0.044, 0.128, 0.091, 0.], [0.061, 0.132, 0.097, 0.], [0.121, 0.144, 0.103, 0.]]);
    b.spine(-0.115, 0.117, 0.064);
    b.tube(VESSEL, v3(-0.016, -0.119, 0.031), v3(-0.016, 0.119, 0.031), 0.008);
    b.organ(LIVER, v3(0.057, 0.063, -0.024), v3(0.077, 0.046, 0.055));
    b.organ(STOMACH, v3(-0.052, 0.054, -0.036), v3(0.051, 0.048, 0.041));
    b.organ(SPLEEN, v3(-0.099, 0.068, 0.004), v3(0.023, 0.046, 0.031));
    b.organ(BOWEL, v3(0., -0.042, -0.012), v3(0.112, 0.069, 0.069));
    let hips = &mut s[HIPS];
    hips.rings = rings(&[[-0.102, 0.115, 0.074, 0.], [-0.043, 0.161, 0.108, 0.009], [0.048, 0.154, 0.105, 0.], [0.103, 0.134, 0.093, 0.]]);
    hips.spine(0.006, 0.099, 0.065);
    hips.organ(BLADDER, v3(0., -0.012, -0.037), v3(0.042, 0.043, 0.034));
    for i in 0..2 {
        let side = if i != 0 { 1f32 } else { -1. };
        s[NECK].tube(VESSEL, v3(side * 0.033, -0.072, -0.009), v3(side * 0.032, 0.078, -0.009), 0.005);
        let c = &mut s[CHEST];
        c.organ(if i != 0 { RIGHT_LUNG } else { LEFT_LUNG }, v3(side * 0.081, 0.009, 0.), v3(0.067, 0.111, 0.083));
        c.tube(BONE, v3(0., 0.11, -0.074), v3(side * 0.167, 0.097, -0.035), 0.009);
        for j in 0..8 {
            let y = -0.111 + 0.031 * j as f32;
            let r = c.slice(y);
            let arc = |k: i32| {
                let t = k as f32 * PI / 10.;
                v3(side * (r.x - 0.021) * t.sin(), y - 0.016 * t.cos(), (0.079 - r.z) * 0.5 - (r.z - 0.027) * t.cos())
            };
            for k in if j < 2 { 2 } else { 0 }..10 { c.tube(BONE, arc(k), arc(k + 1), 0.0054); }
        }
        s[BELLY].organ(if i != 0 { RIGHT_KIDNEY } else { LEFT_KIDNEY }, v3(side * 0.061, 0.021, 0.048), v3(0.029, 0.051, 0.026));
        let hips = &mut s[HIPS];
        hips.tube(BONE, v3(0., 0.023, 0.066), v3(side * 0.110, 0.045, 0.003), 0.027);
        hips.tube(BONE, v3(side * 0.110, 0.045, 0.003), v3(side * 0.087, -0.059, -0.007), 0.026);
        hips.tube(BONE, v3(side * 0.087, -0.059, -0.007), v3(0., -0.044, -0.058), 0.016);
        hips.tube(VESSEL, v3(-0.016, 0.096, 0.031), v3(side * 0.063, -0.092, -0.029), 0.006);
        let a = &mut s[L_ARM + i];
        a.rings = rings(&[[-0.164, 0.042, 0.042, 0.], [-0.062, 0.053, 0.062, 0.], [0.065, 0.059, 0.064, 0.], [0.141, 0.064, 0.063, 0.], [0.189, 0.031, 0.031, 0.]]);
        a.tube(BONE, v3(0., -0.142, 0.), v3(0., 0.151, 0.), 0.014);
        let f = &mut s[L_FORE + i];
        f.rings = rings(&[[-0.142, 0.034, 0.033, 0.], [-0.028, 0.046, 0.046, 0.], [0.082, 0.058, 0.061, 0.], [0.145, 0.047, 0.046, 0.]]);
        f.tube(BONE, v3(-0.016, -0.136, 0.), v3(-0.021, 0.136, 0.), 0.010);
        f.tube(BONE, v3(0.016, -0.136, 0.), v3(0.021, 0.136, 0.), 0.010);
        for x in [-0.011f32, 0.006] { f.tube(TENDON, v3(x, -0.139, -0.018), v3(x, 0.065, -0.024), 0.005); }
        for p in [L_ARM + i, L_FORE + i] {
            s[p].tube(VESSEL, v3(-0.026 * side, -0.129, -0.007), v3(-0.033 * side, 0.138, -0.007), 0.0048);
            s[p].tube(NERVE, v3(0., -0.136, 0.021), v3(0., 0.135, 0.024), 0.005);
        }
        let hand = &mut s[L_HAND + i];
        hand.rings = rings(&[[-0.045, 0.037, 0.021, 0.], [-0.018, 0.046, 0.024, 0.], [0.037, 0.035, 0.025, 0.], [0.059, 0.028, 0.021, 0.]]);
        for d in 0..4 {
            let d = d as f32;
            let x = side * (d - 1.5) * 0.019;
            hand.tube(BONE, v3(x, -0.039, 0.), v3(x * 0.48, 0.045, 0.), 0.005);
            hand.tube(TENDON, v3(x, -0.038, -0.011), v3(x * 0.5, 0.043, -0.012), 0.004);
            hand.tube(SKIN, v3(x, -0.039, 0.), v3(x * 1.17, -0.113 + 0.006 * sq(d - 1.), -0.014), 0.009);
        }
        hand.tube(SKIN, v3(-side * 0.026, 0.026, -0.009), v3(-side * 0.062, -0.025, -0.035), 0.014);
        let thigh = &mut s[L_THIGH + i];
        thigh.rings = rings(&[[-0.215, 0.055, 0.059, 0.], [-0.106, 0.069, 0.080, 0.], [0.058, 0.084, 0.091, 0.], [0.209, 0.082, 0.086, 0.]]);
        thigh.tube(BONE, v3(0., -0.200, 0.), v3(0., 0.200, 0.), 0.021);
        thigh.tube(VESSEL, v3(-0.028 * side, -0.205, -0.024), v3(-0.041 * side, 0.205, -0.039), 0.007);
        thigh.tube(NERVE, v3(0., -0.205, 0.037), v3(0., 0.206, 0.050), 0.006);
        let leg = &mut s[L_CALF + i];
        leg.rings = rings(&[[-0.212, 0.038, 0.046, 0.], [-0.100, 0.043, 0.050, 0.], [0.070, 0.065, 0.071, 0.009], [0.201, 0.055, 0.061, 0.]]);
        leg.tube(BONE, v3(-0.009 * side, -0.194, -0.009), v3(-0.008 * side, 0.196, -0.014), 0.016);
        leg.tube(BONE, v3(0.022 * side, -0.186, 0.), v3(0.032 * side, 0.197, 0.), 0.008);
        leg.tube(BONE, v3(0., 0.188, -0.039), v3(0., 0.211, -0.036), 0.023);
        leg.tube(TENDON, v3(0., -0.204, 0.030), v3(0., -0.015, 0.046), 0.007);
        leg.tube(NERVE, v3(0., -0.193, 0.009), v3(0., 0.193, 0.021), 0.005);
        leg.tube(VESSEL, v3(-0.025 * side, -0.191, 0.005), v3(-0.034 * side, 0.187, 0.), 0.005);
        let foot = &mut s[L_FOOT + i];
        foot.rings = rings(&[[-0.046, 0.045, 0.124, 0.], [-0.009, 0.052, 0.132, 0.], [0.025, 0.049, 0.105, 0.019], [0.062, 0.038, 0.050, 0.067]]);
        for d in -2..=2 {
            let d = d as f32;
            foot.tube(BONE, v3(d * 0.006, 0.008, 0.073), v3(d * 0.018, -0.019, -0.100), 0.007);
        }
        foot.tube(TENDON, v3(0., 0.047, 0.083), v3(0., -0.002, 0.098), 0.009);
    }
    // Vein centre lines run from the periphery back to the heart.
    // Radii are continuous in local space, independent of the voxel pitch.
    let mut vein = |part: Part, a: V3, b: V3, radius: f32| s[part].veins.push(Tract { kind: VEIN, a, b, radius });
    vein(CHEST, v3(0.020, -0.136, 0.017), v3(0.018, 0.088, 0.022), 0.009);
    vein(BELLY, v3(0.020, -0.113, 0.017), v3(0.020, 0.114, 0.017), 0.008);
    for i in 0..2 {
        let side = if i != 0 { 1f32 } else { -1. };
        vein(HEAD, v3(0.048 * side, 0.060, 0.005), v3(0.023 * side, -0.077, 0.012), 0.0025);
        vein(NECK, v3(0.038 * side, 0.066, 0.008), v3(0.042 * side, -0.068, 0.012), 0.005);
        vein(CHEST, v3(0.161 * side, 0.080, 0.005), v3(0.018, 0.070, 0.022), 0.0055);
        vein(HIPS, v3(0.066 * side, -0.079, 0.004), v3(0.020, 0.095, 0.017), 0.006);
        vein(L_ARM + i, v3(0.013 * side, -0.142, -0.032), v3(0.022 * side, 0.145, -0.044), 0.0026);
        vein(L_FORE + i, v3(0.015 * side, -0.129, -0.022), v3(0.020 * side, 0.102, -0.042), 0.002);
        vein(L_FORE + i, v3(-0.018 * side, -0.115, 0.018), v3(0.020 * side, 0.102, -0.042), 0.002);
        vein(L_HAND + i, v3(0.014 * side, -0.036, 0.011), v3(0.013 * side, 0.045, 0.014), 0.002);
        vein(L_THIGH + i, v3(-0.039 * side, -0.197, 0.009), v3(-0.056 * side, 0.199, 0.006), 0.0057);
        vein(L_CALF + i, v3(-0.022 * side, -0.180, 0.024), v3(-0.038 * side, 0.185, 0.021), 0.0037);
        vein(L_FOOT + i, v3(0.023 * side, -0.004, -0.094), v3(-0.016 * side, 0.036, 0.071), 0.0021);
    }
    for p in &mut s {
        for r in &p.rings { p.bounds = vmax(p.bounds, v3(r.x, r.y.abs(), r.z + r.back.abs())); }
        for t in &p.paths { p.bounds = vmax(p.bounds, vmax(vabs(t.a), vabs(t.b)) + t.radius); }
    }
    s
}
}
