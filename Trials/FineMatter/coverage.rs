use hewn::wood_grid::WOOD_PITCH;
use hewn::world::*;

/// Count representable material addresses on the actual three landscapes.
/// Only measure the frame of each limb, never allocate a dense volume.
#[derive(Default)]
struct Stats { parts: i32, sites: i64, largest: i64, paged: i32 }
impl Stats {
    fn count(&mut self, n: i64) {
        self.paged += (n > i32::MAX as i64) as i32;
        self.largest = self.largest.max(n);
        self.sites += n;
        self.parts += 1;
    }
}
fn main() {
    for scene in 0..3 {
        let mut w = Box::new(World::new());
        w.scene = scene;
        w.style = BedStyle::Joined;
        w.build(None).unwrap();
        let (mut wood, mut stone) = (Stats::default(), Stats::default());
        for l in w.forest.trees.iter().map(|t| &t.shape).chain(w.forest.wood.iter().map(|b| &b.shape)).flat_map(|m| &m.limbs) {
            if l.role == TreeRole::Foliage { continue; }
            let cells = |x: f32| ((x / WOOD_PITCH).ceil() as i64).max(1);
            let (x, y) = (2 * cells(l.r0.max(l.r1)) + 1, cells(distance(l.b, l.a)));
            assert!(y < 65536);
            wood.count(x * y * x);
        }
        let mesh = &w.props;
        let mut visited = vec![false; mesh.v.len() / 3];
        let (mut open, mut covered) = (0, 0);
        for i in (0..mesh.v.len()).step_by(3) {
            let p = mesh.v[i].pos();
            if visited[i / 3] || !mineral::usable(mesh, i as i32, false) || p.x.abs() > 18.5 || !(-2.5..=23.).contains(&p.z)
                || !stone_offset(&*w, mesh.v[i].attrs >> 16).is_finite() { continue; }
            let Some(rock) = mineral::source(mesh, mesh.v.len(), i as i32, scene, false, None) else { open += 1; continue };
            for f in &rock.faces { visited[f.face as usize / 3] = true; }
            covered += rock.faces.len();
            stone.count(rock.count());
        }
        println!("{scene} wood {} limbs, {} sites, largest {}, {} paged", wood.parts, wood.sites, wood.largest, wood.paged);
        println!("{scene} stone {} bodies, {} sites, largest {}, {} paged, {covered} covered faces and {open} unassigned",
            stone.parts, stone.sites, stone.largest, stone.paged);
        assert!(wood.paged == 0);
    }
}
