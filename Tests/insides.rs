//! Things of the game cut in two: what every kind of matter shows, tools with
//! all their parts, a wounded arm, and the same cut made by a player.
use hewn::handcraft;
use hewn::industry::Bloomery;
use hewn::insides::Interior;
use hewn::limb::{Arm, Cause, Flesh, Plan, Surface, ELBOW, SHOULDER, WRIST};
use hewn::material_cells::cells::Kind;
use hewn::shaping::shaping::{self, Frame};
use hewn::slicing::{self, Halves, Plane};
use hewn::world::*;
use std::collections::{HashMap, HashSet};
use std::time::Instant;

fn grown(item: Item, i: u32) -> ArtifactRef { hewn::forage_shapes::forage::grow(item, specimen_id(0x99, i), 0, false, true) }
/// Edges without a partner that runs the other way.
fn gaps(v: &[Vertex]) -> usize {
    let mut n: HashMap<[[u32; 3]; 2], i32> = HashMap::new();
    let key = |p: V3| [(p.x + 0.).to_bits(), (p.y + 0.).to_bits(), (p.z + 0.).to_bits()];
    for t in v.chunks_exact(3) { for k in 0..3 {
        let (a, b) = (key(t[k].pos()), key(t[(k + 1) % 3].pos()));
        if a != b { *n.entry(if a < b { [a, b] } else { [b, a] }).or_default() += if a < b { 1 } else { -1 }; }
    } }
    n.values().filter(|&&n| n != 0).count()
}
fn area(v: &[Vertex]) -> f64 { v.chunks_exact(3).map(|t| 0.5 * length(cross(t[1].pos() - t[0].pos(), t[2].pos() - t[0].pos())) as f64).sum() }
/// Wood grows as open stems, so its mesh may have gaps from the start. The cut
/// must add none and take none from the skin.
fn cut(name: &str, a: &Artifact, plane: Plane) -> Halves {
    let before = gaps(&a.shape.v);
    let start = Instant::now();
    let h = a.slice(plane).unwrap_or_else(|e| panic!("{name}: {e:?}"));
    let took = start.elapsed().as_secs_f64() * 1000.;
    let (back, front) = (&h.back.v[h.back_skin..], &h.front.v[h.front_skin..]);
    let kinds: HashSet<u32> = back.iter().map(|v| v.attrs & 255).collect();
    let tones: HashSet<u32> = back.iter().map(|v| v.albedo & 0xffffff).collect();
    let sum = slicing::volume(&h.back) + slicing::volume(&h.front);
    println!("{name}: {:.2} cm² laid open in {} faces, {} materials, {} colours, {took:.2} ms, halves {} + {} open edges of {before}", h.area * 1e4, back.len() / 3, kinds.len(), tones.len(),
        gaps(&h.back.v), gaps(&h.front.v));
    assert!(h.area > 0. && back.len() == front.len());
    let skin = a.shape.v.iter().map(|v| length(v.pos())).fold(0., max);
    if before == 0 {
        assert_eq!(gaps(&h.back.v) + gaps(&h.front.v), 0, "{name} is open");
        assert!((area(back) - h.area).abs() < 1e-5 * h.area + 1e-10, "{name}: faces overlap");
        assert!((sum - slicing::volume(&a.shape)).abs() < 2e-6 * (skin as f64).powi(3) + 1e-12, "{name}: {sum} m³ left of {}", slicing::volume(&a.shape));
    }
    let alone = a.behind(plane).unwrap();
    assert_eq!(alone.v.len(), h.back.v.len());
    h
}
fn middle(m: &Mesh, n: V3) -> Plane { Plane::through(shaping::bounds(m).mid() + v3(0.0003, 0.0007, 0.0002), unit(n)) }

fn matter() {
    let slanted = v3(0.3, 0.8, 0.5);
    let stick = grown(Item::Stick, 900);
    let h = cut("stick across", &stick, middle(&stick.shape, Y));
    let face = &h.back.v[h.back_skin..];
    // The rings are those of the very stem, and bark lies only at the rim.
    assert!(face.iter().all(|v| v.grained()) && face.iter().any(|v| v.attrs & 255 == TIMBER) && face.iter().any(|v| v.attrs & 255 == HANDLE));
    let girth = |k: u32| face.iter().filter(|v| v.attrs & 255 == k).filter_map(|v| v.grain()).map(|g| length(g.p.xz())).fold(0f32, max);
    println!("  bark reaches {:.1} mm from the pith, wood {:.1} mm", girth(TIMBER) * 1000., girth(HANDLE) * 1000.);
    assert!(girth(TIMBER) > girth(HANDLE));
    cut("stick along", &stick, middle(&stick.shape, X));
    let stone = grown(Item::Stone, 3);
    cut("stone", &stone, middle(&stone.shape, slanted));
    let mut ore = (*forage_ore()).clone();
    ore.matter.ore = ore.milligrams() / 2;
    cut("ore", &ore, middle(&ore.shape, slanted));
    let iron = Bloomery::lump(77, 400_000, 1100., true);
    let clean = cut("iron", &iron, middle(&iron.shape, slanted));
    let mut bloom = (*iron).clone();
    bloom.matter.slag = bloom.matter.iron / 4;
    let dirty = cut("bloom with slag", &bloom, middle(&bloom.shape, slanted));
    let dark = |h: &Halves| h.back.v[h.back_skin..].iter().filter(|v| v.albedo >> 8 & 255 < 0x70).count();
    assert!(dark(&dirty) > 10 * dark(&clean).max(1), "slag must show in iron, {} against {}", dark(&dirty), dark(&clean));
    let slag = Bloomery::lump(78, 300_000, 900., false);
    cut("slag", &slag, middle(&slag.shape, slanted));
    let mut coal = (*stick).clone();
    coal.matter.carbon = coal.milligrams();
    assert_eq!(Interior::of(&coal).cells.kind, Kind::Charcoal);
    cut("charcoal", &coal, middle(&coal.shape, Y));
    let cord = workshop::twist(&[grown(Item::Fibre, 1), grown(Item::Fibre, 2)]);
    cut("cord", &cord, middle(&cord.shape, slanted));
}
fn forage_ore() -> ArtifactRef { hewn::forage_shapes::forage::grow(Item::Stone, specimen_id(0x99, 5), 0, true, false) }

fn tools() {
    let twine = || workshop::twist(&[grown(Item::Fibre, 700), grown(Item::Fibre, 701)]);
    let wood = (0..90).map(|i| grown(Item::Stick, 2000 + i)).find(|a| handcraft::handle(a) && a.length > 0.5).unwrap();
    let flint = (0..60).filter_map(|i| handcraft::preview(&grown(Item::Stone, i), Form::Axe)).next().unwrap();
    let bloom = handcraft::preview(&Bloomery::lump(5, 900_000, 1150., true), Form::Axe).unwrap();
    for (name, head, metal) in [("stone axe", flint, STONE), ("iron axe", bloom, STEEL)] {
        let axe = handcraft::bind(&wood, &head, &twine()).unwrap();
        let h = cut(name, &axe, Plane { n: Z, d: 0.0004 });
        let found: HashSet<u32> = h.back.v[h.back_skin..].iter().map(|v| v.attrs & 255).collect();
        println!("  cut face shows materials {found:?}");
        assert!(found.contains(&metal) && found.contains(&HANDLE), "both the head and the handle must show");
        // Nowhere two parts at once: the laid open area is at most the sum.
        let apart: f64 = axe.parts.iter().map(|p| area(&p.shape.v)).sum();
        assert!(h.area < apart);
    }
    let arrow = workshop::arrow(&(0..90).map(|i| grown(Item::Stick, 3000 + i)).find(|a| handcraft::handle(a)).unwrap(), &(0..90).filter_map(|i| handcraft::preview(&grown(Item::Stone, i), Form::Point)).next().unwrap(), &twine());
    cut("arrow", &arrow, middle(&arrow.shape, v3(0.9, 0.05, 0.3)));
}

/// An arm with wounds still opens anywhere, and shows its own tissue.
fn arm() {
    let plan = Plan::load("Assets/Body/male-arm.body").unwrap();
    let j = |i: usize| plan.joints[i].at;
    let mut arm = Arm::default();
    let hit = blend(j(ELBOW), j(WRIST), 0.38);
    let draw = |arm: &Arm| { let mut m = Mesh::default(); Surface::build(&plan, arm).draw(&plan, arm, |p| p, &mut m); m };
    let whole = draw(&arm);
    arm.strike(&plan, hit + X * 0.09, hit - X * 0.03, Z, 0.024, 0.007, 60., Cause::Blade);
    let cut = draw(&arm);
    println!("arm: {} cells gone, {:.2} ml of the body", arm.missing(), (slicing::volume(&whole) - slicing::volume(&cut)) * 1e6);
    for (name, p, n) in [("forearm across", hit + Y * 0.02, unit(j(WRIST) - j(ELBOW))), ("through the wound", hit, Z), ("upper arm", blend(j(SHOULDER), j(ELBOW), 0.7), unit(j(ELBOW) - j(SHOULDER))), ("wrist", j(WRIST), Y)] {
        let start = Instant::now();
        let h = slicing::slice(&cut, Plane::through(p, n), &Flesh { plan: &plan, arm: &arm, place: Frame::default() }).unwrap();
        let took = start.elapsed().as_secs_f64() * 1000.;
        let sheen: HashSet<u32> = h.back.v[h.back_skin..].iter().map(|v| v.attrs >> 8).collect();
        let sum = slicing::volume(&h.back) + slicing::volume(&h.front);
        println!("  {name}: {:.1} cm² in {} faces, {} tissues, {took:.1} ms, {} open edges, {} in the skin before", h.area * 1e4, (h.back.v.len() - h.back_skin) / 3, sheen.len(), gaps(&h.back.v) + gaps(&h.front.v), gaps(&cut.v));
        assert!(sheen.len() >= 5 && (sum - slicing::volume(&cut)).abs() < 1e-7);
        assert!(gaps(&h.back.v) + gaps(&h.front.v) <= gaps(&cut.v));
    }
}

/// What a player saws stays hollow where it was hollow.
fn sawn() {
    // A square tube, 40 mm outside and 24 mm inside.
    let mut tube = Mesh::default();
    let ring = |r: f32, y: f32| [v3(-r, y, -r), v3(-r, y, r), v3(r, y, r), v3(r, y, -r)];
    let (ob, ot, ib, it) = (ring(0.02, -0.1), ring(0.02, 0.1), ring(0.012, -0.1), ring(0.012, 0.1));
    for i in 0..4 {
        let k = (i + 1) % 4;
        for q in [[ob[i], ob[k], ot[k], ot[i]], [ib[k], ib[i], it[i], it[k]], [ot[i], ot[k], it[k], it[i]], [ob[k], ob[i], ib[i], ib[k]]] {
            for t in [[q[0], q[1], q[2]], [q[0], q[2], q[3]]] { tube.tri(t[0], t[1], t[2], 0x889099, STEEL); }
        }
    }
    let (full, wall) = (slicing::volume(&tube), 0.04f64.powi(2) - 0.024f64.powi(2));
    assert!((full - wall * 0.2).abs() < 1e-9 && gaps(&tube.v) == 0, "{full}");
    let split = shaping::cleave(&tube, unit(v3(0.2, 1., 0.1)), 0.013, None);
    let (l, r) = (slicing::volume(&split.left), slicing::volume(&split.right));
    println!("sawn tube: {:.3} + {:.3} ml of {:.3} ml, {} open edges, cut faces of {:.3} and {:.3} cm²", l * 1e6, r * 1e6, full * 1e6, gaps(&split.left.v) + gaps(&split.right.v),
        area(&split.left.v[split.surface_left..]) * 1e4, area(&split.right.v[split.surface_right..]) * 1e4);
    assert!(split.ok() && (l + r - full).abs() < 1e-10 && gaps(&split.left.v) + gaps(&split.right.v) == 0);
    // The estimate that masses are shared by counts the wall and not the bore.
    assert!((shaping::volume_estimate(&tube) - full).abs() < 1e-10);
}
fn main() {
    matter();
    tools();
    arm();
    sawn();
}
