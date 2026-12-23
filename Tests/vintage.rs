//! Worlds saved by earlier versions. `HEWN_VINTAGE` names a folder of real
//! saves with cut trees, mined rock and moved soil.
use hewn::archive;
use hewn::field_run::*;

fn restore(bytes: &[u8]) -> (Box<World>, Eye, f32) {
    let (_, revision) = archive::vintage(bytes).unwrap();
    let mut w = Box::new(World::new());
    w.revision = revision;
    match archive::world_seed(bytes) {
        Some(seed) => w.generate(seed),
        // Scene, island and bed style follow the version and two grain sizes.
        None => {
            let at = if revision == WorldSpec::FACETED && archive::vintage(bytes).unwrap().0 <= 23 { 16 } else { 20 };
            let word = |i: usize| i32::from_le_bytes(bytes[at + 4 * i..at + 4 * i + 4].try_into().unwrap());
            (w.scene, w.island, w.style, w.study) = (word(0), word(1), BedStyle::from_index(word(2)), word(3) != 0);
        }
    }
    w.build(None).unwrap();
    let (mut eye, mut time) = (Eye::default(), 0.);
    archive::resume(&mut w, &mut eye, &mut time, bytes).unwrap();
    (w, eye, time)
}
/// A new world records its generators and refuses to be read into another.
fn revisions() {
    let mut w = Box::new(World::new());
    w.build(None).unwrap();
    w.age = 81;
    let bytes = archive::capture(&mut w, Eye::default(), 0.).unwrap();
    assert_eq!(archive::vintage(&bytes), Some((archive::VERSION, WorldSpec::REVISION)));
    let (restored, ..) = restore(&bytes);
    assert_eq!(restored.age, 81);
    let mut other = Box::new(World::new());
    other.revision = WorldSpec::FACETED;
    other.build(None).unwrap();
    assert!(archive::resume(&mut other, &mut Eye::default(), &mut 0., &bytes).is_err());
}
fn main() {
    revisions();
    let Ok(folder) = std::env::var("HEWN_VINTAGE") else { println!("No earlier saves given."); return };
    let mut files: Vec<_> = std::fs::read_dir(folder).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "hewn")).collect();
    files.sort();
    assert!(!files.is_empty());
    std::thread::scope(|s| for path in files.chunks(files.len().div_ceil(3)) { s.spawn(move || for path in path {
        let old = std::fs::read(path).unwrap();
        let (mut w, eye, time) = restore(&old);
        assert_eq!(w.revision, archive::vintage(&old).unwrap().1);
        let cut = w.forest.trees.iter().filter(|t| t.cut.changed).count();
        if w.body.active {
            // Wounds from the rounded body lie in real tissue now.
            let b = &w.body;
            println!("{:?}: {} wounds in {}, status {}", path.file_name().unwrap(), b.wounds.len(),
                b.cuts.keys().map(|&k| b.plan().name(k)).filter(|n| !["skin", "fat"].contains(n)).take(5).collect::<Vec<_>>().join(", "), b.status());
            assert!(b.wounds.keys().all(|&id| b.plan().at((id >> 24) as usize, hewn::world::anatomy::Human::site(id)) != 0));
        }
        let bytes = archive::capture(&mut w, eye, time).unwrap();
        let (mut copy, e, t) = restore(&bytes);
        assert!(archive::capture(&mut copy, e, t).unwrap() == bytes, "{path:?} changed when saved again");
        for _ in 0..30 { w.step(eye, 1. / 60.); copy.step(e, 1. / 60.); }
        assert!(archive::capture(&mut w, eye, time).unwrap() == archive::capture(&mut copy, e, t).unwrap(), "{path:?} diverged");
        println!("{:?} v{:?}: {cut} cut trees, {} mined rocks, {} loose timbers", path.file_name().unwrap(),
            archive::vintage(&old).unwrap().0, w.stone_damage.rocks.len(), w.forest.wood.len());
    }); });
}
