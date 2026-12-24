pub use crate::blood_art::*;
pub use crate::forearm::*;
pub mod gear {
    pub use crate::gear::gear::*;
    use super::*;
    use crate::blood_art::blood_art;

    pub fn forearm(mesh: &mut Mesh, arm: &Forearm) {
        let pose = arm.pose;
        let first = mesh.v.len();
        let segment = |mesh: &mut Mesh, a: V3, b: V3, ra: f32, rb: f32, color: C| mesh.rod_at(pose.point(a), pose.point(b), ra, rb, 10, color, LOOSE, 0.16);
        const SKIN: C = 0xc27a54;
        const WARM: C = 0xdb946c;
        let joint = |mesh: &mut Mesh, at: V3, r: f32, color: C| {
            segment(mesh, at - Y * r, at - Y * (0.55 * r), r * 0.2, r * 0.86, color);
            segment(mesh, at - Y * (0.55 * r), at + Y * (0.55 * r), r * 0.86, r, color);
            segment(mesh, at + Y * (0.55 * r), at + Y * r, r, r * 0.25, color);
        };
        // Project the same tapered envelope used by the tissue sites.
        const HALF: f32 = Forearm::LENGTH * 0.5;
        segment(mesh, v3(0., -HALF, 0.), v3(0., HALF, 0.), Forearm::radius(-HALF), Forearm::radius(HALF), SKIN);
        let elbow = pose.origin - pose.y * HALF;
        mesh.rod(elbow - pose.y * 0.026 - pose.x * 0.008, elbow + 0.17 * arm.view.right() - 0.31 * arm.view.top() - 0.21 * arm.view.forward(),
            0.063, 0.085, 12, 0x43524c, LOOSE);
        segment(mesh, v3(0., -0.178, 0.), v3(0., -0.134, 0.), 0.068, 0.062, 0x594438);
        for y in [-0.171f32, -0.142] { segment(mesh, v3(0., y, 0.), v3(0., y + 0.005, 0.), 0.068, 0.067, 0xb28c54); }
        // Flattened palm. Spread the digits at rest, curling the last two
        // joints around the string as the hand comes up.
        segment(mesh, v3(0., HALF - 0.003, 0.), v3(0., 0.18, 0.), 0.040, 0.032, SKIN);
        let grip = arm.reach * arm.limit();
        for i in 0..4 {
            let i = i as f32;
            let z = (i - 1.5) * 0.021;
            let length = 0.037 - 0.005 * (i - 1.).abs();
            let curl = grip + 0.13 * i;
            let (base, knuckle) = (v3(0.002, 0.17, z * 0.74), v3(0., 0.225 - 0.003 * sq(i - 1.), z));
            let middle = knuckle + v3(-0.012 - 0.012 * curl, length * (1. - 0.45 * curl), z * 0.13);
            let end = middle + v3(-0.013 - 0.011 * curl, 0.023 - 0.031 * curl, 0.);
            let tip = end + v3(-0.011 + 0.014 * curl, 0.014 - 0.031 * curl, 0.);
            segment(mesh, base, knuckle, 0.024, 0.015, SKIN);
            segment(mesh, knuckle, middle, 0.013, 0.011, WARM);
            segment(mesh, middle, end, 0.011, 0.009, SKIN);
            segment(mesh, end, tip, 0.0094, 0.007, WARM);
            joint(mesh, knuckle, 0.014, SKIN);
            joint(mesh, middle, 0.011, WARM);
            joint(mesh, end, 0.0095, SKIN);
            mesh.cuboid(pose.point(blend(end, tip, 0.62)) + pose.x * 0.008, pose.x * 0.001,
                pose.direction(tip - end) * 0.29, pose.z * 0.0048, 0xeab592, LOOSE);
        }
        let thumb = [v3(-0.006, 0.166, -0.016), v3(-0.021, 0.187, -0.050), v3(-0.038, 0.213, -0.058), v3(-0.049, 0.234, -0.043 + arm.reach * 0.017)];
        segment(mesh, thumb[0], thumb[1], 0.028, 0.018, SKIN);
        segment(mesh, thumb[1], thumb[2], 0.018, 0.013, WARM);
        segment(mesh, thumb[2], thumb[3], 0.013, 0.010, SKIN);
        joint(mesh, thumb[1], 0.018, SKIN);
        joint(mesh, thumb[2], 0.013, WARM);

        for hole in &arm.fluid.holes { blood_art::puncture(mesh, first, &pose, hole); }
        blood_art::outside(mesh, &arm.fluid, |_, _| pose, false, None);
    }
}
