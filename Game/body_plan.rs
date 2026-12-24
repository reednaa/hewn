//! The inside of a body: every bone, muscle, vessel, nerve and organ as 2 mm
//! tissue, in the resting pose of the skin around it. `Art/Body/whole.py`
//! fits it to the skin. What is hit, what is drawn and what stops working all
//! come from here.
use crate::anatomy::anatomy::*;
use crate::error::{fail, Error, Res};
use crate::math::*;
use crate::shaping::shaping::Frame;
use crate::skin::Build;
use std::collections::BTreeMap;
use std::sync::LazyLock;

const CELL: f32 = 0.002;
const TILE: usize = 8;
/// A structure of the body, such as one muscle. Zero is air.
pub type Piece = u16;
const PIECE: u16 = 0x7ff;

static PLANS: [LazyLock<Res<Plan>>; 2] = [LazyLock::new(|| Plan::load(Build::Man)), LazyLock::new(|| Plan::load(Build::Woman))];
/// Load both bodies, or say why the game cannot start.
pub fn ready() -> Res {
    std::thread::scope(|s| { s.spawn(|| LazyLock::force(&PLANS[1])); LazyLock::force(&PLANS[0]); });
    PLANS.iter().try_for_each(|p| p.as_ref().map(|_| ()).map_err(|e| Error::new(e.0.clone())))
}

/// Things a limb can do. Each has its own muscles, tendons and nerves.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(usize)]
pub enum Act {
    /// Move the upper arm at the shoulder.
    Reach,
    /// Bend the elbow, to pull.
    Pull,
    /// Straighten the elbow, to push.
    Push,
    /// Close the fingers.
    Close,
    /// Open the fingers and steady the wrist.
    Open,
    /// Straighten the hip and carry the body on it.
    Hip,
    /// Straighten the knee.
    Knee,
    /// Bend the knee.
    Fold,
    /// Push off with the foot.
    Spring,
    /// Lift the foot clear of the ground.
    Lift,
}
pub const ACTS: usize = 10;
/// Muscles whose names hold one of the words, and the nerves that drive them.
struct Drive { muscles: &'static [&'static str], not: &'static [&'static str], nerves: &'static [&'static str] }
const DRIVES: [Drive; ACTS] = {
    const fn d(muscles: &'static [&'static str], not: &'static [&'static str], nerves: &'static [&'static str]) -> Drive { Drive { muscles, not, nerves } }
    [d(&["deltoid", "pectoralis major", "spinatus", "latissimus dorsi", "teres", "subscapularis", "serratus anterior"], &["pronator"], &[]),
    d(&["biceps brachii", "brachialis", "brachioradialis"], &[], &[]),
    d(&["triceps brachii", "anconeus"], &[], &["radial nerve"]),
    d(&["flexor digitorum superficialis", "flexor digitorum profundus", "flexor pollicis", "adductor pollicis", "opponens", "interossei of", "lumbricals of", "flexor digiti minimi"], &["foot"], &["median nerve", "ulnar nerve"]),
    d(&["extensor digitorum", "extensor carpi", "extensor pollicis", "extensor indicis", "abductor pollicis longus"], &["longus toe", "extensor digitorum longus", "extensor digitorum brevis"], &["radial nerve"]),
    d(&["gluteus", "iliacus", "psoas major", "adductor magnus", "adductor longus", "adductor brevis"], &[], &[]),
    d(&["rectus femoris", "vastus"], &[], &["femoral nerve"]),
    d(&["biceps femoris", "semitendinosus", "semimembranosus"], &[], &["sciatic nerve"]),
    d(&["gastrocnemius", "soleus", "calcaneal", "tibialis posterior", "flexor hallucis longus", "flexor digitorum longus"], &[], &["sciatic nerve", "tibial nerve"]),
    d(&["tibialis anterior", "extensor digitorum longus", "extensor hallucis longus", "fibularis"], &[], &["sciatic nerve", "common fibular nerve"])]
};
/// A share of a cross-section that ends the use of a part when it is cut.
/// A blade is swept as three lines, so it cuts more than it counts.
const SPENT: [f32; TISSUES] = {
    let mut s = [0.2; TISSUES];
    s[MUSCLE] = 0.15;
    s[TENDON] = 0.30;
    s[BONE] = 0.17;
    s[NERVE] = 0.50;
    s
};
pub struct Thing { pub name: String, pub tissue: Tissue, pub cells: u32, pub area: f32, axis: [V3; 2], pub middle: V3 }
/// The surface of one section, as its reach around a centre line.
#[derive(Default)]
struct Shell { low: f32, middle: Vec<V2>, reach: Vec<[f32; SIDES]> }
const SIDES: usize = 48;
const ROW: f32 = 0.006;
/// Where to aim for each of `TARGETS`.
pub struct Plan {
    low: [i32; 3], size: [usize; 3], tiles: [usize; 3],
    index: Vec<u32>, cells: Vec<u16>,
    pub things: Vec<Thing>,
    rest: [Frame; PARTS], stretch: [f32; PARTS],
    shell: [Shell; PARTS],
    /// Half the size of the box around a section's origin that holds it.
    pub bounds: [V3; PARTS],
    /// Which structures each section has cells of.
    held: Vec<Vec<bool>>,
    /// Half the true width and depth of a section.
    pub half: [V3; PARTS],
    /// Middle of the joint that each section hangs from, in the resting body.
    joint: [V3; PARTS],
    /// First and last cell of each section in the grid.
    span: [[[usize; 3]; 2]; PARTS],
    /// Per side: muscles with their share, each with its tendon.
    drives: [[Vec<(Piece, f32, Piece)>; ACTS]; 2],
    nerves: [[Vec<Piece>; ACTS]; 2],
    bones: [Vec<(Piece, f32)>; PARTS],
    /// Cells across the main artery and vein of a section.
    pub bore: [[f32; 2]; PARTS],
    pub aim: Vec<V3>,
}
/// How far the skin of one section reaches into the next, around the joint.
const OVERLAP: [f32; PARTS] = [0.050, 0.060, 0.110, 0.110, 0., 0.100, 0.100, 0.048, 0.048, 0.032, 0.032, 0.080, 0.080, 0.062, 0.062, 0.045, 0.045];
/// The section that each one hangs from.
pub const PARENT: [usize; PARTS] = [NECK, CHEST, BELLY, HIPS, HIPS, CHEST, CHEST, L_ARM, R_ARM, L_FORE, R_FORE, HIPS, HIPS, L_THIGH, R_THIGH, L_CALF, R_CALF];

struct Reader<'a>(&'a [u8]);
impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Res<&'a [u8]> {
        if self.0.len() < n { fail!("The file ends early"); }
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        Ok(a)
    }
    fn u32(&mut self) -> Res<u32> { Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap())) }
}
impl Plan {
    pub fn of(build: Build) -> &'static Plan { PLANS[build as usize].as_ref().unwrap_or_else(|e| panic!("{}", e.0)) }
    fn load(build: Build) -> Res<Plan> {
        let path = crate::metal::resource("Assets").join("Body").join(format!("{}.tissue", ["man", "woman"][build as usize]));
        let bytes = std::fs::read(&path).map_err(|e| Error::new(format!("Could not read {}. {e}", path.display())))?;
        let (rest, stretch) = build.skin().sections();
        Self::read(&bytes, rest, stretch).map_err(|e| Error::new(format!("{}. {}", path.display(), e.0)))
    }
    pub fn read(bytes: &[u8], rest: [Frame; PARTS], stretch: [f32; PARTS]) -> Res<Plan> {
        let mut r = Reader(bytes);
        if r.take(4)? != b"HTIS" || r.u32()? != 1 { fail!("Not a body this build can read"); }
        let n = r.u32()? as usize;
        if n == 0 || n >= PIECE as usize { fail!("The body has too many parts"); }
        let mut things = vec![Thing { name: String::new(), tissue: AIR, cells: 0, area: 0., axis: [X, Y], middle: V3::ZERO }];
        for _ in 0..n {
            let h = r.take(2)?;
            let name = std::str::from_utf8(r.take(h[1] as usize)?).map_err(|_| Error::new("A name is damaged"))?.to_string();
            if h[0] == 0 || h[0] as usize >= TISSUES { fail!("A part has no tissue"); }
            things.push(Thing { name, tissue: h[0] as Tissue, cells: 0, area: 0., axis: [X, Y], middle: V3::ZERO });
        }
        let low = [r.u32()? as i32, r.u32()? as i32, r.u32()? as i32];
        let size = [r.u32()? as usize, r.u32()? as usize, r.u32()? as usize];
        if size.iter().any(|&s| s == 0 || s > 2048) || low.iter().any(|l| l.abs() > 4096) { fail!("The body has no size"); }
        let tiles = size.map(|s| s.div_ceil(TILE));
        let runs = r.u32()? as usize;
        if runs > 1 << 24 { fail!("The body is too large"); }
        let (lengths, values) = (r.take(runs * 2)?, r.take(runs * 2)?);
        if !r.0.is_empty() { fail!("The body has extra data"); }
        let short = |b: &[u8], i: usize| u16::from_le_bytes([b[2 * i], b[2 * i + 1]]);
        let mut p = Plan {
            low, size, tiles, index: vec![0; tiles[0] * tiles[1] * tiles[2]], cells: vec![0; TILE * TILE * TILE],
            things, rest, stretch, shell: std::array::from_fn(|_| Shell::default()), bounds: [V3::ZERO; PARTS], held: Vec::new(), half: [V3::ZERO; PARTS], joint: [V3::ZERO; PARTS], span: [[[usize::MAX; 3], [0; 3]]; PARTS],
            drives: Default::default(), nerves: Default::default(), bones: Default::default(), bore: [[0.; 2]; PARTS], aim: Vec::new(),
        };
        // First and second moments of every part, to find how it runs.
        let mut sums = vec![[0f64; 10]; n + 1];
        let mut flow = [[0u32; 2]; PARTS];
        let (mut at, total) = (0usize, size[0] * size[1] * size[2]);
        for i in 0..runs {
            let (len, value) = (short(lengths, i) as usize, short(values, i));
            if at + len > total { fail!("The body does not fit its size"); }
            if value != 0 {
                let (piece, part) = ((value & PIECE) as usize, (value >> 11) as usize);
                if piece == 0 || piece > n || part >= PARTS { fail!("A cell has no part"); }
                let tissue = p.things[piece].tissue;
                if tissue == VESSEL { flow[part][0] += len as u32; }
                if tissue == VEIN { flow[part][1] += len as u32; }
                for k in at..at + len {
                    let c = [k / (size[1] * size[2]), k / size[2] % size[1], k % size[2]];
                    let page = c[0] / TILE + tiles[0] * (c[1] / TILE + tiles[1] * (c[2] / TILE));
                    if p.index[page] == 0 {
                        p.index[page] = p.cells.len() as u32;
                        p.cells.resize(p.cells.len() + TILE * TILE * TILE, 0);
                    }
                    p.cells[p.index[page] as usize + c[0] % TILE + TILE * (c[1] % TILE + TILE * (c[2] % TILE))] = value;
                    for i in 0..3 { p.span[part][0][i] = p.span[part][0][i].min(c[i]); p.span[part][1][i] = p.span[part][1][i].max(c[i]); }
                    let s = &mut sums[piece];
                    let [x, y, z] = c.map(|v| v as f64);
                    for (s, v) in s.iter_mut().zip([1., x, y, z, x * x, y * y, z * z, x * y, y * z, z * x]) { *s += v; }
                }
            }
            at += len;
        }
        if at != total { fail!("The body does not fill its size"); }
        for (t, s) in p.things.iter_mut().zip(&sums).skip(1) { t.measure(s, low); }
        for k in 0..PARTS {
            let (f, up) = (&p.rest[k], [0.078, 0.051, 0.124, 0.093, 0., 0.141, 0.141, 0.141, 0.141, 0.046, 0.046, 0.195, 0.195, 0.195, 0.195, 0.040, 0.040][k]);
            let down = k <= BELLY;
            p.joint[k] = f.point(v3(0., if down { -up } else { up } / p.stretch[k], if k >= L_FOOT { 0.065 } else { 0. }));
        }
        p.wrap();
        for k in 0..PARTS {
            let long = 2. * p.half[k].y / CELL;
            p.bore[k] = flow[k].map(|v| max(4., v as f32 / long));
        }
        p.wire()?;
        Ok(p)
    }
    /// Which muscles, nerves and bones each ability needs.
    fn wire(&mut self) -> Res {
        for (s, side) in ["left ", "right "].into_iter().enumerate() {
            let find = |words: &[&str], not: &[&str], tissue: Tissue| -> Vec<Piece> {
                self.things.iter().enumerate().filter(|(_, t)| t.tissue == tissue && t.cells > 0 && t.name.contains(side) && !not.iter().any(|w| t.name.contains(w)) && words.iter().any(|w| t.name.contains(w)))
                    .map(|(i, _)| i as Piece).collect()
            };
            let mut drives: [Vec<(Piece, f32, Piece)>; ACTS] = Default::default();
            let mut nerves: [Vec<Piece>; ACTS] = Default::default();
            for (i, d) in DRIVES.iter().enumerate() {
                for m in find(d.muscles, d.not, MUSCLE) {
                    let name = format!("{} tendon", self.things[m as usize].name);
                    let mut tendon = self.things.iter().position(|t| t.name == name && t.cells > 0).unwrap_or(0) as Piece;
                    if name.contains("gastrocnemius") || name.contains("soleus") { tendon = find(&["calcaneal tendon"], &[], TENDON).first().copied().unwrap_or(0); }
                    drives[i].push((m, self.things[m as usize].area, tendon));
                }
                let sum: f32 = drives[i].iter().map(|m| m.1).sum();
                if sum <= 0. { fail!("A limb has no muscles"); }
                for m in &mut drives[i] { m.1 /= sum; }
                for w in d.nerves { nerves[i].push(*find(&[w], &["cutaneous", "branch"], NERVE).first().ok_or_else(|| Error::new(format!("No {side}{w}")))?); }
            }
            (self.drives[s], self.nerves[s]) = (drives, nerves);
        }
        // Weight that each bone carries in its section.
        let carries: [&[(&str, f32)]; PARTS] = [&[], &[], &[], &[], &[("left hip bone", 0.35), ("right hip bone", 0.35), ("sacrum", 0.30)],
            &[("left humerus", 1.)], &[("right humerus", 1.)], &[("left radius", 0.6), ("left ulna", 0.4)], &[("right radius", 0.6), ("right ulna", 0.4)], &[], &[],
            &[("left femur", 1.)], &[("right femur", 1.)], &[("left tibia", 0.72), ("left fibula", 0.1), ("left patella", 0.18)], &[("right tibia", 0.72), ("right fibula", 0.1), ("right patella", 0.18)], &[], &[]];
        for (k, list) in carries.into_iter().enumerate() {
            for &(name, share) in list {
                let i = self.things.iter().position(|t| t.name == name && t.tissue == BONE && t.cells > 0).ok_or_else(|| Error::new(format!("No {name}")))?;
                self.bones[k].push((i as Piece, share));
            }
        }
        for (k, side) in [(L_HAND, "left "), (R_HAND, "right "), (L_FOOT, "left "), (R_FOOT, "right ")] {
            let words: &[&str] = if k < L_THIGH { &["metacarpal", "capitate", "scaphoid", "lunate", "hamate", "trapezi", "triquetr"] } else { &["metatarsal", "calcaneus", "talus", "navicular", "cuboid", "cuneiform"] };
            let mut list: Vec<(Piece, f32)> = self.things.iter().enumerate().filter(|(_, t)| t.tissue == BONE && t.cells > 0 && t.name.contains(side) && words.iter().any(|w| t.name.contains(w)))
                .map(|(i, t)| (i as Piece, t.area)).collect();
            let sum: f32 = list.iter().map(|b| b.1).sum();
            if sum <= 0. { fail!("A hand or foot has no bones"); }
            for b in &mut list { b.1 /= sum; }
            self.bones[k] = list;
        }
        for t in &crate::human::anatomy::TARGETS { let at = self.aim_at(t.part, t.seek, t.near)?; self.aim.push(at); }
        Ok(())
    }
    /// The cell of a named part nearest to `near`, in the section `part`.
    fn aim_at(&self, part: Part, seek: &str, near: V3) -> Res<V3> {
        let mut near = near;
        if near == crate::human::anatomy::MIDDLE {
            let (mut sum, mut n) = (V3::ZERO, 0f32);
            self.each(part, |p, piece| if self.things[piece as usize].name.contains(seek) { sum += p; n += 1.; });
            near = sum / max(1., n);
        }
        let mut best = (f32::MAX, V3::ZERO);
        self.each(part, |p, piece| {
            if !self.things[piece as usize].name.contains(seek) { return; }
            let id = crate::human::anatomy::Human::address(part, p);
            let d = distance_squared(p, near);
            if d < best.0 && self.what(part, crate::human::anatomy::Human::site(id)) == piece { best = (d, p); }
        });
        if best.0 == f32::MAX { fail!("Nothing to aim at: {seek}"); }
        Ok(best.1)
    }
    /// Visit the middle of every cell of one section.
    pub fn each(&self, part: Part, mut visit: impl FnMut(V3, Piece)) {
        for (page, &o) in self.index.iter().enumerate() {
            if o == 0 { continue; }
            let base = [page % self.tiles[0], page / self.tiles[0] % self.tiles[1], page / (self.tiles[0] * self.tiles[1])].map(|v| v * TILE);
            for (i, &v) in self.cells[o as usize..o as usize + TILE * TILE * TILE].iter().enumerate() {
                if v == 0 || (v >> 11) as usize != part { continue; }
                let c = [base[0] + i % TILE, base[1] + i / TILE % TILE, base[2] + i / (TILE * TILE)];
                let m = v3((c[0] as i32 + self.low[0]) as f32 + 0.5, (c[1] as i32 + self.low[1]) as f32 + 0.5, (c[2] as i32 + self.low[2]) as f32 + 0.5) * CELL;
                visit(self.local(part, m), v & PIECE);
            }
        }
    }
    /// From a place in the resting body to the same place in a section.
    pub fn local(&self, part: Part, m: V3) -> V3 {
        let (f, v) = (&self.rest[part], m - self.rest[part].origin);
        v3(dot(v, f.x), dot(v, f.y) * self.stretch[part], dot(v, f.z))
    }
    /// From a place in a section to the same place in the resting body.
    #[inline] pub fn model(&self, part: Part, p: V3) -> V3 { self.rest[part].point(v3(p.x, p.y / self.stretch[part], p.z)) }
    /// The axes of a section in the resting body.
    pub fn axes(&self, part: Part) -> &Frame { &self.rest[part] }
    #[inline] fn cell(&self, m: V3) -> u16 {
        let q = m / CELL;
        let c = [q.x.floor() as i32 - self.low[0], q.y.floor() as i32 - self.low[1], q.z.floor() as i32 - self.low[2]].map(|v| v as usize);
        if c[0] >= self.size[0] || c[1] >= self.size[1] || c[2] >= self.size[2] { return 0; }
        let o = self.index[c[0] / TILE + self.tiles[0] * (c[1] / TILE + self.tiles[1] * (c[2] / TILE))] as usize;
        self.cells[o + c[0] % TILE + TILE * (c[1] % TILE + TILE * (c[2] % TILE))]
    }
    /// The section and the structure at a place in the resting body.
    #[inline] pub fn found(&self, m: V3) -> Option<(Part, Piece)> { let v = self.cell(m); (v != 0).then_some(((v >> 11) as usize, v & PIECE)) }
    /// Corners of the blocks of `BLOCK` metres that hold any tissue.
    pub const BLOCK: f32 = TILE as f32 * CELL;
    pub fn blocks(&self) -> impl Iterator<Item = V3> + '_ {
        self.index.iter().enumerate().filter(|b| *b.1 != 0).map(|(i, _)| {
            let t = [i % self.tiles[0], i / self.tiles[0] % self.tiles[1], i / (self.tiles[0] * self.tiles[1])];
            let at = |k: usize| self.low[k] as f32 * CELL + t[k] as f32 * Self::BLOCK;
            v3(at(0), at(1), at(2))
        })
    }
    /// The structure at a place in a section, if the section owns it.
    #[inline] pub fn what(&self, part: Part, p: V3) -> Piece {
        let v = self.cell(self.model(part, p));
        if (v >> 11) as usize == part { v & PIECE } else { 0 }
    }
    #[inline] pub fn at(&self, part: Part, p: V3) -> Tissue { self.things[self.what(part, p) as usize].tissue }
    /// The same, but around a joint a section carries the tissue of its
    /// neighbour too, so a bent elbow has no gap. Says who owns the tissue and
    /// where it lies there.
    pub fn joined(&self, part: Part, p: V3) -> Option<(Part, V3, Piece)> {
        let m = self.model(part, p);
        let v = self.cell(m);
        if v == 0 || !self.carries(part, v, m) && !self.beside(part, v, m) { return None; }
        let owner = (v >> 11) as usize;
        Some((owner, if owner == part { p } else { self.local(owner, m) }, v & PIECE))
    }
    /// Whether a neighbour's cell lies along the seam with this section. Far
    /// from the joint a bent seam would open a slit without it.
    fn beside(&self, part: Part, v: u16, m: V3) -> bool {
        let owner = (v >> 11) as usize;
        if PARENT[part] != owner && PARENT[owner] != part { return false; }
        const WAYS: [V3; 14] = [v3(1., 0., 0.), v3(-1., 0., 0.), v3(0., 1., 0.), v3(0., -1., 0.), v3(0., 0., 1.), v3(0., 0., -1.),
            v3(0.6, 0.6, 0.6), v3(0.6, 0.6, -0.6), v3(0.6, -0.6, 0.6), v3(0.6, -0.6, -0.6), v3(-0.6, 0.6, 0.6), v3(-0.6, 0.6, -0.6), v3(-0.6, -0.6, 0.6), v3(-0.6, -0.6, -0.6)];
        [0.006, 0.012].iter().any(|&r| WAYS.iter().any(|&d| { let q = self.cell(m + d * r); q != 0 && (q >> 11) as usize == part }))
    }
    /// Whether a section moves with this cell, as its own or around a joint.
    #[inline] fn carries(&self, part: Part, v: u16, m: V3) -> bool {
        let owner = (v >> 11) as usize;
        if owner == part { return true; }
        let joint = if PARENT[part] == owner { part } else if PARENT[owner] == part { owner } else { return false };
        distance_squared(m, self.joint[joint]) <= sq(OVERLAP[joint])
    }
    /// The surface of what `shown` picks in one section, in the grid of the
    /// resting body. `gone` says which cells wounds have taken. `visit` gets
    /// the cell, the structure, the way it faces, and whether it is a cut face.
    /// Returns the corner of the grid that the cells count from.
    pub fn surface(&self, part: Part, shown: impl Fn(&Thing) -> bool, gone: impl Fn(Part, V3) -> bool, mut visit: impl FnMut([usize; 3], Piece, V3, bool)) -> (V3, [usize; 3]) {
        let shown: Vec<bool> = self.things.iter().map(shown).collect();
        let reach = (0..PARTS).filter(|&j| PARENT[j] == part || j == part).map(|j| OVERLAP[j]).fold(0., max);
        let pad = (reach / CELL) as usize + 3;
        // Whole tiles, so that the corner lies on the grid.
        let first: [usize; 3] = std::array::from_fn(|i| self.span[part][0][i].saturating_sub(pad) / TILE * TILE);
        let last: [usize; 3] = std::array::from_fn(|i| (self.span[part][1][i] + pad).min(self.size[i] - 1));
        let n: [usize; 3] = std::array::from_fn(|i| last[i] - first[i] + 1);
        let place = |c: [usize; 3]| c[0] + n[0] * (c[1] + n[1] * c[2]);
        let middle = |c: [usize; 3]| v3((c[0] + first[0]) as f32 + self.low[0] as f32 + 0.5, (c[1] + first[1]) as f32 + self.low[1] as f32 + 0.5, (c[2] + first[2]) as f32 + self.low[2] as f32 + 0.5) * CELL;
        // 0 empty, 1 solid, 2 cut away.
        let mut solid = vec![0u8; n[0] * n[1] * n[2]];
        let mut mine = Vec::new();
        for z in 0..n[2] { for y in 0..n[1] { for x in 0..n[0] {
            let c = [x + first[0], y + first[1], z + first[2]];
            let o = self.index[c[0] / TILE + self.tiles[0] * (c[1] / TILE + self.tiles[1] * (c[2] / TILE))] as usize;
            if o == 0 { continue; }
            let v = self.cells[o + c[0] % TILE + TILE * (c[1] % TILE + TILE * (c[2] % TILE))];
            if v == 0 { continue; }
            let c = [x, y, z];
            let m = middle(c);
            let owner = (v >> 11) as usize;
            if gone(owner, self.local(owner, m)) { solid[place(c)] = 2; continue; }
            if !shown[(v & PIECE) as usize] { continue; }
            solid[place(c)] = 1;
            if self.carries(part, v, m) { mine.push((c, v & PIECE)); }
        } } }
        let look = |c: [usize; 3], d: [i32; 3]| {
            let q: [usize; 3] = std::array::from_fn(|i| c[i].wrapping_add_signed(d[i] as isize));
            if (0..3).any(|i| q[i] >= n[i]) { 0 } else { solid[place(q)] }
        };
        for (c, piece) in mine {
            let mut open = false;
            let mut cut = false;
            for d in [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]] {
                match look(c, d) { 0 => open = true, 2 => { open = true; cut = true; } _ => {} }
            }
            if !open { continue; }
            let mut out = V3::ZERO;
            for z in -2i32..=2 { for y in -2i32..=2 { for x in -2i32..=2 {
                if look(c, [x, y, z]) != 1 { out += v3(x as f32, y as f32, z as f32); }
            } } }
            visit(c, piece, if length_squared(out) > 0.01 { unit(out) } else { Y }, cut);
        }
        (v3((first[0] as i32 + self.low[0]) as f32, (first[1] as i32 + self.low[1]) as f32, (first[2] as i32 + self.low[2]) as f32) * CELL, n)
    }
    /// Height of the joint a section hangs from, in the resting body.
    pub fn rest_height(&self, part: Part) -> f32 { self.joint[part].y }
    pub fn name(&self, piece: Piece) -> &str { &self.things[piece as usize].name }
    /// Which column of a structure's cross-section a place lies in.
    pub fn column(&self, part: Part, p: V3, piece: Piece) -> u64 {
        let (m, t) = (self.model(part, p) / CELL, &self.things[piece as usize]);
        let k = |a: V3| (dot(m, a).floor() as i32 + 4096) as u64 & 0x3fff;
        (piece as u64) << 32 | k(t.axis[0]) << 16 | k(t.axis[1])
    }

    /// Reach of the skin around the centre line, from its own cells.
    fn wrap(&mut self) {
        for part in 0..PARTS {
            let (mut lo, mut hi) = (V3::splat(9.), V3::splat(-9.));
            let mut skin = Vec::new();
            let mut held = vec![false; self.things.len()];
            self.each(part, |p, piece| {
                held[piece as usize] = true;
                lo = vmin(lo, p);
                hi = vmax(hi, p);
                if self.things[piece as usize].tissue == SKIN { skin.push(p); }
            });
            self.bounds[part] = vmax(vabs(lo), vabs(hi)) + CELL;
            self.held.push(held);
            self.half[part] = (hi - lo) * 0.5;
            let rows = ((hi.y - lo.y) / ROW).ceil().max(1.) as usize + 1;
            let row = |y: f32| (((y - lo.y) / ROW) as usize).min(rows - 1);
            let mut box_of = vec![(v2(9., 9.), v2(-9., -9.)); rows];
            for p in &skin { let b = &mut box_of[row(p.y)]; *b = (v2(min(b.0.x, p.x), min(b.0.y, p.z)), v2(max(b.1.x, p.x), max(b.1.y, p.z))); }
            let mut middle: Vec<V2> = Vec::with_capacity(rows);
            for b in &box_of { middle.push(if b.0.x < b.1.x { (b.0 + b.1) * 0.5 } else { middle.last().copied().unwrap_or(v2(0., 0.)) }); }
            let smooth: Vec<V2> = (0..rows).map(|i| { let (a, b) = (i.saturating_sub(3), (i + 4).min(rows)); middle[a..b].iter().fold(v2(0., 0.), |s, &m| s + m) / (b - a) as f32 }).collect();
            let mut reach = vec![[0f32; SIDES]; rows];
            for p in &skin {
                let i = row(p.y);
                let (x, z) = (p.x - smooth[i].x, p.z - smooth[i].y);
                let k = (z.atan2(x).rem_euclid(TAU) / TAU * SIDES as f32) as usize % SIDES;
                reach[i][k] = max(reach[i][k], (x * x + z * z).sqrt() + 0.5 * CELL);
            }
            // Fill what no cell fell in from the nearest that has one.
            for i in 0..rows { for k in 0..SIDES {
                if reach[i][k] > 0. { continue; }
                let near = (1..SIDES / 4).find_map(|d| { let v = max(reach[i][(k + d) % SIDES], reach[i][(k + SIDES - d) % SIDES]); (v > 0.).then_some(v) });
                reach[i][k] = near.unwrap_or_else(|| if i > 0 { reach[i - 1][k] } else { 0. });
            } }
            for i in (0..rows - 1).rev() { for k in 0..SIDES { if reach[i][k] <= 0. { reach[i][k] = max(0.008, reach[i + 1][k]); } } }
            for r in &mut reach { for v in r.iter_mut() { *v = max(*v, 0.004); } }
            self.shell[part] = Shell { low: lo.y, middle: smooth, reach };
        }
    }
    /// The place on the skin straight out from `p`, how far out `p` lies as a
    /// share of the way, and the way the skin faces there. None beyond the
    /// ends of the section.
    pub fn skin(&self, part: Part, p: V3) -> Option<(V3, f32, V3)> {
        let s = &self.shell[part];
        let h = (p.y - s.low) / ROW;
        if h <= 0. || h >= s.reach.len() as f32 { return None; }
        let row = min(max(0., h - 0.5), (s.reach.len() - 1) as f32);
        let (i, j, t) = (row as usize, (row as usize + 1).min(s.reach.len() - 1), row.fract());
        let mid = s.middle[i] * (1. - t) + s.middle[j] * t;
        let (x, z) = (p.x - mid.x, p.z - mid.y);
        let far = max(1.0e-6, (x * x + z * z).sqrt());
        let turn = z.atan2(x).rem_euclid(TAU) / TAU * SIDES as f32 - 0.5;
        let read = |i: usize, turn: f32| {
            let k = turn.rem_euclid(SIDES as f32);
            let (a, t) = (k as usize % SIDES, k.fract());
            s.reach[i][a] * (1. - t) + s.reach[i][(a + 1) % SIDES] * t
        };
        let r = blend(read(i, turn), read(j, turn), t);
        let out = v3(x / far, 0., z / far);
        let round = v3(-out.z, 0., out.x);
        let wide = blend(read(i, turn + 1.) - read(i, turn - 1.), read(j, turn + 1.) - read(j, turn - 1.), t) / (2. * TAU / SIDES as f32);
        let (above, below) = ((i + 2).min(s.reach.len() - 1), i.saturating_sub(1));
        let tall = (read(above, turn) - read(below, turn)) / (ROW * max(1., (above - below) as f32));
        let n = unit(out - round * clamp(wide / max(r, 0.004), -1.5, 1.5) - Y * clamp(tall, -1.5, 1.5));
        Some((v3(mid.x + out.x * r, p.y, mid.y + out.z * r), far / r, n))
    }

    /// What is left of one structure after the cuts it has taken.
    fn whole(&self, cuts: &BTreeMap<Piece, f64>, piece: Piece) -> f32 {
        let Some(cut) = cuts.get(&piece) else { return 1. };
        let t = &self.things[piece as usize];
        1. - saturate(*cut as f32 / max(1., SPENT[t.tissue] * t.area))
    }
    /// Strength of one limb in one motion, from 0 to 1.
    pub fn strength(&self, cuts: &BTreeMap<Piece, f64>, side: usize, act: Act) -> f32 {
        if cuts.is_empty() { return 1. }
        let spent: f32 = self.drives[side][act as usize].iter().map(|&(m, share, tendon)| share * (1. - self.whole(cuts, m) * if tendon > 0 { self.whole(cuts, tendon) } else { 1. })).sum();
        let nerves = &self.nerves[side][act as usize];
        // The hand has two nerves that share it. The leg's follow each other.
        let drive = if act == Act::Close { nerves.iter().map(|&n| self.whole(cuts, n)).sum::<f32>() / nerves.len() as f32 } else { nerves.iter().map(|&n| self.whole(cuts, n)).product() };
        saturate((1. - spent) * drive)
    }
    /// How well the bones of a section still carry it.
    pub fn frame(&self, cuts: &BTreeMap<Piece, f64>, part: Part) -> f32 {
        if cuts.is_empty() { return 1. }
        1. - saturate(self.bones[part].iter().map(|&(b, share)| share * (1. - self.whole(cuts, b))).sum())
    }
    /// Whether a section has any of a tissue, or of one structure.
    pub fn holds(&self, part: Part, tissue: Tissue, name: &str) -> bool {
        self.things.iter().zip(&self.held[part]).any(|(t, &here)| here && t.tissue == tissue && (name.is_empty() || t.name == name))
    }
    /// The nearest wound address in a section with the same tissue, and with
    /// the same name if one is given, among those that `free` accepts. For
    /// wounds and dressings that were made on another body.
    pub fn nearest(&self, part: Part, tissue: Tissue, name: &str, p: V3, free: impl Fn(i32) -> bool) -> Option<i32> {
        use crate::human::anatomy::Human;
        if !self.holds(part, tissue, name) { return None; }
        let steps = (0.06 / CELL) as i32;
        let mut best: Option<(f32, i32)> = None;
        let fits = |q: V3| { let t = &self.things[self.what(part, q) as usize]; t.tissue == tissue && (name.is_empty() || t.name == name) };
        for r in 0..=steps {
            if best.is_some_and(|b| b.0 < sq((r - 1) as f32 * CELL)) { break; }
            for x in -r..=r { for y in -r..=r {
                // Only the shell of the cube.
                let step = if r == 0 || x.abs() == r || y.abs() == r { 1 } else { 2 * r };
                let mut z = -r;
                while z <= r {
                    let q = p + v3(x as f32, y as f32, z as f32) * CELL;
                    z += step;
                    let d = distance_squared(p, q);
                    if best.is_some_and(|b| b.0 <= d) || !fits(q) { continue; }
                    // The address must stand for the same tissue.
                    let id = Human::address(part, q);
                    if fits(Human::site(id)) && free(id) { best = Some((d, id)); }
                }
            } }
        }
        best.map(|b| b.1)
    }
}
impl Thing {
    fn measure(&mut self, s: &[f64; 10], low: [i32; 3]) {
        let n = s[0];
        if n < 1. { return; }
        let m = [s[1] / n, s[2] / n, s[3] / n];
        let c = [s[4] / n - m[0] * m[0], s[5] / n - m[1] * m[1], s[6] / n - m[2] * m[2], s[7] / n - m[0] * m[1], s[8] / n - m[1] * m[2], s[9] / n - m[2] * m[0]];
        // The axis along which it varies most, by repeated multiplication.
        let mut v = [0.5774 + 0.01, 0.5774, 0.5774 - 0.01];
        let mut most = 0.;
        for _ in 0..60 {
            let w = [c[0] * v[0] + c[3] * v[1] + c[5] * v[2], c[3] * v[0] + c[1] * v[1] + c[4] * v[2], c[5] * v[0] + c[4] * v[1] + c[2] * v[2]];
            most = (w[0] * w[0] + w[1] * w[1] + w[2] * w[2]).sqrt();
            if most < 1.0e-9 { break; }
            v = w.map(|x| x / most);
        }
        let along = v3(v[0] as f32, v[1] as f32, v[2] as f32);
        let x = unit(cross(along, if along.y.abs() < 0.9 { Y } else { X }));
        self.axis = [x, cross(along, x)];
        self.cells = n as u32;
        self.area = (n / (12. * most).sqrt().max(1.)) as f32;
        self.middle = v3(m[0] as f32 + low[0] as f32 + 0.5, m[1] as f32 + low[1] as f32 + 0.5, m[2] as f32 + low[2] as f32 + 0.5) * CELL;
    }
}
