use hewn::forage_shapes::forage;
use hewn::inventory::*;
use Item::*;
use std::sync::Arc;

fn equal(a: &Mesh, b: &Mesh) -> bool { vertex_bytes(&a.v) == vertex_bytes(&b.v) }
fn same(a: &[ArtifactRef], b: &[ArtifactRef]) -> bool { a.len() == b.len() && a.iter().zip(b).all(|(a, b)| Arc::ptr_eq(a, b)) }
fn finite_mesh(m: &Mesh) { assert!(!m.v.is_empty() && m.v.len() % 3 == 0 && m.v.iter().all(|v| v.x.is_finite() && v.y.is_finite() && v.z.is_finite())); }
fn main() {
    let (mut slow, mut fast, mut variation, mut worst) = (f32::INFINITY, 0f32, 0f32, 0f64);
    for trial in 0..96 {
        let mut offset = 0;
        let mut grow = |item, slot| { offset += 1; forage::grow(item, specimen_id(0x50000 + trial, offset - 1), slot, false, true) };
        let (stone, hammer) = (grow(Stone, 0), grow(Stone, 1));
        let original = stone.shape.clone();
        let split = shaping::cleave(&original, unit(v3(1., 0.13, 0.32)), 0.0075, None);
        assert!(split.ok());
        worst = worst.max((split.old_area - split.left_area - split.right_area).abs() / split.old_area);
        assert!(worst < 0.0001);
        assert!(split.left.v.len() > split.surface_left && split.right.v.len() > split.surface_right);
        let mut bag = Inventory::default();
        assert!(bag.put(stone.clone()) && !bag.can_craft(Stone));
        assert!(bag.put(hammer.clone()) && bag.craft(Stone, false));
        assert!(equal(&stone.shape, &original));
        assert!(bag.find_id(hammer.id).unwrap().wear > 0.);
        let mut points = bag.of(Stone);
        points.retain(|a| a.id != hammer.id);
        assert!(points.len() >= 2);
        assert!(stock_grams(&points) == stone.grams && !bag.put(stone.clone()));
        for fragment in &points {
            assert!(fragment.parts.is_empty() && contains_id(fragment, stone.id));
            assert!(!bag.put(fragment.clone()));
            finite_mesh(&fragment.shape);
        }
        let [branch, spring, mate, shaft] = [0, 1, 2, 3].map(|i| grow(Stick, i));
        assert!(bag.put_stock(&[spring.clone(), mate.clone(), shaft.clone(), branch.clone()]));
        for k in 0..4 {
            let (a, b) = (grow(Fibre, k * 2), grow(Fibre, k * 2 + 1));
            assert!(bag.put_stock(&[a.clone(), b.clone()]));
            assert!(bag.craft(Cord, false));
            assert!(same(&bag.find(Cord).unwrap().parts, &[a, b]));
        }
        let chosen = bag.ingredients(Bow, false);
        assert!(chosen.len() == 4 && Arc::ptr_eq(&chosen[0], &spring) && Arc::ptr_eq(&chosen[1], &mate));
        let bend = workshop::profile(&chosen);
        let mut other = chosen.clone();
        other[0] = branch.clone();
        let different = workshop::profile(&other);
        let alt = fabricate(Bow, &other);
        let spring_mesh = spring.shape.clone();
        let mass = bag.grams();
        assert!(bag.craft(Bow, false));
        let bow = bag.find(Bow).unwrap();
        assert!(same(&bow.parts, &chosen) && bag.find_id(spring.id).is_none());
        assert!(contains_id(&bow, spring.id) && contains_id(&bow, mate.id));
        assert!(!equal(&alt[0].shape, &bow.shape));
        assert!(bow.grams == stock_grams(&chosen));
        let mut bent = Mesh::default();
        let pose = workshop::limb_pose(&chosen, 1., bend.capacity, Some(&mut bent));
        assert!(distance(pose.rest, pose.nock) > 0.25);
        finite_mesh(&bent);
        assert!(equal(&spring.shape, &spring_mesh) && !equal(&bent, &bow.shape));
        assert!(bag.prefer(shaft.id));
        assert!(bag.craft(Arrow, false));
        assert!(bag.grams() == mass);
        let arrows = bag.of(Arrow);
        assert!(arrows.len() == 3);
        let mut total = 0;
        for arrow in &arrows {
            finite_mesh(&arrow.shape);
            let [stick, point, lash] = &arrow.parts[..] else { panic!() };
            assert!(Arc::ptr_eq(&stick.parts[0], &shaft));
            assert!(Arc::ptr_eq(&point.parts[0], &points[0]));
            assert!(lash.parts[0].item == Cord);
            assert!(contains_id(arrow, stone.id));
            assert!(stick.length >= shaft.length * 0.72);
            assert!(stock_grams(&arrow.parts) == arrow.grams);
            total += stick.grams;
            let speed = bend.speed(arrow, 1.);
            assert!(speed > bend.speed(arrow, 0.5) && speed > 1.);
            slow = slow.min(speed);
            fast = fast.max(speed);
            variation = variation.max((speed - different.speed(arrow, 1.)).abs());
        }
        assert!(total == shaft.grams);
        assert!(bag.craft(Axe, false) && bag.grams() == mass);
        let axe = bag.find(Axe).unwrap();
        assert!(Arc::ptr_eq(&axe.parts[0], &branch));
        assert!(contains_id(&axe, stone.id) && !contains_id(&axe, hammer.id));
        assert!(!bag.put(branch) && !bag.put(shaft) && !bag.put(spring));
        assert!(!bag.put_stock(&axe.parts));
        assert!(equal(&stone.shape, &original));
    }
    assert!(variation > 1.);
    println!("96 assemblies and 288 split arrows, {slow:.2} to {fast:.2} m/s. Changing a limb altered speed by up to {variation:.2} m/s. Maximum cut surface error {:.8}%.", 100. * worst);
}
