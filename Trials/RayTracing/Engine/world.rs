pub use crate::backdrop::*;
pub use crate::buildings::*;
pub use crate::headland::*;
pub use crate::meadow::*;
pub use crate::mill::*;
pub use crate::mower_mesh::*;
pub use crate::plants::*;
pub use crate::tarn::*;
pub use crate::tool::*;
pub use crate::tool_mesh::*;
pub use crate::understory::*;
use core::ops::Deref;

#[derive(Clone, Debug)]
pub struct World {
    pub landscape: Landscape,
    pub land: Mesh, pub props: Mesh,
    pub bed: Bed,
    pub tool: Shovel,
    pub meadow: Meadow,
    pub moving: Mesh,
    pub lights: [V3; 6],
    pub sun: V3,
}
impl Default for World {
    fn default() -> World {
        World { landscape: Landscape::default(), land: Mesh::default(), props: Mesh::default(), bed: Bed::default(), tool: Shovel::default(),
            meadow: Meadow::default(), moving: Mesh::default(), lights: [V3::ZERO; 6],
            sun: unit(v3(-0.65, 0.89, -0.49)) }
    }
}
/// The scene choice and its analytic height field read as members of the world.
impl Deref for World { type Target = Landscape; fn deref(&self) -> &Landscape { &self.landscape } }
impl World {
    pub fn clearing(&self, p: V2) -> bool {
        !self.study && (p.x + 2.14).abs() < 1.39 && (p.y - 7.45).abs() < 3.574
    }
    pub fn solid(&mut self, p: V2, radius: f32) {
        if p.x < Layout::X0 - radius || p.y < Layout::Z0 - radius || p.x > Layout::X1 + radius || p.y > Layout::Z1 + radius { return; }
        for id in nearby(p, radius) {
            let c = &mut self.bed.cells[id];
            if distance(c.site, p) < radius { c.fixed = true; }
        }
    }
    pub fn anchor(&mut self, start: usize, p: V2) {
        let id = self.bed.at(p);
        if id < 0 { return; }
        const _: () = assert!(Layout::COUNT < 65536);
        let dy = self.bed.sample(id, p) - self.height(p.x, p.y);
        for v in &mut self.props.v[start..] {
            v.attrs |= ((id + 1) as u32) << 16;
            v.y += dy;
        }
    }
    pub fn step(&mut self, eye: Eye, dt: f64) {
        self.tool.advance(&mut self.bed, eye, dt);
        self.meadow.advance(&self.bed, eye, dt);
        self.moving.v.clear();
        tool_mesh(&mut self.moving, &self.tool);
        mower_mesh(&mut self.moving, &self.meadow.mower);
        clippings_mesh(&mut self.moving, &self.meadow);
    }
    pub fn ground(&self, x: f32, z: f32) -> f32 {
        let p = v2(x, z);
        let k = self.bed.at(p);
        if k < 0 { self.height(x, z) } else { self.bed.sample(k, p) }
    }
    pub fn grass_camera(&self, f: f32) -> Eye {
        let (z, x) = (11.14 - 5.47 * f, -2.12);
        Eye::new(v3(x, self.height(x, z) + 1.58, z), 0., -0.842)
    }
    pub fn camera(&self, t: f32) -> Eye {
        let z = 14. - t * 12.;
        let x = self.path(z);
        let mut e = Eye::at(v3(x, self.height(x, z) + 1.58, z));
        e.look_at(match self.scene { 1 => v3(0.16, 2.14, -5.4), 2 => v3(0.3, 4.1, -18.), _ => v3(-0.6, 2.15, -15.) });
        e
    }
    pub fn build(landscape: Landscape, style: BedStyle) -> World {
        let mut w = World { landscape, ..Default::default() };
        w.fill(style);
        w
    }
    fn fill(&mut self, style: BedStyle) {
        let s = 0.25;
        // Adjacent quads share corners. Keep the heights of two rows.
        let row = |l: &Landscape, z: f32| -> Vec<V3> { (-160..=160).map(|i| { let x = i as f32 * s; v3(x, l.height(x, z), z) }).collect() };
        let mut near = row(&self.landscape, -200. * s);
        for j in -200..120 {
            let z = j as f32 * s;
            let far = row(&self.landscape, z + s);
            for i in 0..320 {
                let (a, b, c, d) = (near[i], far[i], far[i + 1], near[i + 1]);
                if Layout::inside(a.xz()) { continue; }
                let color = self.landscape.tint(a.x, z, (a.y + b.y + c.y + d.y) * 0.25);
                self.land.quad(a, b, c, d, color, EARTH);
            }
            near = far;
        }
        self.bed.create(&self.landscape, style);
        skyline(&mut self.props, self.landscape.scene);
        match self.landscape.scene {
            1 => { self.sun = unit(v3(-0.344, 0.85, 0.37)); mill_glen(self); }
            2 => { self.sun = unit(v3(0.74, 0.539, -0.431)); tarn(self); }
            _ => self.coast(),
        }
        garden(self);
        stones(self);
    }
    fn coast(&mut self) {
        let l = self.landscape;
        let r = &mut RNG::new(8743);
        let p = v3(-7., l.height(-7., -28.) - 0.12, -28.);
        if l.study {
            let g = &mut self.props;
            lighthouse(g, p);
            cottage(g, p + v3(3.05, -0.72, 0.41), 0.19, 0.872, 0xb64632, 0xffdaa5);
            cottage(g, p + v3(5.42, -1.79, 1.28), -0.24, 0.62, 0xce5b2f, 0xffdaa5);
        } else {
            if l.island == 1 { sea_arch(&mut self.props); } else if l.island == 2 { wind_tree(&mut self.props, p); }
            littoral(self);
        }
        let g = &mut self.props;
        let chalk = 0xe6d5af;
        for _ in 0..126 {
            let a = r.f() * TAU;
            let d = r.range(0.79, 1.27);
            let (x, z) = (-7. + a.cos() * 10. * d, -28. + a.sin() * 6. * d);
            let h = l.height(x, z);
            let s = r.range(0.56, 2.55);
            let b = v3(x, h - 0.6 * s, z);
            g.stone(b, v3(s, 1.08 * s, 0.92 * s), shade(chalk, r.range(0.72, 1.09)), 7, 0.12, STONE, r);
            if h > 0.22 && r.chance(0.46) { crown(g, b + Y * (s * 1.075), v3(1., 0.44, 1.) * s * 0.74, 0x688e3f, 4, 6, r); }
        }
        for _ in 0..15 {
            let x = r.range(-15., -9.);
            let z = r.range(-31., -26.);
            if l.height(x, z) > 0.51 { pine(g, v3(x, l.height(x, z), z), r.range(1.77, 4.28), 0x366747, 0, r); }
        }
        r.seed = 109383;
        for _ in 0..100 {
            let x = r.range(8., 19.);
            let z = r.range(-14., 1.);
            let h = l.height(x, z);
            if h < -0.64 { continue; }
            let s = r.range(0.39, 2.9);
            g.stone(v3(x, h - s * 0.21, z), v3(s, s * 1.81, 0.92 * s), shade(chalk, r.range(0.73, 1.08)), 7, 0.12, STONE, r);
            if h > 1.2 && r.chance(0.58) { pine(g, v3(x, h + s * 1.09, z), r.range(2.3, 4.8), 0x42754d, 0, r); }
        }
        r.seed = 932175;
        for _ in 0..152 {
            let z = r.range(1.8, 27.);
            let x = r.range(-25., 25.);
            let off = (x - l.path(z)).abs();
            if off < 5.7 || l.height(x, z) < 1. { continue; }
            let h = r.range(3.3, 8.5);
            let p = v3(x, l.height(x, z) - 0.1, z);
            let detail = (off < 9. && z < 18.) as i32;
            self.solid(p.xz(), h * 0.063);
            pine(&mut self.props, p, h, mix_color(0x24634e, 0x8ea33f, r.f() * 0.74), detail, r);
        }
        for q in [v2(-5.14, 10.04), v2(1.17, 11.22), v2(4.79, 5.21), v2(-8.54, 4.58), v2(-3.6, 17.33), v2(2.7, 16.65)] {
            self.solid(q, 0.41);
            pine(&mut self.props, up(q, l.height(q.x, q.y)), r.range(5.44, 7.83), 0x36774a, 2, r);
        }
    }
}
