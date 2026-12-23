pub use crate::kerf::*;
pub use crate::stroke::*;
pub use crate::timber_dynamics::*;

pub mod wood {
    use super::*;
    use crate::error::FastSet;
    use crate::voronoi::Footprint;
    use std::cmp::Reverse;
    use std::collections::BinaryHeap;

    /// Cells are implicit in an undisturbed taper. Resolve a limb to the same
    /// fixed grain coordinates on first contact. An outer cell only contains
    /// the actual part of the cell inside the original polygonal bark.
    pub fn lattice(m: &Mesh, limb: i32) -> WoodGrid { try_lattice(m, limb, || true).unwrap() }
    pub(crate) fn try_lattice(m: &Mesh, limb: i32, more: impl FnMut() -> bool) -> Option<WoodGrid> {
        let l = &m.limbs[limb as usize];
        let mut grid = WoodGrid { uid: l.uid, grain: hash32(l.uid ^ m.tree_id as u32 ^ hash32((m.tree_id >> 32) as u32)) | 1, ..Default::default() };
        let length = distance(l.a, l.b);
        grid.y = unit(l.b - l.a);
        let mut spoke = m.v[l.first as usize].pos() - l.a;
        spoke -= grid.y * dot(grid.y, spoke);
        grid.z = unit(cross(spoke, grid.y));
        grid.x = unit(cross(grid.y, grid.z));
        let rings = ((l.r0.max(l.r1) / grid.pitch).ceil() as i32).max(1);
        grid.nx = 2 * rings + 1;
        grid.nz = grid.nx;
        grid.ny = ((length / grid.pitch).ceil() as i32).max(1);
        grid.origin = l.a - (grid.x + grid.z) * ((rings as f32 + 0.5) * grid.pitch);
        grid.initialize_with(length, l.r0, l.r1, l.sides as i32, more)?;
        Some(grid)
    }
    /// Index of the limb's grid in `m.grids`, created on first use.
    fn active(m: &mut Mesh, limb: i32) -> usize {
        let uid = m.limbs[limb as usize].uid;
        m.grids.iter().position(|g| g.uid == uid).unwrap_or_else(|| {
            let g = lattice(m, limb);
            m.grids.push(g);
            m.grids.len() - 1
        })
    }
    pub fn activate(m: &mut Mesh, limb: i32) -> &mut WoodGrid {
        let i = active(m, limb);
        &mut m.grids[i]
    }
    /// Work on the active grid beside the rest of its mesh.
    pub(crate) fn with_grid<R>(m: &mut Mesh, limb: i32, work: impl FnOnce(&Mesh, &mut WoodGrid) -> R) -> R {
        let i = active(m, limb);
        let mut g = std::mem::take(&mut m.grids[i]);
        let r = work(m, &mut g);
        m.grids[i] = g;
        r
    }

    /// The strength of an atom relative to typical timber. Trees differ by
    /// species, rot and grain, and atoms by their address.
    #[derive(Clone, Copy)]
    struct Quality { grain: f32, seed: u32 }
    impl Quality {
        fn new(m: &Mesh, l: &TreeLimb) -> Quality {
            let seed = treeparts::fold(m.tree_id);
            let grain = 0.83 + 0.34 * (hash32(seed) & 1023) as f32 / 1023.;
            Quality { grain: grain * treeparts::wood(m, l).strength, seed: hash32(l.uid ^ seed) }
        }
        #[inline(always)] fn at(&self, atom: i32) -> f32 { self.grain * (0.76 + 0.48 / 1023. * (hash32(self.seed ^ atom as u32) & 1023) as f32) }
    }
    /// A weak region spans several neighbouring fibres. Its position is a
    /// material property, independent of the strike, pose and order of visits.
    /// This is `noise` with every lattice corner of the rows in reach resolved.
    struct Weakness { first: i32, nx: i32, side: usize, corners: Vec<f32>, steps: Vec<(usize, f32)> }
    impl Weakness {
        const SCALE: f32 = 0.19;
        /// Resolve the rows `first..last`.
        fn new(g: &WoodGrid, first: i32, last: i32) -> Weakness {
            let steps: Vec<_> = (0..g.nx.max(g.nz)).map(|i| { let x = i as f32 * Self::SCALE; (x as usize, smooth(0., 1., x.fract())) }).collect();
            let side = steps.last().map_or(0, |s| s.0 + 2);
            let mut corners = Vec::with_capacity((last - first).max(0) as usize * side * side);
            for j in first..last {
                let seed = hash32(j as u32 ^ g.grain);
                corners.extend((0..side * side).map(|i| random2((i % side) as i32, (i / side) as i32, seed)));
            }
            Weakness { first, nx: g.nx, side, corners, steps }
        }
        /// The weakness of the atoms in one column, by row.
        #[inline(always)] fn column(&self, c: i32) -> impl Fn(i32) -> f32 + '_ {
            let ((i, a), (j, b)) = (self.steps[(c % self.nx) as usize], self.steps[(c / self.nx) as usize]);
            let (n, corner) = (self.side, j * self.side + i);
            move |row| {
                let p = &self.corners[(row - self.first) as usize * n * n + corner..][..n + 2];
                0.52 + 0.96 * blend(blend(p[0], p[1], a), blend(p[n], p[n + 1], a), b)
            }
        }
    }
    pub fn quality(m: &Mesh, l: &TreeLimb, atom: i32) -> f32 { Quality::new(m, l).at(atom) }
    /// The wooden limb that owns a vertex, or -1.
    pub fn selected_limb(m: &Mesh, face: i32) -> i32 {
        let i = m.limbs.partition_point(|l| (l.first + l.count) as i32 <= face);
        match m.limbs.get(i) { Some(l) if face >= l.first as i32 && l.role != TreeRole::Foliage => i as i32, _ => -1 }
    }

    #[derive(Clone, Copy, Default, Debug)]
    pub struct Fibre { pub atom: i32, pub first: u32, pub end: u32, pub q: V3, pub area: f32, pub limit: f32 }
    #[derive(Clone, Default, Debug)]
    pub struct Slice {
        pub row: i32,
        pub p: V3, pub radius: f32, pub area: f32,
        pub load: V3, pub moment: V3, pub center: V3,
        pub fibres: Vec<Fibre>,
        /// Clipped bond polygons, transverse and in units of the pitch.
        pub outline: Vec<V2>,
    }
    #[derive(Clone, Debug)]
    pub struct Result {
        pub limb: i32, pub low: i32, pub high: i32,
        pub energy: f32, pub penetration: f32,
        pub removed: Vec<i32>,
        pub fragments: Vec<Mesh>,
        pub addresses: kerf::Chunks,
        pub grams: i32, pub failed: i32,
        pub separated: bool,
        pub hinge: Slice,
        pub split: WoodSplit,
    }
    impl Default for Result {
        fn default() -> Result {
            Result { limb: -1, low: 0, high: 0, energy: 0., penetration: 0., removed: vec![], fragments: vec![], addresses: vec![], grams: 0,
                failed: 0, separated: false, hinge: Slice::default(), split: WoodSplit::default() }
        }
    }
    impl Result {
        fn take(&mut self, g: &WoodGrid, id: i32) {
            let row = g.iy(id);
            self.low = self.low.min(row);
            self.high = self.high.max(row);
        }
    }

    /// Order by a non-negative number, then by an index. Bits of positive
    /// floats sort like their values.
    #[inline(always)] fn ranked(cost: f32, id: i32) -> u64 { ((cost.max(0.).to_bits() as u64) << 32) | id as u32 as u64 }
    const FIBRE: f32 = 618.;

    /// The edge deforms a local wedge. Propagation starts at the stone's
    /// sampled surface, spends kinetic energy breaking bonds in order of
    /// penetration and stops at the first section the edge cannot displace.
    /// A thin glancing impact can spend its energy without releasing an atom.
    fn penetrate(m: &Mesh, limb: i32, grid: &WoodGrid, hit: &WoodImpact, result: &mut Result, mut visit: impl FnMut(Option<i32>) -> bool) -> Vec<i32> {
        let branch = &m.limbs[limb as usize];
        let axis = grid.y;
        let direction = unit(hit.motion);
        let axial = dot(direction, axis);
        let across = (1. - axial * axial).max(0.).sqrt();
        if across < 0.055 { return vec![]; }
        let forward = unit(direction - axis * axial);
        let tangent = unit(cross(axis, forward));
        let closest = blend(branch.a, branch.b, saturate(treeparts::projection(branch, hit.point)));
        let incidence = clamp(-dot(unit(hit.point - closest), forward), 0.11, 1.);
        let mut budget = hit.energy * (0.47 + 0.53 * across) * (0.66 + 0.34 * incidence);
        result.energy = budget;
        if budget < 0.006 { return vec![]; }
        let reach = clamp(0.052 + 0.0028 * budget, 0.024, 0.172);
        // The direction along the cutting edge, including its actual tilt.
        let (mut u0, mut u1, mut v0, mut v1) = (0f32, 0f32, 0f32, 0f32);
        for &p in &hit.contacts {
            let d = p - hit.point;
            let (u, v) = (dot(d, tangent), dot(d, axis));
            u0 = u0.min(u); u1 = u1.max(u);
            v0 = v0.min(v); v1 = v1.max(v);
        }
        let center = (v0 + v1) * 0.5;
        let tip_width = (0.37 * (v1 - v0)).max(0.006);
        let bevel = clamp(0.23 + 1.75 * hit.thickness, 0.25, 0.54);
        let tilt = clamp(axial / across.max(0.1), -1., 1.);
        let pitch = grid.pitch;
        let unit_volume = pitch * pitch * pitch;
        let quality = Quality::new(m, branch);
        // Forward travel and offset along the edge are constant in a grain
        // column. The bevel then bounds the rows the edge can reach in it.
        let mut wave: Vec<u64> = Vec::with_capacity((0.35 * reach * reach * reach / unit_volume) as usize);
        for k in 0..grid.nz {
            if !visit(None) { return vec![]; }
            let base = grid.center(grid.cell(0, 0, k)) - hit.point;
            for i in 0..grid.nx {
                let col = k * grid.nx + i;
                if grid.state.profile().columns[col as usize].n == 0 { continue; }
                let q = base + grid.x * (i as f32 * pitch);
                let along = dot(q, forward);
                if along < -0.037 || along > reach { continue; }
                let edge = dot(q, tangent);
                let travel = along.max(0.) + 1.4 * (u0 - edge).max(edge - u1).max(0.);
                if travel > reach { continue; }
                // Splitting along the grain opens both cheeks of the cut.
                // The blade thickness expands that opening toward the exit.
                let band = tip_width + (reach - travel) * bevel;
                let mid = center + tilt * along * 0.56 - dot(q, axis);
                let first = (((mid - band) / pitch).ceil() as i32).max(0);
                let last = (((mid + band) / pitch).floor() as i32).min(grid.ny - 1);
                for j in first..=last {
                    if grid.state.at_row(j, col) != 1 { continue; }
                    let id = j * grid.layer() + col;
                    let span = ((j as f32 * pitch - mid).abs() - tip_width).max(0.);
                    wave.push(ranked(travel + span / bevel + pitch * 0.27 * quality.at(id), id));
                }
            }
        }
        // Usually only the first few percent of this wave consume the
        // available work. Partition and sort further bands only as needed.
        let batch = ((1.6 * budget / (pitch * pitch * 800.)) as usize).max(32);
        let mut cells = vec![];
        result.low = grid.ny;
        let intact_volume = treeparts::volume(branch);
        let mut lost = 0.;
        let profile = kerf::Section::new(branch, grid);
        let mut rest = &mut wave[..];
        'spend: while !rest.is_empty() {
            let n = batch.min(rest.len());
            if n < rest.len() { rest.select_nth_unstable(n); }
            let (band, next) = std::mem::take(&mut rest).split_at_mut(n);
            band.sort_unstable();
            rest = next;
            for &atom in &*band {
                let id = atom as u32 as i32;
                let volume = profile.volume(id);
                if volume < unit_volume * 0.000001 { continue; }
                let links = |axis: i32| (grid.linked(id, axis) as i32 + grid.linked(grid.adjacent(id, axis, -1), axis) as i32) as f32;
                // End-grain bonds consume more fracture work than lateral ones.
                let energy = quality.at(id) * sq((volume / unit_volume).cbrt()) * sq(pitch)
                    * (0.5 * 55.33 * (links(0) + links(2) + links(3)) + 0.5 * FIBRE * links(1) + 61.);
                if energy > budget || lost + volume > intact_volume * 0.986 { break 'spend; }
                if !visit(Some(id)) { break 'spend; }
                cells.push(id);
                budget -= energy;
                lost += volume;
                result.penetration = result.penetration.max(dot(grid.center(id) - hit.point, forward));
                result.take(grid, id);
            }
        }
        result.energy -= budget;
        cells
    }

    /// A convex stone loads a patch of wood in compression. The contact point
    /// and normal come from the collision of an actual vertex with a rock face.
    /// Only connected atoms reached from the impacted surface can be crushed.
    /// Compressive work grows with volume. Splitting carries the cost of the
    /// bonds at the sides, with grain resisting cross-cutting more strongly.
    fn crush(m: &Mesh, limb: i32, grid: &WoodGrid, hit: &WoodImpact, result: &mut Result, mut visit: impl FnMut(Option<i32>) -> bool) -> Vec<i32> {
        const YIELD: f32 = 1.03e5;
        const SPLIT: f32 = 319.;
        let l = &m.limbs[limb as usize];
        let pitch = grid.pitch;
        let inward = unit(hit.motion);
        let budget = hit.energy;
        // Blunt contact loads a finite area even on a finer lattice. Yield
        // requires enough work to crush a 2 mm bark layer and start a split
        // across the loaded patch. Each released atom pays its actual cost.
        let footprint = (pitch * pitch).max(0.0001);
        if budget < footprint * (0.002 * YIELD + SPLIT) || hit.momentum / (0.006 * footprint) < 1.6e6 { return vec![]; }
        let at = grid.local(hit.point) / pitch;
        let profile = kerf::Section::new(l, grid);
        let (mut seed, mut nearest) = (-1, f32::INFINITY);
        for j in -1..=1 {
            for i in -1..=1 {
                for k in -1..=1 {
                    let id = grid.cell(at.x.floor() as i32 + i, at.y.floor() as i32 + j, at.z.floor() as i32 + k);
                    if !grid.solid(id) { continue; }
                    let err = length_squared(grid.center(id) - hit.point - inward * (0.34 * pitch));
                    if err >= nearest || profile.volume(id) < 1.0e-11 { continue; }
                    nearest = err;
                    seed = id;
                }
            }
        }
        if seed < 0 { return vec![]; }
        let quality = Quality::new(m, l);
        let mut fringe = BinaryHeap::new();
        let mut visited = FastSet::default();
        let mut offer = |fringe: &mut BinaryHeap<Reverse<u64>>, id: i32| {
            if !visited.insert(id) { return; }
            let d = grid.center(id) - hit.point;
            let depth = dot(d, inward).max(0.);
            let tangent = d - inward * depth;
            let priority = length_squared(tangent) - 0.47 * sq(dot(tangent, grid.y)) + 4.2 * depth * depth;
            fringe.push(Reverse(ranked(priority * quality.at(id), id)));
        };
        offer(&mut fringe, seed);
        let mut cells = vec![];
        result.low = grid.ny;
        let (mut volume, bound) = (0., treeparts::volume(l) * 0.95);
        while let Some(Reverse(next)) = fringe.pop() {
            let id = next as u32 as i32;
            let v = profile.volume(id);
            if v < 1.0e-11 { continue; }
            let work = quality.at(id) * (v * YIELD + sq(v.cbrt()) * SPLIT);
            if volume + v > bound || result.energy + work > budget { break; }
            volume += v;
            result.energy += work;
            if !visit(Some(id)) { break; }
            cells.push(id);
            result.take(grid, id);
            for axis in 0..4 {
                let before = grid.adjacent(id, axis, -1);
                if grid.linked(id, axis) { offer(&mut fringe, grid.adjacent(id, axis, 1)); }
                if grid.linked(before, axis) { offer(&mut fringe, before); }
            }
        }
        cells
    }

    /// The preview observes the same energy-ordered cut, before any fibre
    /// edits, secondary collapse, chip meshing or motion. None bounds row work.
    pub(crate) fn cut_cells(m: &Mesh, limb: i32, grid: &WoodGrid, hit: &WoodImpact, result: &mut Result,
        visit: impl FnMut(Option<i32>) -> bool) -> Vec<i32> {
        if hit.stone { crush(m, limb, grid, hit, result, visit) }
        else { penetrate(m, limb, grid, hit, result, visit) }
    }

    /// Mass and mass moment beyond a cross section.
    #[derive(Clone, Copy, Default)]
    struct Supported { kg: f32, moment: V3 }
    /// Only material on the far side of a cross section loads its bonds.
    /// A heavy off-axis branch can reverse the bending moment. Each arm is a
    /// whole child of this limb, with the place where it is attached.
    struct Arms<'a> { l: &'a TreeLimb, arms: Vec<(f32, Supported)> }
    impl<'a> Arms<'a> {
        fn new(m: &'a Mesh, limb: i32) -> Arms<'a> {
            let first = limb as usize + 1;
            let mut arms: Vec<(f32, Supported)> = vec![];
            let mut arm = vec![usize::MAX; m.limbs.len()];
            for (i, l) in m.limbs.iter().enumerate().skip(first) {
                if l.parent < limb { continue; }
                if l.parent == limb {
                    arm[i] = arms.len();
                    arms.push((l.attach, Supported::default()));
                } else { arm[i] = arm[l.parent as usize]; }
                let Some((_, s)) = arms.get_mut(arm[i]) else { continue };
                let kg = l.kilograms();
                s.kg += kg;
                s.moment += Self::center(l, 0.) * kg;
            }
            Arms { l: &m.limbs[limb as usize], arms }
        }
        /// Mass centre of the part of a taper beyond `u`.
        fn center(l: &TreeLimb, u: f32) -> V3 {
            let (a, b) = (blend(l.r0, l.r1, u), l.r1);
            let sum = a * a + a * b + b * b;
            let mut f = if sum > 0. { (a * a + 2. * a * b + 3. * b * b) / (4. * sum) } else { 0.5 };
            if l.role == TreeRole::Foliage && l.u1 < 1. { f *= l.u1; }
            blend(l.a, l.b, blend(u, 1., f))
        }
        fn beyond(&self, p: V3) -> Supported {
            let l = self.l;
            let t = saturate(treeparts::projection(l, p));
            let ring = |a: f32| a * a + a * l.r1 + l.r1 * l.r1;
            let kg = l.kilograms() * (1. - t) * ring(blend(l.r0, l.r1, t)) / ring(l.r0).max(1.0e-9);
            let mut s = Supported { kg, moment: Self::center(l, t) * kg };
            for (_, arm) in self.arms.iter().filter(|a| a.0 >= t) { s.kg += arm.kg; s.moment += arm.moment; }
            s
        }
    }

    /// The beam calculation finds an initiation site. Resolve the actual
    /// failure surface only in its neighbourhood, in original grain coordinates.
    #[derive(Clone, Copy, Default)]
    struct Tip { offset: V3, strength: f32, side_work: f32, live: bool }
    struct CrackFront { split: WoodSplit, fibres: Vec<Tip> }

    /// Buffers shared by consecutive sections of one limb.
    #[derive(Default)]
    pub(crate) struct Scratch {
        links: Vec<u8>, layers: Vec<u8>,
        /// One for each open crack beside live fibres, with a row of zeros at
        /// either side. Dry bark is not a crack.
        gaps: Vec<u8>,
    }
    /// Local tensile stress rises at a crack tip. Weaken a fibre by the
    /// longest run of open cells leading away from it.
    #[inline] fn intensity(gaps: &[u8], at: usize, nx: usize) -> f32 {
        let run = |by: isize| {
            let (mut n, mut steps) = (at as isize + by, 0);
            while steps < 26 && gaps[n as usize] != 0 { steps += 1; n += by; }
            steps
        };
        let nx = nx as isize;
        let longest = run(1).max(run(-1)).max(run(nx)).max(run(-nx));
        if longest == 0 { 1. } else { 1. + 1.75 * (longest as f32).sqrt() }
    }
    /// A limb resolved to its grain, ready to be cut into sections.
    pub(crate) struct Beam<'a> { l: &'a TreeLimb, pub g: &'a WoodGrid, profile: kerf::Section<'a>, quality: Quality }
    impl<'a> Beam<'a> {
        pub fn new(m: &'a Mesh, limb: i32, g: &'a WoodGrid) -> Beam<'a> {
            let l = &m.limbs[limb as usize];
            Beam { l, g, profile: kerf::Section::new(l, g), quality: Quality::new(m, l) }
        }
        /// The reference point of a cross section and its place along the limb.
        fn place(&self, row: i32) -> (V3, f32) {
            let p = self.l.a + self.g.y * (row as f32 * self.g.pitch - self.g.local(self.l.a).y);
            (p, treeparts::projection(self.l, p))
        }
        /// Build the surviving atom cross section for a specified internal load.
        /// An axe supplies an edge force. During a fall the elastic solver supplies
        /// the transmitted sectional force and moment directly.
        pub fn section(&self, row: i32, force: V3, moment: V3, clipped: bool, scratch: &mut Scratch, out: &mut Slice) {
            self.section_on(row, force, moment, clipped, None, scratch, out);
        }
        #[allow(clippy::too_many_arguments)]
        fn section_on(&self, row: i32, force: V3, moment: V3, clipped: bool, mut front: Option<&mut CrackFront>, scratch: &mut Scratch, out: &mut Slice) {
            let (l, g) = (self.l, self.g);
            out.fibres.clear();
            out.outline.clear();
            let (p, t) = self.place(row);
            *out = Slice { row, p, fibres: std::mem::take(&mut out.fibres), outline: std::mem::take(&mut out.outline), ..Default::default() };
            if t <= 0. || t >= 1. { return; }
            out.radius = blend(l.r0, l.r1, t);
            out.load = force;
            let (stride, nx) = (g.layer() as usize, g.nx as usize);
            let Scratch { links, layers, gaps } = scratch;
            links.resize(stride, 0);
            layers.resize(2 * stride, 0);
            gaps.clear();
            gaps.resize(stride + 2 * nx, 0);
            match &front {
                Some(front) => for (s, f) in links.iter_mut().zip(&front.fibres) { *s = (f.live as u8) << 1; },
                None => g.bonds.layer(row - 1, links),
            }
            let (below, above) = layers.split_at_mut(stride);
            g.state.layer(row - 1, below);
            g.state.layer(row, above);
            let mut cracked = 0;
            for (((gap, &s), &a), &b) in gaps[nx..].iter_mut().zip(&*links).zip(&*below).zip(&*above) {
                *gap = (s & 2 == 0) as u8 & ((a == 2) as u8 | (b == 2) as u8 | ((a == 1) as u8 & (b == 1) as u8));
                cracked |= *gap;
            }
            let full = sq(g.pitch);
            let core2 = sq((out.radius * (PI / l.sides as f32).cos() - g.pitch).max(0.));
            let mut offset = V3::ZERO;
            for k in 0..g.nz {
                let foot = Footprint::new(k);
                let delta = foot.centroid() - 0.5;
                let z = g.pitch * ((k - g.nz / 2) as f32 + delta.y);
                for i in 0..nx {
                    let col = k as usize * nx + i;
                    if links[col] & 2 == 0 { continue; }
                    let end = front.as_ref().map_or(row, |f| f.split.height[col]);
                    let id = (end - 1) * stride as i32 + col as i32;
                    let x = g.pitch * ((i as i32 - g.nx / 2) as f32 + delta.x);
                    let (mut d, mut area) = (g.x * x + g.z * z, full);
                    let first = out.outline.len() as u32;
                    if end == row && x * x + z * z <= core2 {
                        // No side of the limb reaches this cell.
                        if clipped { out.outline.extend(foot.rim.map(|r| r + v2(i as f32, k as f32))); }
                    } else {
                        let base = v3(i as f32, (end - 1) as f32, k as f32);
                        let face = self.profile.bond_face_of(&foot, base, clipped.then_some(&mut out.outline));
                        if !(face.area > 0.) { continue; }
                        area = area.min(face.area);
                        d = face.center - p;
                    }
                    let strength = match front.as_deref_mut() {
                        Some(front) => { front.fibres[col].offset = d; front.fibres[col].strength }
                        None => self.quality.at(id),
                    };
                    let limit = if cracked == 0 { strength } else { strength / intensity(gaps, nx + col, nx) };
                    out.fibres.push(Fibre { atom: id, first, end: out.outline.len() as u32, q: p + d, area, limit });
                    offset += d * area;
                    out.area += area;
                }
            }
            out.balance(offset, moment);
        }
    }
    impl Slice {
        /// Move the reference of the moment to the centre of the live area.
        fn balance(&mut self, offset: V3, moment: V3) {
            let offset = if self.area > 0. { offset / self.area } else { offset };
            self.center = self.p + offset;
            self.moment = moment - cross(offset, self.load);
        }
        /// Area moments along the two transverse grain axes: xx, zz and xz.
        pub(crate) fn second_moments(&self, g: &WoodGrid) -> (f32, f32, f32) {
            let (mut xx, mut zz, mut xz) = (0., 0., 0.);
            for f in &self.fibres {
                let d = f.q - self.center;
                let (a, b) = (dot(g.x, d), dot(g.z, d));
                xx += f.area * (a * a + f.area / 12.);
                zz += f.area * (b * b + f.area / 12.);
                xz += f.area * a * b;
            }
            (xx, zz, xz)
        }
    }

    /// Equilibrate the exact remaining longitudinal links. In the frame of the
    /// grain the linear strain field has three unknowns (shortening and two
    /// bending curvatures). The area-weighted second moment matrix includes
    /// off-diagonal terms because a chipped section is rarely symmetric.
    #[derive(Clone, Copy, Default, Debug)]
    pub struct Stress { pub normal: f32, pub dx: f32, pub dz: f32, pub shear: f32, pub centroid: V3, slope: V3 }
    impl Stress {
        #[inline] pub fn demand(&self, f: &Fibre) -> f32 {
            let pressure = self.normal + dot(f.q - self.centroid, self.slope);
            let strength = if pressure > 0. { 2.87e6 } else { 2.24e6 };
            (sq(pressure / strength) + sq(self.shear / 0.94e6)) / sq(f.limit)
        }
    }
    pub fn stress(s: &Slice, g: &WoodGrid) -> Stress {
        stress_from_moments(s, g, s.second_moments(g))
    }
    pub(crate) fn stress_from_moments(s: &Slice, g: &WoodGrid, (xx, zz, xz): (f32, f32, f32)) -> Stress {
        let determinant = (xx * zz - xz * xz).max(1.0e-25);
        let area = s.area.max(1.0e-12);
        let load = dot(s.load, g.y);
        let (ux, uz) = (dot(s.moment, g.z), -dot(s.moment, g.x));
        let (dx, dz) = ((zz * ux - xz * uz) / determinant, (xx * uz - xz * ux) / determinant);
        Stress { normal: load / area, dx, dz, shear: length(s.load - g.y * load) / area, centroid: s.center, slope: g.x * dx + g.z * dz }
    }
    /// Work to open a side bond relative to an end bond of the same area.
    const PEEL: f32 = 0.044;
    /// The bond record behind a face that `WoodSplit::faces` visits.
    #[inline] fn bond_origin(g: &WoodGrid, id: i32, axis: i32, sign: i32) -> i32 { if sign > 0 { id } else { g.adjacent(id, axis, -1) } }

    /// Advance from the most overloaded fibre through its six neighbours.
    /// At each step compare cutting across the grain with peeling the cheap
    /// side bonds to reach a weaker end above or below the advancing crack.
    /// Stop at a void or an earlier break. Never jump across a missing fibre.
    /// `demand` is the overload of one fibre. Its last argument is the section
    /// centroid in the coordinates of `Slice::outline`.
    fn trace_crack(quality: Quality, g: &WoodGrid, start: &Slice, demand: &impl Fn(&Stress, &Fibre, &Slice, V2) -> f32) -> CrackFront {
        let (stride, row) = (g.layer(), start.row);
        let mut path = WoodSplit { row, first: row, last: row, height: vec![row; stride as usize] };
        let mut fibres = vec![Tip::default(); stride as usize];
        let field = stress(start, g);
        let center = g.local(field.centroid).xz() / g.pitch;
        #[derive(Clone, Copy, PartialEq)]
        enum State { Missing, Intact, Pending, Reached }
        #[derive(Clone, Copy)]
        struct Site { load: f32, state: State }
        let mut sites = vec![Site { load: 0., state: State::Missing }; stride as usize];
        // Most overloaded first, then in address order.
        let key = |load: f32, c: i32| ranked(load, !c);
        let mut seed = None;
        for f in &start.fibres {
            let c = f.atom % stride;
            let load = demand(&field, f, start, center);
            sites[c as usize] = Site { load, state: State::Intact };
            seed = seed.max(Some((key(load, c), c)));
        }
        // Bound the search by the local radius and by the ends of this piece.
        let reach = clamp((0.65 * start.radius / g.pitch).ceil() as i32, 3, 16);
        let (begin, end) = g.shaft();
        let (lo, hi) = ((begin + 1).max(row - reach), (end - 1).min(row + reach));
        // One bit per height and column for the bonds with wood on both
        // sides, and for those of them that still hold.
        let columns = stride as usize;
        let (mut whole, mut intact) = (vec![0u64; columns], vec![0u64; columns]);
        let (mut below, mut above, mut links) = (vec![0u8; columns], vec![0u8; columns], vec![0u8; columns]);
        g.state.layer(lo - 1, &mut above);
        for h in lo..=hi {
            std::mem::swap(&mut below, &mut above);
            g.state.layer(h, &mut above);
            g.bonds.layer(h - 1, &mut links);
            for c in 0..columns {
                let both = (below[c] == 1 && above[c] == 1) as u64;
                whole[c] |= both << (h - lo);
                intact[c] |= (both & (links[c] >> 1) as u64) << (h - lo);
            }
        }
        let grain = Weakness::new(g, lo - 1, hi);
        let least = 0.999 * 0.76 * 0.52 * quality.grain;
        let mut pending = BinaryHeap::new();
        if let Some((k, c)) = seed { sites[c as usize].state = State::Pending; pending.push(k); }
        let mut next = 0;
        loop {
            let Some(c) = pending.pop().map(|k| !(k as u32) as i32) else {
                // A deep notch may leave several unconnected ligaments.
                while next < stride && sites[next as usize].state != State::Intact { next += 1; }
                if next == stride { break; }
                sites[next as usize].state = State::Pending;
                pending.push(key(sites[next as usize].load, next));
                continue;
            };
            let (mut neighbours, mut count) = ([0i32; 6], 0);
            for axis in [0, 2, 3] {
                for sign in [-1, 1] {
                    let n = g.adjacent(c, axis, sign);
                    if n < 0 { continue; }
                    let site = &mut sites[n as usize];
                    match site.state {
                        State::Intact => { site.state = State::Pending; pending.push(key(site.load, n)); }
                        State::Reached => { neighbours[count] = path.height[n as usize]; count += 1; }
                        _ => {}
                    }
                }
            }
            let (whole, intact, weakness) = (whole[c as usize], intact[c as usize], grain.column(c));
            let neighbours = &neighbours[..count];
            let (mut best, mut height, mut toughness) = (f32::INFINITY, row, 0.);
            // Returns whether a height even further out can still be cheaper.
            let mut consider = |h: i32| {
                let bit = 1u64 << (h - lo);
                if whole & bit == 0 { return false; }
                let holds = intact & bit != 0;
                // A longer detour unloads the tip. Each already opened
                // neighbour also contributes the length of the new side seam.
                let seam: i32 = neighbours.iter().map(|n| (h - n).abs()).sum();
                let detour = 0.012 * (h - row).abs() as f32 + PEEL * seam as f32;
                if detour + if holds { least } else { 0. } < best {
                    let strength = quality.at((h - 1) * stride + c) * weakness(h - 1);
                    let cost = detour + if holds { strength } else { 0. };
                    if cost < best { best = cost; height = h; toughness = strength; }
                }
                holds && (detour < best || neighbours.iter().any(|&n| (n > h) == (h > row) && n != h))
            };
            if row >= lo && row <= hi { consider(row); }
            if count > 0 {
                let _ = (row + 1..=hi).all(&mut consider);
                let _ = (lo..row).rev().all(&mut consider);
            }
            sites[c as usize].state = State::Reached;
            path.height[c as usize] = height;
            fibres[c as usize].strength = toughness;
            path.first = path.first.min(height);
            path.last = path.last.max(height);
        }
        // Price only intact links, once, now that both sides of every step
        // are known. A previously opened seam costs no additional work.
        for f in &start.fibres {
            let c = f.atom % stride;
            let tip = &mut fibres[c as usize];
            path.faces(g, c, |id, axis, sign, _| {
                let lower = bond_origin(g, id, axis, sign);
                if !g.linked(lower, axis) { return; }
                tip.live = true;
                if axis != 1 { tip.side_work += PEEL * sq(g.pitch) * quality.at(lower); }
            });
        }
        CrackFront { split: path, fibres }
    }

    /// Once a path is chosen, peeling only removes fibres. Their clipped
    /// polygons, areas and lever arms in the original beam never move. Compact
    /// in the same order and recompute the crack-tip exposure and the neutral
    /// axis after each round. A dry bark edge contributes no exposure.
    fn redistribute(g: &WoodGrid, front: &CrackFront, prior: &mut Slice, moment: V3, next: &mut Slice, gaps: &[u8]) {
        let nx = g.nx as usize;
        let mut fibres = std::mem::take(&mut next.fibres);
        fibres.clear();
        *next = Slice { row: prior.row, p: prior.p, radius: prior.radius, load: prior.load, outline: std::mem::take(&mut prior.outline), fibres, ..Default::default() };
        let mut offset = V3::ZERO;
        for f in &prior.fibres {
            let col = (f.atom % g.layer()) as usize;
            let tip = &front.fibres[col];
            if !tip.live { continue; }
            next.fibres.push(Fibre { limit: tip.strength / intensity(gaps, nx + col, nx), ..*f });
            offset += tip.offset * f.area;
            next.area += f.area;
        }
        next.balance(offset, moment);
    }

    /// Project the uneven front onto the beam for each redistribution of
    /// load. Opening a fibre requires both its end and every intervening side
    /// bond. The exact failed links persist even if the crack arrests.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn tear(m: &Mesh, limb: i32, g: &mut WoodGrid, result: &mut Result, start: Slice, work: f32, budget: &mut f32, clipped: bool,
        demand: impl Fn(&Stress, &Fibre, &Slice, V2) -> f32) -> bool {
        let mut front = trace_crack(Quality::new(m, &m.limbs[limb as usize]), g, &start, &demand);
        let moment = start.moment + cross(start.center - start.p, start.load);
        let (mut slice, mut scratch) = (Slice::default(), Scratch::default());
        Beam::new(m, limb, g).section_on(front.split.row, start.load, moment, clipped, Some(&mut front), &mut scratch, &mut slice);
        result.hinge = start;
        let (stride, nx) = (g.layer(), g.nx as usize);
        while !slice.fibres.is_empty() {
            let field = stress(&slice, g);
            let center = g.local(field.centroid).xz() / g.pitch;
            let mut advanced = false;
            for f in &slice.fibres {
                if demand(&field, f, &slice, center) <= 1. { continue; }
                let c = f.atom % stride;
                let tip = &mut front.fibres[c as usize];
                let end = if g.linked(f.atom, 1) { f.area * tip.strength } else { 0. };
                let cost = work * (end + tip.side_work);
                if cost > *budget { continue; }
                let mut opened = [(0, 0); 6 * 32 + 1];
                let mut count = 0;
                front.split.faces(g, c, |id, axis, sign, _| { opened[count] = (bond_origin(g, id, axis, sign), axis); count += 1; });
                for &(id, axis) in &opened[..count] { result.failed += g.sever(id, axis) as i32; }
                tip.live = false;
                scratch.gaps[c as usize + nx] = 1;
                advanced = true;
                *budget -= cost;
            }
            if !advanced { return false; }
            std::mem::swap(&mut result.hinge, &mut slice);
            redistribute(g, &front, &mut result.hinge, moment, &mut slice, &scratch.gaps);
        }
        // Roundoff can leave a topological edge with zero clipped
        // area at a bark tangent. Never hand a live bridge to detach.
        for c in 0..stride {
            let id = (front.split.height[c as usize] - 1) * stride + c;
            let tip = &front.fibres[c as usize];
            if tip.live && tip.side_work > 0. { return false; }
            if !g.linked(id, 1) { continue; }
            if kerf::bond(m, limb, g, id).area > 0. { return false; }
            result.failed += g.sever(id, 1) as i32;
        }
        result.split = front.split;
        true
    }

    /// Find the weakest section around a notch and tear it as far as the load
    /// carries. Returns whether the limb came apart.
    pub fn solve(m: &mut Mesh, limb: i32, result: &mut Result, gravity: V3, hit: &WoodImpact, rooted: bool) -> bool {
        with_grid(m, limb, |m, g| solve_on(m, limb, g, result, gravity, hit, rooted))
    }
    fn solve_on(m: &Mesh, limb: i32, grid: &mut WoodGrid, result: &mut Result, gravity: V3, hit: &WoodImpact, rooted: bool) -> bool {
        let (begin, end) = grid.shaft();
        let (first, last) = ((begin + 1).max(result.low), (end - 1).min(result.high + 1));
        #[derive(Default)]
        struct Job { best: Slice, spare: Slice, scratch: Scratch, score: f32 }
        let rows = (last - first + 1).max(0);
        let jobs = if rows * grid.layer() >= 6000 { rows.min(8) } else { 1 };
        let mut parts: Vec<Job> = (0..jobs).map(|_| Job { score: -1., ..Default::default() }).collect();
        let (beam, arms) = (Beam::new(m, limb, grid), Arms::new(m, limb));
        let (low, high) = (grid.local(beam.l.a).y + 0.012, grid.local(beam.l.b).y - 0.012);
        // A supported horizontal section also sees the transverse shock as
        // bending between its two supports. The contact lasts a few ms.
        let shock = unit(hit.motion) * (hit.momentum / if hit.stone { 0.018 } else { 0.005 } * if rooted { 1. } else { 1.32 });
        work_each(&mut parts, |i, job| {
            let i = i as i32;
            for row in first + rows * i / jobs..first + rows * (i + 1) / jobs {
                let elevation = row as f32 * grid.pitch;
                if elevation < low || elevation > high { continue; }
                let p = beam.place(row).0;
                let supported = arms.beyond(p);
                let arm = if supported.kg > 0. { supported.moment / supported.kg - p } else { -p };
                let weight = gravity * (supported.kg * if rooted { 1. } else { 0.33 });
                let link = if rooted { 0.19 } else { length(arm).min(0.61) };
                let moment = cross(arm, weight) + cross(grid.y * link, shock);
                beam.section(row, weight + shock, moment, false, &mut job.scratch, &mut job.spare);
                let field = stress(&job.spare, grid);
                let demand = if job.spare.fibres.is_empty() { f32::INFINITY } else { job.spare.fibres.iter().fold(0., |d: f32, f| d.max(field.demand(f))) };
                if demand <= job.score { continue; }
                job.score = demand;
                std::mem::swap(&mut job.best, &mut job.spare);
            }
        });
        let Job { best: weakest, score, .. } = parts.into_iter().reduce(|a, b| if b.score > a.score { b } else { a }).expect("at least one job");
        if weakest.row == 0 || score < 1. { result.hinge = weakest; return false; }
        // Contact work spent crushing the notch cannot be spent again to
        // break every remaining longitudinal bond in the same section. A
        // detached limb also carries elastic strain, resolved independently.
        // A prescribed impulse may arrive without an explicit work value.
        // Once a standing crown begins to tip its weight can also open
        // the hinge, by at most one section radius before separation.
        let kinetic = if hit.energy > 0. { hit.energy } else { 0.5 * hit.momentum * length(hit.motion) };
        let available = (kinetic - result.energy).max(0.);
        let gravity_work = if rooted { arms.beyond(weakest.p).kg * length(gravity) * weakest.radius } else { 0. };
        let before = available + gravity_work;
        let mut remaining = before;
        let free = tear(m, limb, grid, result, weakest, FIBRE, &mut remaining, false, |s, f, _, _| s.demand(f));
        result.energy += available.min(before - remaining);
        free
    }

    #[derive(Clone, Copy, Default, Debug, PartialEq)]
    #[repr(C)]
    pub struct Tie { pub atom: i32, pub lever: f32, pub failure: f32, pub force: f32 }
    /// Pull-out of the last yielding fibres. Each still resists at its actual
    /// lateral lever arm until extension pulls it out of the opposite surface.
    #[derive(Clone, Default, Debug)]
    pub struct Bridge { pub ties: Vec<Tie>, pub local: V3, pub anchor: V3, pub axis: V3, pub angle: f32 }
    impl Bridge {
        pub fn capacity(&self) -> f32 { self.ties.iter().map(|t| t.lever * t.force).sum() }
        /// `shift` is the origin of the loose piece in the coordinates of the slice.
        pub fn setup(&mut self, s: &Slice, g: &WoodGrid, shift: V3, pose: &shaping::Frame, motion: &TimberDynamics, impulse: V3) {
            self.local = s.center - shift;
            self.anchor = pose.point(self.local);
            let grain = pose.direction(g.y);
            let mut torque = cross(motion.center(pose) - self.anchor, -Y * (9.81 * motion.mass));
            if length_squared(torque) < 0.04 { torque = cross(grain, impulse); }
            if length_squared(torque) < 0.00001 { torque = cross(grain, X); }
            self.axis = unit(torque);
            self.ties.extend(s.fibres.iter().map(|f| {
                let lever = (length_squared(cross(self.axis, pose.direction(f.q - s.center))) + sq(g.pitch) * 0.21).sqrt();
                let pullout = (g.iy(f.atom) + 1 - s.row).abs() as f32 * g.pitch;
                Tie { atom: f.atom, lever, failure: g.pitch * (0.13 + 0.44 * f.limit) + 0.12 * pullout, force: f.area * 1.06e5 * f.limit }
            }));
        }
        pub fn tether(&self, dt: f32, inertia: f32) -> TimberTether {
            let (mut limit, mut k) = (0., 0.);
            for t in &self.ties {
                let moment = t.force * t.lever * (1. - saturate(self.angle.abs() * t.lever / t.failure));
                limit += moment;
                k += moment * t.lever / t.failure * 4.;
            }
            let stiffness = k.min(0.42 * inertia / (dt * dt));
            TimberTether { local: self.local, anchor: self.anchor, axis: self.axis, stiffness, damping: 0.18 * (stiffness * inertia).sqrt(),
                limit, angle: self.angle, torque: V3::ZERO }
        }
        pub fn advance(&mut self, delta: f32) {
            self.angle += delta;
            let angle = self.angle.abs();
            self.ties.retain(|t| angle * t.lever < t.failure);
        }
    }

    /// A stroke can do this work in separate fixed-order passes during its
    /// wind-up. Direct contacts use the very same passes synchronously.
    #[derive(Clone, Default, Debug)]
    pub struct FractureWork { pub result: Result, pub removed: Vec<i32>, old_bonds: WoodField, old_state: WoodField }
    impl FractureWork {
        pub fn sweep(&mut self, m: &mut Mesh, hit: &WoodImpact) {
            let limb = selected_limb(m, hit.face);
            if limb < 0 || hit.energy <= 0. { return; }
            let l = m.limbs[limb as usize];
            self.result.limb = limb;
            // Terminal twigs can shear at the joint without creating a chip.
            if l.grams < 3 || distance(l.a, l.b) < 0.034 {
                if l.parent >= 0 && hit.energy > PI * sq(l.r0) * 680. {
                    self.result.separated = true;
                    self.result.hinge.p = l.a;
                    self.result.hinge.center = l.a;
                }
                return;
            }
            let i = active(m, limb);
            self.removed = cut_cells(m, limb, &m.grids[i], hit, &mut self.result, |_| true);
            let grid = &mut m.grids[i];
            if self.removed.is_empty() {
                // A broad blow at an old notch still bends surviving fibres.
                let y=(grid.local(hit.point).y/grid.pitch).round() as i32;
                if hit.momentum<=0. || !((y-4).max(0)..=(y+4).min(grid.ny-1)).any(|j|
                    grid.state.rows[j as usize].is_some() || grid.bonds.rows[j as usize].is_some()){return}
                self.result.low=(y-4).max(0);
                self.result.high=(y+4).min(grid.ny-1);
                self.old_bonds=grid.bonds.clone();
                self.old_state=grid.state.clone();
                return
            }
            self.old_bonds = grid.bonds.clone();
            self.old_state = grid.state.clone();
            for &id in &self.removed { grid.erase(id, true); }
            kerf::release_unsupported(grid, &mut self.removed);
        }
        pub fn resolve(&mut self, m: &mut Mesh, hit: &WoodImpact, gravity: V3, rooted: bool) {
            if self.removed.is_empty() && self.old_bonds.base.is_none() { return; }
            let limb = self.result.limb;
            self.result.separated = solve(m, limb, &mut self.result, gravity, hit, rooted);
            if self.result.failed != 0 { kerf::release_unsupported(activate(m, limb), &mut self.removed); }
        }
        pub fn skin(&mut self, m: &mut Mesh, hit: &WoodImpact) {
            if self.removed.is_empty() { return; }
            let limb = self.result.limb;
            let before = treeparts::volume(&m.limbs[limb as usize]);
            let Some((fragments, addresses)) = kerf::bite(m, limb, &self.removed, Some(&self.old_bonds), &hit.contacts) else {
                self.result.separated = false;
                let grid = activate(m, limb);
                grid.state = std::mem::take(&mut self.old_state);
                grid.bonds = std::mem::take(&mut self.old_bonds);
                return;
            };
            let l = &mut m.limbs[limb as usize];
            let loss = (before - treeparts::volume(l)).max(0.);
            let grams = clamp((loss / before * l.grams as f32).round() as i32, 1, (l.grams as i32 - 2).max(1));
            l.grams -= grams as u32;
            self.result = Result { removed: std::mem::take(&mut self.removed), fragments, addresses, grams, ..std::mem::take(&mut self.result) };
        }
    }

    pub fn fracture(m: &mut Mesh, hit: &WoodImpact, gravity: V3, rooted: bool) -> Result {
        let mut work = FractureWork::default();
        work.sweep(m, hit);
        work.resolve(m, hit, gravity, rooted);
        work.skin(m, hit);
        work.result
    }
    /// Move everything beyond a complete fracture into `high`.
    pub fn detach(source: &mut Mesh, result: &Result, high: &mut Mesh) -> bool {
        if !result.separated { return false; }
        let along = treeparts::projection(&source.limbs[result.limb as usize], result.hinge.p);
        let cut = treeparts::cut_at(source, result.limb, along);
        if !cut.valid() || !kerf::separate(source, cut, high, (result.split.row != 0).then_some(&result.split)) { return false; }
        // Without a chip on the ground the fibres were pulled apart.
        if result.removed.is_empty() {
            for s in source.scars.iter_mut().chain(&mut high.scars).filter(|s| s.born == 0) { s.torn = true; }
        }
        true
    }
}
