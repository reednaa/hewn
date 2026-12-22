use hewn::archive::{self, Archive};
use hewn::exhibit::*;
use hewn::wood_grid::WoodGrid;
use std::sync::Arc;

fn old_grain() {
    let mut m = Mesh::default();
    treeparts::record(&mut m, 934);
    treeparts::rod(&mut m, -1, TreeRole::Trunk, V3::ZERO, Y, 0.065, 0.05, 8, 0x895331);
    wood::activate(&mut m, 0);
    let original = &mut m.grids[0];
    original.grain = 0;
    let id = original.cell(original.nx / 2, 11, original.nz / 2);
    assert!(original.sever(id, 1) && original.erase(id + 2, true));
    let mut old = Archive::writer();
    old.version = 12;
    old.geometry(&mut m).unwrap();
    let mut loaded = Mesh::default();
    let mut reader = Archive::reader(&old.out);
    reader.version = 12;
    reader.geometry(&mut loaded).unwrap();
    let (original, restored) = (&m.grids[0], &loaded.grids[0]);
    assert!(reader.cursor == old.out.len() && restored.grain == 0);
    let same = |a: &WoodGrid, b: &WoodGrid| a.state.iter().eq(b.state.iter()) && a.bonds.iter().eq(b.bonds.iter());
    assert!(same(restored, original));
}

fn old_mineral() {
    let mut stock = Artifact { id: 474, seed: 472, item: Item::Stone, ..Default::default() };
    stock.set_mass(125000);
    stock.shape.block(V3::ZERO, V3::splat(0.018), 0x78716e, STONE);
    let mut state = MineralState { legacy: true, original: stock.shape.clone(), initial_mg: stock.milligrams() as i32, ..Default::default() };
    let mut rock = StoneRock::default();
    assert!(mineral::source(&mut rock, &stock.shape, stock.shape.v.len() as i32, 0, stock.seed as i32, true, None));
    let atom = rock.grid.at(V3::ZERO);
    state.cracks.push(Crack { atom, joules: 0.0002 });
    stock.mineral_state = Some(Arc::new(state));
    let mut current = Arc::new(stock);
    for version in [13, 16, Archive::writer().version] {
        let mut writer = Archive::writer();
        writer.version = version;
        writer.specimen(&mut Some(current)).unwrap();
        let mut reader = Archive::reader(&writer.out);
        reader.version = version;
        let mut loaded = None;
        reader.specimen(&mut loaded).unwrap();
        current = loaded.unwrap();
        let state = current.mineral_state.as_ref().unwrap();
        assert!(reader.cursor == writer.out.len() && state.legacy && state.cracks[0].atom == atom);
    }
}

fn verify(scene: &mut World, eye: Eye, time: f32, label: &str) {
    let mut data = archive::capture(scene, eye, time).unwrap();
    let mut restored = Box::new(World::new());
    restored.scene = scene.scene;
    restored.style = scene.style;
    restored.build(None).unwrap();
    let (mut e, mut t) = (Eye::default(), 0.);
    archive::resume(&mut restored, &mut e, &mut t, &data).unwrap();
    assert!(e.p == eye.p && e.fov == eye.fov && e.pitch == eye.pitch && e.yaw == eye.yaw && time == t);
    assert!(restored.bed.inventory() == scene.bed.inventory());
    assert!(restored.bed.active == scene.bed.active);
    assert!(restored.meadow.total() == scene.meadow.total());
    assert!(restored.survival.inv == scene.survival.inv);
    assert!(restored.storage.baskets.len() == scene.storage.baskets.len());
    assert!(restored.housing.plans().len() == scene.housing.plans().len());
    let round_trip = archive::capture(&mut restored, e, t).unwrap();
    if round_trip != data {
        let j = data.iter().zip(&round_trip).take_while(|(a, b)| a == b).count();
        panic!("Round trip changed {label} at {j} of {}", data.len());
    }
    let mut rejected = |file: &[u8]| archive::resume(&mut restored, &mut e, &mut t, file).is_err();
    let middle = data.len() / 2;
    data[middle] ^= 1;
    assert!(rejected(&data));
    assert!(rejected(&data[..middle]));
    assert!(archive::capture(&mut restored, e, t).unwrap() == round_trip);
    println!("  {label:<16} {} bytes, exact round trip, damaged and truncated records rejected", round_trip.len());
}

fn main() {
    old_grain();
    old_mineral();
    let world = |scene| {
        let mut w = Box::new(World::new());
        w.scene = scene;
        w.style = BedStyle::Joined;
        w.build(None).unwrap();
        w
    };
    for scene in 0..3 {
        let mut w = world(scene);
        let e = Exhibit::default().animate(&mut w, "store", 0., 1. / 60.).unwrap();
        assert!(w.storage.baskets.len() == 1 && w.storage.baskets[0].count(Item::Arrow) == 2);
        verify(&mut w, e, 1.83, "furnished home");
    }
    let mut w = world(0);
    let mut route = FieldRun::new(&mut w);
    route.first_tools().unwrap();
    let id = route.face_tree(false).unwrap();
    let i = id as usize;
    assert!(Actions::use_(route.w, route.eye));
    Actions::release_use(route.w, route.eye);
    route.wait(0.29);
    assert!(route.w.forest.trees[i].cut.removed > 0 && route.w.forest.debris.active() > 0);
    verify(route.w, route.eye, 0.29, "notch & chips");
    route.wait(0.37);
    route.weaken(id, 0).unwrap();
    assert!(route.w.forest.trees[i].falling());
    verify(route.w, route.eye, 3.4, "falling tree");
    route.settle(id).unwrap();
    verify(route.w, route.eye, 6.1, "settled timber");
    route.equip(Item::Bow).unwrap();
    assert!(Actions::use_(route.w, route.eye));
    route.wait(0.89);
    Actions::release_use(route.w, route.eye);
    verify(route.w, route.eye, 6.9, "launched arrow");
    route.equip(Item::Count).unwrap();
    let w = &mut *route.w;
    w.meadow.mower.equipped = true;
    w.meadow.mower.powered = true;
    for i in 0..120 {
        let e = w.grass_camera(i as f32 / 300.);
        w.step(e, 1. / 60.);
    }
    w.meadow.mower.powered = false;
    w.meadow.mower.equipped = false;
    assert!(w.meadow.cuts > 100);
    let e = w.grass_camera(0.40);
    verify(w, e, 8.9, "mown meadow");
    let z = 3.45;
    let x = w.path(z);
    route.eye = Eye::new(v3(x, w.height(x, z) + 1.58, z), 0., -1.02);
    assert!(w.tool.start(&w.bed, route.eye));
    route.wait(0.5);
    verify(route.w, route.eye, 9.4, "cut in progress");
    route.wait(0.72);
    route.eye.yaw = 0.54;
    route.w.tool.tipping = true;
    route.wait(0.31);
    assert!(!route.w.tool.parcels.is_empty());
    verify(route.w, route.eye, 10.31, "airborne soil");
}
