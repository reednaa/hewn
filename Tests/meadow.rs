use hewn::meadow::*;

fn main() {
    let mut bed = Bed::default();
    bed.create(&Landscape::default(), BedStyle::Joined, None);
    for c in bed.cells.iter_mut() { c.base = 0.; }
    for r in bed.rims.iter_mut() { r.y = 0.; }
    let mut m = Meadow::default();
    // A level calibration strip. The camera advances in fixed distance steps.
    for i in -24..=24 { for j in 0..127 {
        assert!(m.plant(&bed, v2(0.025 * i as f32, 1.6 + j as f32 * 0.025), V2::ZERO, v2(0.012, 0.), 0.32, 0x87b52f));
        m.stems.last_mut().unwrap().bend = 0.;
    } }
    let all = m.total();
    m.mower.equipped = true;
    let pass = |m: &mut Meadow, height: f32, powered: bool| {
        m.mower.primed = false;
        m.mower.powered = powered;
        m.mower.speed = if powered { Mower::SPEED } else { 0. };
        m.mower.clearance = height;
        let before = m.cuts;
        let mut eye = Eye::new(v3(0., 1.58, 6.38), 0., -1.02);
        for j in 0..=400 {
            eye.p.z = 6.38 - 0.01 * j as f32;
            m.advance_bed(&bed, eye, 1. / 120.);
            if j % 30 == 0 { assert!(m.total() == all); }
        }
        m.mower.powered = false;
        m.advance_bed(&bed, eye, 0.95);
        assert!(m.airborne.is_empty());
        assert!(m.outside.is_empty() && m.conserved());
        assert!(m.total() == all);
        println!("  {:.1} cm, power {}: {} more cuts, {:.1} g rooted, {:.1} g settled", height * 100., powered as i32,
            m.cuts - before, m.standing() as f64 * 1.0e-6, (all - m.standing()) as f64 * 1.0e-6);
        m.cuts - before
    };
    assert!(pass(&mut m, 0.125, false) == 0);
    let first = pass(&mut m, 0.125, true);
    assert!(first > 3500);
    let mut missed = 0;
    for (b, &kept) in m.stems.iter().zip(&m.retained) {
        let h = b.base.y + b.base.w * kept;
        if b.base.x.abs() < 0.355 {
            // Sever the junction nearest the cutting plane. The two
            // jittered sites place it within one cell of that plane.
            let expected = b.interface_at((0.125 - b.base.y) / b.base.w);
            if kept != expected || (h - 0.125).abs() > b.base.w / b.cells() as f32 { missed += 1; }
        }
        if b.base.x.abs() > 0.397 { assert!(kept == 1.); }
    }
    assert!(missed == 0);
    assert!(pass(&mut m, 0.125, true) == 0);
    assert!(pass(&mut m, 0.2, true) == 0);
    assert!(pass(&mut m, 0.062, true) == first);
    // From rest the motor needs a moment, and without it the blade runs down.
    let turn = |m: &mut Meadow, powered: bool, seconds: f64| {
        (m.mower.powered, m.mower.primed) = (powered, false);
        for _ in 0..(seconds * 120.) as i32 { m.advance_bed(&bed, Eye::new(v3(0., 1.58, 40.), 0., -1.02), 1. / 120.); }
        m.mower.speed
    };
    m.mower.speed = 0.;
    let (soon, full) = (turn(&mut m, true, 0.1), turn(&mut m, true, 3.));
    let (less, still) = (turn(&mut m, false, 1.), turn(&mut m, false, 200.));
    println!("  the blade reaches {soon:.1} rad/s in 0.1 s and {full:.1} in the end, {less:.1} a second after the motor stops");
    assert!(0. < soon && soon < 0.5 * Mower::SPEED && (full / Mower::SPEED - 1.).abs() < 0.01 && less < full && still == 0.);
    let clip = m.settled[0];
    m.settled[0].source = m.settled[1].source;
    assert!(!m.conserved());
    m.settled[0] = clip;
    m.outside.push(clip);
    m.settled.remove(0);
    assert!(m.total() == all && m.conserved());
    println!("  {} blades, {} landed clippings, mass conserved to the microgram", m.stems.len(), m.settled.len());
}
