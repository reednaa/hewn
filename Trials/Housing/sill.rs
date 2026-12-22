use hewn::housing_contact::HouseContact;
use hewn::world::*;

/// Exhaust the available natural sill stock. This geometry check operates
/// on references to the specimens at their growth sites. No saved state,
/// inventory or original geometry is changed by the comparison.
fn main() {
    let mut tested = 0;
    for scene in 0..3 {
        let mut w = Box::new(World::new());
        w.scene = scene;
        w.style = BedStyle::Joined;
        w.build(None).unwrap();
        let parts = || w.survival.nodes.iter().flat_map(|n| &n.objects);
        let poles: Stock = parts().filter(|p| fits_log(HousePart::Deck, p)).cloned().collect();
        let stones: Stock = parts().filter(|p| p.item == Item::Stone).take(4).cloned().collect();
        assert!(poles.len() >= 2 && stones.len() == 4);
        let eye = Eye::new(v3(0., w.ground(0., 11.5) + 1.58, 11.5), 0., -0.36);
        w.housing.toggle();
        Housing::update(&mut w, eye);
        let mut p = w.housing.proposed().clone();
        assert!(w.housing.selected() == HousePart::Deck && distance(p.center, v2(0., 8.)) < 0.001);
        for (k, pole) in poles.iter().enumerate() {
            p.stock[0] = [pole, &poles[(k + 1) % poles.len()]].into_iter().chain(&stones).cloned().collect();
            let mut mesh = Mesh::default();
            house_art::deck(&mut house_art::Assembly::new(&mut mesh), &p);
            let mut hit = HouseContact::default();
            hit.add(&mesh, 0, 0, HousePart::Deck, 0);
            for side in [1, 3] {
                for j in 0..=82 {
                    let q = p.world(0., j as f32 * 0.025, side);
                    assert!(!hit.blocked(&mesh, 0, q, p.grade(q), 0.197), "Obstructed in scene {scene} at pole {k} side {side}");
                }
                tested += 1;
            }
        }
        println!("Scene {scene} cleared {} crossings", 2 * poles.len());
    }
    println!("All {tested} crossings cleared");
}
