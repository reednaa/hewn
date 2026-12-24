pub use crate::connections::*;
pub mod work {
    use super::*;
    pub use crate::connections::work::*;
    use std::sync::Arc;
    /// Existing hand motions have different effects when the workpiece can flow.
    pub fn forging_verb(op: Op) -> &'static str {
        ["Flatten", "Draw", "Taper", "Dish"].get(op as usize).copied().unwrap_or_else(|| verb(op))
    }
    #[derive(Clone, Copy, Debug, Default)]
    pub struct Forging { pub contact: V3, pub normal: V3, pub along: V3, pub across: V3, pub radius: f32, pub spread: f32, pub pressure: f32 }
    impl Forging {
        pub fn new(a: &Artifact, hammer: Option<&Artifact>, step: &Step) -> Forging {
            let area = shaping::bounds(&a.shape);
            let contact = nearest(a, area.mid() + area.size() * step.at);
            let normal = unit(contact - area.mid());
            let frame = rotation(step.angles, V3::ZERO);
            let across = unit(cross(normal, if dot(normal, frame.y).abs() > 0.93 { frame.x } else { frame.y }));
            let kg = hammer.map_or(0.3, |h| h.milligrams() as f32 * 1.0e-6);
            let energy = min(step.effort, 75. * kg);
            let radius = clamp(hammer.map_or(0.08, |h| h.diameter) * 0.13, 0.002, max(0.002, 0.24 * a.length + 0.001));
            Forging { contact, normal, across, along: unit(cross(across, normal)), radius,
                spread: radius + min(0.64 * a.diameter, 0.006 * energy.sqrt()), pressure: energy / (PI * radius * radius * 0.001) }
        }
        pub fn draw(&self, m: &mut Mesh, a: &Artifact) {
            for (reach, r, stride, attrs) in [(self.radius, 0.00032, 1, CONTACT_LINE), (self.spread, 0.00018, 2, DAMAGE_LINE)] {
                let point = |i: i32| {
                    let t = TAU * i as f32 / 36.;
                    nearest(a, self.contact + (self.along * t.cos() + self.across * t.sin()) * reach) + self.normal * 0.00014
                };
                for i in (0..36).filter(|i| stride == 1 || i % 4 < 2) {
                    let (p, q) = (point(i), point(i + 1));
                    if distance_squared(p, q) > 1.0e-12 { m.rod(p, q, r, r, 4, 0xffffff, attrs); }
                }
            }
        }
        pub fn strike(&self, a: &ArtifactRef, tool: Option<&ArtifactRef>, step: &Step) -> Result {
            let fail = |why: &str| Result { why: why.into(), ..Default::default() };
            if a.matter.temperature < 640. { return fail("Reheat iron in the bloomery"); }
            let Some(tool) = tool.filter(|t| t.item == Item::Stone && t.matter.slag == 0 && t.matter.carbon == 0 && t.matter.temperature <= 640.) else {
                return fail("Use a cool stone or iron face");
            };
            let grains = cells::Structure::new(a);
            let resistance = material(a).hardness * grains.crossing(self.contact, self.normal).resistance;
            let strain = 0.32 * saturate(self.pressure / resistance) * smooth(580., 1060., a.matter.temperature);
            if strain < 0.003 { return fail("Use more force or reheat the iron"); }
            if a.ancestors.len() >= 256 { return fail("Workpiece history is full"); }
            let mut out = (**a).clone();
            out.ancestors.push(a.id);
            out.id = specimen_id(a.id, 0xf047);
            // A worked surface replaces the stress-free reference mesh.
            // Keep the existing missing volume and retire its old indices.
            out.cell_seed = grains.field.seed;
            out.mineral_state = None;
            let volume = shaping::volume_estimate(&out.shape);
            let center = shaping::bounds(&out.shape).mid();
            for v in &mut out.shape.v {
                let mut p = v.pos();
                let d = p - self.contact;
                let (x, y) = (dot(d, self.across), dot(d, self.along));
                let mut s = strain * (-(x * x + y * y) / sq(self.spread)).exp();
                if step.op == Op::Grind { p -= self.normal * (s * self.spread * 0.65); } else {
                    let bias = match step.op { Op::Split => 0.94, Op::Scrape => 0.18, _ => 0.5 };
                    if step.op == Op::Scrape { s *= saturate(0.6 + x / self.spread * if step.side != 0 { -1. } else { 1. }); }
                    p += s * (self.along * (bias * y) + self.across * ((1. - bias) * x) - self.normal * dot(p - center, self.normal));
                }
                v.set_pos(p);
            }
            let mid = shaping::bounds(&out.shape).mid();
            out.cell_origin += mid;
            out.fracture.remap(mid);
            let heat=smooth(500.,1100.,a.matter.temperature);
            for b in &mut out.fracture.bonds {b.strain*=1.-heat;}
            out.fracture.bonds.push(crate::fracture::Bond{point:self.contact-mid,normal:unit(self.normal),
                strain:saturate(strain*(1.-heat)),area:PI*sq(self.radius).max(1e-8),work:0.});
            let scale = ((volume / shaping::volume_estimate(&out.shape)) as f32).cbrt();
            if !(0.65..=1.4).contains(&scale) { return fail("Try a lighter blow"); }
            for v in &mut out.shape.v { v.set_pos((v.pos() - mid) * scale); }
            for t in out.shape.v.chunks_exact_mut(3) {
                let n = cross(t[1].pos() - t[0].pos(), t[2].pos() - t[0].pos());
                if length_squared(n) > 1.0e-21 {
                    let normal = Vertex::encode(unit(n));
                    t.iter_mut().for_each(|v| v.normal = normal);
                }
            }
            let size = shaping::bounds(&out.shape).size();
            out.diameter = max(size.x, size.z);
            out.length = size.y;
            let mut worn = (**tool).clone();
            crate::heat::hammered(&mut out, &mut worn, PI as f64 * sq(self.radius) as f64, true);
            worn.wear = min(PI, worn.wear + strain * 0.018);
            Result { pieces: vec![Arc::new(out)], tool: Some(Arc::new(worn)), spent: step.effort, why: String::new() }
        }
    }
}
