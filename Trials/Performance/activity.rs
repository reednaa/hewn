//! Deterministic scenes that use the regular material, tool and flow solvers.
use hewn::walker::*;

pub fn stage(w: &mut World, eye: Eye, shot: &str) {
    let p = eye.p.xz() + unit(eye.forward()).xz() * 2.;
    let at = up(p, w.ground(p.x, p.y));
    match shot {
        "flood" => {
            let f = &mut w.water;
            for dz in -12..=12 {
                for dx in -12..=12 {
                    let id = WaterSystem::id(p + v2(dx as f32, dz as f32) * WaterSystem::PITCH);
                    if id >= 0 {
                        f.cells[id as usize].depth += 0.85;
                        f.incoming += 0.85 * WaterSystem::AREA as f64;
                    }
                }
            }
            f.refresh();
            assert!(f.conserved());
        }
        "collapse" => {
            // Separate structural components all lose their footings together.
            for i in 0..96 {
                let pin = at + v3((i % 12) as f32 * 0.21 - 1.2, 0.85, (i / 12) as f32 * 0.22);
                let member = forage::grow(Item::Stick, 482000 + i, 0, false, false);
                let pose = shaping::Frame { origin: pin + 0.2 * Y, ..Default::default() };
                w.housing.structure.nodes.push(work::Joint {
                    member: Some(member),
                    pin,
                    pose,
                    capacity: 1.0e6,
                    ..Default::default()
                });
            }
            w.housing.restore_frame();
            w.housing.structure.revision = -1;
        }
        "debris" => cloud(w, at),
        _ => (),
    }
}
fn cloud(w: &mut World, at: V3) {
    use hewn::wood_atoms::*;
    use hewn::wood_debris::*;
    let mut trunk = Mesh::default();
    treeparts::record(&mut trunk, 109);
    treeparts::rod(&mut trunk, -1, TreeRole::Trunk, V3::ZERO, Y * 2., 0.17, 0.12, 7, 0x673b24, treeparts::Species::Pine);
    let mut grid = wood::lattice(&trunk, 0);
    let mut removed = vec![];
    for i in 0..grid.state.size() as i32 {
        if !grid.solid(i) {
            continue;
        }
        let p = grid.center(i) - Y;
        if p.x > 0.037 + p.y.abs() * 0.74 && grid.erase(i, true) {
            removed.push(i);
        }
    }
    let uid = grid.uid;
    trunk.grids.push(grid);
    let (pieces, groups) = kerf::bite(&mut trunk, 0, &removed, None, &[]).unwrap();
    assert_eq!(groups.iter().map(Vec::len).sum::<usize>(), removed.len());
    let mut r = RNG::new(552);
    for (shape, atoms) in pieces.into_iter().zip(groups) {
        let milligrams = max(1, (kerf::volume(&shape) * 460.0e6).round() as i32);
        let velocity = radial(TAU * r.f()) * r.range(0.45, 2.7) + Y * r.range(0.35, 2.21);
        let omega = radial(TAU * r.f()) * r.range(12., 51.) + Y * r.range(-25., 25.);
        let pose = shaping::Frame { origin: at, ..Default::default() };
        w.forest.debris.launch(WoodChip {
            origin: trunk.tree_id,
            uid,
            atoms,
            shape,
            milligrams,
            velocity,
            omega,
            pose,
            ..Default::default()
        });
    }
    assert!(w.forest.debris.active() > 0);
}
