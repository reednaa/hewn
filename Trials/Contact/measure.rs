use hewn::exhibit::*;
use std::collections::BTreeSet;

fn join<T>(rows: impl IntoIterator<Item = T>, text: impl FnMut(T) -> String) -> String { rows.into_iter().map(text).collect::<Vec<_>>().join(",") }
/// Repeat the first camera's input trace. Export measurements directly from
/// the solved crown and soil, with no changes to the simulation or renderer.
fn main() {
    let mut w = Box::new(World::new());
    w.style = BedStyle::Joined;
    w.build(None).unwrap();
    let mut e = Exhibit::default();
    let initial = w.bed.inventory();
    let mut edited = BTreeSet::new();
    let (mut first, mut last) = (-1, -1);
    print!("{{\"frames\":[");
    const FRAMES: i32 = 628;
    for i in 0..FRAMES {
        e.animate(&mut w, "cutaway", i as f32 / (FRAMES - 1) as f32, 1. / 60.).unwrap();
        if e.release_time < 0. { continue; }
        if first < 0 { first = i; }
        let (b, f) = (&w.bed, &w.forest);
        let torn = f.debris.chips.iter().filter(|c| c.foliage).count();
        let mineral: i64 = w.stone_damage.rocks.iter().map(|r| r.milligrams).sum();
        let litres = f.landing.displaced as f64 / LITRE as f64;
        print!("{}{{\"i\":{i},\"soil\":{litres:.6},\"detached\":{torn},\"damage\":{},\"breaks\":{},\"peak\":{:.3},\"stone\":{:.3},\"bed\":[",
            if i > first { "," } else { "" }, f.landing.stone_atoms, f.landing.branch_breaks, f.landing.peak_stone, mineral as f64 * 0.001);
        let changed: Vec<_> = b.cells.iter().enumerate().filter(|(_, c)| c.volume() != c.initial).collect();
        assert!(changed.iter().map(|(_, c)| c.volume() - c.initial).sum::<Units>() == 0);
        if last < 0 && !changed.is_empty() { last = i; }
        edited.extend(changed.iter().map(|c| c.0));
        print!("{}],\"wood\":[", join(&changed, |(id, c)| format!("[{id},{:.4}]", c.offset() * 1000.)));
        let (mut bend, mut below, mut close) = (0f32, 0, 0);
        let (mut touching, mut limbs) = (Vec::new(), Vec::new());
        for d in f.wood.iter().filter(|d| d.shape.tree_id == f.trees[e.id as usize].shape.tree_id) {
            let mut m = Mesh::default();
            d.submit(&mut m);
            for (limb, l) in d.shape.limbs.iter().enumerate() {
                if l.role != TreeRole::Foliage {
                    let (a, q) = (d.point(limb as i32, l.a), d.point(limb as i32, l.b));
                    limbs.push(format!("[{:.4},{:.4},{:.4},{:.4},{:.4}]", a.x, a.z, q.x, q.z, l.r0 + l.r1));
                    continue;
                }
                for k in l.first as usize..(l.first + l.count) as usize {
                    if m.v[k].attrs & 255 != LEAF { continue; }
                    let p = m.v[k].pos();
                    bend = max(bend, distance(d.pose.point(d.shape.v[k].pos()), p));
                    let gap = p.y - wood_support(&*w, p.x, p.z);
                    below += (gap < -0.001) as i32;
                    if gap.abs() < 0.005 { close += 1; touching.push((p.x, p.z)); }
                }
            }
        }
        touching.sort_unstable_by(|a, b| a.partial_cmp(b).unwrap());
        touching.dedup();
        print!("{}],\"near\":[{}],\"bend\":{bend:.5},\"below\":{below}}}", limbs.join(","), join(&touching, |p| format!("[{:.4},{:.4}]", p.0, p.1)));
        if i % 20 == 0 || i == FRAMES - 1 {
            eprintln!("frame {i}  {} cells, {litres:.4} L, bend {bend:.3}m, near {close}, below {below}, torn {torn}", edited.len());
        }
    }
    let b = &w.bed;
    assert!(!edited.is_empty() && initial == b.inventory() && b.conserved(&Mix::default()));
    let (mut lo, mut hi) = (V2::splat(1.0e5), V2::splat(-1.0e5));
    let cells = join(&edited, |&id| {
        let rims = b.rims.of(&b.cells[id]);
        for r in rims { lo = vmin(lo, r.p); hi = vmax(hi, r.p); }
        format!("\"{id}\":[{}]", join(rims, |r| format!("[{:.5},{:.5}]", r.p.x, r.p.y)))
    });
    let impact = w.forest.landing.point;
    let rock = join(w.stone_damage.rocks.iter().flat_map(|r| r.original.v.chunks_exact(3)),
        |t| format!("[{:.4},{:.4},{:.4},{:.4},{:.4},{:.4}]", t[0].x, t[0].z, t[1].x, t[1].z, t[2].x, t[2].z));
    println!("],\"cells\":{{{cells}}},\"impact\":[{:.5},{:.5}],\"rock\":[{rock}],\"bounds\":[{:.6},{:.6},{:.6},{:.6}],\"first\":{last}}}",
        impact.x, impact.z, lo.x, hi.x, lo.y, hi.y);
    eprintln!("extent {:.6} {:.6} {:.6} {:.6}, first change {last}", lo.x, hi.x, lo.y, hi.y);
}
