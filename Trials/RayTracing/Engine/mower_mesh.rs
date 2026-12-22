use crate::meadow::*;
pub fn mower_mesh(g: &mut Mesh, mower: &Mower) {
    if !mower.equipped { return; }
    let pose = &mower.pose;
    let x = pose.right; let z = -pose.front; let y = cross(z, x);
    let p = |a: f32, b: f32, c: f32| pose.center+a*x+b*y+c*z;
    let block = |g: &mut Mesh, a: f32, b: f32, c: f32, w: f32, h: f32, d: f32, color: C, mat: Material| {
        g.cuboid(p(a, b, c), x*w, y*h, z*d, color, mat);
    };
    let tyre: C = 0x292a32; let iron: C = 0x435059; let red: C = 0xd44c25; let cream: C = 0xf4db96; let brass: C = 0xdd9a3f;
    let r = pose.rotor(); let q = cross(r, y);
    g.cuboid(p(0., 0., 0.), r*Mower::RADIUS, y*0.008, q*0.037, 0x76838c, STEEL);
    g.rod(p(0., -0.018, 0.), p(0., 0.126, 0.), 0.028, 0.028, 8, iron, METAL);
    g.rod(p(0., 0.041, 0.), p(0., 0.085, 0.), 0.397, 0.392, 24, 0x662719, METAL);
    g.rod(p(0., 0.084, 0.), p(0., 0.145, 0.), 0.393, 0.332, 24, red, METAL);
    block(g, 0., 0.135, 0., 0.325, 0.041, 0.254, red, METAL);
    block(g, 0., 0.209, -0.015, 0.216, 0.052, 0.157, iron, METAL);
    for k in 0..5 { block(g, 0., 0.184+0.018*k as f32, -0.015, 0.232, 0.006, 0.174, if k == 4 { cream } else { tyre }, METAL); }
    g.rod(p(0., 0.266, -0.024), p(0., 0.334, -0.024), 0.159, 0.145, 14, tyre, METAL);
    g.rod(p(0., 0.332, -0.024), p(0., 0.34, -0.024), 0.079, 0.073, 12, brass, METAL);
    for k in 0..13 {
        let a: f32 = TAU*k as f32/13.;
        let d = x*a.cos()+z*a.sin();
        g.cuboid(p(0., 0.337, -0.024)+d*0.113, d*0.023, y*0.005, cross(d, y)*0.009, iron, METAL);
    }
    block(g, 0., 0.177, 0.226, 0.178, 0.024, 0.052, red, METAL);
    block(g, 0., 0.202, 0.222, 0.117, 0.006, 0.032, if mower.powered { 0x71ff94 } else { 0x484a40 }, if mower.powered { LAMP } else { METAL });
    let back = unit(v3(z.x, 0., z.z)); let side = cross(Y, back);
    let grip = pose.center+back*1.17+Y*0.717;
    for k in [-1, 1] {
        for l in [-1, 1] {
            let y0: f32 = 0.119-mower.clearance;
            let a = p(0., y0, l as f32*0.296);
            let b = a+x*(k as f32*0.397);
            g.rod(a, b, 0.021, 0.021, 6, tyre, METAL);
            g.rod(b-x*0.052, b+x*0.052, 0.127, 0.127, 14, tyre, METAL);
            g.rod(b-x*0.061, b+x*0.061, 0.081, 0.081, 12, cream, METAL);
            g.rod(b-x*0.069, b+x*0.069, 0.037, 0.037, 8, iron, METAL);
            for i in 0..13 {
                let angle: f32 = TAU*i as f32/13.;
                let u = y*angle.cos()+z*angle.sin();
                g.cuboid(b+u*0.125, x*0.053, u*0.005, cross(x, u)*0.016, 0x393842, METAL);
            }
            g.rod(p(k as f32*0.29, 0.126, l as f32*0.148), b, 0.034, 0.03, 6, red, METAL);
        }
        let a = p(k as f32*0.24, 0.128, 0.207); let c = grip+side*(k as f32*0.295); let b = blend(a, c, 0.81);
        g.rod(a, b, 0.022, 0.022, 7, 0xabb7b6, STEEL);
        g.rod(b, c, 0.026, 0.027, 7, tyre, METAL);
        g.rod(a, blend(a, c, 0.24), 0.033, 0.026, 7, iron, METAL);
    }
    g.rod(grip-side*0.292, grip+side*0.292, 0.031, 0.031, 9, tyre, METAL);
    g.cuboid(grip+Y*0.011, side*0.096, Y*0.036, back*0.055, red, METAL);
}
pub fn clippings_mesh(g: &mut Mesh, meadow: &Meadow) {
    let mut strip = |cutting: &Cutting, landed: bool| {
        let stem = &meadow.stems[cutting.source as usize];
        let axis = cutting.axis;
        let len: f32 = (cutting.hi-cutting.lo)*(sq(stem.base.w)+length_squared(stem.shape.xy())).sqrt();
        let transverse = unit(cross(axis, if landed { Y } else { Z }))*length(stem.shape.zw());
        let a = cutting.p-axis*(len*0.5); let b = cutting.p+axis*(len*0.5);
        let w = transverse*(1.-cutting.lo); let v = transverse*(1.-cutting.hi);
        let color: C = mix_color(stem.color, 0xc7c94e, if landed { 0.28 } else { 0.14 });
        g.tri_n(a-w, b+v, a+w, color, GRASS, Y);
        if cutting.hi < 1. { g.tri_n(a-w, b-v, b+v, color, GRASS, Y); }
    };
    for c in &meadow.airborne { strip(c, false); }
    for c in &meadow.settled { strip(c, true); }
}
