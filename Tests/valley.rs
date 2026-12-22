use hewn::archive;
use hewn::distant_ground::DistantGround;
use hewn::field_run::*;
use hewn::matter::LITRE;
use hewn::soil_impact::*;

fn area(m: &Mesh) -> f64 {
    m.v.chunks_exact(3).map(|t| {
        let [a, b, c] = [0, 1, 2].map(|k| t[k].pos().xz());
        let det = cross2(c - a, b - a) as f64;
        assert!(det >= -0.0000001);
        det * 0.5
    }).sum()
}
fn distant(bed: &Bed) {
    let mut lod = DistantGround::default();
    let mut low = Mesh::default();
    let mut reduced = 0;
    for (i, patch) in bed.patches.iter().enumerate() {
        low.v.clear();
        if !lod.patch(&mut low, bed, i as i32) { continue; }
        assert!(patch.revision == 1);
        assert!((area(&low) - area(&patch.mesh)).abs() < 1.0e-5);
        reduced += 1;
    }
    assert!(reduced > (0.98 * bed.patches.len() as f32) as i32);
}
fn valley(scene: i32) {
    let mut w = Box::new(World::default());
    w.style = BedStyle::Joined;
    w.scene = scene;
    w.build(None).unwrap();
    if scene == 0 { distant(&w.bed); }
    let before = w.bed.inventory();
    let (mut moved, mut touched) = (0, Vec::new());
    for p in [v2(-17.2, -1.2), v2(17.6, -0.96), v2(16.93, 21.54), v2(-17.47, 21.81), v2(-6.4, 7.53), v2(8.2, 12.46), v2(0., 20.3), v2(-0.5, 8.3)] {
        let b = &mut w.bed;
        let id = b.receiving_cell(p);
        assert!(id >= 0 && distance(p, b.cells[id as usize].site) < 2.4);
        let c = &b.cells[id as usize];
        let was = c.volume();
        let site = up(c.site, c.elevation());
        let hit = b.hit(site + Y * 1.12, -Y, 2.65).unwrap();
        assert!(distance(site, hit) < 0.002);
        let amount = press_soil(b, &TimberStrike { point: site, normal: Y, joules: 64., impulse: 97., ..Default::default() }, 0., V2::ZERO);
        assert!(amount > 0 && b.cells[id as usize].volume() < was);
        b.update_meshes();
        assert!(!DistantGround::default().patch(&mut Mesh::default(), b, Bed::block(id % Bed::COLS, id / Bed::COLS)));
        touched.push(id);
        moved += amount;
    }
    assert!(touched.iter().any(|&i| i >= 65536));
    assert!(w.bed.inventory() == before && w.bed.conserved(&Mix::default()));
    if scene == 0 {
        let was = w.bed.revision;
        w.step_on_soil(v2(-0.26, 7.8), v2(0., -1.), 2.46, 3.2);
        assert!(w.bed.revision > was && w.bed.conserved(&Mix::default()));
        let mut f = FieldRun::new(&mut w);
        f.first_tools().unwrap();
        f.equip(Item::Axe).unwrap();
        let mut struck = false;
        for i in 0..12 {
            if struck { break; }
            let p = v2(0.09 * i as f32, 8.07);
            f.eye = Eye::new(up(p, f.w.floor(p) + 1.13), 0.1, -1.08 - 0.032 * i as f32);
            let h = f.forecast(f.eye);
            if h.surface != Impact::Soil || h.energy < 4. { continue; }
            let total = f.w.bed.cells[h.face as usize].volume();
            f.chop().unwrap();
            struck = f.w.bed.cells[h.face as usize].volume() < total;
        }
        assert!(struck && f.w.bed.conserved(&Mix::default()));
    }
    let eye = w.camera(0.);
    let save = archive::capture(&mut w, eye, 1.).unwrap();
    let mut restored = Box::new(World::default());
    restored.scene = scene;
    restored.style = w.style;
    restored.build(None).unwrap();
    let (mut eye, mut t) = (Eye::default(), 0.);
    archive::resume(&mut restored, &mut eye, &mut t, &save).unwrap();
    for &id in &touched {
        let (a, b) = (&w.bed.cells[id as usize], &restored.bed.cells[id as usize]);
        assert!(a.volume() == b.volume());
        assert!(a.source == id as u32);
    }
    assert!(save == archive::capture(&mut restored, eye, t).unwrap());
    println!("Scene {scene}, {} soil columns. Moved {:.3} L across eight sites including the valley corners. Exact roundtrip.",
        Bed::COUNT, moved as f64 / LITRE as f64);
}
fn main() { for i in 0..3 { valley(i); } }
