//! The hollow a stone leaves when it comes out of the soil. Prying it loose
//! pushes the soil beside and below it up around the rim, so none is lost.
use crate::bed::Bed;
use crate::world::*;

/// The faces of a stone, three corners each, where it lay in the ground.
pub(crate) type Socket = Vec<V3>;
/// How much of the stone's depth stays open. The rest crumbles back in.
const OPEN: f32 = 0.7;
/// Nothing grew under the stone, and prying breaks up the earth it lay on.
const CRUST: f32 = 0.007;
const RIM: f32 = 1.5 * Bed::PITCH;

/// The lowest point of the stone above or below `p`.
fn underside(faces: &[V3], p: V2) -> Option<f32> {
    let mut low = f32::INFINITY;
    for t in faces.chunks_exact(3) {
        let (a, b, c) = (t[0].xz(), t[1].xz(), t[2].xz());
        let area = cross2(b - a, c - a);
        if area.abs() < 1e-9 { continue; }
        let (u, v) = (cross2(p - a, c - a) / area, cross2(b - a, p - a) / area);
        if u >= 0. && v >= 0. && u + v <= 1. { low = min(low, t[0].y + u * (t[1].y - t[0].y) + v * (t[2].y - t[0].y)); }
    }
    low.is_finite().then_some(low)
}
fn vmin2(a: V2, b: V2) -> V2 { v2(min(a.x, b.x), min(a.y, b.y)) }
fn vmax2(a: V2, b: V2) -> V2 { v2(max(a.x, b.x), max(a.y, b.y)) }
fn cross2(a: V2, b: V2) -> f32 { a.x * b.y - a.y * b.x }

/// Open the hollows of all stones taken since the last call. This runs when a
/// stone is picked up and as a tick ends, so none is ever waiting between two
/// ticks, when people walk and worlds are saved.
pub fn open_hollows(w: &mut World) {
    for socket in std::mem::take(&mut w.survival.sockets) { open(&mut w.bed, &socket); }
}
fn open(bed: &mut Bed, faces: &Socket) {
    if faces.is_empty() { return; }
    let (lo, hi) = faces.iter().fold((faces[0].xz(), faces[0].xz()), |(lo, hi), p| (vmin2(lo, p.xz()), vmax2(hi, p.xz())));
    let middle = (lo + hi) * 0.5;
    let reach = faces.iter().map(|p| distance(p.xz(), middle)).fold(0., f32::max);
    // A stone can be smaller than a cell, so measure between their centres.
    const STEP: f32 = 0.25 * Bed::PITCH;
    let n = (reach / STEP).ceil() as i32;
    let mut inside: Vec<(i32, f32, f32)> = Vec::new();
    for j in -n..=n { for i in -n..=n {
        let p = middle + v2(i as f32, j as f32) * STEP;
        let Some(low) = underside(faces, p) else { continue };
        let id = bed.at(p);
        if id < 0 || bed.cells[id as usize].fixed { continue; }
        let depth = bed.sample(id, p) - low;
        if depth <= 0. { continue; }
        let (volume, crust) = (STEP * STEP * depth, STEP * STEP * CRUST);
        match inside.iter_mut().find(|c| c.0 == id) { Some(c) => { c.1 += volume; c.2 += crust; } None => inside.push((id, volume, crust)) }
    } }
    // A cell barely touched keeps its turf. So does the place of a pebble.
    inside.retain(|c| c.2 > 0.35 * CRUST * bed.cells[c.0 as usize].area);
    if inside.is_empty() { return; }
    let mut rim = Vec::new();
    bed.nearby(middle, reach + RIM, |id, c| {
        if distance(c.site, middle) < reach + RIM && !inside.iter().any(|i| i.0 == id) { rim.push((id, c.area)); }
    });
    // Rock all around holds the soil in place.
    if rim.is_empty() { return; }
    let mut load = Mix::default();
    let units = |v: f32| (v as f64 * CUBIC_METRE) as Units;
    for (id, volume, crust) in inside {
        let c = &mut bed.cells[id as usize];
        load += c.extract(units(OPEN * volume));
        let broken = c.extract(units(crust.max((1. - OPEN) * volume)));
        c.loose += broken;
        bed.touch(id);
    }
    let mut total: f32 = rim.iter().map(|r| r.1).sum();
    let last = rim.len() - 1;
    for (k, (id, area)) in rim.into_iter().enumerate() {
        // The last cell takes the rest, whatever rounding has left.
        let volume = load.volume();
        let part = if k == last { volume } else { ((volume as f64 * (area / total) as f64).round() as Units).min(volume) };
        let part = load.take(part);
        bed.deposit(id, &part);
        total -= area;
    }
}
