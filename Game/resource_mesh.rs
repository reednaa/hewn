pub use crate::forage_shapes::*;

/// A node groups neighbouring objects for targeting. The stock itself is the
/// source of truth. Its count, material name and geometry are all derived.
#[derive(Clone, Debug)]
pub struct Resource {
    pub p: V3,
    pub objects: Stock,
    pub tool: Item,
    pub seed: u32,
    pub dropped: bool,
    pub axis: V2,
    pub posed: bool,
    /// Relative to the floor after actual contact
    pub settled: shaping::Frame,
}
impl Default for Resource {
    fn default() -> Self {
        Resource { p: V3::ZERO, objects: Vec::new(), tool: Item::Count, seed: 0, dropped: false, axis: V2::ZERO, posed: false, settled: Default::default() }
    }
}
impl Resource {
    #[inline] pub fn count(&self) -> i32 { self.objects.len() as i32 }
    #[inline] pub fn item(&self) -> Item { self.objects.first().map_or(Item::Count, |a| a.item) }
    #[inline] pub fn solid(&self) -> bool { self.tool == Item::Pick || self.item() == Item::Log }
    /// A natural stone sits in the soil until someone takes it.
    pub fn sunk(&self) -> bool { !self.dropped && !self.posed && self.tool == Item::Count && self.item() == Item::Stone }
    /// Set so low that things can be built or put down over it.
    pub fn flush(&self) -> bool { self.sunk() && self.objects.iter().all(|a| a.length < 0.12) }
    pub fn radius(&self) -> f32 {
        if self.item() == Item::Log { return 0.5 * self.objects[0].length + 0.082; }
        if self.tool == Item::Pick { return 0.324; }
        if self.item() == Item::Stick { return 0.421; }
        0.223
    }
    pub fn aim_height(&self) -> f32 {
        if !self.dropped && self.item() == Item::Fibre { return 0.402; }
        if self.item() == Item::Log { return 0.83 * self.objects[0].diameter; }
        if self.item() == Item::Stone { return if self.tool == Item::Pick { 0.034 } else { clamp(self.objects[0].length * 0.4, 0.012, 0.14) }; }
        0.078
    }
}

pub mod forage {
pub use crate::forage_shapes::forage::*;
use super::*;

/// Pose jitter depends on this particular plant or stone. Depleting part of
/// a cluster cannot rearrange the survivors or grow a replacement.
pub fn resting_frame(r: &Resource, a: &Artifact, slope: V2) -> shaping::Frame {
    if r.posed { let mut frame = r.settled; frame.origin += r.p; return frame; }
    let rank = a.seed & 31;
    let mut random = RNG::new(hash32(a.seed ^ r.seed));
    let theta = TAU * ((r.seed & 255) as f32 / 255.) + 2.4 * rank as f32;
    let mut offset = V2::ZERO;
    let mut direction = radial(theta).xz();
    if r.dropped {
        if r.seed & 1 != 0 { offset = random.disk() * 0.136; }
        if length_squared(r.axis) > 0.01 { direction = r.axis; }
    } else if a.item == Item::Fibre {
        offset = direction * random.range(0.046, 0.163);
        let base = r.p + up(offset, dot(slope, offset) - 0.011);
        let y = unit(up(direction * random.range(0.075, 0.25), 1.));
        return shaping::along_ref(base + y * (0.5 * a.length), y, up(direction, 0.));
    } else if a.item == Item::Stick {
        let phase = TAU * (r.seed & 255) as f32 / 255.;
        direction = radial(phase + random.range(-0.46, 0.46) + if rank % 4 == 3 { 0.724 } else { 0. }).xz();
        offset = v2(-direction.y, direction.x) * ((rank % 4) as f32 - 1.5) * 0.081 + direction * random.range(-0.085, 0.085);
    } else if a.item == Item::Stone {
        if rank != 0 { offset = direction * (if r.tool == Item::Pick { 0.085 } else { 0.119 } * (rank as f32).sqrt()); }
    } else if a.item == Item::Log {
        direction = r.axis;
    }
    if length_squared(direction) < 0.001 { direction = v2(1., 0.); }

    let origin = r.p + up(offset, dot(slope, offset));
    let n = unit(v3(-slope.x, 1., -slope.y));
    let tangent = unit(up(direction, dot(direction, slope)));
    let side = unit(cross(tangent, n));
    let mut frame = shaping::Frame { origin, x: side, y: tangent, z: n };
    if a.item == Item::Stone {
        // In the ground a stone lies on its side. Thrown down it may lean.
        let lean = random.range(0.27, 1.36);
        let axis = unit(n * if r.sunk() { 0.2 * lean } else { lean } + tangent);
        frame = shaping::along_ref(origin, axis, side);
    }
    // Seat the lowest actual vertex on the support plane. A buried nodule
    // stays partly embedded until the player frees that same stone.
    let mut low = f32::INFINITY;
    for v in &a.shape.v {
        let q = frame.direction(v.pos());
        low = min(low, q.y - dot(q.xz(), slope));
    }
    let bare = if r.tool == Item::Pick { 0.31 } else if r.sunk() { 0.05 + 0.75 * random2(a.seed as i32, 3, 7) } else { 1. };
    frame.origin.y -= low * bare;
    if a.item == Item::Stick && !r.dropped { frame.origin.y += (rank % 4) as f32 * 0.009; }
    frame
}
}

pub fn resource_mesh(g: &mut Mesh, node: &Resource, slope: V2) {
    for object in &node.objects {
        let start = g.v.len();
        let frame = forage::resting_frame(node, object, slope);
        shaping::rigid(g, &object.shape, &frame);
        if node.dropped || object.item != Item::Fibre { continue; }
        for (v, rest) in g.v[start..].iter_mut().zip(&object.shape.v) {
            let t = rest.y / object.length + 0.5;
            v.attrs = wind(v.attrs & 255, 0.66 * smooth(0., 0.91, t));
        }
    }
}
