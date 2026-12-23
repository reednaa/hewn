use hewn::edge_wear::*;
use hewn::leaf_geometry::*;
use cells::Kind;
use shaping::{Frame, Method};
use std::sync::Arc;

fn nearest() {
    let mut rng = RNG { seed: 194723 };
    for trial in 0..1000 {
        let field = cells::Lattice::new(hash32(trial));
        let p = v3(rng.range(-14., 14.), rng.range(-14., 14.), rng.range(-14., 14.));
        let b = field.address(p);
        assert!(field.address(field.site(b)) == b);
        let d = distance_squared(field.site(b), p);
        for n in 0..125 {
            let alt = b + v3((n / 25 - 2) as f32, (n / 5 % 5 - 2) as f32, (n % 5 - 2) as f32);
            assert!(distance_squared(field.site(alt), p) + 1.0e-6 >= d);
            assert!(cells::mineral_bond(&field, b, alt, 0.4) == cells::mineral_bond(&field, alt, b, 0.4));
        }
    }
}
fn block(kind: Kind, id: u64) -> ArtifactRef {
    let mut a = Artifact { id, seed: 179, item: Item::Stone, length: 0.05, diameter: 0.05, ..Default::default() };
    a.set_mass(222123);
    match kind {
        Kind::Wood => a.item = Item::Log,
        Kind::Cord => a.item = Item::Cord,
        Kind::Plant => a.item = Item::Fibre,
        Kind::Charcoal => a.matter.carbon = 178230,
        Kind::Ore => a.matter.ore = 150000,
        Kind::Iron => (a.matter.iron, a.matter.carbon, a.matter.slag) = (206701, 971, 12100),
        Kind::Slag => a.matter.slag = 180000,
        _ => {}
    }
    a.shape.block(V3::ZERO, V3::splat(0.025), 0x776655, if kind == Kind::Iron { STEEL } else { STONE });
    assert!(cells::kind(&a) == kind && work::material(&a).kind == kind);
    Arc::new(a)
}
fn tear(a: &Artifact, n: V3, offset: f32) -> shaping::Split { shaping::fracture(a, &a.shape, n, offset, Method::Strike) }
fn section(kind: Kind) {
    let a = block(kind, 317);
    let n = unit(v3(0.11, 1., -0.03));
    let (cut, again) = (tear(&a, n, 0.001), tear(&a, n, 0.001));
    assert!(cut.ok() && cut.bond_area > 0. && cut.bond_area == again.bond_area);
    assert!(vertex_bytes(&cut.left.v) == vertex_bytes(&again.left.v));
    let (left, right) = (&cut.left.v[cut.surface_left..], &cut.right.v[cut.surface_right..]);
    assert!(left.len() == right.len());
    let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
    for (i, v) in left.iter().enumerate() {
        let p = v.pos();
        assert!(p == right[i - i % 3 + (3 - i % 3) % 3].pos());
        let h = dot(p, n);
        lo = lo.min(h);
        hi = hi.max(h);
    }
    assert!(hi - lo > 0.0001);
    // The two skins must each close as a single solid, including on
    // long faces where internal samples outnumber the original corners.
    let mut volume = 0.;
    for half in [&cut.left, &cut.right] {
        let region = mineral::source(half, half.v.len(), 0, a.seed as i32, Some(&a)).unwrap();
        assert!(region.original.v.len() == half.v.len());
        volume += region.original_milligrams as f64 / (1.0e6 * region.density as f64);
    }
    assert!((volume - shaping::volume_estimate(&a.shape)).abs() < 2.0e-8);
    let origin = shaping::bounds(&cut.left).mid();
    let pieces = work::divide(&a, cut);
    assert!(pieces.len() == 2 && stock_milligrams(&pieces) == a.milligrams());
    for i in 0..4 { assert!(pieces[0].matter.fields()[i] + pieces[1].matter.fields()[i] == a.matter.fields()[i]); }
    let (parent, child) = (cells::Structure::new(&a), cells::Structure::new(&pieces[0]));
    assert!(child.field.seed == parent.field.seed && child.local(V3::ZERO) == parent.local(origin));
    assert!(child.field.seed != cells::seed(&block(kind, 9913)));
    println!("Material {}, peak to valley {:.2} mm, {:.3} J", kind as i32, 1000. * (hi - lo), again.bond_area as f32 * work::material(&a).fracture_energy);
}
fn loading() {
    for kind in [Kind::Wood, Kind::Plant, Kind::Cord] {
        let a = block(kind, 317);
        let load = |n| work::resistance(&a, &tear(&a, n, 0.));
        assert!(load(Y) > 1.25 * load(X));
    }
    let (a, driver) = (block(Kind::Rock, 317), block(Kind::Rock, 415));
    let load = work::resistance(&a, &tear(&a, X, 0.));
    let part = work::separate(Some(&a), Some(&driver), X, 0., load * 0.75, false);
    assert!(part.pieces.len() == 1);
    let wrong = work::separate(part.pieces.first(), Some(&driver), Y, 0., load * 0.33, false);
    assert!(wrong.pieces.len() == 1);
    let finish = work::separate(part.pieces.first(), Some(&driver), X, 0., load * 0.5, false);
    assert!(finish.pieces.len() == 2 && (finish.spent - load * 0.25).abs() < 0.0001);
}
fn wear() {
    for kind in [Kind::Iron, Kind::Charcoal, Kind::Slag, Kind::Ore] {
        let a = block(kind, 317);
        let f = MineralFracture::cut(&a, &Frame::default(), Y * 0.025, Y, -Y, 0.9, StoneDriver::Pick).unwrap();
        assert!(!f.chips.is_empty() && valid_artifact(&f.remnant));
        let rock = mineral::source(&a.shape, a.shape.v.len(), 0, a.seed as i32, Some(&a)).unwrap();
        for c in &f.chips {
            let expected: Vec<_> = c.atoms.iter().map(|&id| rock.grid.center(id)).collect();
            assert_eq!(c.source_sites, expected);
        }
        for i in 0..4 {
            let mut amount = f.remnant.matter.fields()[i];
            for c in &f.chips {
                assert!(c.matter.valid(c.milligrams as i64));
                assert!(c.cell_seed == cells::seed(&a));
                amount += c.matter.fields()[i];
            }
            assert!(amount == a.matter.fields()[i]);
        }
    }
}
fn tissues() {
    let mut leaf = TreeLimb { b: Y * 0.09, uid: 72, ..Default::default() };
    let veins = botany::Veins::new(&leaf);
    for i in 1..veins.count {
        let u = veins.boundary(i);
        assert!(u > veins.boundary(i - 1) && veins.weakest(u) == i);
        leaf.u1 = u;
        assert!(botany::Veins::new(&leaf).end == i);
    }
    assert!(veins.side_offset(1.) != veins.side_offset(-1.));
    let mut c = Column { source: 83, skin: GRAVEL, area: 0.001, top: 27000, subsoil: 88000, ..Default::default() };
    let top = c.bearing();
    assert!(top.amount > 0 && top.amount < c.top);
    let loose = c.extract(c.top);
    let clay = c.bearing();
    assert!(clay.pressure < top.pressure);
    c.loose = loose;
    assert!(c.bearing().pressure < top.pressure);
}
fn main() {
    nearest();
    tissues();
    for kind in [Kind::Wood, Kind::Plant, Kind::Cord, Kind::Rock, Kind::Ore, Kind::Charcoal, Kind::Slag, Kind::Iron] { section(kind); }
    loading();
    wear();
}
