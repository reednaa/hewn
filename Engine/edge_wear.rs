pub use crate::inventory::*;
pub use crate::stone_damage::*;
pub use crate::stroke::*;
use mineral::Fracture;
use shaping::Frame;
use std::sync::Arc;

/// The flake and the target use the same fracture solver. Work on the
/// flake is in the opposite direction to work on the struck surface.
/// Keep all results until ownership has been changed successfully.
#[derive(Clone, Debug)]
pub struct MineralFracture { pub remnant: ArtifactRef, pub chips: Vec<WoodChip>, pub milligrams: i32, pub spent: f32 }
impl MineralFracture {
    pub fn emit(self, debris: &mut WoodDebris) { for item in self.chips { debris.launch(item); } }

    /// Work `joules` into a piece of stone at `local_point` in its own frame.
    /// `out` and `motion` are in the world.
    pub fn cut(part: &ArtifactRef, pose: &Frame, local_point: V3, out: V3, motion: V3, joules: f32, driver: StoneDriver) -> Option<MineralFracture> {
        if joules <= 0.00001 || part.item != Item::Stone { return None; }
        // In the forging range the bloom flows under the hammer.
        if part.matter.iron != 0 && part.matter.temperature >= 640. { return None; }
        let mut state = part.mineral_state.as_deref().cloned()
            .unwrap_or_else(|| MineralState { original: part.shape.clone(), initial_mg: part.milligrams() as i32, ..Default::default() });
        let original = &state.original;
        let mut r = mineral::source(original, original.v.len(), 0, part.seed as i32, Some(part))?;
        if r.original.v.len() != original.v.len() || r.count() > 2000000 { return None; }
        r.removed = std::mem::take(&mut state.removed);
        r.wear = std::mem::take(&mut state.cracks);
        let local = |d: V3| v3(dot(pose.x, d), dot(pose.y, d), dot(pose.z, d));
        let mut cut = Fracture::new(&mut r, Fracture::aim(local_point, local(out), local(unit(motion)), driver));
        let spent = cut.propagate(joules);
        if spent <= 0. { return None; }
        let groups = cut.release_pieces();
        let Fracture { grains, freed, wear, mut lost, .. } = cut;
        let mut after = Artifact::clone(part);
        let mut chips = Vec::with_capacity(groups.len());
        let mut milligrams = 0;
        if !freed.is_empty() {
            // Calibrate the original source volume to its weighed mass.
            // Re-integrate the lost cells to avoid rounding drift on
            // successive blows, including chips below a milligram.
            let earlier: i64 = r.removed.iter().map(|&id| mineral::nanograms(&r, &mineral::measure(&r, r.grid.base(id)).atom)).sum();
            let removed = ((lost + earlier) as f64 * 1.0e-6 * state.initial_mg as f64 / r.original_milligrams as f64).round() as i64;
            let next = state.initial_mg as i64 - removed;
            let loss = part.milligrams() - next;
            if next < 1000 || loss < groups.len() as i64 { return None; }
            r.removed.extend_from_slice(&freed);
            r.removed.sort_unstable();
            mineral::rebuild(&mut r, Some((&freed, &grains)));
            milligrams = loss as i32;
            let mut mg = milligrams;
            let speed = min(5., (0.034 * spent / (loss as f32 * 1.0e-6)).sqrt());
            let mut later = groups.len() as i32;
            for atoms in groups {
                later -= 1;
                let shape = mineral::chip(&r, &atoms, &grains);
                let share: i64 = atoms.iter().map(|id| mineral::nanograms(&r, &grains[id].atom)).sum();
                if shape.v.is_empty() || share <= 0 || lost < share { return None; }
                let weight = if later > 0 { clamp((mg as f64 * share as f64 / lost as f64).round() as i32, 1, mg - later) } else { mg };
                let matter = partition(&mut after.matter, next + mg as i64, weight as i64);
                lost -= share;
                mg -= weight;
                let mut scatter = RNG { seed: hash32(part.id as u32 ^ atoms[0] as u32) };
                let d = radial(scatter.f() * TAU) + Y * scatter.range(-1., 1.);
                let along = d - out * dot(d, out);
                chips.push(WoodChip {
                    source_sites: atoms.iter().map(|&id| r.grid.center(id)).collect(),
                    origin: part.id, mineral: true, atoms, shape, pose: *pose, milligrams: weight, matter,
                    cell_seed: cells::seed(part), cell_origin: part.cell_origin,
                    velocity: unit(out * 0.84 + along * 1.19) * (speed * scatter.range(0.46, 0.95)),
                    omega: cross(out, d) * min(105., 28. * speed), ..Default::default()
                });
            }
            after.shape = std::mem::take(&mut r.skin);
            after.set_mass(next);
        }
        state.removed = r.removed;
        state.cracks = wear;
        after.mineral_state = Some(Arc::new(state));
        Some(MineralFracture { remnant: Arc::new(after), chips, milligrams, spent })
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct EdgeContact { pub normal: f32, pub area: f32, pub pressure: f32, pub driver: StoneDriver, pub free_grip: bool }
impl EdgeContact {
    pub fn new(blade: &StoneEdge, hit: &WoodImpact, held: Item) -> EdgeContact {
        let free_grip = blade.mode != Motion::Standard;
        let driver = if if free_grip { blade.profile.point > 0.34 } else { held == Item::Pick } { StoneDriver::Pick } else { StoneDriver::Axe };
        let normal = hit.energy * sq(saturate(-dot(unit(hit.motion), hit.normal)));
        // Width at first contact grows as facets are knocked off.
        let width = clamp(blade.width, 0.012, 0.091);
        let area = if free_grip && blade.profile.area > 0. { blade.profile.area }
            else if driver == StoneDriver::Pick { 0.000023 + 0.008 * blade.flat }
            else { 0.000054 + width * (0.00075 + blade.flat * 0.46) };
        EdgeContact { normal, area, pressure: normal / (area * 0.0038), driver, free_grip }
    }
    /// Bind appends the two original triangle ranges, then its lashings.
    /// Follow a surface sample into that tree and replace just the struck
    /// range as the remnant propagates back up to the hand. The remnant of
    /// the result is all of `a`.
    fn chip(&self, a: &ArtifactRef, vertex: usize, pose: &Frame, hit: &WoodImpact, budget: f32) -> Option<MineralFracture> {
        let contact = a.shape.v.get(vertex)?.pos();
        if a.item == Item::Stone { return MineralFracture::cut(a, pose, contact, -hit.normal, -hit.motion, budget, self.driver); }
        if a.item != Item::Assembly || a.parts.len() != 3 { return None; }
        let mut start = 0;
        for i in 0..2 {
            let end = start + a.parts[i].shape.v.len();
            if end > a.shape.v.len() { return None; }
            if vertex >= end { start = end; continue; }
            let frame = if i == 0 { Frame::default() } else { work::rotation(a.angles, a.offset) };
            let mut cut = self.chip(&a.parts[i], vertex - start, &shaping::combined(pose, &frame), hit, budget)?;
            let mut changed = Artifact::clone(a);
            changed.shape.v.truncate(start);
            shaping::rigid(&mut changed.shape, &cut.remnant.shape, &frame);
            changed.shape.v.extend_from_slice(&a.shape.v[end..]);
            let delta = changed.shape.v.len() as i64 - a.shape.v.len() as i64;
            for m in &mut changed.mounts {
                if m.end as usize >= end { m.end = (m.end as i64 + delta) as u32; }
            }
            changed.parts[i] = cut.remnant;
            changed.set_mass(stock_milligrams(&changed.parts));
            cut.remnant = Arc::new(changed);
            return Some(cut);
        }
        None
    }
    /// Wear the held tool at the contact. Returns the milligrams lost.
    pub fn abrade(&self, inv: &mut Inventory, debris: &mut WoodDebris, contact: &WoodImpact, held: Item, resistance: f32, available: f32) -> i32 {
        if contact.flake < 0 || self.normal <= 0. || resistance <= 0. { return 0; }
        let Some(before) = inv.find(held) else { return 0 };
        let give = saturate(1. - 1.45e7 / max(1., self.pressure));
        let budget = min(available, self.normal * give * 0.044 * saturate(resistance / 6.0e7));
        if budget <= 0. { return 0; }
        let worn = if self.free_grip { self.chip(&before, contact.flake as usize, &contact.tool_pose, contact, budget) }
            else { self.abrade_mounted(&before, contact, held, budget) };
        let Some(cut) = worn.filter(|cut| inv.update_tool(&before, &cut.remnant)) else { return 0 };
        let milligrams = cut.milligrams;
        cut.emit(debris);
        milligrams
    }
    fn abrade_mounted(&self, tool: &ArtifactRef, contact: &WoodImpact, held: Item, budget: f32) -> Option<MineralFracture> {
        let mut parts = tool.parts.clone();
        let count = stock_count(&parts, Item::Stone);
        let flake = parts.iter_mut().filter(|p| p.item == Item::Stone).nth(contact.flake as usize)?;
        let mount = workshop::stone_mount(held, tool.length, contact.flake, count, flake);
        let (pose, local) = (shaping::combined(&contact.tool_pose, &mount), shaping::inverse_point(&mount, contact.tool_point));
        let mut cut = MineralFracture::cut(flake, &pose, local, -contact.normal, -contact.motion, budget, self.driver)?;
        *flake = cut.remnant;
        cut.remnant = workshop::handled(held, &parts);
        Some(cut)
    }
}
