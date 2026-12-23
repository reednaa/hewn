use hewn::{archive, fracture, practice::*};
use std::time::{Duration, Instant};

fn world() -> Box<World> {
    let mut w = Box::new(World::new());
    w.build(None).unwrap();
    w
}
fn main() {
    materials();
    let mut w = world();
    let eye = split_start(&mut w).unwrap();
    // Strike the actual binding of a fitted hammer. The unstruck
    // head and handle must keep their identities when the cord snaps.
    let tool = w.survival.inv.find(w.actions.held).unwrap();
    assert_eq!(tool.mounts.len(), 3);
    let tie = tool.mounts[2];
    let hit = WoodImpact {
        face: ((tool.mounts[1].end + tie.end) / 6 * 3) as i32,
        point: tie.pose.origin,
        normal: X,
        edge: Z,
        motion: -X * 6.,
        energy: 20.,
        momentum: 2.,
        ..Default::default()
    };
    let snapped = fracture::strike(&tool, Default::default(), &hit, 0.00004).unwrap();
    assert_eq!(snapped.message, "Cord snapped");
    assert_eq!(snapped.pieces.len(), 4);
    for p in &tool.parts[..2] {
        assert!(snapped.pieces.iter().any(|(a, _)| a.id == p.id));
    }
    assert_eq!(snapped.pieces.iter().map(|(a, _)| a.milligrams()).sum::<i64>(), tool.milligrams());
    let before = archive::capture(&mut w, eye, 0.).unwrap();
    for _ in 0..8 {
        AimCache::draw(&mut w, eye, 1. / 60.);
    }
    let wait = Instant::now();
    while w.aim.refining() {
        assert!(wait.elapsed() < Duration::from_secs(5));
        AimCache::draw(&mut w, eye, 1. / 60.);
        std::thread::sleep(Duration::from_millis(5));
    }
    let h = &w.aim.estimate.contact;
    let n = h.normal;
    let offset = Y * stone_offset(&*w, w.props.v[h.face as usize].attrs >> 16);
    let a = w.survival.inv.find(w.actions.held).unwrap();
    println!(
        "Practice {:?} {:.1} J normal {:.1} J, area {} joint {} preview {}",
        h.surface,
        h.energy,
        EdgeContact::new(&w.actions.edge, h, w.actions.held).normal,
        w.actions.edge.profile.area,
        a.joint_limit,
        w.aim.metrics()
    );
    let triangles: Vec<_> =
        w.aim.marks.v.chunks_exact(3).filter(|v| v[0].attrs == RELEASE_PATCH).map(|v| [0, 1, 2].map(|i| v[i].pos())).collect();
    println!("Preview {} triangles", triangles.len());
    assert_eq!(before.len(), archive::capture(&mut w, eye, 0.).unwrap().len());
    assert!(before == archive::capture(&mut w, eye, 0.).unwrap());
    assert!(Actions::use_(&mut w, eye));
    Actions::release_use(&mut w, eye);
    for _ in 0..80 {
        w.step(eye, 1. / 120.);
        if w.stone_damage.rocks.iter().any(|r| r.propagating()) {
            break;
        }
    }
    w.step(eye, 1. / 120.);
    assert!(w.stone_damage.rocks.iter().any(|r| r.propagating()));
    let mid = archive::capture(&mut w, eye, 0.2).unwrap();
    let mut twin = world();
    archive::resume(&mut twin, &mut Eye::default(), &mut 0., &mid).unwrap();
    for _ in 0..126 {
        w.step(eye, 1. / 120.);
        twin.step(eye, 1. / 120.);
    }
    println!("Result {}, largest fragment {} cells", w.actions.message, w.forest.debris.chips.iter().map(|c| c.atoms.len()).max().unwrap());
    let biggest = |w: &World| w.forest.debris.chips.iter().max_by_key(|c| c.atoms.len()).unwrap().atoms.clone();
    assert!(biggest(&w).len() > 1000 && triangles.len() >= 32);
    let mut ids = biggest(&w);
    assert!(ids == biggest(&twin));
    for _ in 0..360 {
        w.step(eye, 1. / 120.);
        twin.step(eye, 1. / 120.);
    }
    let (index, c) = twin.forest.debris.chips.iter().enumerate().find(|(_, c)| c.atoms == ids).unwrap();
    let r = twin.stone_damage.rocks.iter().find(|r| r.source == c.origin).unwrap();
    let inside = |q: V3| {
        triangles.iter().any(|&[a, b, c]| {
            let t = unit(cross(b - a, c - a));
            [(a, b), (b, c), (c, a)].into_iter().all(|(a, b)| dot(cross(unit(b - a), q - a), t) >= -0.5 * r.grid.pitch)
        })
    };
    let mut covered = 0;
    for &id in &ids {
        if inside(r.grid.center(id) + offset) {
            covered += mineral::nanograms(r, &mineral::measure(r, r.grid.base(id)).atom);
        }
    }
    let recall = covered as f64 / (c.milligrams as f64 * 1e6);
    let correct = triangles
        .iter()
        .filter(|&&[a, b, c]| {
            let p = (a + b + c) / 3. - offset;
            ids.iter().any(|&id| length(cross(n, r.grid.center(id) - p)) < r.grid.pitch)
        })
        .count();
    println!("Mass recall {recall:.3}, {correct}/{} patch samples on the piece", triangles.len());
    assert!(recall > 0.9 && correct * 10 >= triangles.len() * 9);
    assert!(c.settled);
    let mid = c.pose.point(shaping::bounds(&c.shape).mid());
    let mut view = eye;
    view.look_at(mid);
    assert!(Actions::hint(&w, view, None).contains("Pick up stone"));
    Actions::equip(&mut w, Item::Count);
    assert!(Actions::recover_chip(&mut w, view, false), "{}", w.actions.message);
    let part = w.survival.inv.find(Item::Stone).unwrap();
    assert_eq!(part.source_cells, ids);
    assert_eq!(part.source_sites.len(), ids.len());
    let halves = work::divide(&part, shaping::cleave(&part.shape, X, 0., None));
    assert_eq!(halves.len(), 2);
    assert_eq!(halves.iter().map(|a| a.source_cells.len()).sum::<usize>(), ids.len());
    for (i, p) in halves.iter().enumerate() {
        for site in &p.source_sites {
            assert_eq!((site.x + p.cell_origin.x - part.cell_origin.x > 0.) as usize, i);
        }
    }
    assert_eq!(part.milligrams(), c.milligrams as i64);
    let normal = c.pose.direction(n);
    let h = WoodImpact {
        point: mid,
        normal,
        motion: -normal * 10.,
        edge: c.pose.direction(unit(cross(n, X))),
        surface: Impact::Fragment,
        source: index as i32,
        energy: 100.,
        momentum: 10.,
        ..Default::default()
    };
    let (mass, ore, origin) = (c.milligrams, c.matter.ore, c.origin);
    let count = twin.forest.debris.chips.len();
    assert!(fracture::fragment(&mut twin, &h, 0.0004) > 0.);
    let chips = &twin.forest.debris.chips;
    assert_eq!(chips.len(), count + 1);
    let parts = &chips[count - 1..];
    assert_eq!(parts.iter().map(|p| p.milligrams).sum::<i32>(), mass);
    assert_eq!(parts.iter().map(|p| p.matter.ore).sum::<i64>(), ore);
    assert!(parts.iter().all(|p| p.origin == origin));
    let mut got: Vec<_> = parts.iter().flat_map(|p| p.atoms.iter().copied()).collect();
    got.sort_unstable();
    ids.sort_unstable();
    assert!(got == ids);
}

fn materials() {
    use cells::Kind::*;
    for kind in [Rock, Ore, Wood, Plant, Cord, Charcoal, Slag, Iron] {
        let mut a = Artifact {
            id: 83,
            seed: 738,
            item: match kind {
                Wood | Charcoal => Item::Stick,
                Plant => Item::Fibre,
                Cord => Item::Cord,
                _ => Item::Stone,
            },
            grams: 80,
            length: 0.14,
            diameter: 0.024,
            ..Default::default()
        };
        match kind {
            Ore => a.matter.ore = 40000,
            Charcoal => a.matter.carbon = 53000,
            Slag => a.matter.slag = 71000,
            Iron => a.matter.iron = 76000,
            _ => {}
        }
        a.shape.block(V3::ZERO, v3(0.012, 0.07, 0.012), 0x989898, STONE);
        let mut a = ArtifactRef::new(a);
        assert_eq!(cells::kind(&a), kind);
        let mut hit =
            WoodImpact { point: X * 0.012, normal: X, motion: -X * 9., edge: Z, energy: 0.014, momentum: 1., ..Default::default() };
        if kind == Iron {
            let mut hot = (*a).clone();
            hot.matter.temperature = 960.;
            let h = WoodImpact { energy: 55., ..hit.clone() };
            let result = fracture::strike(&ArtifactRef::new(hot), Default::default(), &h, 0.00002).unwrap();
            assert_eq!(result.pieces.len(), 1);
            assert_eq!(result.message, "Iron yielded");
            assert_eq!(result.pieces[0].0.milligrams(), 80000);
        }
        let mut changed = false;
        for i in 0..30 {
            if i > 0 {
                hit.energy = if kind == Iron { 140. } else { 12. }
            }
            let Some(r) = fracture::strike(&a, Default::default(), &hit, 0.00002) else { continue };
            assert!(r.spent <= hit.energy + 0.00001);
            if r.pieces.len() == 1 {
                a = r.pieces[0].0.clone();
                assert!(!a.fracture.bonds.is_empty());
            } else {
                assert_eq!(r.pieces.iter().map(|(p, _)| p.milligrams()).sum::<i64>(), 80000);
                for j in 0..4 {
                    assert_eq!(r.pieces.iter().map(|(p, _)| p.matter.fields()[j]).sum::<i64>(), a.matter.fields()[j]);
                }
                println!("{kind:?} after {} blows, {}", i + 1, r.message);
                changed = true;
                break;
            }
        }
        assert!(changed, "{kind:?}");
    }
}
