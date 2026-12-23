pub use crate::bed::*;
pub use crate::timber_dynamics::*;

/// Work against a yielding bed moves grains, preserving both mass and the
/// addresses of the original layers. The bed support used by the next
/// collision substep already sees the dent and its displaced rim.
/// A zero `area` spreads a blunt load by its energy. `edge` is the line of
/// contact of a cutting edge. Returns the volume that moved.
pub fn press_soil(bed: &mut Bed, hit: &TimberStrike, area: f32, edge: V2) -> Units {
    let site = hit.point.xz();
    if hit.joules < 0.08 || hit.impulse <= 0. || !bed.contains(site) { return 0; }
    let at = bed.at(site);
    if at < 0 || bed.cells[at as usize].fixed { return 0; }
    // A cutting edge concentrates the impulse before friction spreads
    // work into the surrounding bed. A boot or a trunk loads a broad area.
    let half = length(edge) * 0.5;
    let push = hit.joules.cbrt();
    let spread = if area > 0. { max(0.89 * Bed::PITCH, (area / PI).sqrt() + 0.009 * push) } else { min(0.205, 0.042 + 0.018 * push) };
    let peak = hit.impulse / (0.013 * if area > 0. { area } else { PI * sq(spread) });
    let distance2 = |d: V2| {
        let along = dot(d, edge) / max(1.0e-10, length_squared(edge));
        length_squared(d - edge * clamp(along, -0.5, 0.5))
    };
    let mut total = 0;
    let budget = hit.joules * 0.45;
    let mut work = budget;
    let mut patch = vec![];
    bed.nearby(site, spread + half, |id, col| if distance2(col.site - site) < sq(spread) {
        patch.push((distance_squared(col.site, site), col.source, id));
    });
    // Spend work closest to the impact first. Cells buried beneath a
    // footing cannot take displaced soil. Flow sideways along that edge.
    patch.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    for (_, source, id) in patch {
        if work <= 0. { break; }
        let col = &bed.cells[id as usize];
        let d = col.site - site;
        let near = 1. - distance2(d) / sq(spread);
        let pressure = max(0.01, peak * 2. * near);
        if near <= 0. || pressure <= col.bearing().pressure { continue; }
        let outward = if length_squared(d) > 1.0e-9 { normalize(d) } else { radial(TAU * random2(source as i32, 17, 32)).xz() };
        let rim = [0, 1, -1, 2, -2, 3, -3, 4].into_iter().find_map(|turn| {
            let r = radial(turn as f32 * (PI / 4.)).xz();
            let n = outward * r.x + v2(-outward.y, outward.x) * r.y;
            let k = bed.at(site + n * (spread + half + 1.01 * Bed::PITCH));
            let open = k >= 0 && !bed.cells[k as usize].fixed && distance2(bed.cells[k as usize].site - site) > sq(spread);
            open.then_some(k)
        });
        let Some(rim) = rim else { continue };
        // Once the loose cover yields, pay for each newly exposed
        // band at its own pressure. A thin soft cap cannot carry a
        // strike straight through the compacted material underneath it.
        let col = &mut bed.cells[id as usize];
        let mut local = min(work, budget * 2. * near * col.area / (PI * sq(spread)));
        let mut limit = col.units(0.074);
        let mut material = Mix::default();
        while local > 0. && limit > 0 {
            let layer = col.bearing();
            if layer.amount == 0 || pressure <= layer.pressure { break; }
            let cost = layer.pressure / (1. - layer.pressure / pressure);
            let n = limit.min(layer.amount).min((local as f64 * CUBIC_METRE / cost as f64) as Units);
            if n == 0 { break; }
            material += col.extract(n);
            let spent = (n as f64 / CUBIC_METRE) as f32 * cost;
            work -= spent;
            local -= spent;
            limit -= n;
        }
        let moved = material.volume();
        if moved == 0 { continue; }
        total += moved;
        bed.touch(id);
        bed.deposit(rim, &material);
    }
    total
}
