pub use crate::inventory::*;
pub use crate::stroke::*;

pub mod gear {
    use super::*;
    use crate::shaping::shaping;
    use crate::assembly::workshop;
    use crate::skin::{Build, Hold};

    pub struct BowHold { pub frame: shaping::Frame, pub nock: V3, pub aim: V3 }
    pub fn arrow(mesh: &mut Mesh, object: &Artifact, tip: V3, direction: V3) { arrow_facing(mesh, object, tip, direction, X); }
    /// `arrow` with an explicit sideways reference.
    pub fn arrow_facing(mesh: &mut Mesh, object: &Artifact, tip: V3, direction: V3, right: V3) {
        let pose = shaping::along_ref(tip - direction * (0.5 * object.length), direction, right);
        shaping::rigid(mesh, &object.shape, &pose);
    }
    /// How a hand closes around a handle at `grip` running along `along`. The
    /// palm lies outside the tool, and the fingers curl round its far side.
    pub fn hold(eye: Eye, grip: V3, along: V3, left: bool) -> Hold {
        let mirror = if left { -1f32 } else { 1. };
        // The hand stands beside an upright handle and over or under a level
        // one, whichever keeps the thumb towards its head.
        let across = (eye.right() - eye.top() * dot(along, eye.right())) * mirror;
        let side = across - along * dot(across, along);
        let side = if length_squared(side) > 0.0001 { unit(side) } else { unit(cross(eye.forward(), along)) * mirror };
        // Behind a thrust the forearm lines up with the handle.
        let back = cross(side, along) * mirror - along * (0.9 * max(0., dot(along, eye.forward())));
        Hold { at: grip, along, palm: -side, back: unit(back) }
    }
    /// The arm alone, where there is no body to do the holding.
    pub fn grasp(g: &mut Mesh, build: Build, eye: Eye, hold: &Hold, left: bool) {
        let mirror = if left { -1f32 } else { 1. };
        let (x, down) = (eye.right(), -Y);
        let z = cross(x, Y);
        let shoulder = shaping::Frame { origin: eye.p + down * 0.196 + x * (0.183 * mirror) + z * 0.065, x, y: Y, z };
        build.skin().arm_mesh(g, left, shoulder, hold, eye.p + down * 0.56 + x * (0.40 * mirror));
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
    pub fn bow(g: &mut Mesh, build: Build, eye: Eye, weapon: &Artifact, draw: f32, recoil: f32, clock: f32, arrowhead: Option<&ArtifactRef>, draw_hand: bool, show_hand: bool) {
        let mut bent = Mesh::default();
        let hold = bow_hold(eye, weapon, draw, recoil, clock, arrowhead, draw_hand, Some(&mut bent), !show_hand);
        shaping::rigid(g, &bent, &hold.frame);
        if let Some(a) = arrowhead { arrow_facing(g, a, hold.nock + hold.aim * a.length, hold.aim, hold.frame.x); }
        if show_hand { grasp(g, build, eye, &self::hold(eye, hold.frame.origin, hold.frame.y, true), true); }
    }
    pub fn stone_tool(g: &mut Mesh, eye: Eye, tool: &Artifact, edge: &StoneEdge, phase: f32, time: f32, pull: f32) -> Hold {
        let p = stroke_pose(eye, edge, phase, time, pull);
        shaping::rigid(g, &tool.shape, &p.frame);
        hold(eye, p.hand, p.frame.y, false)
    }
}
