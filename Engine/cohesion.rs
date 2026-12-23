//! Cohesive sections. Each section is a set of parallel load paths with
//! elastic load sharing. A break costs energy even after a neighbour fails.
use crate::math::*;

#[derive(Clone, Copy, Default, Debug)]
pub struct MaterialContact {
    pub point: V3,
    pub normal: V3,
    pub direction: V3,
    pub area: f32,
    pub joules: f32,
    pub impulse: f32,
}
impl MaterialContact {
    pub fn incidence(self) -> f32 {
        dot(self.normal, self.direction).abs().min(1.)
    }
    pub fn pressure(self) -> f32 {
        self.joules * sq(self.incidence()) / (self.area * 0.0038)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Law {
    pub tensile: f32,
    pub shear: f32,
    pub crush: f32,
    pub modulus: f32,
    pub toughness: f32,
    pub plastic: f32,
}
#[derive(Clone, Copy, Default, Debug)]
pub struct Bond {
    pub point: V3,
    pub normal: V3,
    pub area: f32,
    pub work: f32,
    pub strain: f32,
}
#[derive(Clone, Default, Debug)]
pub struct FractureState {
    pub bonds: Vec<Bond>,
}
impl FractureState {
    pub fn remap(&mut self, shift: V3) {
        for b in &mut self.bonds {
            b.point -= shift;
        }
    }
    pub fn find(&self, p: V3, n: V3, r: f32) -> Option<usize> {
        self.bonds
            .iter()
            .enumerate()
            .filter(|(_, b)| dot(n, b.normal).abs() > 0.8 && distance_squared(p, b.point) < sq(r))
            .min_by(|(_, a), (_, b)| distance_squared(p, a.point).total_cmp(&distance_squared(p, b.point)))
            .map(|x| x.0)
    }
}

pub trait MaterialBody {
    fn law(&self) -> Law;
    fn damage(&self) -> &FractureState;
}
#[derive(Default, Debug)]
pub struct FractureResult {
    pub spent: f32,
    pub remaining: f32,
    pub failed: bool,
    pub paths: usize,
}
/// Area is the surviving cross section. Geometry controls the stress
/// concentration. Transfer is the share of external work available here.
#[derive(Clone, Copy, Default, Debug)]
pub struct Path {
    pub point: V3,
    pub normal: V3,
    pub area: f32,
    pub strength: f32,
    pub concentration: f32,
}
pub fn solve(
    body: &impl MaterialBody,
    contact: MaterialContact,
    paths: &[Path],
    available: f32,
    radius: f32,
) -> (FractureState, FractureResult) {
    let mut state = body.damage().clone();
    let law = body.law();
    let mut out = FractureResult::default();
    if paths.is_empty() || law.toughness <= 0. || available <= 0. {
        return (state, out);
    }
    let mut active = vec![];
    let mut area = 0.;
    let mut claimed = Vec::new();
    for p in paths {
        if p.area <= 0. {
            continue;
        }
        // Each unit of work can weaken at most one path on this cut.
        let old = state.find(p.point, p.normal, radius).filter(|i| !claimed.contains(i));
        if let Some(i) = old {
            claimed.push(i)
        }
        let b = old.map(|i| state.bonds[i]).unwrap_or_default();
        let cost = law.toughness * p.area * p.strength * (1. + b.strain * law.plastic);
        let left = (cost - b.work).max(0.);
        if left > 0. {
            area += p.area * (left / cost);
            active.push((old, *p, left, left / cost));
        }
    }
    // Elastic storage per loaded volume is stress²/(2 E). Tension,
    // shear and the opening moment at the notch compete for this work.
    let mut budget = available.min(contact.joules);
    while !active.is_empty() && budget > 0. {
        let stress = (2. * law.modulus * budget / (area.max(1e-9) * radius.max(0.004))).sqrt();
        let demand = |p: &Path| {
            let c = dot(p.normal, contact.direction).abs().min(1.);
            let opening = stress * c * p.concentration / law.tensile;
            let shear = stress * (1. - c * c).sqrt() / law.shear;
            (sq(opening) + sq(shear)).sqrt() / p.strength
        };
        let (at, ratio) =
            active.iter().enumerate().map(|(i, (_, p, _, f))| (i, demand(p) / f.sqrt())).max_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
        if ratio < 1. {
            break;
        }
        let (old, p, left, f) = active.remove(at);
        let i = match old {
            Some(i) => i,
            None => {
                if state.bonds.len() >= 65536 {
                    out.paths += 1;
                    out.remaining += left;
                    break;
                }
                state.bonds.push(Bond { point: p.point, normal: p.normal, area: p.area, ..Default::default() });
                state.bonds.len() - 1
            }
        };
        let used = budget.min(left);
        state.bonds[i].work += used;
        out.spent += used;
        budget -= used;
        if used < left {
            out.remaining += left - used;
            out.paths += 1;
            break;
        }
        area -= p.area * f;
    }
    out.remaining += active.iter().map(|t| t.2).sum::<f32>();
    out.paths += active.len();
    out.failed = out.paths == 0;
    (state, out)
}
