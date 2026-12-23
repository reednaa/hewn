//! Bounds are in world metres. The aggregate path carries the same coordinates
//! as the detailed integrator, so no approximation debt crosses a tick or save.
use crate::stone_contact::*;

pub const LOCAL_ERROR: f32 = 0.004;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Level {
    Sleeping,
    Aggregate,
    Articulated,
    Contact,
    Material,
}

/// Resolve uncertainty toward the more detailed solver. An unbounded rotation,
/// bend or load must never be classified as coherent motion.
pub fn level(asleep: bool, material: bool, clearance: Option<f32>, deformation: f32) -> Level {
    if material {
        return Level::Material;
    }
    if asleep {
        return Level::Sleeping;
    }
    if !clearance.is_some_and(|gap| gap.is_finite() && gap > LOCAL_ERROR) {
        return Level::Contact;
    }
    if deformation != 0. {
        return Level::Articulated;
    }
    Level::Aggregate
}

/// Enclose the centre's complete ballistic arc, including both endpoints,
/// and all rotations of the fitted material. Gravity is downward, hence the
/// lower end of the arc is an endpoint. A missing height bound forces contact.
pub fn flight(w: &(impl TimberWorld + ?Sized), p: V3, v: V3, radius: f32, dt: f32) -> Option<f32> {
    let travel = v * dt;
    let center = p.xz() + travel.xz() * 0.5;
    let span = radius + length(travel.xz()) * 0.5 + LOCAL_ERROR;
    let low = p.y + (travel.y - 4.905 * dt * dt).min(0.) - radius;
    let ceiling = w.surface_ceiling(center, span)?;
    if low <= ceiling + LOCAL_ERROR {
        return None;
    }
    if w.stone_contact().is_some_and(|s| s.may_touch(up(center, low + span), span)) {
        return None;
    }
    Some(low - ceiling)
}

/// Bound a section by its tensor-derived maximum demand. A missing,
/// nonfinite or competitive bound always goes to the material solver.
pub fn section(bound: Option<f32>, worst: f32) -> Level {
    if crate::scheduler::config().reference || !bound.is_some_and(|d| d.is_finite() && d >= 0. && d < worst) {
        Level::Material
    } else {
        Level::Aggregate
    }
}
