//! What grows where, and why. The land comes first: slope, height above the
//! water, exposure, sun, soil and wetness decide which biome a place can bear.
//! A biome splits into stands with one leading species and one age, and trees
//! in a stand compete for room. Everything here is a pure function of the
//! world seed and the ground, so any part of the map can be grown alone.
use crate::world::treeparts::Species;
use crate::world::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Biome { Oakwood, Birchwood, Pinewood, Firwood, Carr, Marsh, Meadow, Heath, Crag, Shore }
impl Biome {
    pub const COUNT: usize = 10;
    pub const ALL: [Biome; Self::COUNT] = [Biome::Oakwood, Biome::Birchwood, Biome::Pinewood, Biome::Firwood, Biome::Carr,
        Biome::Marsh, Biome::Meadow, Biome::Heath, Biome::Crag, Biome::Shore];
    pub fn name(self) -> &'static str {
        ["Oak and hazel wood", "Birch wood", "Pine forest", "Fir slope", "Willow carr", "Reed marsh", "Flood meadow", "Heath", "Crag and scree", "Shore"][self as usize]
    }
    /// The trees that can lead a stand, with their shares.
    fn leaders(self) -> &'static [(Species, f32)] {
        use Species::*;
        match self {
            Biome::Oakwood => &[(Oak, 0.72), (Maple, 0.28)],
            Biome::Birchwood => &[(Birch, 1.)],
            Biome::Pinewood | Biome::Crag => &[(Pine, 1.)],
            Biome::Firwood => &[(Fir, 1.)],
            Biome::Carr => &[(Willow, 0.86), (Birch, 0.14)],
            Biome::Meadow => &[(Oak, 0.45), (Maple, 0.30), (Willow, 0.25)],
            Biome::Heath => &[(Pine, 0.65), (Birch, 0.35)],
            Biome::Marsh | Biome::Shore => &[(Willow, 1.)],
        }
    }
    /// A tree that grows between the leaders, and how common it is.
    fn guest(self) -> (Species, f32) {
        match self {
            Biome::Oakwood => (Species::Birch, 0.09),
            Biome::Birchwood => (Species::Pine, 0.08),
            Biome::Pinewood => (Species::Birch, 0.07),
            Biome::Firwood => (Species::Birch, 0.05),
            _ => (Species::Birch, 0.05),
        }
    }
    /// The share of places where a tree tries to grow. Competition thins them.
    fn cover(self) -> f32 {
        match self {
            Biome::Oakwood => 0.40, Biome::Birchwood => 0.46, Biome::Pinewood => 0.34, Biome::Firwood => 0.50, Biome::Carr => 0.30,
            Biome::Marsh => 0.006, Biome::Meadow => 0.008, Biome::Heath => 0.022, Biome::Crag => 0.035, Biome::Shore => 0.,
        }
    }
}

/// The ground of one place, as a plant meets it.
#[derive(Clone, Copy, Debug)]
pub struct Site {
    pub height: f32,
    /// Metres above the nearest river or sea level.
    pub dry: f32,
    /// Rise per metre, and how squarely it faces the sun, from -1 to 1.
    pub slope: f32, pub sun: f32,
    /// Metres above the mean of the land around. Hollows are negative.
    pub exposure: f32,
    /// Depth of loose soil in metres, and the share of it that is sand.
    pub soil: f32, pub sand: f32,
    pub wet: f32,
    /// How near the sea is, from zero to one.
    pub coast: f32,
}

/// One tree that won its place.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Stem {
    /// The place in the grid of candidates. It never depends on other plants.
    pub key: i32,
    pub seed: u32,
    pub p: V2,
    pub species: Species,
    pub height: f32,
    /// From a sapling at zero to a giant at one.
    pub age: f32,
    /// Radius of the crown in metres.
    pub crown: f32,
    pub dead: bool,
}

/// A patch of one age and one leading species.
#[derive(Clone, Copy, Debug)]
pub struct Stand { pub seed: u32, pub age: f32, pub open: f32 }

pub struct Ecology<'a> { g: &'a WorldGenerator, seed: u32, sun: V2,
    /// A wide land climbs higher before trees give up, and its biomes are larger.
    rise: f32, breadth: f32,
    /// Room between crowns that just touch would be 1. About 200 grown trees
    /// to the hectare is what a frame has time for.
    room: f32,
    /// Share of the guests that find a place.
    guests: f32 }

/// Metres between candidates for a tree.
const PACE: f32 = 1.7;
/// Mean width of a stand in metres.
const STAND: f32 = 38.;
/// The widest crown. A place further away than two of these cannot compete.
const WIDEST: f32 = 4.4;

impl<'a> Ecology<'a> {
    pub fn new(g: &'a WorldGenerator) -> Self {
        let wide = g.shed.is_some();
        Ecology { g, seed: g.stream(211), sun: v2(-0.82, 0.57), rise: if wide { 0.42 } else { 1. }, breadth: if wide { 2.1 } else { 1. },
            room: if wide { 1.5 } else { 1.12 }, guests: if wide { 0.85 } else { 1. } }
    }
    fn field(&self, p: V2, metres: f32, kind: u32) -> f32 { noise(p.x / metres, p.y / metres, self.seed.wrapping_add(kind.wrapping_mul(7919))) }

    pub fn site(&self, p: V2) -> Site {
        let g = self.g;
        let h = g.height(p);
        let at = |x: f32, z: f32| g.height(p + v2(x, z));
        let grade = v2(at(2., 0.) - at(-2., 0.), at(0., 2.) - at(0., -2.)) * 0.25;
        let slope = length(grade);
        let sun = if slope > 0.001 { -dot(grade, self.sun) / slope * smooth(0., 0.5, slope) } else { 0. };
        let ring = |r: f32| (0..6).map(move |k| { let d = radial(k as f32 * TAU / 6.); at(d.x * r, d.z * r) });
        let around = ring(22.).sum::<f32>() / 6.;
        let low = ring(14.).fold(h, f32::min);
        let exposure = h - around;
        let river = if g.shed.is_some() { let d = g.dry(p, h); if d < h { d } else { f32::INFINITY } } else if matches!(g.region, Region::Islands | Region::Heath) { f32::INFINITY } else {
            let q = g.basin(p);
            // A river only wets the land beside it.
            h - g.stage(q.y) + max(0., q.x.abs() - g.breadth(q.y) - 10.) * 0.09
        };
        let coast = if g.region == Region::Heath && g.shed.is_none() { 0. } else { smooth(0.9, -0.5, low) * smooth(2.6, 0.9, h) * if river < h { 0. } else { 1. } };
        let sea = if g.region == Region::Heath && g.shed.is_none() { f32::INFINITY } else { h };
        let dry = min(river, sea);
        let gravel = smooth(0.55, 0.95, g.stratum(p, h));
        let sand = saturate(0.62 * self.field(p, 95., 1) + 0.28 * self.field(p, 31., 2) + 0.35 * coast + 0.25 * gravel + 0.02 * exposure);
        let soil = max(0.03, 1.05 - 0.95 * smooth(0.12, 0.85, slope) - 0.06 * max(0., exposure) + 0.03 * max(0., -exposure)
            - 0.45 * smooth(9., 28., h * self.rise) - 0.22 * gravel);
        let wet = saturate(0.42 * g.rain + 0.62 * smooth(2.6, 0.1, dry) - 0.035 * exposure - 0.26 * sand - 0.25 * smooth(0.1, 0.6, slope)
            - 0.10 * sun + 0.24 * (self.field(p, 60., 3) - 0.5));
        Site { height: h * self.rise, dry, slope, sun, exposure, soil, sand, wet, coast }
    }

    /// How well each biome suits a place. The values are only compared.
    pub fn suits(&self, p: V2, s: &Site) -> [f32; Biome::COUNT] {
        let flat = smooth(0.42, 0.10, s.slope);
        let deep = smooth(0.25, 0.85, s.soil);
        let high = smooth(6., 19., s.height);
        let bare = smooth(0.55, 1.0, s.slope);
        let (near, low) = (smooth(3.4, 0.9, s.dry), smooth(0.75, 0.25, s.dry));
        let away = smooth(0.7, 1.9, s.dry);
        // Broad fields decide between biomes that would do equally well.
        let taste = |k: u32| 0.62 + 0.76 * self.field(p, 120. * self.breadth, 20 + k);
        let mut out = [0f32; Biome::COUNT];
        let mut set = |b: Biome, v: f32| out[b as usize] = v * taste(b as u32);
        set(Biome::Oakwood, away * deep * (1. - 0.85 * high) * (1. - 0.55 * s.sand) * smooth(0.6, 0.25, s.slope) * 1.22);
        set(Biome::Birchwood, away * (0.50 + 0.30 * (1. - deep) + 0.35 * s.wet + 0.42 * smooth(0.52, 0.78, self.field(p, 85. * self.breadth, 9))) * (1. - 0.6 * high) * (1. - bare));
        set(Biome::Pinewood, away * (0.32 + 0.75 * s.sand + 0.05 * clamp(s.exposure, -4., 6.) - 0.35 * s.wet) * (1. - bare) * 1.05);
        set(Biome::Firwood, away * (0.28 + 0.72 * high - 0.32 * s.sun + 0.25 * s.wet) * smooth(0.10, 0.35, s.soil) * (1. - 0.75 * bare));
        set(Biome::Carr, near * smooth(0.18, 0.5, s.dry) * flat * (0.45 + 0.85 * s.wet) * (1. - s.coast) * 1.05);
        set(Biome::Marsh, low * flat * (0.75 + 0.6 * s.wet) * (1. - s.coast) * 1.2);
        set(Biome::Meadow, near * smooth(0.35, 0.9, s.dry) * smooth(0.26, 0.07, s.slope) * deep * (1. - s.coast) * 1.35);
        set(Biome::Heath, away * (0.30 + 0.5 * s.sand + 0.06 * clamp(s.exposure, 0., 7.) + 0.25 * (1. - deep)
            + if self.g.region == Region::Heath { 0.34 } else { 0. }) * (1. - 0.8 * bare) * 0.92);
        set(Biome::Crag, max(smooth(0.62, 1.05, s.slope) * 1.6, smooth(0.20, 0.05, s.soil) * 1.05) * smooth(0.8, 2., s.dry));
        set(Biome::Shore, max(s.coast * 1.7, smooth(0.25, -0.1, s.dry) * if s.height < 0.6 { 1.4 } else { 0.4 }));
        out
    }
    pub fn biome(&self, p: V2, s: &Site) -> Biome {
        let q = self.suits(p, s);
        Biome::ALL[(0..Biome::COUNT).max_by(|&a, &b| q[a].total_cmp(&q[b])).unwrap()]
    }
    /// The biome a single plant belongs to. Near an edge the two sides mix.
    fn drawn(&self, p: V2, s: &Site, r: &mut RNG) -> Biome {
        let q = self.suits(p, s).map(|v| v * (1. + 0.16 * (r.f() - 0.5)));
        Biome::ALL[(0..Biome::COUNT).max_by(|&a, &b| q[a].total_cmp(&q[b])).unwrap()]
    }
    /// The biome of the nearest sampled place, for grass and other small things.
    pub fn quick(&self, p: V2) -> Biome { self.g.sampled(p).unwrap_or_else(|| self.biome(p, &self.site(p))) }
    /// What leaves, needles, moss and bare soil make of the ground's colour.
    pub fn floor(&self, p: V2, s: &Site) -> V3 {
        const TONE: [C; Biome::COUNT] = [0x77803e, 0x8fa24b, 0x8a7f43, 0x5a6d3c, 0x64803f, 0x5c723c, 0x80a844, 0x86834f, 0x948f7a, 0xdcc48f];
        let q = self.suits(p, s);
        let best = q.iter().fold(0.001f32, |a, &b| a.max(b));
        let (mut sum, mut total) = (V3::ZERO, 0.);
        for (k, &v) in q.iter().enumerate() {
            let share = max(0., v / best - 0.80).powi(2);
            sum += rgb(TONE[k]) * share;
            total += share;
        }
        // A steep bank by the water suits nothing. It shows bare earth.
        if total > 0. { sum / total } else { rgb(TONE[Biome::Crag as usize]) }
    }
    /// The species that sheds its branches at a place.
    pub fn leader(&self, p: V2, biome: Biome) -> Species {
        let mut share = (hash32(self.stand(p).seed ^ biome as u32) >> 8) as f32 / 16777216.;
        let mut leader = biome.leaders()[0].0;
        for &(species, part) in biome.leaders() { leader = species; if share < part { break; } share -= part; }
        leader
    }
    /// Bushes in the gaps and along the edges of a wood.
    pub fn bushes(&self, trees: &[Stem]) -> Vec<Stem> {
        const PITCH: f32 = 2.9;
        let n = (self.g.extent().metres as f32 / PITCH) as i32;
        // Trees near each square of eight metres.
        let side = self.g.extent().metres / 8 + 1;
        let square = |p: V2| { let q = (p + self.g.extent().half()) / 8.; v2(q.x.floor(), q.y.floor()) };
        let mut near = vec![Vec::new(); (side * side) as usize];
        for (k, t) in trees.iter().enumerate() { let q = square(t.p); near[(q.y as i32 * side + q.x as i32) as usize].push(k); }
        let mut rows: Vec<Vec<Stem>> = vec![Vec::new(); n as usize];
        crate::work_ranges::work_each(&mut rows, |j, row| for i in 0..n {
            let key = j as i32 * n + i;
            let mut r = RNG::new(hash32(self.seed ^ hash32(key as u32 ^ 0xb05)));
            let p = (v2(i as f32, j as f32) + v2(r.range(0.1, 0.9), r.range(0.1, 0.9))) * PITCH - self.g.extent().half();
            if !self.g.extent().inside(p, 1.) { continue; }
            let s = self.site(p);
            if s.dry < 0.25 || s.slope > 0.8 || s.height > 32. { continue; }
            let (species, share, tall) = match self.drawn(p, &s, &mut r) {
                Biome::Oakwood => (Species::Hazel, 0.10, 2.3), Biome::Birchwood => (Species::Hazel, 0.05, 1.8),
                Biome::Pinewood => (Species::Juniper, 0.05, 1.5), Biome::Firwood => (Species::Juniper, 0.015, 1.1),
                Biome::Carr => (Species::Willow, 0.26, 2.2), Biome::Marsh => (Species::Willow, 0.03, 1.5),
                Biome::Meadow => (Species::Hazel, 0.025, 2.1), Biome::Heath => (Species::Juniper, 0.11, 1.4),
                Biome::Crag => (Species::Juniper, 0.04, 0.9), Biome::Shore => (Species::Willow, 0.012, 1.1),
            };
            // They gather in thickets rather than an even sprinkle.
            if !r.chance(share * 2.2 * smooth(0.35, 0.75, self.field(p, 17., 31))) { continue; }
            let q = square(p);
            let mut shade = 0.;
            let mut free = true;
            for z in max(0, q.y as i32 - 1)..=min(side - 1, q.y as i32 + 1) { for x in max(0, q.x as i32 - 1)..=min(side - 1, q.x as i32 + 1) {
                for &k in &near[(z * side + x) as usize] {
                    let d = distance(trees[k].p, p);
                    free &= d > 0.8;
                    if d < trees[k].crown { shade += 1.; }
                }
            } }
            if !free || (shade > 1. && r.chance(0.7)) { continue; }
            let height = tall * r.range(0.55, 1.15);
            row.push(Stem { key, seed: r.seed, p, species, height, age: 0.5, crown: height * 0.4, dead: false });
        });
        rows.concat()
    }
    pub fn stand(&self, p: V2) -> Stand {
        // Crooked edges, since no gap in a wood is a polygon.
        let q = (p + v2(self.field(p, 13., 5) - 0.5, self.field(p, 13., 6) - 0.5) * 13.) / STAND;
        let (i, j) = (q.x.floor() as i32, q.y.floor() as i32);
        let mut best = (f32::INFINITY, 0u32);
        for z in j - 1..=j + 1 { for x in i - 1..=i + 1 {
            let mut r = RNG::new(hash32(self.seed ^ hash32((x as u32).wrapping_mul(0x9e37).wrapping_add(z as u32)) ^ 0x57a4d));
            let c = v2(x as f32 + r.range(0.1, 0.9), z as f32 + r.range(0.1, 0.9));
            let d = distance_squared(c, q);
            if d < best.0 { best = (d, r.seed); }
        } }
        let mut r = RNG::new(best.1);
        // Most stands are middle-aged. A few are thickets or old growth.
        let age = r.f();
        Stand { seed: hash32(best.1), age: 0.12 + 0.88 * (0.55 * age + 0.45 * sq(age)), open: if r.chance(0.30) { 0.07 } else { 1. } }
    }
    fn size(species: Species, age: f32) -> (f32, f32) {
        // Height at full age, and the crown's radius as a share of it.
        let (tall, wide) = match species {
            Species::Pine => (10.5, 0.17), Species::Fir => (11.5, 0.17), Species::Birch => (9.5, 0.17), Species::Oak => (9.5, 0.40),
            Species::Maple => (9., 0.29), Species::Willow => (7., 0.38), Species::Hazel => (3., 0.40), Species::Juniper => (2., 0.35),
        };
        let h = tall * (0.16 + 0.84 * age.powf(0.7));
        (h, min(WIDEST, h * wide))
    }
    fn grid(&self) -> i32 { (self.g.extent().metres as f32 / PACE) as i32 }
    /// The tree that would grow at one place of the grid if it stood alone.
    fn candidate(&self, i: i32, j: i32) -> Option<Stem> {
        let n = self.grid();
        if i < 0 || j < 0 || i >= n || j >= n { return None; }
        let key = j * n + i;
        let mut r = RNG::new(hash32(self.seed ^ hash32(key as u32 ^ 0x7ee5)));
        let p = (v2(i as f32, j as f32) + v2(r.range(0.08, 0.92), r.range(0.08, 0.92))) * PACE - self.g.extent().half();
        if !self.g.extent().inside(p, 1.) { return None; }
        let s = self.site(p);
        if s.dry < 0.31 || s.slope > 1.05 || s.height > 34. { return None; }
        let (biome, stand) = (self.drawn(p, &s, &mut r), self.stand(p));
        let open = if biome.cover() > 0.2 { stand.open } else { 1. };
        if !r.chance(biome.cover() * open) { return None; }
        let leader = self.leader(p, biome);
        let (other, some) = biome.guest();
        let guest = r.chance(self.guests * some);
        let species = if guest { other } else { leader };
        // Saplings wait in every stand. They live where the crowns leave room.
        let mut age = if r.chance(0.16) { r.range(0.02, 0.22) } else { clamp(stand.age * r.range(0.72, 1.18), 0.05, 1.) };
        // A tree alone in the open had centuries without neighbours.
        if biome == Biome::Meadow { age = r.range(0.7, 1.); }
        let hardship = match biome { Biome::Crag => 0.42, Biome::Heath => 0.68, _ => 1. } * (1. - 0.3 * smooth(0.45, 0.1, s.soil)) * (1. - 0.25 * smooth(4., 9., s.exposure));
        let (height, crown) = Self::size(species, age);
        let height = max(0.7, height * hardship * r.range(0.9, 1.1));
        let dead = age > 0.35 && r.chance(0.025 + 0.05 * smooth(0.6, 1., age));
        Some(Stem { key, seed: r.seed, p, species, height, age, crown: crown * hardship, dead })
    }
    /// Whether `a` takes the light from `b`. The order is total, so any part
    /// of a wood settles the same way whichever tree is asked first.
    fn above(a: &Stem, b: &Stem) -> bool { (a.height, a.key) > (b.height, b.key) }
    fn crowd(&self, a: &Stem, b: &Stem) -> bool {
        // Two leaders keep their crowns apart. A sapling bears some shade.
        let shade = if b.age < 0.23 || a.age < 0.23 { 0.62 } else { 0.86 };
        distance_squared(a.p, b.p) < sq(max(0.75, (a.crown + b.crown) * shade * self.room))
    }
    /// All trees of the map, in the order of their keys.
    pub fn trees(&self) -> Vec<Stem> {
        let n = self.grid();
        let mut rows: Vec<Vec<Option<Stem>>> = (0..n).map(|_| Vec::new()).collect();
        crate::work_ranges::work_each(&mut rows, |j, row| row.extend((0..n).map(|i| self.candidate(i, j as i32))));
        let all: Vec<Option<Stem>> = rows.into_iter().flatten().collect();
        let mut order: Vec<usize> = (0..all.len()).filter(|&k| all[k].is_some()).collect();
        order.sort_by(|&a, &b| { let (a, b) = (all[a].as_ref().unwrap(), all[b].as_ref().unwrap()); b.height.total_cmp(&a.height).then(b.key.cmp(&a.key)) });
        let reach = (2. * WIDEST * 0.86 * self.room / PACE).ceil() as i32 + 1;
        let mut stands = vec![false; all.len()];
        for k in order {
            let b = all[k].as_ref().unwrap();
            let (i, j) = (k as i32 % n, k as i32 / n);
            let free = (max(0, j - reach)..=min(n - 1, j + reach)).all(|z| (max(0, i - reach)..=min(n - 1, i + reach)).all(|x| {
                let q = (z * n + x) as usize;
                !stands[q] || !self.crowd(all[q].as_ref().unwrap(), b)
            }));
            stands[k] = free;
        }
        debug_assert!(all.iter().flatten().zip(all.iter().flatten().skip(1)).all(|(a, b)| Self::above(a, b) != Self::above(b, a)));
        all.into_iter().zip(stands).filter(|(_, s)| *s).filter_map(|(t, _)| t).collect()
    }
}

#[cfg(test)]
mod checks {
    use super::*;
    fn land(seed: u64) -> WorldGenerator { let mut g = WorldGenerator::new(seed); g.generate(); g }
    #[test]
    fn woods_have_leaders_and_room() {
        let (mut alike, mut pairs, mut kinds) = (0, 0, [false; Biome::COUNT]);
        for seed in 1..=12 {
            let g = land(seed);
            let e = Ecology::new(&g);
            let trees = e.trees();
            assert!(trees == e.trees(), "the same seed grew two forests");
            for t in &trees {
                let s = e.site(t.p);
                assert!(s.dry >= 0.31 && g.extent().inside(t.p, 1.), "a tree stands in water");
                kinds[e.biome(t.p, &s) as usize] = true;
            }
            for (i, a) in trees.iter().enumerate() {
                let next = trees.iter().enumerate().filter(|(k, _)| *k != i).min_by(|x, y| distance_squared(x.1.p, a.p).total_cmp(&distance_squared(y.1.p, a.p)));
                if let Some((_, b)) = next && distance(a.p, b.p) < 8. {
                    pairs += 1;
                    alike += (a.species == b.species) as usize;
                    assert!(!e.crowd(a, b), "two trees share one place");
                }
            }
        }
        assert!(alike as f32 > 0.72 * pairs as f32, "{alike} of {pairs} neighbours share a species");
        assert!(kinds.iter().filter(|k| **k).count() >= 7, "{kinds:?}");
    }
    /// A kilometre holds several kinds of country, some of them wide.
    #[test]
    fn wide_lands_have_wide_biomes() {
        const STEP: f32 = 10.;
        let survey = |seed: u64| {
            let mut g = WorldGenerator::revised(seed, WorldSpec::WIDE);
            g.generate();
            let e = Ecology::new(&g);
            let n = (g.extent().metres as f32 / STEP) as usize;
            let at = |i: usize| v2((i % n) as f32 + 0.5, (i / n) as f32 + 0.5) * STEP - 0.5 * n as f32 * STEP;
            let map: Vec<Option<Biome>> = (0..n * n).map(|i| { let s = e.site(at(i)); (s.dry >= 0.31).then(|| e.biome(at(i), &s)) }).collect();
            let kinds = Biome::ALL.iter().filter(|b| map.iter().filter(|m| **m == Some(**b)).count() >= 25).count();
            let (mut seen, mut wide) = (vec![false; n * n], [false; Biome::ALL.len()]);
            for first in 0..n * n {
                if seen[first] || map[first].is_none() { continue; }
                let (mut lo, mut hi, mut list, mut cells) = ((n, n), (0, 0), vec![first], 0);
                seen[first] = true;
                while let Some(i) = list.pop() {
                    let (x, z) = (i % n, i / n);
                    cells += 1;
                    (lo, hi) = ((lo.0.min(x), lo.1.min(z)), (hi.0.max(x), hi.1.max(z)));
                    let next = [(x > 0).then(|| i - 1), (x + 1 < n).then(|| i + 1), (z > 0).then(|| i - n), (z + 1 < n).then(|| i + n)];
                    for j in next.into_iter().flatten() { if !seen[j] && map[j] == map[first] { seen[j] = true; list.push(j); } }
                }
                if (hi.0 - lo.0).max(hi.1 - lo.1) as f32 * STEP >= 200. && cells as f32 * sq(STEP) > 10000. { wide[Biome::ALL.iter().position(|b| Some(*b) == map[first]).unwrap()] = true; }
            }
            let wide = wide.iter().filter(|w| **w).count();
            (kinds < 5 || wide < 2).then(|| format!("seed {seed}: {kinds} biomes, {wide} of them over 200 m across"))
        };
        // Each seed stands alone, so four threads share them out.
        let poor: Vec<String> = std::thread::scope(|s| {
            let parts: Vec<_> = (1..=4u64).map(|k| { let survey = &survey; s.spawn(move || (k..=100).step_by(4).filter_map(survey).collect::<Vec<_>>()) }).collect();
            parts.into_iter().flat_map(|p| p.join().unwrap()).collect()
        });
        assert!(poor.is_empty(), "{}", poor.join("\n"));
    }
}
