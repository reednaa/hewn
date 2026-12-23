pub use crate::artifact::*;

/// The projected silhouette of an object on the grid.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackingFootprint { pub w: i32, pub h: i32, pub depth: i32, pub cells: Vec<i32> }
impl Default for PackingFootprint { fn default() -> Self { PackingFootprint { w: 1, h: 1, depth: 1, cells: Vec::new() } } }
#[derive(Clone, Debug)]
pub struct PackingEntry { pub id: u64, pub at: i32, pub turn: i32, pub shape: PackingFootprint, pub kind: Item }

/// A slot identifies a location, never a second owner. Negative places are
/// the two hands, the sling, the frame and the hauling grip respectively.
#[derive(Clone, Debug)]
pub struct PackingLayout { pub cols: i32, pub rows: i32, pub depth: i32, pub entries: Vec<PackingEntry> }
impl Default for PackingLayout { fn default() -> Self { PackingLayout { cols: 9, rows: 6, depth: 240, entries: Vec::new() } } }
impl PackingLayout {
    pub const LEFT: i32 = -1;
    pub const RIGHT: i32 = -2;
    pub const SLING: i32 = -3;
    pub const WORN: i32 = -4;
    pub const TOW: i32 = -5;
    pub fn project(a: &Artifact, turn: i32) -> PackingFootprint {
        // Rasterize the projected triangles. Narrow strands bend and bundle.
        if a.item == Item::Fibre || a.item == Item::Cord {
            let length = clamp((a.length / 0.6).ceil() as i32, 1, 2);
            let (w, h) = if turn % 2 != 0 { (length, 1) } else { (1, length) };
            return PackingFootprint { w, h, depth: max(1, (a.diameter * 680.).ceil() as i32), cells: (0..length).collect() };
        }
        let pos = |v: &Vertex| {
            let mut p = v2(v.x, -v.y);
            for _ in 0..turn { p = v2(-p.y, p.x); }
            p
        };
        let (mut lo, mut hi) = (V2::splat(f32::INFINITY), V2::splat(f32::NEG_INFINITY));
        let (mut z0, mut z1) = (f32::INFINITY, f32::NEG_INFINITY);
        for v in &a.shape.v {
            let p = pos(v);
            lo = vmin(lo, p);
            hi = vmax(hi, p);
            z0 = min(z0, v.z);
            z1 = max(z1, v.z);
        }
        let ext = hi - lo;
        if !ext.ge(0.).all() || ext.gt(10.).any() || !(z1 - z0).is_finite() {
            return PackingFootprint { w: 100, h: 100, depth: 10000, cells: Vec::new() };
        }
        let (width, height) = (max(1, (ext.x / 0.15).ceil() as i32), max(1, (ext.y / 0.15).ceil() as i32));
        let mut f = PackingFootprint { w: width, h: height, depth: max(2, ((z1 - z0) * 1000.).ceil() as i32), cells: Vec::new() };
        if width > 12 || height > 12 { return f; }
        let mut used = [false; 144];
        let (scale, cells) = (vmax(ext, V2::splat(0.00001)), v2(width as f32 - 0.001, height as f32 - 0.001));
        let grid = |v: &Vertex| (pos(v) - lo) / scale * cells;
        for t in a.shape.v.chunks_exact(3) {
            let (p, b, c) = (grid(&t[0]), grid(&t[1]), grid(&t[2]));
            let n = 1 + (2. * max(max(distance(p, b), distance(p, c)), distance(b, c))) as i32;
            for j in 0..=n {
                for k in 0..=n - j {
                    let q = p + (b - p) * (j as f32 / n as f32) + (c - p) * (k as f32 / n as f32);
                    used[(clamp(q.x as i32, 0, width - 1) + width * clamp(q.y as i32, 0, height - 1)) as usize] = true;
                }
            }
        }
        f.cells.extend((0..width * height).filter(|&i| used[i as usize]));
        f
    }
    pub fn find(&self, id: u64) -> Option<&PackingEntry> { self.entries.iter().find(|e| e.id == id) }
    pub fn covers(&self, e: &PackingEntry, p: i32) -> bool {
        if e.at < 0 || p < 0 { return e.at == p; }
        let (dx, dy) = (p % self.cols - e.at % self.cols, p / self.cols - e.at / self.cols);
        dx >= 0 && dx < e.shape.w && dy >= 0 && dy < e.shape.h && e.shape.cells.contains(&(dx + dy * e.shape.w))
    }
    pub fn top(&self, at: i32) -> u64 { self.entries.iter().rev().find(|e| self.covers(e, at)).map_or(0, |e| e.id) }
    /// Depth in use at a place, not counting the object `skip`.
    pub fn occupied(&self, at: i32, skip: u64) -> i32 {
        self.entries.iter().filter(|e| e.id != skip && self.covers(e, at)).map(|e| e.shape.depth).sum()
    }
    pub fn fits(&self, e: &PackingEntry) -> bool {
        let long = |k: Item| k == Item::Log || k == Item::Stick;
        if e.at == Self::SLING && long(e.kind) && self.cols == 12 {
            let mut count = 0;
            for other in &self.entries {
                if other.at == Self::SLING && other.id != e.id {
                    if !long(other.kind) { return false; }
                    count += 1;
                }
            }
            return count < 5;
        }
        if e.at < 0 {
            let top = self.top(e.at);
            return e.at > Self::TOW && (e.at != Self::WORN || e.kind == Item::Pack) && (top == 0 || top == e.id);
        }
        let f = &e.shape;
        if e.at >= self.cols * self.rows || e.at % self.cols + f.w > self.cols || e.at / self.cols + f.h > self.rows || f.cells.is_empty() { return false; }
        for &cell in &f.cells {
            let at = e.at + cell % f.w + (cell / f.w) * self.cols;
            if self.occupied(at, e.id) + f.depth > self.depth { return false; }
            for other in &self.entries {
                if other.id != e.id && self.covers(other, at)
                    && (e.kind != other.kind || e.at != other.at || f.w != other.shape.w || f.h != other.shape.h || f.cells != other.shape.cells || e.kind == Item::Assembly) { return false; }
            }
        }
        true
    }
    pub fn shift(&mut self, a: &ArtifactRef, at: i32, turn: i32) -> bool {
        if !(0..=3).contains(&turn) || at <= Self::TOW || at == Self::WORN || a.item == Item::Pack { return false; }
        let e = PackingEntry { id: a.id, at, turn, shape: Self::project(a, turn), kind: a.item };
        if !self.fits(&e) { return false; }
        self.entries.retain(|row| row.id != e.id);
        self.entries.push(e);
        true
    }
    pub fn rotate(&mut self, a: &ArtifactRef) -> bool {
        let Some((at, turn)) = self.find(a.id).filter(|e| e.at >= 0).map(|e| (e.at, (e.turn + 1) % 4)) else { return false };
        let f = Self::project(a, turn);
        let (cols, rows) = (self.cols, self.rows);
        if f.w > cols || f.h > rows { return false; }
        let at = min(at % cols, cols - f.w) + cols * min(at / cols, rows - f.h);
        let mut e = PackingEntry { id: a.id, at: 0, turn, shape: f, kind: a.item };
        for radius in 0..cols + rows {
            for i in 0..cols * rows {
                if (i % cols - at % cols).abs() + (i / cols - at / cols).abs() != radius { continue; }
                e.at = i;
                if self.fits(&e) { return self.shift(a, i, turn); }
            }
        }
        false
    }
    pub fn first(&self, e: &PackingEntry) -> i32 {
        let Some(&c) = e.shape.cells.first().filter(|_| e.at >= 0) else { return e.at };
        e.at + c % e.shape.w + (c / e.shape.w) * self.cols
    }
    pub fn place(&mut self, a: &Artifact, basket: bool) -> bool { self.lay(a, basket, true) }
    /// `spread` leaves separate working pieces accessible where space permits.
    fn lay(&mut self, a: &Artifact, basket: bool, spread: bool) -> bool {
        let mut e = PackingEntry { id: a.id, at: 0, turn: 0, shape: Default::default(), kind: a.item };
        if a.item == Item::Pack && !basket {
            e.at = Self::WORN;
            self.entries.push(e);
            return true;
        }
        let spread = spread && !matches!(a.item, Item::Fibre | Item::Cord | Item::Arrow | Item::Stick);
        for turn in [0, 1] {
            e.turn = turn;
            e.shape = Self::project(a, turn);
            for pass in 0..2 {
                for at in 0..self.cols * self.rows {
                    e.at = at;
                    if pass == 0 && spread && self.top(at) != 0 { continue; }
                    if self.fits(&e) { self.entries.push(e); return true; }
                }
            }
        }
        if basket { return false; }
        if self.cols == 12 && (e.kind == Item::Log || e.kind == Item::Stick) {
            e.at = Self::SLING;
            if self.fits(&e) { self.entries.push(e); return true; }
        }
        for slot in [Self::LEFT, Self::RIGHT, Self::SLING] {
            e.at = slot;
            if self.fits(&e) { self.entries.push(e); return true; }
        }
        false
    }
    pub fn empty_for(stock: &[ArtifactRef], basket: bool) -> PackingLayout {
        let (cols, rows, depth) = if basket { (10, 7, 400) } else if stock_count(stock, Item::Pack) != 0 { (12, 9, 340) } else { (9, 6, 240) };
        PackingLayout { cols, rows, depth, entries: Vec::new() }
    }
    /// Lay everything out again, the largest pieces first. Long things that
    /// are held or slung stay where they are.
    pub fn repack(&mut self, stock: &[ArtifactRef]) -> bool {
        let mut out = Self::empty_for(stock, false);
        for e in self.entries.iter().filter(|e| e.at < 0 && !matches!(e.kind, Item::Fibre | Item::Cord)) {
            if stock.iter().any(|a| a.id == e.id) && out.fits(e) { out.entries.push(e.clone()); }
        }
        let mut order: Vec<_> = stock.iter().filter(|a| out.find(a.id).is_none()).collect();
        order.sort_by_key(|a| std::cmp::Reverse(Self::project(a, 0).cells.len()));
        if !order.into_iter().all(|a| out.lay(a, false, false)) { return false; }
        *self = out;
        true
    }
    /// Repack only new or invalidated shapes. Preserve gaps and stack order.
    pub fn reconcile(&mut self, stock: &[ArtifactRef], basket: bool) -> bool {
        let mut out = Self::empty_for(stock, basket);
        for e in &self.entries {
            let Some(a) = stock.iter().find(|a| a.id == e.id) else { continue };
            if out.find(e.id).is_some() { continue; }
            let next = PackingEntry { id: e.id, at: e.at, turn: e.turn, shape: Self::project(a, e.turn), kind: a.item };
            if out.fits(&next) { out.entries.push(next); }
        }
        for a in stock { if out.find(a.id).is_none() && !out.place(a, basket) { return false; } }
        *self = out;
        true
    }
}
