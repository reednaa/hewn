use hewn::archive;
use hewn::exhibit::*;
use std::path::Path;

/// Practice saves use the normal acquisition route. Test a real swing
/// after loading a fresh instance, leaving the supplied save untouched.
fn main() {
    for (name, shot, face) in [("Practice", "practice", Impact::Tree), ("Quarry", "knap", Impact::Rock), ("Shelter", "ruin", Impact::House),
                               ("Pick", "pickwood", Impact::Tree), ("Bough", "bough", Impact::Flight), ("Grass", "grasscut", Impact::Flight)] {
        let (grass, leaf) = (shot == "grasscut", shot == "bough");
        let build = || {
            let mut w = Box::new(World::new());
            w.style = BedStyle::Voronoi;
            w.build(None).unwrap();
            w
        };
        let mut w = build();
        let mut e = Exhibit::default();
        let mut eye = e.animate(&mut w, shot, 0., 1. / 30.).unwrap();
        if ImpactStudy::has(shot) { eye = e.impact.player; }
        let data = archive::capture(&mut w, eye, 0.).unwrap();
        drop(w);
        let mut b = build();
        let mut time = 0.;
        archive::resume(&mut b, &mut eye, &mut time, &data).unwrap();
        assert!(time == 0. && data == archive::capture(&mut b, eye, time).unwrap());
        let mut walker = Walker::default();
        for _ in 0..60 {
            walker.advance(&mut b, &mut eye, V2::ZERO, false, grass || face == Impact::Rock, 1. / 60.);
            b.step(eye, 1. / 60.);
        }
        let (cuts, before) = (b.meadow.cuts, b.forest.debris.chips.len());
        let mut f = FieldRun::new(&mut b);
        f.eye = eye;
        let predicted = f.forecast(eye);
        if !grass && !leaf { assert!(predicted.valid() && predicted.surface == face); }
        f.chop().unwrap();
        let chips = &b.forest.debris.chips[before..];
        assert!(if grass { b.meadow.cuts > cuts && b.meadow.conserved() } else if leaf { chips.iter().any(|c| c.foliage) } else { !chips.is_empty() });
        if face == Impact::Rock { assert!(b.actions.edge.loss > 0); }
        archive::store(&Path::new("Output/Field").join(format!("{name}.hewn")), &data).unwrap();
        println!("{name}, {} bytes, {} detached fragments, {} severed stems", data.len(), chips.len(), b.meadow.cuts - cuts);
    }
}
