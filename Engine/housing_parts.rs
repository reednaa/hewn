pub use crate::inventory::*;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default, Hash)]
#[repr(u8)]
pub enum HousePart { #[default] Empty, Deck, Door, Window, Wall, Roof }
impl HousePart {
    pub fn from_index(i: u32) -> Option<HousePart> {
        use HousePart::*;
        [Empty, Deck, Door, Window, Wall, Roof].get(i as usize).copied()
    }
}

/// A bill is a set of constraints on candidates. No part can be built,
/// rendered, saved or reclaimed using the counts alone.
pub fn house_cost(part: HousePart) -> &'static [Stack] {
    const FOOTING: &[Stack] = &[Stack::new(Item::Log, 2), Stack::new(Item::Stone, 4)];
    const ENTRANCE: &[Stack] = &[Stack::new(Item::Log, 3), Stack::new(Item::Stick, 3), Stack::new(Item::Cord, 2), Stack::new(Item::Fibre, 3)];
    const WINDOW: &[Stack] = &[Stack::new(Item::Log, 3), Stack::new(Item::Stick, 2), Stack::new(Item::Cord, 1), Stack::new(Item::Fibre, 5)];
    const WALL: &[Stack] = &[Stack::new(Item::Log, 4), Stack::new(Item::Cord, 2), Stack::new(Item::Fibre, 6)];
    const ROOF: &[Stack] = &[Stack::new(Item::Log, 4), Stack::new(Item::Cord, 3), Stack::new(Item::Fibre, 18)];
    match part {
        HousePart::Deck => FOOTING,
        HousePart::Door => ENTRANCE,
        HousePart::Window => WINDOW,
        HousePart::Wall => WALL,
        HousePart::Roof => ROOF,
        HousePart::Empty => &[],
    }
}
pub fn house_name(part: HousePart) -> &'static str {
    match part {
        HousePart::Deck => "Stone footings",
        HousePart::Door => "Stick gate",
        HousePart::Window => "Window",
        HousePart::Wall => "Brush wall",
        HousePart::Roof => "Bough roof",
        HousePart::Empty => "Opening",
    }
}
pub fn weave_name(part: HousePart) -> &'static str {
    match part {
        HousePart::Door => "Frame gate",
        HousePart::Window => "Frame window",
        HousePart::Wall => "Weave wall",
        HousePart::Roof => "Thatch roof",
        _ => house_name(part),
    }
}

pub fn fits_log(part: HousePart, piece: &Artifact) -> bool {
    if piece.item != Item::Log || piece.shape.v.is_empty() || piece.grams <= 0 || piece.diameter <= 0. { return false; }
    if part == HousePart::Deck { return piece.length >= 0.68 && piece.length <= 3.95 && piece.diameter <= 0.48; }
    piece.length >= 2.55 && piece.length <= 3.95 && piece.diameter <= 0.23
}
/// A bare shaft is useful for the gate. Only a retained crown can be
/// interlaced as brush. A cut from a living tree qualifies by its own leaves.
pub fn fits_brush(a: &Artifact) -> bool {
    if a.item != Item::Stick || a.id == 0 || a.grams <= 0 || a.length < 0.42 || a.length > 2.2 || a.diameter <= 0. || a.diameter > 0.19 { return false; }
    a.shape.limbs.iter().any(|limb| {
        let (first, count) = (limb.first as usize, limb.count as usize);
        limb.role == TreeRole::Foliage && first + count <= a.shape.v.len()
            && a.shape.v[first..first + count].chunks_exact(3).any(|t| t[0].attrs & 255 == LEAF)
    })
}
pub fn house_count(part: HousePart) -> i32 { house_cost(part).iter().map(|s| s.count).sum() }
pub fn house_limit(part: HousePart) -> i32 {
    match part {
        HousePart::Door => 1,
        HousePart::Window => 2,
        HousePart::Wall => 3,
        HousePart::Roof => 8,
        _ => 0,
    }
}
pub fn brush_cost() -> &'static [Stack] { const REQUIRED: &[Stack] = &[Stack::new(Item::Stick, 2), Stack::new(Item::Cord, 1)]; REQUIRED }
pub fn house_fits(part: HousePart, piece: &Artifact) -> bool {
    if piece.id == 0 || piece.grams <= 0 || piece.shape.v.is_empty() || piece.shape.v.len() % 3 != 0 { return false; }
    match piece.item {
        Item::Log => fits_log(part, piece),
        Item::Stick => piece.length >= 0.54 && piece.length <= 1.46 && piece.diameter > 0. && piece.diameter < 0.12 && !fits_brush(piece),
        Item::Cord => piece.length > 0.45 && piece.flex > 0.1,
        Item::Fibre => piece.length > 0.21,
        Item::Stone => piece.diameter > 0.,
        _ => false,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HouseRect { pub p: V2, pub x: V2, pub z: V2, pub w: f32, pub d: f32 }
impl Default for HouseRect { fn default() -> Self { HouseRect::new(V2::ZERO, v2(1., 0.), v2(0., 1.), 0., 0.) } }
impl HouseRect {
    pub const fn new(p: V2, x: V2, z: V2, w: f32, d: f32) -> HouseRect { HouseRect { p, x, z, w, d } }
    pub fn touches(&self, q: V2, radius: f32) -> bool {
        let dx = max(0., dot(q - self.p, self.x).abs() - self.w);
        let dz = max(0., dot(q - self.p, self.z).abs() - self.d);
        dx * dx + dz * dz <= radius * radius
    }
    pub fn overlaps(&self, b: &HouseRect) -> bool {
        [self.x, self.z, b.x, b.z].into_iter().all(|n| {
            let a_span = self.w * dot(self.x, n).abs() + self.d * dot(self.z, n).abs();
            let b_span = b.w * dot(b.x, n).abs() + b.d * dot(b.z, n).abs();
            !(dot(self.p - b.p, n).abs() >= a_span + b_span)
        })
    }
}

#[derive(Clone, Default, Debug)]
pub struct HousePlan {
    pub center: V2,
    pub level: f32, pub angle: f32,
    pub ground: [f32; 4],
    pub panels: [HousePart; 4],
    pub open: [bool; 4],
    pub roof: bool,
    pub gable: i32,
    /// Floor, four sides, then roof. Every piece remains an immutable, actual
    /// object, down to any attached twigs or cut marks carried in its mesh.
    pub stock: [Stock; 6],
    /// Depleted sockets in the original bill. Only present specimens remain
    /// in stock. Removed ones live in the world exactly once.
    pub lost: [u32; 6],
}
impl HousePlan {
    pub const RADIUS: f32 = 1.22;
    pub const EAVE: f32 = 2.08;
    pub const OVERHANG: f32 = 0.68;
    pub const DOOR_HALF: f32 = 0.475;
    pub const BODY_RADIUS: f32 = 0.198;

    pub fn base_count(&self, slot: i32) -> i32 { house_count(self.part_at(slot)) - self.lost[slot as usize].count_ones() as i32 }
    /// Socket of the original bill filled by the stock at `index`.
    pub fn ordinal(&self, slot: i32, mut index: i32) -> i32 {
        for k in 0..house_count(self.part_at(slot)) {
            if self.lost[slot as usize] & (1 << k) == 0 {
                if index == 0 { return k; }
                index -= 1;
            }
        }
        -1
    }
    pub fn fitted(&self, slot: i32, item: Item, nth: i32) -> Option<&ArtifactRef> {
        let (mut k, lost) = (0, self.lost[slot as usize]);
        for stack in house_cost(self.part_at(slot)) {
            if stack.item == item {
                if nth >= stack.count { return None; }
                k += nth;
                if lost & (1 << k) != 0 { return None; }
                let index = k - (lost & ((1 << k) - 1)).count_ones() as i32;
                return Some(&self.stock[slot as usize][index as usize]);
            }
            k += stack.count;
        }
        None
    }
    pub fn gate(&self, side: i32) -> bool { self.panels[side as usize] == HousePart::Door && self.fitted(side + 1, Item::Cord, 0).is_some() }

    pub fn front(&self, side: i32) -> V2 {
        let n = v2(-self.angle.sin(), self.angle.cos());
        match side & 3 { 0 => n, 1 => v2(n.y, -n.x), 2 => -n, _ => v2(-n.y, n.x) }
    }
    pub fn right(&self, side: i32) -> V2 { self.front(side + 1) }
    pub fn local(&self, at: V2, side: i32) -> V2 { v2(dot(at - self.center, self.right(side)), dot(at - self.center, self.front(side))) }
    pub fn world(&self, x: f32, z: f32, side: i32) -> V2 { self.center + self.right(side) * x + self.front(side) * z }
    pub fn post(&self, side: i32) -> V2 { self.world(Self::RADIUS - 0.10, Self::RADIUS - 0.10, side) }
    /// Grade for attachments between the four measured post sites. Feet and
    /// dropped objects still use the actual terrain and assembly triangles.
    pub fn grade(&self, p: V2) -> f32 {
        let q = self.local(p, 0) / (Self::RADIUS - 0.10);
        let g = &self.ground;
        let (x, z) = (0.5 * (q.x + 1.), 0.5 * (q.y + 1.));
        let mid = 0.25 * (g[0] + g[1] + g[2] + g[3]);
        blend(blend(g[2], g[1], x), blend(g[3], g[0], x), z) + (self.level - mid) * saturate(1. - q.x * q.x) * saturate(1. - q.y * q.y)
    }

    pub fn panel_count(&self) -> i32 { self.panels.iter().filter(|&&p| p != HousePart::Empty).count() as i32 }
    pub fn has_door(&self) -> bool { self.panels.contains(&HousePart::Door) }
    pub fn nearest_side(&self, at: V2) -> i32 {
        let q = self.local(at, 0);
        if q.x.abs() > q.y.abs() { if q.x > 0. { 1 } else { 3 } } else if q.y > 0. { 0 } else { 2 }
    }
    /// Opposing frames hold the roof beams. The remaining
    /// sides can be added later, or kept open while working under cover.
    pub fn supports_roof(&self) -> bool {
        let pane = |i: usize| self.panels[i] != HousePart::Empty;
        (pane(0) && pane(2)) || (pane(1) && pane(3))
    }
    pub fn bears_roof(&self, side: i32) -> bool {
        let g = self.gable as usize;
        let across = self.panels[g] != HousePart::Empty && self.panels[g + 2] != HousePart::Empty;
        let axis = if across { self.gable } else { 1 - self.gable };
        self.roof && (side & 1) == axis
    }
    pub fn complete(&self) -> bool { self.roof && self.has_door() && self.panel_count() == 4 }
    pub fn footprint(&self, extra: f32) -> HouseRect {
        HouseRect::new(self.center, self.right(0), self.front(0), Self::RADIUS + extra, Self::RADIUS + extra)
    }
    pub fn contains(&self, p: V2, margin: f32) -> bool {
        length_squared(p - self.center) <= sq(1.74 + margin) && self.footprint(0.).touches(p, margin)
    }
    pub fn index(part: HousePart, side: i32) -> i32 { match part { HousePart::Deck => 0, HousePart::Roof => 5, _ => side + 1 } }
    pub fn part_at(&self, index: i32) -> HousePart {
        match index {
            0 => HousePart::Deck,
            5 => if self.roof { HousePart::Roof } else { HousePart::Empty },
            _ => self.panels[index as usize - 1],
        }
    }
    /// After the structural members, each group is a pair of full boughs
    /// and the cord that binds them. The order is also the removal order.
    pub fn courses(&self, slot: i32) -> i32 {
        if !(1..=5).contains(&slot) { return 0; }
        max(0, (self.stock[slot as usize].len() as i32 - self.base_count(slot)) / 3)
    }
    pub fn swing(&self, side: i32) -> f32 {
        let mut length = 0.;
        for a in &self.stock[side as usize + 1] { if a.item == Item::Stick && !fits_brush(a) { length = max(length, a.length); } }
        length
    }
}

#[derive(Clone, Default, Debug)]
pub struct House {
    pub plan: HousePlan,
    /// Only release terrain anchors owned by this building.
    pub footing: Vec<i32>,
}
