use hewn::industry::remainder;
use hewn::walker::*;

/// The route planner can see the location of natural clusters. Progress is
/// limited to the same movement, contact, inventory and crafting APIs as play.
pub struct Expedition<'a> { pub w: &'a mut World, pub walker: Walker, pub e: Eye, pub metres: f32, pub frames: i32, pub visited: Vec<i32>,
    pub film: Option<Box<dyn FnMut(&World, Eye, i32) + 'a>> }
impl<'a> Expedition<'a> {
    pub fn new(w: &'a mut World) -> Expedition<'a> { let e = w.spawn; Expedition { w, walker: Walker::default(), e, metres: 0., frames: 0, visited: Vec::new(), film: None } }
    fn step(&mut self, axes: V2) {
        let old = self.e.p;
        self.walker.advance(self.w, &mut self.e, axes, false, false, 1. / 30.);
        self.metres += distance(self.e.p.xz(), old.xz());
        self.w.step(self.e, 1. / 30.);
        self.frames += 1;
        if let Some(film) = &mut self.film { film(self.w, self.e, self.frames); }
    }
    /// The next unvisited cluster that lies within 45 metres.
    fn choose(&self, kind: Item, needed: i32) -> Option<i32> {
        let s = &self.w.survival;
        let cost = |i: i32| distance(self.e.p, s.focus(i)) + if (s.nodes[i as usize].objects.len() as i32) < needed { 3. } else { 0. };
        (0..s.nodes.len() as i32).filter(|&i| {
            let n = &s.nodes[i as usize];
            s.active(i) && n.item() == kind && !valid_item(n.tool) && !self.visited.contains(&i)
        }).map(|i| (cost(i), i)).filter(|c| c.0 < 45.).min_by(|a, b| a.0.total_cmp(&b.0)).map(|c| c.1)
    }
    pub fn axe(&mut self) -> bool {
        for kind in [Item::Stone, Item::Stick, Item::Fibre] {
            let needed = if kind == Item::Stick { 1 } else { 2 };
            let mut tries = 0;
            while self.w.survival.inv.count(kind) < needed {
                let Some(id) = self.choose(kind, needed).filter(|_| tries < 5) else { return false };
                tries += 1;
                self.visited.push(id);
                self.gather(id);
            }
        }
        for item in [Item::Stone, Item::Cord, Item::Axe] {
            if !Actions::craft(self.w, item) { return false; }
            for _ in 0..16 { self.step(V2::ZERO); }
        }
        self.w.survival.inv.has(Item::Axe, 1)
    }
    fn gather(&mut self, id: i32) {
        for j in 0..570 {
            let target = self.w.survival.focus(id);
            let mut aim = self.e;
            aim.look_at(target);
            let diff = remainder(aim.yaw - self.e.yaw, TAU);
            self.e.yaw += clamp(diff, -0.098, 0.098);
            let range = distance(self.e.p.xz(), target.xz());
            let pitch = if range < 3. { aim.pitch } else { max(-0.29, aim.pitch) };
            self.e.pitch += clamp(pitch - self.e.pitch, -0.075, 0.075);
            if range < 1.58 && Actions::resource(self.w, self.e) == id {
                if Actions::interact(self.w, self.e) { for _ in 0..9 { self.step(V2::ZERO); } }
                return;
            }
            self.step(v2(0., if diff.abs() < 0.27 { 1. } else { 0. }));
            if j > 50 && length_squared(self.walker.velocity) < 0.001 && range > 2. { return; }
        }
    }
}
#[allow(dead_code)]
fn main() {
    let first = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(7);
    for seed in first..first + 10 {
        let mut w = Box::new(World::new());
        w.generate(seed);
        w.build(None).unwrap();
        let mut run = Expedition::new(&mut w);
        let ok = run.axe();
        eprintln!("Seed {seed}, {:.1} m in {:.1} s, {} sites, {}", run.metres, run.frames as f32 / 30., run.visited.len(),
            if ok { "axe ready" } else { &run.w.actions.message });
        if ok { return; }
    }
    std::process::exit(1);
}
