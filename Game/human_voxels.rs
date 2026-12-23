pub use crate::blood_art::*;
pub mod anatomy {
pub use crate::human_art::anatomy::*;
use super::*;
/// What the view into the body shows. Each takes away more than the last.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
#[repr(u32)]
pub enum Layer { Muscles, Deep, BloodView }
/// What a vessel cell carries. The renderer reads it from the high byte.
#[derive(Clone, Copy)]
#[repr(u32)]
enum Bore { Supply, Return, LeftPump = 3, RightPump, Pulmonary }
/// One page table per section, in the grid of the resting body. A nonzero
/// entry is an offset into the same array, addressing an 8 x 8 x 8 block of
/// two-mm cells. Empty blocks consume one word. Only cells on a surface are
/// stored.
#[derive(Clone, Debug, Default)]
pub struct HumanVoxels { pub lower: V3, pub size: V3, pub data: Vec<u32>, pub occupied: i32 }
/// Preserve the source normal for lighting on small or distant cells.
/// The high byte stores a quantized octahedral normal or a vessel tag.
fn normal(n: V3) -> u32 {
    let a = vabs(n);
    let mut p = n.xy() / max(0.00001, a.x + a.y + a.z);
    if n.z < 0. {
        let fold = |other: f32, own: f32| (1. - other.abs()) * if own < 0. { -1. } else { 1. };
        p = v2(fold(p.y, p.x), fold(p.x, p.y));
    }
    let level = |f: f32| ((f * 7.).round() + 7.) as u32;
    level(p.x) + 15 * level(p.y)
}
impl HumanVoxels {
    pub const PITCH: f32 = Human::PITCH;
    pub const TILE: i32 = 8;
    #[inline] fn write(&mut self, x: i32, y: i32, z: i32, value: u32) {
        let (nx, ny, nz) = (self.size.x as u32, self.size.y as u32, self.size.z as u32);
        let (x, y, z) = (x as u32, y as u32, z as u32);
        if x >= nx * 8 || y >= ny * 8 || z >= nz * 8 { return; }
        let index = ((x >> 3) + nx * ((y >> 3) + ny * (z >> 3))) as usize;
        let mut offset = self.data[index] as usize;
        if offset == 0 {
            offset = self.data.len();
            self.data[index] = offset as u32;
            self.data.resize(offset + 512, 0);
        }
        let cell = &mut self.data[offset + ((x & 7) + 8 * (y & 7) + 64 * (z & 7)) as usize];
        self.occupied += (*cell == 0) as i32;
        *cell = value;
    }
    /// Build one section, with the cells that wounds have taken left out.
    pub fn bake(&mut self, body: &Human, part: Part, layer: Layer) {
        let plan = body.plan();
        let shown = |t: &crate::body_plan::Thing| match layer {
            Layer::Muscles => !matches!(t.tissue, AIR | SKIN | FAT),
            Layer::Deep => !matches!(t.tissue, AIR | SKIN | FAT | MUSCLE) && !(t.tissue == TENDON && (t.name.ends_with(" tendon") || t.name.contains("linea alba"))),
            Layer::BloodView => matches!(t.tissue, VESSEL | VEIN) || t.name.starts_with("cavity of"),
        };
        // Only look for wounds in the box around those of each section.
        let boxes: [(V3, V3); PARTS] = std::array::from_fn(|i| {
            let reach = 2. * Human::PITCH;
            body.wounds.range((i as i32) << 24..(i as i32 + 1) << 24).filter(|w| *w.1 >= 1.)
                .fold((V3::splat(9.), V3::splat(-9.)), |b, w| { let p = Human::site(*w.0); (vmin(b.0, p - reach), vmax(b.1, p + reach)) })
        });
        let within = |b: &(V3, V3), p: V3| p.x >= b.0.x && p.x <= b.1.x && p.y >= b.0.y && p.y <= b.1.y && p.z >= b.0.z && p.z <= b.1.z;
        let gone = |owner: Part, p: V3| within(&boxes[owner], p) && body.wounds.get(&Human::address(owner, p)).is_some_and(|&w| w >= 1.);
        let mut cells = Vec::new();
        let (lower, n) = plan.surface(part, shown, gone, |c, piece, out, cut| cells.push((c, piece, out, cut)));
        self.lower = lower;
        let tiles = n.map(|v| v.div_ceil(Self::TILE as usize));
        self.size = v3(tiles[0] as f32, tiles[1] as f32, tiles[2] as f32);
        self.data.clear();
        self.data.resize(tiles[0] * tiles[1] * tiles[2], 0);
        self.occupied = 0;
        let heart = plan.things.iter().find(|t| t.name == "cavity of left ventricle").map_or(V3::ZERO, |t| t.middle);
        let limit = plan.rest_height(part);
        for (c, piece, out, cut) in cells {
            let t = &plan.things[piece as usize];
            let value = if layer == Layer::BloodView {
                let m = lower + v3(c[0] as f32 + 0.5, c[1] as f32 + 0.5, c[2] as f32 + 0.5) * Self::PITCH;
                let bore = match t.tissue {
                    HEART => if t.name.contains("left") { Bore::LeftPump } else { Bore::RightPump },
                    VESSEL if t.name.contains("pulmonary") => Bore::Pulmonary,
                    VESSEL => Bore::Supply,
                    _ => Bore::Return,
                };
                // Bands of colour run away from the heart in the arteries and
                // back to it in the veins.
                let away = if part == CHEST { distance(m, heart) } else if part <= NECK { m.y - limit } else { limit - m.y };
                let along = 2. + if t.tissue == VEIN { -away } else { away };
                // Cells drop out one by one as a vessel runs dry.
                let thin = hash32((c[0] + 640 * (c[1] + 640 * c[2])) as u32) % 216;
                (240 + bore as u32) << 24 | thin << 16 | (along * 1000.) as u32 & 0xffff
            } else {
                // A little lighter or darker, so that neighbours stand apart.
                let color = shade(MATERIALS[t.tissue].color, 0.86 + 0.24 * (hash32(piece as u32) % 97) as f32 / 97.);
                let color = if cut { mix_color(color, 0x5a0c14, 0.7) } else { color };
                (color & 0xffffff) | normal(out) << 24
            };
            self.write(c[0] as i32, c[1] as i32, c[2] as i32, value);
        }
    }
}
}
