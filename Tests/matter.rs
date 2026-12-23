use hewn::tool::*;

fn check_mix() {
    let mut m = Mix::of([100001, 122823, 5454613, 17, 90210]);
    let initial = m.clone();
    let mut removed = Mix::default();
    let mut r = RNG::new(32);
    while m.volume() > 0 {
        let n = (r.pick(3000) as Units + 1).min(m.volume());
        let sample = m.take(n);
        assert!(sample.volume() == n);
        removed += &sample;
        assert!(&m + &removed == initial);
    }
}
fn check_geometry(bed: &Bed) {
    let (mut area, mut irregular) = (0., 0);
    for (id, c) in bed.cells.iter().enumerate() {
        let id = id as i32;
        area += c.area as f64;
        if c.count != 4 { irregular += 1; }
        assert!(bed.at(c.site) == id);
        let rims = bed.rims.of(c);
        let mut left = rims.last().unwrap();
        for b in rims {
            let a = left.p;
            let centroid = (c.site + a + b.p) / 3.;
            assert!(bed.at(centroid) == id);
            let measured = bed.sample(id, centroid);
            let expected = (c.elevation() + bed.rim_height(c, left) + bed.rim_height(c, b)) / 3.;
            if distance(a, b.p) > 0.00008 { assert!((measured - expected).abs() < 0.0003); }
            if b.other >= 0 && distance(a, b.p) > 0.00002 {
                let other = bed.rims.of(&bed.cells[b.other as usize]);
                assert!(other.iter().any(|q| q.other == id && distance(q.p, a) < 0.00005));
            }
            left = b;
        }
    }
    assert!((area - (Bed::X1 - Bed::X0) as f64 * (Bed::Z1 - Bed::Z0) as f64).abs() < 0.0005);
    if bed.style == BedStyle::Voronoi { assert!(irregular as f32 > Bed::COUNT as f32 * 0.74); }
    print!("footprint {area:.6} m2, {irregular} irregular, ");
}
fn check_stroke(method: BedStyle) {
    let landscape = Landscape::default();
    let mut bed = Bed::default();
    bed.create(&landscape, method, None);
    print!("Style {}: ", method as i32);
    check_geometry(&bed);
    let total = bed.inventory();
    let mut tool = Shovel::default();
    let z = 3.45;
    let x = landscape.path(z);
    let mut eye = Eye::new(v3(x, landscape.height(x, z) + 1.58, z), 0., -1.02);
    let run = |tool: &mut Shovel, bed: &mut Bed, eye: Eye, frames: i32| {
        for i in 0..frames {
            tool.advance(bed, eye, 1. / 60.);
            if i % 24 == 0 { assert!(total == &bed.inventory() + &tool.inventory()); }
        }
        assert!(total == &bed.inventory() + &tool.inventory());
    };
    assert!(tool.start(&bed, eye));
    let cut = tool.target.xz();
    let id = bed.at(cut);
    let old = bed.sample(id, cut);
    run(&mut tool, &mut bed, eye, 95);
    let hole = old - bed.sample(id, cut);
    assert!(hole > 0.025);
    assert!(tool.load.volume() > LITRE && tool.load.volume() <= tool.capacity);
    print!("{:.3} L, {:.3} kg, cut {:.1} cm, ", tool.load.volume() as f64 / LITRE as f64, tool.load.kg(), hole * 100.);
    eye.yaw = 0.57;
    tool.tipping = true;
    run(&mut tool, &mut bed, eye, 24);
    assert!(!tool.parcels.is_empty());
    assert!(tool.load.volume() > 0);
    run(&mut tool, &mut bed, eye, 136);
    assert!(tool.load.volume() == 0 && tool.parcels.is_empty() && tool.escaped.volume() == 0);
    let (mut rise, mut top) = (0., 0);
    for (j, c) in bed.cells.iter().enumerate() { if c.offset() > rise { rise = c.offset(); top = j; } }
    assert!(rise > 0.025);
    print!("pile {:.1} cm, {} active", rise * 100., bed.active.len());
    eye.look_at(up(bed.cells[top].site, bed.cells[top].elevation()));
    tool.tipping = false;
    run(&mut tool, &mut bed, eye, 25);
    assert!(tool.start(&bed, eye));
    run(&mut tool, &mut bed, eye, 117);
    assert!(tool.load.volume() > 0);
    assert!(bed.cells[top].offset() < rise);
    assert!(total == &bed.inventory() + &tool.inventory());
    println!(", balanced");
}
/// Compare the integrated rendered height change with the amount transferred.
fn rendered_volume(bed: &Bed) -> f64 {
    bed.patches.iter().flat_map(|p| p.mesh.v.chunks_exact(3)).map(|t| {
        let (a, b, c) = (&t[0], &t[1], &t[2]);
        let area = 0.5 * ((b.x - a.x) * (c.z - a.z) - (c.x - a.x) * (b.z - a.z)).abs() as f64;
        area * (a.y as f64 + b.y as f64 + c.y as f64) / 3.
    }).sum()
}
fn check_transfer(method: BedStyle) {
    let mut bed = Bed::default();
    bed.create(&Landscape::default(), method, None);
    let start = rendered_volume(&bed);
    let total = bed.inventory();
    let mut tray = Mix::default();
    let site = v2(0., 3.04); // straddles four mesh patches
    bed.nearby_mut(site, 0.34, |bed, id| {
        let c = &mut bed.cells[id as usize];
        let d = distance(site, c.site);
        if d < 0.27 {
            tray += &c.extract(c.units(0.22 * (1. - sq(d / 0.27))));
            bed.touch(id);
        }
    });
    for _ in 0..160 { bed.settle(); }
    bed.update_meshes();
    let deficit = start - rendered_volume(&bed);
    assert!((deficit - tray.volume() as f64 / CUBIC_METRE).abs() < 1.1e-6);
    assert!(&bed.inventory() + &tray == total);
    assert!(bed.conserved(&tray));
    let mut edited = tray.clone();
    edited.portions[0].start += 1;
    assert!(edited == tray && !bed.conserved(&edited));
    let mut r = RNG::new(124);
    let mut narrow: Option<(i32, f32)> = None;
    bed.nearby(v2(1.4, 4.5), 0.36, |id, c| if narrow.is_none_or(|n| c.area < n.1) { narrow = Some((id, c.area)); });
    let landing = bed.cells[narrow.unwrap().0 as usize].site;
    let mut worst = 0f32;
    for _ in 0..1024 {
        if tray.volume() > 0 { for _ in 0..3 { bed.impact(landing + r.disk() * 0.039, 0.026, tray.take(78500)); } }
        bed.settle();
        bed.nearby(landing, 0.42, |_, c| for k in bed.rims.of(c) {
            worst = max(worst, c.offset() - bed.cells[k.other as usize].offset());
        });
        if tray.volume() == 0 && bed.active.is_empty() { break; }
    }
    bed.update_meshes();
    assert!(tray.volume() == 0);
    assert!(bed.active.is_empty());
    assert!(bed.inventory() == total && bed.conserved(&tray));
    let err = (start - rendered_volume(&bed)).abs() * 1000.;
    println!("  {}: peak neighbour jump {:.2} cm, residual {err:.5} L", method as i32, worst * 100.);
    assert!(worst < 0.16);
    assert!(err < 0.0011);
}
fn repeated() {
    let mut bed = Bed::default();
    let world = Landscape::default();
    bed.create(&world, BedStyle::Joined, None);
    let mut tool = Shovel::default();
    let mut r = RNG::new(831);
    let baseline = bed.inventory();
    for repeat in 0..18 {
        let yaw = r.range(-0.31, 0.31);
        let mut e = Eye::new(v3(0.31, world.height(0.31, 3.5) + 1.58, 3.5), yaw, r.range(-1.36, -0.93));
        tool.tipping = false;
        tool.advance(&mut bed, e, 0.38);
        assert!(tool.start(&bed, e));
        tool.advance(&mut bed, e, 1.26);
        assert!(tool.load.volume() > 0);
        e.yaw = r.range(-1.33, 1.33);
        tool.fling = repeat % 3 == 0;
        tool.tipping = true;
        tool.advance(&mut bed, e, 1.91);
        assert!(tool.load.volume() == 0);
        assert!(baseline == &bed.inventory() + &tool.inventory() && bed.conserved(&tool.inventory()));
    }
    assert!(tool.escaped.volume() == 0);
    // Cross the boundary deliberately. The transfer must stay in the ledger.
    let edge = Bed::X1 - 0.86;
    let mut e = Eye::new(v3(edge, world.height(edge, 3.1) + 1.58, 3.1), 0., -1.15);
    tool.tipping = false;
    tool.advance(&mut bed, e, 0.38);
    assert!(tool.start(&bed, e));
    tool.advance(&mut bed, e, 1.27);
    e.yaw = 1.57;
    tool.fling = true;
    tool.tipping = true;
    tool.advance(&mut bed, e, 2.6);
    assert!(tool.escaped.volume() > 0);
    assert!(baseline == &bed.inventory() + &tool.inventory() && bed.conserved(&tool.inventory()));
    println!("19 strokes including a boundary throw, {:.3} kg crossed edge, balanced", tool.escaped.kg());
}
fn main() {
    check_mix();
    for style in [BedStyle::Shared, BedStyle::Steps, BedStyle::Voronoi, BedStyle::Joined] {
        check_stroke(style);
        check_transfer(style);
    }
    repeated();
}
