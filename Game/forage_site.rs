pub use crate::resource_mesh::*;

pub mod forage {
pub use crate::resource_mesh::forage::*;
use super::*;
use crate::contact::ContactWorld;
use crate::world::World;

/// The highest house floor at `p`, or `ground`.
pub trait FloorWorld { fn housing_floor(&self, _p: V2, ground: f32) -> f32 { ground } }
#[inline] pub fn floor<W: FloorWorld + ?Sized>(w: &W, p: V2, ground: f32) -> f32 { w.housing_floor(p, ground) }

pub fn clear_sight<W: ContactWorld + ?Sized>(w: &W, from: V3, to: V3) -> bool {
    let mut hit = V3::ZERO;
    if w.trace_housing(from, to, &mut hit) || w.trace_machines(from, to, &mut hit) { return false; }
    let (m, index) = w.rocks();
    if index.trace(m, from, to, &mut hit) { return false; }
    let (m, index) = w.trees();
    !index.trace(m, from, to, &mut hit)
}

/// This temporary map keeps natural resources out from under rocks
/// and flowers. Large solids also get an exact visibility check.
struct Cover { height: Vec<u8> }
impl Cover {
    const COLS: i32 = 128;
    const ROWS: i32 = 88;
    fn new(w: &World) -> Cover {
        let n = (Self::COLS * Self::ROWS) as usize;
        let mut height = vec![0u8; n];
        let mut base = vec![f32::INFINITY; n];
        for v in w.props.v.iter().step_by(3) {
            if v.x < -16. || v.x >= 16. || v.z < 0. || v.z >= 22. { continue; }
            let (x, z) = ((v.x * 4.).floor() as i32 + 64, (v.z * 4.) as i32);
            let k = (x + z * Self::COLS) as usize;
            if !base[k].is_finite() { base[k] = w.ground((x as f32 - 63.5) * 0.25, (z as f32 + 0.5) * 0.25); }
            let rise = v.y - base[k];
            if rise < 0.075 || rise > 1.84 { continue; }
            height[k] = max(height[k], (rise * 100.) as u8);
        }
        Cover { height }
    }
    fn clear(&self, p: V2, tall: bool) -> bool {
        let (x, z) = ((p.x * 4. + 64.) as i32, (p.y * 4.) as i32);
        for j in z - 2..=z + 2 {
            for i in x - 2..=x + 2 {
                if i < 0 || j < 0 || i >= Self::COLS || j >= Self::ROWS { continue; }
                let span = max((x - i).abs(), (z - j).abs());
                if self.height[(i + j * Self::COLS) as usize] as i32 > if tall { 34 } else { 19 } + span * 26 { return false; }
            }
        }
        true
    }
}

fn free(w: &World, nodes: &[Resource], start: f32, p: V2, margin: f32) -> bool {
    if p.y < 0.35 || p.y > 21.48 || p.x.abs() > 16.85 { return false; }
    if p.x.abs() < 2. + margin && p.y > 5.75 - margin && p.y < 11. + margin { return false; }
    if (p.x + 2.14).abs() < 1.39 + margin && (p.y - 7.45).abs() < 3.574 + margin { return false; }
    if distance_squared(p, v2(start, 14.)) < sq(1. + margin) { return false; }
    if w.trunks.iter().any(|t| distance_squared(t.p, p) < sq(t.radius + margin + 0.087)) { return false; }
    for other in nodes {
        let mut d = p - other.p.xz();
        let mut width = other.radius();
        if other.item() == Item::Log {
            let half = 0.5 * other.objects[0].length;
            d -= other.axis * clamp(dot(d, other.axis), -half, half);
            width = 0.263;
        }
        if length_squared(d) < sq(width + margin + 0.114) { return false; }
    }
    true
}

/// Preserve the clearings and reject collisions along the full span of a
/// fallen pole. A bent bough needs clear ground at both ends and the middle.
pub fn populate(w: &World, nodes: &mut Vec<Resource>) {
    nodes.clear();
    let mut r = RNG::new((84163 + 311 * w.scene) as u32);
    let grow_cluster = |r: &RNG, nodes: &[Resource], item: Item, n: i32, tool: Item| {
        let count = nodes.len() as u32;
        let owner = specimen_id(0x10000u64.wrapping_add(w.scene as u64), count);
        Resource {
            seed: hash32(r.seed.wrapping_add(count.wrapping_mul(917))),
            tool,
            objects: (0..n).map(|slot| grow(item, specimen_id(owner, slot as u32), slot, tool == Item::Pick, count == 0)).collect(),
            ..Default::default()
        }
    };
    let start = w.path(14.);
    for (p, item, count) in [
        (v2(max(start + 0.19, w.path(11.92) - 0.41), 11.92), Item::Stick, 4),
        (v2(w.path(12.33) + 0.586, 12.33), Item::Stone, 3),
        (v2(w.path(12.59) - 0.576, 12.59), Item::Fibre, 8),
    ] {
        let mut node = grow_cluster(&r, nodes, item, count, Item::Count);
        node.p = up(p, w.ground(p.x, p.y));
        nodes.push(node);
    }
    let cover = Cover::new(w);
    let mut scatter = |r: &mut RNG, item: Item, tool: Item, round: i32, count: i32| {
        let mut node = grow_cluster(r, nodes, item, count, tool);
        let pole = item == Item::Log;
        let large = pole || tool == Item::Pick;
        'attempts: for attempt in 0..580 {
            let mut z = r.range(0.95, 20.75);
            let mut x = w.path(z) + r.range(-6.25, 6.25);
            if round < if item == Item::Fibre { 3 } else { 1 } && attempt < 52 {
                z = r.range(11.65, 18.45);
                x = start + r.range(-4.1, 4.1);
            } else if item == Item::Stone && round < 5 {
                z = r.range(0.6, 4.5);
                x = r.range(-6.3, 6.3);
            }
            if attempt > 64 {
                x = r.range(-14.55, 14.55);
                z = r.range(1.33, 20.65);
            }
            let p = v2(x, z);
            if large && (x - w.path(z)).abs() < 0.76 { continue; }
            if z < 4.5 && (x - w.path(z)).abs() < 1.48 { continue; }
            if !cover.clear(p, large || item == Item::Fibre) || !free(w, nodes, start, p, if pole { 0.284 } else { 0.351 }) { continue; }
            let h = w.ground(x, z);
            if h < if item == Item::Fibre { 0.26 } else { 0.112 } { continue; }
            node.p = up(p, h);
            if !clear_sight(w, node.p + Y * 1.55, node.p + Y * node.aim_height()) { continue; }
            if pole {
                let half = 0.5 * node.objects[0].length;
                if x.abs() < 2.15 + half && z > 5.6 - half && z < 11.1 + half { continue; }
                node.axis = radial(r.f() * TAU).xz();
                let mut ends = [0f32; 2];
                for j in [-3, -2, -1, 1, 2, 3] {
                    let site = p + node.axis * (half * j as f32 / 3.);
                    if !free(w, nodes, start, site, 0.24) || (site.x - w.path(site.y)).abs() < 0.447 { continue 'attempts; }
                    let y = w.ground(site.x, site.y);
                    if y < 0.055 || (y - h).abs() > 0.72 { continue 'attempts; }
                    if i32::abs(j) == 3 { ends[(j > 0) as usize] = y; }
                }
                if (h - 0.5 * (ends[0] + ends[1])).abs() > 0.174 { continue; }
            }
            nodes.push(node);
            return;
        }
    };
    // Neighbouring plants remain separate material specimens. Interleave
    // habitat placement so early species do not claim every open patch.
    for k in 0..32 {
        if k < 6 { let n = 5 + r.pick(3); scatter(&mut r, Item::Stone, Item::Pick, k, n); }
        if k < 22 { let n = 8 + r.pick(4); scatter(&mut r, Item::Fibre, Item::Count, k, n); }
        if k < 16 { let n = 2 + r.pick(3); scatter(&mut r, Item::Stick, Item::Count, k, n); }
        if k < 13 { let n = 2 + r.pick(2); scatter(&mut r, Item::Stone, Item::Count, k, n); }
        scatter(&mut r, Item::Log, Item::Count, k, 1);
    }
}
}
