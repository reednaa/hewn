pub use crate::inventory::*;
pub use crate::mesh::*;
pub use crate::stroke::*;

pub mod gear {
    use super::*;
    use crate::shaping::shaping;
    use crate::assembly::workshop;

    pub struct BowHold { pub frame: shaping::Frame, pub nock: V3, pub aim: V3 }
    pub fn arrow(mesh: &mut Mesh, object: &Artifact, tip: V3, direction: V3) { arrow_facing(mesh, object, tip, direction, X); }
    /// `arrow` with an explicit sideways reference.
    pub fn arrow_facing(mesh: &mut Mesh, object: &Artifact, tip: V3, direction: V3, right: V3) {
        let pose = shaping::along_ref(tip - direction * (0.5 * object.length), direction, right);
        shaping::rigid(mesh, &object.shape, &pose);
    }
    /// Local grasp frame. The palm is outside the tool, fingertips curve
    /// behind it, and the thumb opposes them on the camera-facing side.
    pub fn grasp(g: &mut Mesh, eye: Eye, grip: V3, along: V3, left: bool) {
        let mirror = if left { -1f32 } else { 1. };
        let side = unit(cross(eye.forward(), along)) * mirror;
        let front = unit(cross(side, along)) * mirror;
        let p = |x: f32, y: f32, z: f32| grip + side * x + along * y + front * z;
        const SKIN: C = 0xba7351;
        const WARM: C = 0xd48a60;
        const SHADE: C = 0x935034;
        let mut limb = |a: V3, b: V3, r: f32, s: f32, tint: C| g.rod_at(a, b, r, s, 8, tint, LOOSE, 0.18);
        let wrist = p(0.071, -0.078, 0.076);
        let elbow = eye.p - eye.top() * 0.56 + eye.right() * (0.398 * mirror) + eye.forward() * 0.12;
        let arm = blend(wrist, elbow, 0.58);
        limb(elbow, arm, 0.071, 0.06, SKIN);
        limb(arm, wrist, 0.061, 0.043, SKIN);
        limb(wrist, p(0.054, 0.005, 0.013), 0.044, 0.04, SKIN);
        limb(p(0.048, -0.049, -0.012), p(0.046, 0.024, -0.008), 0.036, 0.04, SKIN);
        for digit in 0..4 {
            let digit = digit as f32;
            let (y, t) = (0.025 - 0.022 * digit, 1. - 0.052 * digit);
            let (a, b) = (p(0.041, y, -0.017), p(-0.017, y - 0.004, -0.036));
            let (c, d) = (p(-0.041, y - 0.009, -0.009), p(-0.032, y - 0.017, 0.021 - 0.003 * digit));
            limb(a, b, 0.017 * t, 0.015 * t, WARM);
            limb(b, c, 0.015 * t, 0.014 * t, SKIN);
            limb(c, d, 0.014 * t, 0.011 * t, SHADE);
        }
        let (a, b, c) = (p(0.047, -0.023, 0.031), p(0.015, 0.008, 0.046), p(-0.018, 0.023, 0.038));
        limb(a, b, 0.028, 0.019, WARM);
        limb(b, c, 0.019, 0.015, WARM);
        g.cuboid(blend(b, c, 0.69) + front * 0.014, side * 0.008, along * 0.006, front * 0.002, 0xe8ac7d, LOOSE);
    }
    #[allow(clippy::too_many_arguments)]
    pub fn bow_hold(eye: Eye, weapon: &Artifact, draw: f32, recoil: f32, clock: f32, arrowhead: Option<&ArtifactRef>, draw_hand: bool,
        bent: Option<&mut Mesh>, full_body: bool) -> BowHold {
        let (f, r, u) = (eye.forward(), eye.right(), eye.top());
        let tilt = 0.36 - 0.17 * draw + 0.035 * (clock * 1.8).sin();
        let along = u * tilt.cos() + r * tilt.sin();
        let side = cross(f, along);
        let mut grip = eye.p + f * (0.626 + 0.162 * draw + 0.033 * recoil)
            + r * (-0.232 + 0.159 * draw) + u * (-0.149 + 0.086 * draw + 0.007 * (clock * 2.1).sin());
        // Leave room under the sight line for the knuckles at full draw.
        if draw_hand { grip += (f * 0.125 - u * 0.072 - r * 0.040) * draw; }
        if full_body {
            // A shoulder is approximately one arm length from the bow grip.
            grip = eye.p + f * (0.495 + 0.084 * draw + 0.013 * recoil) + r * (-0.18 + 0.11 * draw) - u * (0.20 - 0.085 * draw);
        }
        let pose = shaping::Frame { origin: grip, x: side, y: along, z: -f };
        let profile = workshop::profile(&weapon.parts);
        let stroke = arrowhead.map_or(profile.capacity, |a| min(a.length * 0.78, profile.capacity));
        let tension = draw + recoil * 0.083 * (21. * recoil).sin();
        let local = workshop::limb_pose(&weapon.parts, tension, stroke, bent);
        BowHold { frame: pose, nock: pose.point(local.nock), aim: unit(pose.direction(local.rest - local.nock)) }
    }
    #[allow(clippy::too_many_arguments)]
    pub fn bow(g: &mut Mesh, eye: Eye, weapon: &Artifact, draw: f32, recoil: f32, clock: f32, arrowhead: Option<&ArtifactRef>, draw_hand: bool, show_hand: bool) {
        let mut bent = Mesh::default();
        let hold = bow_hold(eye, weapon, draw, recoil, clock, arrowhead, draw_hand, Some(&mut bent), !show_hand);
        shaping::rigid(g, &bent, &hold.frame);
        if let Some(a) = arrowhead { arrow_facing(g, a, hold.nock + hold.aim * a.length, hold.aim, hold.frame.x); }
        if show_hand { grasp(g, eye, hold.frame.origin, hold.frame.y, true); }
    }
    pub fn stone_tool(g: &mut Mesh, eye: Eye, tool: &Artifact, edge: &StoneEdge, phase: f32, time: f32, pull: f32) {
        let p = stroke_pose(eye, edge, phase, time, pull);
        shaping::rigid(g, &tool.shape, &p.frame);
        grasp(g, eye, p.hand, p.frame.y, false);
    }
}
