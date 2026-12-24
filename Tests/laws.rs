//! Gas, fire and turning things against textbook values.
use engine::burning::*;
use engine::embers::{self, Bed, Breath, Place};
use engine::gas::*;
use engine::math::v3;
use engine::medium::Medium;
use engine::rotation::*;
use std::f64::consts::PI;

fn near(what: &str, got: f64, want: f64, share: f64) {
    println!("  {what}: {got:.5} against {want:.5}");
    assert!((got - want).abs() <= share * want.abs().max(1e-30), "{what}: {got} is not {want}");
}
fn capacity(m: &Mix, t: f64) -> f64 { energy(m, t).1 / total(m) }
fn pure(kind: usize) -> Mix { let mut m = [0.; KINDS]; m[kind] = 1.; m }
/// Air with petrol vapour at a richness.
fn charge(rich: f64) -> Mix { let mut m = AIR; m[FUEL] = rich * AIR[OXYGEN] / OXYGEN_PER_FUEL; let all = total(&m); m.map(|v| v / all) }
fn fill(m: Mix, volume: f64, p: f64, t: f64) -> Space {
    let kg = p * volume / (amount(&m) * t);
    let kg = m.map(|v| v * kg);
    Space { kg, joules: energy(&kg, t).0, volume }
}

fn gases() {
    println!("Heat capacity");
    // JANAF tables, heat capacity at constant volume in J/(kg K).
    near("air at 300 K", capacity(&AIR, 300.), 718., 0.01);
    near("air at 1500 K", capacity(&AIR, 1500.), 924., 0.03);
    near("carbon dioxide at 300 K", capacity(&pure(CARBONIC), 300.), 657., 0.02);
    near("carbon dioxide at 1500 K", capacity(&pure(CARBONIC), 1500.), 1140., 0.03);
    near("steam at 400 K", capacity(&pure(STEAM), 400.), 1440., 0.03);
    near("steam at 1500 K", capacity(&pure(STEAM), 1500.), 2150., 0.05);
    // Reid, Prausnitz and Poling, octane as a gas.
    near("petrol vapour at 300 K", capacity(&pure(FUEL), 300.), 1590., 0.02);
    near("petrol vapour at 1000 K", capacity(&pure(FUEL), 1000.), 3728., 0.02);
    // 5074 kJ a mole at one pressure is 5083 kJ in a closed space.
    near("heat of a kilogram of petrol", heating(1.), 5.0832e6 / 0.114232, 0.001);
    near("air for a kilogram of petrol", OXYGEN_PER_FUEL / AIR[OXYGEN], 15.1, 0.01);
    near("atoms are kept", OXYGEN_PER_FUEL + 1., CARBONIC_PER_FUEL + STEAM_PER_FUEL, 1e-12);
    // C8H18 leaves nine molecules of water.
    near("steam from a kilogram of petrol", STEAM_PER_FUEL, 9. * 0.018015 / 0.114232, 1e-3);

    println!("Squeezing");
    let mut a = fill(AIR, 1e-3, 1e5, 300.);
    let before = a.joules;
    let work = a.stretch(1e-3 / 8.);
    near("eightfold squeeze heats to", a.temperature(), 300. * 8f64.powf(0.39), 0.02);
    near("work turns into heat", -work, a.joules - before, 1e-9);
    let mut b = fill(AIR, 1e-3, 1e5, 300.);
    for i in 1..=4000 { b.stretch(1e-3 * (1. - 0.875 * i as f64 / 4000.)); }
    near("one step does as much as 4000", a.joules, b.joules, 0.01);
    b.stretch(1e-3);
    println!("  back and forth leaves {:.3} J of {before:.1}", b.joules - before);
    assert!((b.joules - before).abs() < 0.02 * work.abs(), "Squeezing and letting go left {:.2} J", b.joules - before);

    println!("Streaming");
    let air = State::of(Medium::EARTH, 300.);
    near("density of the air", air.density, 1.177, 0.005);
    near("choked stream", rush(&air, 0.), 0.04042 * 101325. / 300f64.sqrt(), 0.005);
    near("sound of air in the hole", speed(&air, 0.), (1.4f64 * 287. * 250.).sqrt(), 0.01);
    let (mut x, mut y) = (fill(AIR, 1e-3, 5e5, 400.), fill(AIR, 3e-3, 1e5, 300.));
    let (kg, joules) = (total(&x.kg) + total(&y.kg), x.joules + y.joules);
    for _ in 0..40000 { flow(&mut x, &mut y, 2e-5, 2e-5); }
    near("pressures level out", x.pressure(), y.pressure(), 1e-4);
    near("mass is kept", total(&x.kg) + total(&y.kg), kg, 1e-12);
    near("energy is kept", x.joules + y.joules, joules, 1e-12);
    // The stream may not swing back and forth around the balance.
    let (mut p, mut q, mut turns, mut last) = (fill(AIR, 1e-4, 1.4e5, 300.), fill(AIR, 1e-4, 1e5, 300.), 0, 0.);
    for _ in 0..2000 { let s = flow(&mut p, &mut q, 1e-3, 1e-4).kg; if s * last < 0. { turns += 1; } last = s; }
    assert!(turns <= 1, "The stream changed sides {turns} times");
    let mut void = fill(AIR, 1e-3, 1e5, 300.);
    let space = State::of(Medium::VACUUM, 300.);
    for _ in 0..200000 { vent(&mut void, &space, 1e-4, 1e-4); }
    println!("  a vessel open to a vacuum keeps {:.2e} Pa", void.pressure());
    assert!(void.pressure() < 1.);
    assert_eq!(vent(&mut void, &space, 1e-4, 1e-4).kg.min(0.), 0., "Air came out of a vacuum");
    // However long it leaks, the last of the gas keeps some warmth, and every joule is on one side or the other.
    let mut leaking = fill(AIR, 1e-3, 1e5, 300.);
    let (all, mut gone, mut coldest) = (leaking.joules, 0., 300f64);
    for _ in 0..20000 {
        gone += vent(&mut leaking, &space, 1e-4, 1e-4).joules;
        coldest = coldest.min(leaking.temperature());
        assert!(leaking.joules >= energy(&leaking.kg, COLDEST).0 * (1. - 1e-9), "{:.2e} J in {:.2e} kg", leaking.joules, total(&leaking.kg));
    }
    println!("  what stays behind cools to {coldest:.0} K");
    near("energy of a long leak", gone + leaking.joules, all, 1e-9);
    assert!(coldest == COLDEST);
    // A vessel that tears open all at once cools as it empties, like any other.
    let mut torn = fill(AIR, 1e-3, 4e6, 2600.);
    let (all, first) = (total(&torn.kg), torn.joules - energy(&torn.kg, 20.).0);
    let mut hot = torn.temperature();
    for _ in 0..12 {
        vent(&mut torn, &space, 9e-3, 5e-5);
        let t = torn.temperature();
        let kept = total(&torn.kg) / all;
        assert!(t <= hot + 1e-6 && torn.joules >= energy(&torn.kg, 20.).0, "Venting left {:.2} J of {first:.0} at {t:.0} K", torn.joules);
        // What stays has done work on what left: colder with the power of what is left.
        if kept > 0.02 { near("temperature of what stays", t / 2600., kept.powf(0.30), 0.12); }
        hot = t;
    }
    // Gas so thin that a wall could heat it a thousand times over just takes on its temperature.
    let mut thin = fill(AIR, 1e-3, 0.5, 300.);
    let (before, kelvin) = (thin.joules, 600.);
    let heat = thin.soak(300., kelvin, 5., 1.);
    near("thin gas takes on the heat of the wall", thin.temperature(), kelvin, 1e-6);
    near("and no more than that", before - heat, thin.joules, 1e-12);
    assert_eq!(Space { volume: 1e-3, ..Space::default() }.soak(300., 600., 5., 1.), 0., "Nothing took up heat");
}

fn flames() {
    println!("Fire");
    // Complete burning at one pressure from 298 K, without dissociation.
    let mix = charge(1.);
    let mut g = Space { kg: mix, joules: energy(&mix, ROOM).0, volume: 1. };
    let warm = g.joules + amount(&g.kg) * ROOM;
    g.burn(1.);
    assert!(g.kg[FUEL] < 1e-12 && g.kg[OXYGEN] < 1e-9);
    let (mut low, mut high) = (1000., 4000.);
    while high - low > 0.01 { let t = 0.5 * (low + high); if energy(&g.kg, t).0 + amount(&g.kg) * t < warm { low = t } else { high = t } }
    near("flame temperature at one pressure", low, 2411., 0.02);
    near("smooth flame in cold gas", flame_speed(&charge(1.1), 298., 101325.), 0.30, 0.05);
    assert_eq!(flame_speed(&charge(0.4), 298., 101325.), 0.);
    assert_eq!(flame_speed(&charge(3.), 298., 101325.), 0.);

    let drum = Drum { radius: 0.0525, low: 0., high: 0.035 };
    let (v, a) = drum.ball(v3(0., 0.017, 0.), 0.015);
    near("volume of a ball", v, 4. / 3. * PI * 0.015f64.powi(3), 0.005);
    near("surface of a ball", a, 4. * PI * 0.015 * 0.015, 1e-9);
    near("a ball that fills the drum", drum.ball(v3(-0.046, 0.01, 0.), 1.).0, PI * 0.0525 * 0.0525 * 0.035, 1e-9);
    // Slope of the volume is the surface, also where the walls cut the ball.
    for r in [0.02, 0.04, 0.07, 0.09] {
        let c = v3(-0.046, 0.01, 0.);
        let slope = (drum.ball(c, r + 1e-4).0 - drum.ball(c, r - 1e-4).0) / 2e-4;
        near("surface against the growth of the volume", drum.ball(c, r).1, slope, 0.02);
    }

    let burn = |rich: f64, dt: f64| {
        let volume = PI * drum.radius * drum.radius * drum.high;
        let mut g = fill(charge(rich), volume, 5e5, 550.);
        let (start, joules, fuel) = (g.pressure(), g.joules, g.kg[FUEL]);
        let mut f = Flame::spark(&g, v3(-0.046, 0.01, 0.)).expect("A good mixture lights");
        let (mut t, mut last) = (0., 0.);
        while f.lit && t < 0.2 { f.advance(&mut g, &drum, 1., dt); t += dt; assert!(f.radius >= last - 1e-5); last = f.radius; }
        assert!((g.joules - joules).abs() < 1e-9 * joules.abs(), "Fire made energy");
        println!("  richness {rich}: {:.1} ms, {:.1} bar to {:.1} bar, {:.0} K, front reached {:.0} mm, {:.1} % of the fuel left", t * 1e3, start / 1e5, g.pressure() / 1e5, g.temperature(), f.radius * 1e3, 100. * g.kg[FUEL] / fuel);
        (t, g, fuel)
    };
    let (t, g, fuel) = burn(1., 2e-5);
    assert!((0.004..0.06).contains(&t) && g.kg[FUEL] < 0.02 * fuel);
    near("half the step burns as long", burn(1., 1e-5).0, t, 0.03);
    // Gas hotter than any petrol flame burns too.
    let mut g = fill(charge(1.), 1e-4, 5e5, 3300.);
    let mut f = Flame::spark(&g, v3(0., 0.01, 0.)).unwrap();
    for _ in 0..400 { f.advance(&mut g, &drum, 1., 2e-5); let z = f.zones(&g); assert!(z.burnt >= g.temperature() - 1e-6 && z.burnt.is_finite()); }
    let (_, g, fuel) = burn(1.5, 2e-5);
    assert!(g.kg[FUEL] > 0.25 * fuel && g.kg[OXYGEN] < 0.04 * AIR[OXYGEN] * total(&g.kg), "A rich mixture has to run out of oxygen");
    assert!(Flame::spark(&fill(AIR, 1e-3, 1e5, 300.), v3(0., 0., 0.)).is_none(), "Air alone burned");
    assert!(Flame::spark(&fill(charge(1.), 1e-3, 500., 300.), v3(0., 0., 0.)).is_none(), "Near vacuum burned");
}

fn turning() {
    println!("Turning");
    let c = Crank { throw: 0.06, rod: 0.24 };
    for a in [0.3, 1.1, 2., 3., 4.4, 6.] {
        let h = 1e-5;
        let (m, p) = (c.slide(a - h), c.slide(a + h));
        assert!((c.slide(a).1 - (p.0 - m.0) / (2. * h)).abs() < 1e-8 && (c.slide(a).2 - (p.1 - m.1) / (2. * h)).abs() < 1e-7);
        let f = c.felt(1.4, a);
        assert!((f.1 - (c.felt(1.4, a + h).0 - c.felt(1.4, a - h).0) / (2. * h)).abs() < 1e-7);
    }
    near("stroke", c.slide(0.).0 - c.slide(PI).0, 0.12, 1e-12);
    // A crank that spins freely with a heavy piston keeps its energy.
    let own = 0.05;
    let mut s = Shaft { speed: 20., ..Shaft::new(own) };
    let all = |s: &Shaft| 0.5 * (own + c.felt(1.4, s.angle).0) * s.speed * s.speed;
    let (first, dt) = (all(&s), 2e-5);
    for _ in 0..200000 {
        let (m, d) = c.felt(1.4, s.angle);
        s.inertia = own + m;
        let t = -0.5 * d * s.speed * s.speed;
        s.turn(t, dt);
    }
    println!("  {:.0} turns", s.angle / (2. * PI));
    near("energy of a free crank", all(&s), first, 0.005);

    let (mut a, mut b) = (Shaft { speed: 30., ..Shaft::new(4.) }, Shaft::new(1.));
    let (spin, start, mut heat) = (a.inertia * a.speed + b.inertia * b.speed, a.energy() + b.energy(), 0.);
    for _ in 0..40000 { heat += clutch(&mut a, &mut b, 40., 5e-5); }
    near("a clutch brings both to one speed", a.speed, b.speed, 1e-9);
    near("spin is kept", a.inertia * a.speed + b.inertia * b.speed, spin, 1e-9);
    near("lost motion is heat", heat, start - a.energy() - b.energy(), 1e-9);
    // It holds against less than it can carry, and slips under more.
    let slip = |load: f64| {
        let (mut a, mut b) = (Shaft { speed: 10., ..Shaft::new(4.) }, Shaft { speed: 10., ..Shaft::new(4.) });
        for _ in 0..20000 { a.turn(load, 5e-5); b.turn(-load, 5e-5); clutch(&mut a, &mut b, 40., 5e-5); }
        a.speed - b.speed
    };
    assert!(slip(39.).abs() < 1e-9 && slip(45.) > 1., "{} {}", slip(39.), slip(45.));
    let mut held = Shaft { speed: 5., ..Shaft::new(2.) };
    for _ in 0..20000 { drag(&mut held, 30., 5e-5); }
    assert_eq!(held.speed, 0., "A brake turned the shaft back");

    let cam = Cam::between(1., 3., 0.009);
    assert!(cam.at(1.) < 1e-12 && cam.at(3.) < 1e-12 && cam.at(5.) == 0. && (cam.at(2.) - 0.009).abs() < 1e-12 && (cam.at(2. + 4. * PI) - 0.009).abs() < 1e-12);
    let mut g = Governor { speed: 30., droop: 0.1, lag: 0.1, open: 1. };
    for _ in 0..20000 { g.advance(33., 1e-4); }
    assert!(g.open < 0.01);
    for _ in 0..20000 { g.advance(27., 1e-4); }
    assert!(g.open > 0.99);

    let mut rope = Rope { stiffness: 2e5, strength: 2e4, damping: 0.08, slack: 7., parted: false };
    let (mut y, mut v, dt) = (7f64, 0f64, 1e-4);
    for _ in 0..200000 { let f = rope.pull(y, v, 250.); v += (9.81 - f / 250.) * dt; y += v * dt; }
    near("a rope carries its load", rope.pull(y, v, 250.), 250. * 9.81, 1e-3);
    assert_eq!(rope.pull(6.9, -3., 250.), 0., "A rope pushed");
    rope.pull(8., 0., 250.);
    assert!(rope.parted && rope.pull(7.5, 0., 250.) == 0.);
}

/// Straw clay around a shaft as wide as a hand is long.
const CLAY: embers::Shaft = embers::Shaft { foot: 0.093, mouth: 0.063, height: 0.22, wall: 0.04, density: 1200., capacity: 1000., conduction: 0.3, pipe: 0.0125, lump: 0.025, grain: 0.0015 };
fn yard() -> Place { Place { air: State::of(Medium::EARTH, 293.15), wind: 0.5, pull: 9.81, sees: 293.15 } }
/// Seconds of blowing until this share of the ore is iron, and everything that
/// went in and out.
fn smelt(bed: &mut Bed, shaft: &embers::Shaft, blast: f64, share: f64, dt: f64) -> (f64, Breath) {
    let (mut t, mut all) = (0., Breath::default());
    while t < 4. * 3600. && (share == 0. || bed.share() < share) && bed.lit { all += bed.breathe(shaft, &yard(), blast, dt); t += dt; }
    (t, all)
}
fn coals() {
    println!("Glowing coal");
    // 283.0 kJ for a mole of monoxide at one pressure.
    near("a flame of monoxide", embers::flame(1.), 283.0e3 / 0.02801, 0.003);
    near("iron in hematite", embers::METAL, 0.6994, 1e-3);
    // A model of 22 layers, with gas that streams up through sinking coal.
    let thin = embers::Shaft { wall: 0.0175, density: 1800., conduction: 0.9, ..CLAY };
    for (litres, layers) in [(30., 615.), (120., 942.), (210., 1080.), (450., 1279.)] {
        let mut b = Bed { waiting: [50., 0., 0.], lit: true, ..Bed::cold(293.15) };
        for _ in 0..3600 { b.breathe(&thin, &yard(), litres / 6e4, 1.); }
        near(&format!("bed blown with {litres} l a minute, in C"), b.kelvin - 273.15, layers, 0.03);
    }
    let blast = 0.0069;
    let fire = |ore: f64| Bed { waiting: [4., 0.6 * ore, 0.4 * ore], lit: true, ..Bed::cold(293.15) };
    // From cold to a finished smelt nothing gets lost.
    let mut bed = fire(1.);
    let (t, all) = smelt(&mut bed, &CLAY, blast, 0.9, 0.25);
    let solid = bed.waiting.iter().sum::<f64>() + bed.coal + bed.ore + bed.rock + bed.iron();
    println!("  1 kg of ore and rock: {:.1} min, {:.0} g of coal, {:.0} g of iron, bed at {:.0} C", t / 60., 1e3 * all.coal, 1e3 * bed.iron(), bed.kelvin - 273.15);
    near("mass", solid + total(&all.gas), 5. + all.air, 1e-9);
    near("oxygen of the ore", all.oxygen, (1. - embers::METAL) * bed.freed, 1e-9);
    near("energy", bed.energy(&CLAY) + all.carried + all.skin + all.mouth, Bed::cold(293.15).energy(&CLAY) + all.brought, 1e-6);
    assert!((400. ..800.).contains(&t) && (0.6..1.3).contains(&all.coal), "{t:.0} s and {:.2} kg", all.coal);
    // Hot cinder brings its heat along, and what shines goes to the walls around.
    {
        let mut hot = Bed { spare: 4e5, ..fire(1.) };
        let place = Place { sees: 260., ..yard() };
        let (start, mut all, mut t) = (hot.energy(&CLAY) + hot.spare, Breath::default(), 0.);
        while hot.share() < 0.9 { all += hot.breathe(&CLAY, &place, blast, 0.25); t += 0.25; }
        println!("  with 400 kJ in the charge {:.1} min and {:.0} g. {:.0} kJ leave it from the skin and the heap, {:.0} of them shine, {:.0} still wait", t / 60., 1e3 * all.coal, 1e-3 * all.skin, 1e-3 * all.shine, 1e-3 * hot.spare);
        let fresh = 4. - hot.waiting[0];
        near("energy with a hot charge", hot.energy(&CLAY) + hot.spare + all.carried + all.skin + all.mouth, start + all.brought - (4e5 - hot.spare) , 1e-6);
        assert!(fresh > 0. && hot.spare < 0.2 * 4e5);
        // Without the heap, about half of what the clay gives off is light.
        let skin = Bed { spare: 0., ..hot }.breathe(&CLAY, &place, blast, 0.25);
        println!("  {:.0} % of what leaves the clay shines", 100. * skin.shine / skin.skin);
        assert!((0.25..0.75).contains(&(skin.shine / skin.skin)));
    }
    // Cold coal in a hot room takes its warmth from there, and only once.
    let warm = 393.15;
    let place = Place { air: State::of(Medium::EARTH, warm), sees: warm, ..yard() };
    let mut b = Bed::cold(warm);
    b.lay([3., 0.5, 0.5], 293.15);
    let mut took = 0.;
    for _ in 0..40000 { let o = b.breathe(&CLAY, &place, 0., 10.); took -= o.skin + o.mouth; }
    near("joules that cold coal and ore take from a hot room", took, (3. * 1600. + 900.) * 100., 2e-3);
    near("the heap ends as warm as the room", b.heaped(), warm, 1e-3);
    // Gas analyses of real furnaces, and their air for a gram of coal.
    let moles: f64 = (0..KINDS).map(|k| all.gas[k] / molar(k)).sum();
    let (monoxide, litres) = (all.gas[MONOXIDE] / molar(MONOXIDE) / moles, all.air / 1.204 / all.coal);
    println!("  the gas holds {:.0} % of monoxide, and {litres:.1} l of air went for a gram of coal", 100. * monoxide);
    assert!((0.18..0.32).contains(&monoxide) && (3.4..5.).contains(&litres));
    // The length of a step doesn't matter.
    for dt in [0.05, 1., 5.] { near(&format!("minutes in steps of {dt} s"), smelt(&mut fire(1.), &CLAY, blast, 0.9, dt).0 / 60., t / 60., 0.02); }
    let second = smelt(&mut Bed { waiting: [4., 0.6, 0.4], ore: 0., rock: 0., freed: 0., ..bed }, &CLAY, blast, 0.9, 0.25);
    let double = smelt(&mut fire(2.), &CLAY, blast, 0.9, 0.25);
    println!("  once warm {:.1} min and {:.0} g, 2 kg {:.1} min and {:.0} g", second.0 / 60., 1e3 * second.1.coal, double.0 / 60., 1e3 * double.1.coal);
    assert!(second.0 < 0.9 * t && double.0 > 1.2 * t && double.0 < 2. * t);
    // Fist-sized ore is hardly touched in that time.
    let mut coarse = fire(1.);
    for _ in 0..(4. * t) as usize { coarse.breathe(&embers::Shaft { grain: 0.03, ..CLAY }, &yard(), blast, 0.25); }
    println!("  lumps of 3 cm are {:.0} % iron by then", 100. * coarse.share());
    assert!(coarse.share() < 0.15);
    // A kindled fire lives on its own draught. Here that is far from smelting.
    let mut idle = Bed { coal: 0.9, waiting: [3.1, 0.6, 0.4], kelvin: 700., ..fire(1.) };
    for _ in 0..3600 { idle.breathe(&CLAY, &yard(), 0., 1.); }
    println!("  after an hour without bellows the bed has {:.0} C and {:.0} g of coal are gone", idle.kelvin - 273.15, 1e3 * (4. - idle.fuel()));
    assert!(idle.lit && idle.freed < 0.01 && (600. ..1000.).contains(&idle.kelvin) && idle.fuel() > 3.6);
    // It goes out without air, in used air, and where nothing makes hot gas rise.
    for (what, place, blast) in [("no air", Place { air: State::of(Medium::VACUUM, 293.15), ..yard() }, blast), ("no weight", Place { pull: 0., ..yard() }, 0.),
        ("used air", Place { air: State { mix: pure(CARBONIC), ..yard().air }, ..yard() }, blast)] {
        let mut b = Bed { lit: true, coal: 0.9, kelvin: 1200., wall: 800., ..Bed::default() };
        b.breathe(&CLAY, &place, blast, 1.);
        assert!(!b.lit && b.coal == 0.9, "It burns with {what}");
    }
    let mut out = Bed { waiting: [0.02, 0., 0.], lit: true, ..Bed::cold(293.15) };
    let gone = smelt(&mut out, &CLAY, blast, 0., 0.25).1.coal;
    assert!(!out.lit && out.fuel().abs() < 1e-12 && (gone - 0.02).abs() < 1e-12, "{gone}");
    for _ in 0..40 { out.breathe(&CLAY, &yard(), blast, 3600.); }
    near("a dead furnace ends as warm as the air", out.kelvin, 293.15, 1e-3);
    // Iron in the embers takes from the bed what it gains.
    let mut b = Bed { lit: true, coal: 0.9, kelvin: 1400., wall: 800., ..Bed::default() };
    let (before, iron) = (b.capacity() * b.kelvin, 0.4 * 650.);
    let mut k = 293.;
    for _ in 0..480 { k = b.warm(k, iron, 0.008, 0.25); }
    println!("  400 g of iron reach {:.0} C in two minutes", k - 273.15);
    near("heat of both", b.capacity() * b.kelvin + iron * k, before + iron * 293., 1e-9);
    assert!(k > 1000. && k < b.kelvin);
}
fn main() { gases(); flames(); turning(); coals(); println!("ok"); }
