pub use crate::wood_atoms::*;

pub mod wood {
    use super::*;
    pub use crate::wood_atoms::wood::*;

    /// Green wood can bend elastically before a crack opens. These material
    /// coefficients apply to the uncut fibres. Quality and nearby exposed cells
    /// alter the local demand at the individual bond, even on one cross section.
    pub mod bending {
        use super::*;
        use crate::wood_atoms::wood::{Beam, Scratch, stress_from_moments, tear, with_grid};
        use std::sync::Arc;

        pub const TENSION: f32 = 24.0e6;
        pub const COMPRESSION: f32 = 20.0e6;
        pub const SHEAR: f32 = 5.6e6;
        /// Joules per square metre of exposed grain.
        pub const FRACTURE_WORK: f32 = 880.;
        /// Sections this close to a fork or a tip are not evaluated.
        const MARGIN: f32 = 0.012;

        #[derive(Clone, Copy, Default, Debug)]
        pub struct Load { pub moment: V3, pub force: V3, pub span: f32, pub energy: f32 }
        impl Load {
            pub fn new(b: &Bend) -> Load {
                let moment = b.peak * (b.stiffness * b.capacity);
                let span = if b.incident_weight > 0. { b.incident_span / b.incident_weight } else { b.length };
                let span = clamp(span, b.length.min(0.5 * WOOD_PITCH), b.length);
                Load { moment, force: cross(moment, b.axis) / span, span, energy: 0.5 * dot(moment, b.peak) }
            }
            fn section(&self, beam: &Beam, row: i32, x: f32, scratch: &mut Scratch, out: &mut Slice) {
                beam.section(row, self.force, self.moment * (1. - x / self.span), true, scratch, out);
            }
        }

        /// A narrow shoot can occupy less than one cell across. Evaluate strain
        /// at the outer edges of the actual clipped bond instead of assuming that
        /// its centre, which can be on the neutral axis, carries all the strain.
        pub fn demand(state: &Stress, fibre: &Fibre, slice: &Slice, center: V2, pitch: f32) -> f32 {
            let slope = v2(state.dx, state.dz) * pitch;
            let (mut low, mut high) = (0f32, 0f32);
            for &q in &slice.outline[fibre.first as usize..fibre.end as usize] {
                let pressure = state.normal + dot(slope, q - center);
                low = low.min(pressure);
                high = high.max(pressure);
            }
            (sq((high / TENSION).max(-low / COMPRESSION)) + sq(state.shear / SHEAR)) / sq(fibre.limit)
        }

        /// For a tapered cantilever the maximum nominal stress need not be at
        /// the base. Use its analytic maximum only to cull unloaded forks. When
        /// the margin is small the solver below checks each original grain row.
        pub fn nominal(b: &Bend, l: &TreeLimb, applied: &Load) -> f32 {
            let taper = (l.r0 - l.r1) / (l.r0 * b.length);
            let x = if taper > 0. { clamp((3. * applied.span * taper - 1.) / (2. * taper), 0., applied.span.min(b.length - MARGIN).max(0.)) } else { 0. };
            let ratio = (1. - taper * x).max(0.0001);
            length(applied.moment) * (1. - x / applied.span) * l.r0 / (b.section * ratio * ratio * ratio)
        }
        /// The most overloaded section so far, starting from the failure limit.
        #[derive(Clone, Copy, Debug)]
        pub struct Site { pub limb: i32, pub row: i32, pub x: f32, pub demand: f32, pub applied: Load }
        impl Default for Site { fn default() -> Site { Site { limb: -1, row: 0, x: 0., demand: 1., applied: Load::default() } } }

        /// A cross section bears repeated loads while its material geometry
        /// stays identical. Bound its maximum pressure by the largest eigenvalue
        /// of the inverse area tensor, the most distant corner and the weakest
        /// bond. Only a section which can exceed the current maximum needs to
        /// clip and inspect the individual grain faces again.
        fn limit_of(s: &Slice, (xx, zz, xz): (f32, f32, f32)) -> BendLimit {
            let weak = s.fibres.iter().fold(f32::INFINITY, |weak, f| weak.min(f.limit));
            let det = (xx * zz - xz * xz).max(1.0e-25);
            let inverse = 0.5 * (xx + zz + (sq(xx - zz) + 4. * xz * xz).sqrt()) / det;
            let eccentricity = distance(s.center, s.p) + 0.00002;
            let radial = s.radius + eccentricity + 0.00002;
            let weight = 1.001 / weak;
            BendLimit { eccentricity, axial: weight / (s.area * COMPRESSION), shear: weight / (s.area * SHEAR), bending: weight * radial * inverse / COMPRESSION }
        }

        pub fn inspect(m: &mut Mesh, b: &mut Bend, worst: &mut Site, peak_strain: &mut f32) {
            let l = m.limbs[b.limb as usize];
            if l.grams < 2 || b.length < 2. * MARGIN || length_squared(b.peak) < 1.0e-17 { return; }
            let applied = Load::new(b);
            let estimate = nominal(b, &l, &applied);
            *peak_strain = peak_strain.max(estimate / b.modulus);
            let damaged = l.net_volume > 0. || b.capacity < 1.;
            if (!damaged && estimate < COMPRESSION * 0.5 * b.strength) || applied.energy < 1.0e-9 { return; }
            with_grid(m, b.limb, |m, grid| {
                let grid = &*grid;
                let low = grid.local(l.a).y;
                let (begin, end) = grid.shaft();
                let first = (begin + 1).max(((low + MARGIN) / grid.pitch).ceil() as i32);
                let last = (end - 1).min(((low + applied.span.min(b.length - MARGIN)) / grid.pitch).floor() as i32);
                if b.limits.is_empty() {
                    b.layout = Some(Arc::new(SectionLayout::new(grid, &l)));
                    b.limits.resize(grid.ny as usize, BendLimit::default());
                }
                if last < first { return; }
                let (force, moment) = (length(applied.force), length(applied.moment));
                let axial = dot(applied.force, grid.y).abs();
                let beam = Beam::new(m, b.limb, grid);
                let (limb, span) = (b.limb, b.length - MARGIN);
                // Distinct rows read the same material and write disjoint bounds.
                // Combine maxima in grain order to preserve the serial tie break.
                let rows = (last - first + 1) as usize;
                // The thick end of a taper has many more live bonds per
                // row. Short ranges let workers share that end as well.
                let jobs = if rows >= 24 && rows as i32 * grid.layer() >= 6000 { (rows / 4).min(24) } else { 1 };
                let per = rows.div_ceil(jobs);
                let mut parts: Vec<_> = b.limits[first as usize..=last as usize].chunks_mut(per).map(|limits| (limits, *worst)).collect();
                work_each(&mut parts, |i, (limits, worst)| {
                    let (mut scratch, mut slice) = (Scratch::default(), Slice::default());
                    for (row, limit) in (first + (i * per) as i32..).zip(limits.iter_mut()) {
                        let x = row as f32 * grid.pitch - low;
                        if x < MARGIN || x > span || x > applied.span { continue; }
                        if limit.bending > 0. {
                            let bending = moment * (1. - x / applied.span) + force * limit.eccentricity;
                            let bound = sq(axial * limit.axial + bending * limit.bending) + sq(force * limit.shear);
                            if crate::adaptive::section(Some(bound),worst.demand) == crate::adaptive::Level::Aggregate { continue; }
                        }
                        applied.section(&beam, row, x, &mut scratch, &mut slice);
                        if slice.fibres.is_empty() { continue; }
                        // The bound and exact stress use the same tensor.
                        let moments = slice.second_moments(grid);
                        if limit.bending == 0. { *limit = limit_of(&slice, moments); }
                        let state = stress_from_moments(&slice, grid, moments);
                        let center = grid.local(state.centroid).xz() / grid.pitch;
                        for fibre in &slice.fibres {
                            let demand = demand(&state, fibre, &slice, center, grid.pitch);
                            if demand > worst.demand { *worst = Site { limb, row, x, demand, applied }; }
                        }
                    }
                });
                for (_, site) in &parts { if site.demand > worst.demand { *worst = *site; } }
            });
        }

        #[derive(Clone, Default, Debug)]
        pub struct Fracture { pub cut: Result, pub previous: WoodField }
        impl Fracture {
            pub fn rollback(&self, m: &mut Mesh) { activate(m, self.cut.limb).bonds = self.previous.clone(); }
        }

        /// Open the most overloaded section as far as its energy lasts. Returns what is left.
        fn part(m: &mut Mesh, worst: &Site, result: &mut Fracture) -> f32 {
            let limb = worst.limb;
            let mut budget = worst.applied.energy;
            result.previous = activate(m, limb).bonds.clone();
            let cut = &mut result.cut;
            cut.limb = limb;
            cut.separated = with_grid(m, limb, |m, g| {
                let mut start = Slice::default();
                worst.applied.section(&Beam::new(m, limb, g), worst.row, worst.x, &mut Scratch::default(), &mut start);
                let pitch = g.pitch;
                tear(m, limb, g, cut, start, FRACTURE_WORK, &mut budget, true, |s, f, slice, center| demand(s, f, slice, center, pitch))
            });
            cut.energy = worst.applied.energy - budget;
            budget
        }

        /// Two hands on one limb. The first holds it at `hold`, the other pushes
        /// at `push`, both in metres from the limb's lower end. A root, a fork or
        /// a trunk can stand in for the first hand.
        #[derive(Clone, Copy, Debug)]
        pub struct Grip { pub limb: i32, pub hold: f32, pub push: f32, pub moment: V3, pub energy: f32 }
        /// Where the wood between the hands is closest to breaking. The demand is
        /// one at failure and grows with the square of the moment.
        pub fn strain(m: &mut Mesh, grip: &Grip) -> Option<Site> {
            let l = *m.limbs.get(grip.limb as usize).filter(|l| l.role != TreeRole::Foliage && l.grams > 1)?;
            let length = distance(l.a, l.b);
            let (hold, span) = (grip.hold.max(0.), grip.push.min(length) - grip.hold.max(0.));
            if span < 2. * MARGIN { return None; }
            let axis = (l.b - l.a) / length;
            let applied = Load { moment: grip.moment, force: cross(grip.moment, axis) / span, span, energy: grip.energy };
            let mut worst = Site { limb: grip.limb, demand: 0., applied, ..Default::default() };
            with_grid(m, grip.limb, |m, grid| {
                let grid = &*grid;
                let low = grid.local(l.a).y + hold;
                let (begin, end) = grid.shaft();
                let first = (begin + 1).max((low / grid.pitch).ceil() as i32);
                let last = (end - 1).min(((low + span) / grid.pitch).floor() as i32);
                let beam = Beam::new(m, grip.limb, grid);
                let (mut scratch, mut slice) = (Scratch::default(), Slice::default());
                for row in first..=last {
                    let x = row as f32 * grid.pitch - low;
                    let at = hold + x;
                    if at < MARGIN || at > length - MARGIN { continue; }
                    applied.section(&beam, row, x, &mut scratch, &mut slice);
                    if slice.fibres.is_empty() { continue; }
                    let state = stress_from_moments(&slice, grid, slice.second_moments(grid));
                    let center = grid.local(state.centroid).xz() / grid.pitch;
                    for fibre in &slice.fibres {
                        let demand = demand(&state, fibre, &slice, center, grid.pitch);
                        if demand > worst.demand { (worst.row, worst.x, worst.demand) = (row, x, demand); }
                    }
                }
            });
            (worst.demand > 0.).then_some(worst)
        }
        /// Bend a limb by hand. The fibres part, crack or hold as in a fall.
        pub fn wrench(m: &mut Mesh, grip: &Grip) -> Fracture {
            let mut result = Fracture::default();
            if let Some(worst) = strain(m, grip).filter(|w| w.demand > 1.) { part(m, &worst, &mut result); }
            result
        }

        /// The elastic energy stored in the fork pays for the same fibre ends
        /// and longitudinal splits that a direct strike can open.
        pub fn solve(m: &mut Mesh, modes: &mut BranchStrain, peak_strain: &mut f32, peak_bend: &mut f32) -> Fracture {
            let mut result = Fracture::default();
            let mut worst = Site::default();
            for b in &mut modes.bends {
                *peak_bend = peak_bend.max(length(b.peak));
                inspect(m, b, &mut worst, peak_strain);
            }
            if worst.limb < 0 { return result; }
            let limb = worst.limb;
            let budget = part(m, &worst, &mut result);
            let cut = &mut result.cut;
            if cut.failed != 0 && !cut.separated {
                let i = modes.index(limb) as usize;
                let b = &mut modes.bends[i];
                let rows = &activate(m, limb).bonds.rows;
                for ((old, new), limit) in result.previous.rows.iter().zip(rows).zip(&mut b.limits[1..]) {
                    let same = match (old, new) { (Some(a), Some(b)) => Arc::ptr_eq(a, b), (None, None) => true, _ => false };
                    if !same { *limit = BendLimit::default(); }
                }
                b.angle *= (budget / worst.applied.energy).max(0.).sqrt();
                modes.refresh();
            }
            result
        }
    }
}
