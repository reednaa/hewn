//! What things are made of all the way through. Any cut asks here what it lays
//! open: the rings and bark of the very stem a piece grew in, the grains and
//! veins that stone breaks along, slag in iron, bubbles in slag, fibres.
use crate::boulders::Rock;
use crate::fracture::Mount;
use crate::grain::Stock;
use crate::material_cells::*;
use crate::shaping::shaping::{self, Frame};
use crate::slicing::{self, Body, Fill, Flaw, Gap, Halves, Inside, Plane, Rim};
use cells::{Kind, Structure};

/// The matter of one object that is the same kind of thing throughout.
#[derive(Clone, Debug)]
pub struct Interior {
    pub cells: Structure,
    /// Places the object in the frame of the cut.
    pub pose: Frame,
    /// Colour and attributes of its skin.
    pub skin: Fill,
}
impl Interior {
    pub fn of(a: &Artifact) -> Interior {
        let v = a.shape.v.iter().find(|v| !matches!(v.attrs & 255, LEAF | FALLEN | PETAL)).copied().unwrap_or_default();
        Interior { cells: Structure::new(a), pose: Frame::default(), skin: Interior::skin(&v) }
    }
    /// Read the kind of matter from its skin, for a mesh that nothing else describes.
    pub fn from_skin(v: &Vertex, seed: u32) -> Interior {
        let kind = match v.attrs & 255 {
            STEEL | METAL | FINISH => Kind::Iron,
            TIMBER | HANDLE => Kind::Wood,
            STONE | PLASTER => Kind::Rock,
            _ => Kind::Plant,
        };
        let a = Artifact { item: match kind { Kind::Wood => Item::Stick, Kind::Rock => Item::Stone, _ => Item::Fibre }, cell_seed: seed | 1, ..Artifact::default() };
        let mut cells = Structure::new(&a);
        if kind == Kind::Iron { cells = Structure { kind, scale: V3::splat(0.002), bedding: 0., ..cells }; }
        Interior { cells, pose: Frame::default(), skin: Interior::skin(v) }
    }
    fn skin(v: &Vertex) -> Fill {
        let mark = if v.attrs & 255 == FINISH { v.attrs } else { v.attrs & 255 };
        Fill { color: if v.grained() { v.albedo & 0xffffff } else { v.albedo }, attrs: mark }
    }
    fn grain(&self, base: V3, salt: u32) -> f32 { (self.cells.field.key(base, self.cells.field.seed ^ salt) >> 8) as f32 / 16777216. }
    fn stone(&self, p: V3) -> C {
        let base = self.cells.field.address(self.cells.local(p));
        // The same shades as a face that a blow lays open.
        let (layer, grain) = (random2(base.y as i32, 1, self.cells.field.seed), self.grain(base, 61));
        let mut c = shade(mix_color(self.skin.color, 0xc8c9ce, 0.41), 0.79 + 0.16 * layer + 0.19 * grain);
        if grain > 0.962 { c = mix_color(c, 0xffefd0, 0.37); }
        // The veins that `mineral_bond` makes hard to break.
        let q = self.cells.local(p) + self.cells.field.origin;
        let vein = noise(q.x * 0.19 + q.y * 3., q.z * 0.21, self.cells.field.seed);
        c = mix_color(c, 0xe6dfd0, 0.5 * smooth(0.80, 0.93, vein));
        if self.cells.kind == Kind::Ore { c = mix_color(c, 0xa8431f, smooth(0.35, 0.75, noise(q.x * 0.4 + q.y * 0.9, q.z * 0.4, self.cells.field.seed ^ 9))); }
        c
    }
}
impl Inside for Interior {
    fn fill(&self, p: V3) -> Option<Fill> {
        let p = shaping::inverse_point(&self.pose, p);
        let skin = self.skin;
        let base = || self.cells.field.address(self.cells.local(p));
        let color = match self.cells.kind {
            // The shader draws the minerals of the four rocks itself.
            Kind::Rock | Kind::Ore => match skin.color & 7 << 24 { 0 => self.stone(p), _ => Rock::broken(&Vertex { albedo: skin.color, ..Vertex::default() }, mix_color(skin.color, 0xc8c9ce, 0.41)) },
            Kind::Iron => {
                // Coarse crystals, and threads of the slag that is still in it,
                // drawn out along its length.
                let q = p + self.cells.origin;
                let bend = 0.004 * noise(q.y * 38., q.x * 38., self.cells.field.seed ^ 5);
                let thread = noise((q.x + bend) * 640., q.y * 42. + q.z * 640., self.cells.field.seed);
                let crystal = random2((q.x * 700.).floor() as i32, ((q.y + q.z) * 700.).floor() as i32, self.cells.field.seed);
                let bare = shade(mix_color(skin.color, 0xd3d8dc, 0.42), 0.86 + 0.24 * crystal);
                let slag = if self.cells.pores > 0. { smooth(0.27 + 0.5 * self.cells.pores, 0.17, thread) } else { 0. };
                mix_color(bare, 0x34302e, 0.8 * slag)
            }
            Kind::Slag => {
                let b = base();
                if self.grain(b, 713) < self.cells.pores { 0x171414 } else { shade(mix_color(skin.color, 0x5c6468, 0.35 * self.grain(b, 5)), 0.8 + 0.5 * self.grain(b, 6)) }
            }
            Kind::Charcoal => {
                // Coal keeps the rings and the pores of its wood.
                let ring = (length((p + self.cells.origin).xz()) / 0.0024).fract();
                shade(if self.grain(base(), 713) < 0.4 * self.cells.pores { 0x0e0d0d } else { 0x2b2927 }, 0.75 + 0.6 * smooth(0.5, 0.9, ring))
            }
            Kind::Wood => 0xdfae72,
            Kind::Plant | Kind::Cord | Kind::Mixed => shade(mix_color(skin.color, 0xd9c28c, 0.5), 0.7 + 0.45 * self.grain(base(), 3)),
        };
        Some(Fill { color, attrs: if self.cells.kind == Kind::Wood { HANDLE } else { skin.attrs } })
    }
    fn detail(&self) -> f32 {
        match self.cells.kind {
            Kind::Rock | Kind::Ore if self.skin.color & 7 << 24 == 0 => 0.0016,
            Kind::Iron => 0.0013,
            Kind::Slag | Kind::Charcoal => 0.0012,
            Kind::Plant | Kind::Cord => 0.0008,
            _ => f32::INFINITY,
        }
    }
    fn within(&self, rim: &Rim) -> Option<Box<dyn Inside + '_>> {
        if self.cells.kind == Kind::Wood { return Some(Box::new(Stem::new(rim))); }
        if self.cells.kind != Kind::Mixed { return None; }
        let v = &rim.edges.iter().find_map(|e| rim.face(e.1))?[0];
        if matches!(v.attrs & 255, TIMBER | HANDLE) { return Some(Box::new(Stem::new(rim))); }
        Some(Box::new(Interior { pose: self.pose, ..Interior::from_skin(v, self.cells.field.seed) }))
    }
    fn gap(&self, face: &[Vertex]) -> Gap { shaping::missing(&face[0]) }
}

/// Wood around one piece of a cut, in the stem that its skin remembers.
pub struct Stem { stock: Option<Stock>, bark: Vec<([V3; 2], f32)>, thick: f32, bast: C, pale: C }
impl Stem {
    pub fn new(rim: &Rim) -> Stem {
        let n = unit(rim.plane.n);
        let faces = || rim.edges.iter().filter_map(|e| Some((e.0, rim.face(e.1)?))).filter(|(_, t)| t[0].grained())
            .map(|(ends, t)| (ends, t, cross(t[1].pos() - t[0].pos(), t[2].pos() - t[0].pos())));
        let (mut widest, mut stock) = (0f32, None);
        for (_, t, over) in faces() { if length(over) > widest && let Some(s) = Stock::fit(t) { (widest, stock) = (length(over), Some(s)); } }
        let (mut bark, mut reach, mut tone) = (Vec::new(), (0f32, 0f32), 0x76503c);
        for (ends, t, over) in faces() {
            // The end of a stem is no bark, whatever its colour.
            let out = unit(over);
            if t[0].attrs & 255 != TIMBER || stock.is_some_and(|s: Stock| dot(out, s.y).abs() > 0.8) { continue; }
            // A slanted cut shows more bark than it is thick.
            bark.push((ends, length(cross(out, n))));
            tone = t[0].albedo & 0xffffff;
            let w = distance(ends[0], ends[1]);
            reach = (reach.0 + w * t.iter().filter_map(|v| v.grain()).map(|g| length(g.p.xz())).sum::<f32>() / 3., reach.1 + w);
        }
        let thick = if reach.1 > 0. { clamp(reach.0 / reach.1 * 0.085, 0.0007, 0.022) } else { 0. };
        Stem { stock, bark, thick, bast: shade(tone, 0.72), pale: 0xdfae72 }
    }
    fn depth(&self, p: V3) -> f32 {
        self.bark.iter().map(|&([a, b], slant)| {
            let d = b - a;
            let l = length_squared(d);
            slant * distance(p, a + d * if l > 0. { saturate(dot(p - a, d) / l) } else { 0. })
        }).fold(f32::INFINITY, min)
    }
}
impl Inside for Stem {
    fn fill(&self, p: V3) -> Option<Fill> {
        let deep = !self.bark.is_empty() && {
            // Bark is as uneven inside as outside.
            let q = self.stock.map_or(p, |s| s.local(p));
            let around = q.z.atan2(q.x);
            self.depth(p) < self.thick * (0.72 + 0.56 * noise(around * 9., q.y * 30., 3))
        };
        Some(if deep { Fill { color: self.bast, attrs: TIMBER } } else { Fill { color: self.pale, attrs: HANDLE } })
    }
    fn detail(&self) -> f32 { if self.bark.is_empty() { f32::INFINITY } else { max(0.0012, self.thick * 0.8) } }
    fn mark(&self, v: &mut Vertex) { if let Some(s) = self.stock { s.mark(v); } }
}

/// The rigid pieces of an object, each with its own matter, hardest first. What
/// is hard keeps its shape where two are pressed together.
fn pieces(a: &Artifact) -> Vec<(Mesh, Interior)> {
    fn collect(a: &Artifact, skin: &[Vertex], pose: Frame, out: &mut Vec<(Mesh, Interior)>) {
        let mut first = 0;
        for &Mount { end, part, pose: at, flexible } in &a.mounts {
            let (Some(own), Some(part)) = (skin.get(first..end as usize), a.parts.get(part as usize)) else { return };
            first = end as usize;
            if flexible { out.push((bare(a, own), Interior { cells: Structure { twist: 0., ..Structure::new(part) }, ..Interior::of(part) })); }
            else { collect(part, own, shaping::combined(&pose, &at), out); }
        }
        let rest = &skin[first..];
        if !rest.is_empty() { out.push((bare(a, rest), Interior { pose, ..Interior::of(a) })); }
    }
    fn bare(a: &Artifact, v: &[Vertex]) -> Mesh { Mesh { v: v.to_vec(), scars: a.shape.scars.clone(), decay: a.shape.decay, ..Mesh::default() } }
    let mut out = Vec::new();
    collect(a, &a.shape.v, Frame::default(), &mut out);
    out.sort_by_key(|p| match p.1.cells.kind {
        Kind::Iron => 0, Kind::Rock | Kind::Ore => 1, Kind::Slag => 2, Kind::Wood => 3, Kind::Charcoal => 4, Kind::Mixed => 5, Kind::Plant => 6, Kind::Cord => 7,
    });
    out
}
impl Artifact {
    /// Cut the whole object along a plane in its own frame, every part of it
    /// with what that part is made of.
    pub fn slice(&self, plane: Plane) -> Result<Halves, Flaw> {
        let pieces = pieces(self);
        let bodies: Vec<Body> = pieces.iter().map(|(skin, inside)| Body { skin, inside }).collect();
        let cut = slicing::slice_all(&bodies, plane)?;
        let mut whole = Halves::default();
        for h in &cut { whole.back.v.extend_from_slice(&h.back.v[..h.back_skin]); whole.front.v.extend_from_slice(&h.front.v[..h.front_skin]); whole.area += h.area; }
        (whole.back_skin, whole.front_skin) = (whole.back.v.len(), whole.front.v.len());
        for h in &cut { whole.back.v.extend_from_slice(&h.back.v[h.back_skin..]); whole.front.v.extend_from_slice(&h.front.v[h.front_skin..]); }
        for half in [&mut whole.back, &mut whole.front] { (half.scars, half.decay) = (self.shape.scars.clone(), self.shape.decay); }
        Ok(whole)
    }
    /// Only the half behind the plane, to look inside.
    pub fn behind(&self, plane: Plane) -> Result<Mesh, Flaw> {
        let pieces = pieces(self);
        let bodies: Vec<Body> = pieces.iter().map(|(skin, inside)| Body { skin, inside }).collect();
        let mut half = Mesh { scars: self.shape.scars.clone(), decay: self.shape.decay, ..Mesh::default() };
        for m in slicing::behind_all(&bodies, plane)? { half.v.extend(m.v); }
        Ok(half)
    }
}
