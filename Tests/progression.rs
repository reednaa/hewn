//! From a boulder to a large pick, from sticks to a door and from ore to iron.
use hewn::field_run::*;
use hewn::handcraft::{self, Carving};
use hewn::industry::Bloomery;
use hewn::interface::Interface;
use hewn::stone_damage::{StoneDamage, StoneDriver, StoneStrike, StoneWorld};

/// A squared block with vertical sides, on its own.
struct Block { props: Mesh, debris: WoodDebris, supports: Vec<V2>, damage: StoneDamage }
impl TimberWorld for Block {
    fn ground(&self, _: f32, _: f32) -> f32 { -1. }
    fn anchor_shift(&self, anchor: u32) -> f32 { support_shift(Some(&[1]), &self.supports, &[], anchor) }
}
impl StoneWorld for Block {
    fn scene(&self) -> i32 { 17 }
    fn stone_parts(&mut self) -> (&mut StoneDamage, &mut Mesh, &mut WoodDebris) { (&mut self.damage, &mut self.props, &mut self.debris) }
}
impl Block {
    fn new() -> Block {
        let mut w = Block { props: Mesh::default(), debris: WoodDebris::default(), supports: vec![V2::ZERO], damage: StoneDamage::default() };
        w.props.cuboid(V3::ZERO, X * 0.5, Y * 0.35, Z * 0.5, 0x888888, STONE);
        w
    }
    /// Strike down on the top face, `back` metres from the side at +X.
    fn blow(&mut self, back: f32, joules: f32, area: f32) -> i32 {
        let hit = StoneStrike { point: v3(0.5 - back, 0.35, 0.03), motion: -Y, energy: joules, area, driver: StoneDriver::Pick, ..Default::default() };
        let before = self.damage.rocks.iter().map(|r| r.milligrams).sum::<i64>();
        StoneDamage::strike(self, &hit);
        for _ in 0..4000 {
            if !self.damage.rocks.iter().any(|r| r.propagating()) { break; }
            StoneDamage::advance(self);
        }
        (self.damage.rocks.iter().map(|r| r.milligrams).sum::<i64>() - before) as i32 / 1000
    }
    /// Blows until something heavier than `grams` comes away, and its mass.
    fn work(back: f32, joules: f32, area: f32, grams: i32) -> Option<(i32, i32)> {
        let mut w = Block::new();
        let found = (1..=12).find_map(|n| Some((n, w.blow(back, joules, area))).filter(|f| f.1 > grams));
        // A rock that no blow has marked is not recorded.
        if let Some(r) = w.damage.rocks.first() {
            assert_eq!(r.milligrams + r.remaining(), r.original_milligrams);
            assert_eq!(w.debris.chips.iter().map(|c| c.milligrams as i64).sum::<i64>(), r.milligrams);
        }
        found
    }
}
const HAMMER: f32 = 0.0018;
fn edges() {
    let (blows, grams) = Block::work(0.11, 140., HAMMER, 1000).expect("a large flake from an edge");
    println!("11 cm from the edge: {grams} g in {blows} blows");
    assert!(grams > 5000 && (2..=10).contains(&blows));
    let (_, thin) = Block::work(0.04, 140., HAMMER, 60).expect("a small flake from an edge");
    println!("4 cm from the edge: {thin} g");
    assert!(thin * 5 < grams, "platform depth sets the size of a flake");
    assert!(Block::work(0.32, 140., HAMMER, 400).is_none(), "no flake runs out through the middle of a block");
    assert!(Block::work(0.11, 140., 0.00002, 400).is_none(), "a point cannot drive a broad flake");
    let light = Block::work(0.11, 45., HAMMER, 1000);
    println!("With 45 J: {light:?}");
    assert!(light.is_none_or(|l| l.0 > blows), "a light hammer needs more blows");
}
fn lengthwise() {
    let mut m = Mesh::default();
    let f = shaping::along_ref(v3(3., 1., 2.), unit(v3(0.4, 0.3, 0.8)), X);
    m.cuboid(f.origin, f.x * 0.05, f.y * 0.2, f.z * 0.02, 0, STONE);
    let mut out = Mesh::default();
    shaping::rigid(&mut out, &m, &shaping::lengthwise(&m));
    let size = shaping::bounds(&out).size();
    assert!((size.x - 0.1).abs() < 0.004 && (size.y - 0.4).abs() < 0.004 && (size.z - 0.04).abs() < 0.004, "{size:?}");
    assert!((shaping::volume_estimate(&out) / shaping::volume_estimate(&m) - 1.).abs() < 0.001);
}
fn site() -> Box<World> {
    let mut w = Box::<World>::default();
    w.generate(7);
    w.build(None).unwrap();
    w
}
fn grown(kind: Item, id: u32) -> ArtifactRef { forage::grow(kind, specimen_id(0x77, id), 0, false, false) }
fn iron(w: &mut World) {
    let e = w.spawn;
    let hammer = (0..60).map(|i| grown(Item::Stone, i)).find(|a| (200..900).contains(&a.grams)).unwrap();
    let lump = |grams: i64, heat: f32| Bloomery::lump(0x5150 + grams as u64, grams * 1000, heat, true);
    for (i, form) in Form::HEADS.into_iter().enumerate() {
        let a = lump(700 + i as i64, 1150.);
        w.survival.inv = Default::default();
        assert!(w.survival.inv.put(a.clone()) && w.survival.inv.put(hammer.clone()));
        let loose = w.housing.loose.len();
        assert!(Carving::start(w, a.id, hammer.id, form), "{}", w.actions.message);
        for _ in 0..260 { Carving::advance(w, e, 0.05); }
        let head = w.survival.inv.stock().iter().find(|a| a.form == form).expect("a finished head").clone();
        assert_eq!((head.milligrams(), head.matter.iron, head.passes), (a.milligrams(), a.matter.iron, 0));
        let volume = shaping::volume_estimate(&a.shape) as f32;
        assert!((shaping::volume_estimate(&head.shape) as f32 / volume - 1.).abs() < 0.01);
        assert_eq!(w.housing.loose.len(), loose, "iron leaves no flakes");
        assert!(handcraft::head(&head));
        let f = |i: u32| grown(Item::Fibre, 500 + i);
        let handle = (0..60).map(|i| grown(Item::Stick, 900 + i)).filter(|a| handcraft::handle(a)).max_by(|a, b| a.diameter.total_cmp(&b.diameter)).unwrap();
        let tool = handcraft::bind(&handle, &head, &workshop::twist(&[f(0), f(1)])).unwrap();
        // An arrow is its own kind of item.
        if form == Form::Point { assert_eq!(tool.item, Item::Arrow); } else { assert_eq!(tool.form, form); }
        if form == Form::Axe {
            w.survival.inv = Default::default();
            assert!(w.survival.inv.put(tool.clone()));
            let heat = |w: &World| w.survival.inv.find_id(tool.id).unwrap().parts[1].matter.temperature;
            let before = heat(w);
            hewn::industry::Industry::advance(w, e, 2.5);
            assert!(heat(w) < before, "a bound head keeps cooling");
        }
    }
    let cold = lump(700, 300.);
    w.survival.inv = Default::default();
    assert!(w.survival.inv.put(cold.clone()) && w.survival.inv.put(hammer.clone()));
    assert!(!Carving::start(w, cold.id, hammer.id, Form::Axe), "cold iron does not flow");
    assert!(handcraft::preview(&lump(60, 1150.), Form::Pick).is_none());
    let mut remnant = (*lump(60, 1150.)).clone();
    (remnant.form, remnant.passes) = (Form::Pick, 1);
    assert!(!handcraft::fits(&remnant, Form::Pick), "too little left of a started pick");
    // It cools while it is worked, and keeps the shape reached so far.
    let warm = lump(701, 650.);
    assert!(w.survival.inv.put(warm.clone()));
    assert!(Carving::start(w, warm.id, hammer.id, Form::Knife));
    for _ in 0..50 { Carving::advance(w, e, 0.05); }
    let half = w.survival.inv.find_id(w.carving.stone).unwrap();
    assert!(half.passes > 0 && half.milligrams() == warm.milligrams());
    let mut chilled = (*half).clone();
    chilled.matter.temperature = 500.;
    let chilled = std::sync::Arc::new(chilled);
    w.survival.inv.update_tool(&half, &chilled);
    for _ in 0..50 { Carving::advance(w, e, 0.05); }
    assert!(!w.carving.active() && w.survival.inv.find_id(half.id).is_some_and(|a| a.passes == half.passes));
    w.survival.inv = Default::default();
}
/// No axe, no bench, no felled tree.
fn woven_door(w: &mut World) {
    let e = w.spawn;
    let sticks: Vec<_> = (0..90).map(|i| grown(Item::Stick, 2000 + i)).filter(|a| handcraft::handle(a) && a.length >= 0.42).take(2).collect();
    let flax: Vec<_> = (0..8).map(|i| grown(Item::Fibre, 3000 + i)).collect();
    for a in sticks.iter().chain(&flax) { assert!(w.survival.inv.put(a.clone())); }
    let mut ui = Interface { survival: true, ..Default::default() };
    ui.show(w, -1);
    ui.at_work(w, e);
    assert!(ui.hands.ground);
    ui.station_action(w, e, 6);
    assert!(ui.hands.station, "designs still need a bench");
    ui.station_action(w, e, 2);
    assert!(w.housing.active && w.housing.hinged, "{}", w.actions.message);
    let door = w.survival.inv.stock().iter().find(|a| a.form == Form::Door).cloned().or(w.survival.inv.hauled()).unwrap();
    assert_eq!(door.form, Form::Door);
    assert_eq!(door.milligrams(), stock_milligrams(&sticks) + stock_milligrams(&flax));
}
/// Late ore needs its own time.
fn hearth() {
    let ore = |i| {
        let mut a = (*forage::grow(Item::Stone, specimen_id(0x99, i), 0, true, false)).clone();
        a.matter.ore = a.milligrams() / 2;
        std::sync::Arc::new(a)
    };
    let mut bag = Inventory::default();
    let mut b = Bloomery::default();
    // A hot furnace in which the first piece is done.
    b.bed.kelvin = 1500.;
    b.bed.freed = 0.2;
    assert!(b.ready());
    for i in 0..2 {
        let a = ore(i);
        assert!(bag.put(a.clone()) && b.feed(&mut bag, Some(a)));
    }
    assert!(!b.ready() && b.share() > 0.);
}
/// Mill a log, then a sawn offcut of it, and save the world.
fn offcuts(w: &mut World) {
    let mut e = w.spawn;
    let axe = (0..60).filter_map(|i| handcraft::preview(&grown(Item::Stone, i), Form::Axe)).next().unwrap();
    let f = |i: u32| grown(Item::Fibre, 700 + i);
    let handle = (0..60).map(|i| grown(Item::Stick, 900 + i)).find(|a| handcraft::handle(a)).unwrap();
    let mut trunk = Mesh::default();
    treeparts::record(&mut trunk, 0x4242);
    pine(&mut trunk, &mut RNG::new(151), V3::ZERO, 6.8, 0x36774a, 1);
    let log = treeparts::to_artifact(&trunk, 0x4242).unwrap();
    let sawn = work::divide(&log, shaping::cleave(&log.shape, Z, 0.03, None)).into_iter().next().expect("a ripped log");
    assert!(sawn.shape.limbs.is_empty());
    for piece in [log, sawn] {
        w.survival.inv = Default::default();
        for k in 1..3 { assert!(w.survival.inv.put(workshop::twist(&[f(4 * k), f(4 * k + 1)]))); }
        assert!(w.survival.inv.put(handcraft::bind(&handle, &axe, &workshop::twist(&[f(0), f(1)])).unwrap()));
        assert!(w.survival.inv.haul(piece.clone()));
        w.actions.haul.attach(&piece, &shaping::along_ref(e.p - Y * 1.5, X, Y), e.p);
        let mut ui = Interface { survival: true, focus: piece.id, ..Default::default() };
        ui.make_site(w, e, Form::Door);
        let door = w.survival.inv.hauled().filter(|a| a.form == Form::Door);
        println!("Door: {:?}, {}", door.as_ref().map(|a| shaping::bounds(&a.shape).size()), w.actions.message);
        let door = door.expect("a split door");
        assert!((0.12..0.8).contains(&shaping::bounds(&door.shape).size().x));
        if w.housing.active { w.housing.toggle(); }
        let bytes = hewn::archive::capture(w, e, 0.).expect("a world with offcuts can be saved");
        let mut next = site();
        hewn::archive::resume(&mut next, &mut e, &mut 0., &bytes).unwrap();
        // The hauled load settles into its saved pose once, then stays.
        let again = hewn::archive::capture(&mut next, e, 0.).unwrap();
        assert_eq!((again.len(), stock_milligrams(next.survival.inv.stock())), (bytes.len(), stock_milligrams(w.survival.inv.stock())));
        let mut third = site();
        hewn::archive::resume(&mut third, &mut e, &mut 0., &again).unwrap();
        assert!(again == hewn::archive::capture(&mut third, e, 0.).unwrap());
    }
}
fn main() {
    edges();
    hearth();
    lengthwise();
    let mut w = site();
    iron(&mut w);
    offcuts(&mut w);
    let mut w = site();
    woven_door(&mut w);
    println!("Edge flakes, recovered slabs, forged heads and a woven door passed");
}
