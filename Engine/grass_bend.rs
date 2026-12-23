pub use crate::bed::*;
pub use crate::grass_pose::*;
use crate::archive::{check, fields, Archive};
use crate::error::Res;

/// Polar angle about the root, represented as a vector in the horizontal
/// plane. A blade can pass through vertical without a discontinuous azimuth.
#[inline] pub fn grass_tilt(v: V3) -> V2 {
    let r = length(v.xz());
    if r < 1.0e-8 { V2::ZERO } else { v.xz() * (r.atan2(v.y) / r) }
}
#[inline] pub fn grass_direction(tilt: V2) -> V3 {
    let a = length(tilt);
    if a < 1.0e-7 { Y } else { let (s, c) = a.sin_cos(); up(tilt * (s / a), c) }
}
#[inline] pub fn grass_unit(p: V2, fallback: V2) -> V2 { if length_squared(p) < 1.0e-10 { fallback } else { normalize(p) } }

#[derive(Clone, Copy, Debug)]
pub struct GrassBend {
    pub id: i32,
    pub pose: GrassPose,
    pub angle: [V2; 3], pub velocity: [V2; 3], pub set: [V2; 3],
    /// Positive while a passing foot or a moving branch is bearing down.
    /// A sustained load records the exact body keeping the blade pinned.
    pub hold: f32, pub load: f32, pub gap: f32,
    pub pin: u64,
    pub quiet: bool,
}
impl Default for GrassBend {
    fn default() -> Self {
        let z = [V2::ZERO; 3];
        GrassBend { id: -1, pose: GrassPose::default(), angle: z, velocity: z, set: z, hold: 0., load: 0., gap: 0., pin: 0, quiet: false }
    }
}
/// How a passing or resting body bears on one blade. A resting body gives
/// its identity as the owner, a passing one leaves it zero.
#[derive(Clone, Copy, Debug, Default)]
pub struct GrassPress { pub direction: V2, pub gap: f32, pub strength: f32, pub severity: f32, pub duration: f32, pub owner: u64 }

#[derive(Clone, Default, Debug)]
pub struct GrassBends { outcomes: Vec<i8>, pub records: Vec<GrassBend>, pub slot: Vec<i32>, pub revision: i32 }
impl GrassBends {
    #[inline] pub fn pose(&self, id: i32, fraction: f32) -> GrassPose {
        let i = self.slot[id as usize];
        if i < 0 { return GrassPose::upright(fraction); }
        GrassPose { retained: fraction, ..self.records[i as usize].pose }
    }
    pub fn erase(&mut self, id: i32) {
        let i = self.slot[id as usize];
        if i < 0 { return; }
        self.records.swap_remove(i as usize);
        if let Some(moved) = self.records.get(i as usize) { self.slot[moved.id as usize] = i; }
        self.slot[id as usize] = -1;
        self.revision += 1;
    }
    pub fn touch(&mut self, id: i32) -> &mut GrassBend {
        let slot = &mut self.slot[id as usize];
        if *slot < 0 {
            *slot = self.records.len() as i32;
            self.records.push(GrassBend { id, ..Default::default() });
        }
        &mut self.records[*slot as usize]
    }
    pub fn archive(&mut self, ar: &mut Archive) -> Res {
        let GrassBends { records, slot, revision, .. } = self;
        let reading = ar.reading;
        if reading { slot.fill(-1); }
        let mut index = 0;
        ar.list(records, slot.len(), |ar, b| {
            fields!(ar; b.id, b.hold, b.load, b.gap, b.pin, b.quiet);
            check(b.id >= 0 && (b.id as usize) < slot.len() && (0. ..=2.).contains(&b.hold) && (0. ..=2.).contains(&b.load) && b.gap >= 0.)?;
            if reading {
                check(slot[b.id as usize] == -1)?;
                slot[b.id as usize] = index;
            }
            for k in 0..3 {
                fields!(ar; b.pose.joints[k], b.angle[k], b.velocity[k], b.set[k]);
                check(b.pose.joints[k] != 0 && length_squared(b.angle[k]) < 36. && length_squared(b.velocity[k]) < 1.0e4
                    && length_squared(b.set[k]) < 36.)?;
            }
            index += 1;
            Ok(())
        })?;
        if reading { *revision += 1; }
        Ok(())
    }
    /// Drive a contact to the available gap between a moving face and
    /// the soil. Work from the root out so each link keeps its own length.
    /// Only motion past the elastic limit contributes a permanent crease.
    pub fn press(&mut self, bed: &Bed, s: &Stem, id: i32, by: GrassPress) {
        if by.strength > 0.001 && Self::deform(self.touch(id), bed, s, by) { self.revision += 1; }
    }
    /// True if a packed joint changed.
    pub fn deform(b: &mut GrassBend, bed: &Bed, s: &Stem, by: GrassPress) -> bool {
        let GrassPress { direction, gap, strength, severity, duration, owner } = by;
        if owner == 0 && (b.pin != 0 || (b.hold > 0. && b.load > strength)) { return false; }
        if b.pin != 0 && (b.load > strength || (b.load >= strength - 0.001 && b.gap <= gap + 0.0001)) { return false; }
        let az = grass_unit(direction, grass_unit(s.shape.xy(), v2(1., 0.)));
        let root = s.base.xyz() + Y * bed.supports[s.cell as usize].x;
        let mut prev = root;
        let thickness = clamp(length(s.shape.zw()) * 0.027, 0.000105, 0.00049);
        let flexible = 0.004 + 0.033 * s.base.w;
        let demand = saturate(strength);
        let ceiling = clamp(gap / max(0.001, s.arc()), -0.55, 0.95);
        let mut altered = false;
        for k in 0..3 {
            let stem = s.segment(k);
            let span = length(stem);
            let rest = grass_tilt(stem);
            let push = grass_unit(az + grass_unit(stem.xz(), az) * (0.17 + 0.055 * k as f32), az);
            let soil = bed.probe(prev.xz() + push * span).unwrap_or(root.y + 0.008);
            // Where terrain rises, the available bending plane climbs
            // with it. At the first link clear the buried root collar.
            let floor = clamp((soil + 0.004 - prev.y) / max(0.001, span), -0.65, 0.88);
            let forced = push * max(ceiling, floor).acos() - rest;
            let target = blend(b.set[k], forced, demand);
            let change = length(target - b.angle[k]);
            let strain = 0.5 * thickness * length(target - b.set[k]) / flexible;
            let flow = saturate((strain - 0.014) / 0.023) * saturate(severity);
            if change > 0.00004 && flow > 0. {
                // The basal crease bears the largest moment. A subsequent
                // footfall works against the set left by earlier impacts.
                b.set[k] = blend(b.set[k], target, (0.91 - 0.114 * k as f32) * flow * saturate(change));
            }
            b.angle[k] = target;
            b.velocity[k] = V2::ZERO;
            let axis = grass_direction(rest + target);
            let code = GrassPose::encode(axis);
            altered |= code != b.pose.joints[k];
            b.pose.joints[k] = code;
            prev += axis * span;
        }
        b.hold = duration;
        b.gap = gap;
        b.pin = owner;
        b.load = demand;
        b.quiet = false;
        altered
    }
    pub fn release(&mut self, still_here: impl Fn(u64) -> bool) {
        for b in &mut self.records {
            if b.pin != 0 && !still_here(b.pin) { b.pin = 0; b.hold = 0.; b.load = 0.; b.quiet = false; }
        }
    }
    pub fn relax(&mut self, stems: &[Stem], clock: f32, dt: f32) {
        // A blade reads its own retained pose. Apply removals in the
        // original swap-remove order so slots and save bytes stay identical.
        let solve = |b: &mut GrassBend| -> i8 {
            if b.pin != 0 || b.quiet { return 0; }
            if b.hold > 0. { b.hold = max(0., b.hold - dt); return 0; }
            b.load = 0.;
            let s = &stems[b.id as usize];
            let freq = clamp((0.51 + 17. * length(s.shape.zw())) / max(0.035, s.base.w), 1.2, 9.8);
            let (mut still, mut permanent, mut changed) = (true, false, false);
            let mut breeze = None;
            for k in 0..3 {
                let delta = b.angle[k] - b.set[k];
                let w = freq * (1. + 0.106 * k as f32);
                b.velocity[k] = (b.velocity[k] - delta * (dt * w * w)) / (1. + dt * 1.68 * w + sq(dt * w));
                b.angle[k] += b.velocity[k] * dt;
                still &= length_squared(delta) < 1.0e-6 && length_squared(b.velocity[k]) < 0.00005;
                let creased = length_squared(b.set[k]) > 1.0e-5;
                permanent |= creased;
                let mut rest = grass_tilt(s.segment(k));
                let free = saturate(1. - 1.28 * length(b.angle[k]));
                if free > 0. && !creased {
                    let knots = breeze.get_or_insert_with(|| s.curve(clock));
                    rest = blend(rest, grass_tilt(knots[k + 1] - knots[k]), free);
                }
                let code = GrassPose::encode(grass_direction(rest + b.angle[k]));
                changed |= code != b.pose.joints[k];
                b.pose.joints[k] = code;
            }
            if still && !permanent { return -1; }
            b.quiet = still;
            changed as i8
        };
        if self.records.len() < 512 || crate::scheduler::config().reference {
            let mut i = 0;
            while i < self.records.len() {
                let result = solve(&mut self.records[i]);
                if result < 0 { self.erase(self.records[i].id); }
                else { self.revision += result as i32; i += 1; }
            }
            return;
        }
        use crate::work_ranges::{Shared,work_ranges};
        let mut outcomes = std::mem::take(&mut self.outcomes);
        outcomes.resize(self.records.len(),0);
        {
            let records = Shared::new(&mut self.records);
            let flags = Shared::new(&mut outcomes);
            work_ranges(records.len().div_ceil(128), |k| {
                let (a,b) = (k*128,records.len().min((k+1)*128));
                // SAFETY: disjoint blocks in both equal-length slices.
                let (chunk,out) = unsafe { (records.range(a,b),flags.range(a,b)) };
                for (blade,flag) in chunk.iter_mut().zip(out) { *flag = solve(blade); }
            });
        }
        let mut i = 0;
        while i < outcomes.len() {
            if outcomes[i] < 0 { self.erase(self.records[i].id); outcomes.swap_remove(i); }
            else { self.revision += outcomes[i] as i32; i += 1; }
        }
        self.outcomes = outcomes;
    }
}
