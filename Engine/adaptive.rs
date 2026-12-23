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
pub(crate) fn section(bound: Option<f32>, worst: f32) -> Level {
    if crate::scheduler::config().reference || !bound.is_some_and(|d| d.is_finite() && d >= 0. && d < worst) {
        Level::Material
    } else {
        Level::Aggregate
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::archive;
    use crate::world::{Archery, Impact, Shaft, WoodChip, World, sweep_contact};

    #[test]
    fn intermediate_presentations_do_not_change_the_next_snapshot() {
        let run = |batch: usize| {
            let mut w = Box::<World>::default();
            w.generate(7);
            w.build(None).unwrap();
            let eye = w.camera(0.);
            w.body.start(eye, false);
            let mut trajectory = Vec::new();
            for tick in 1..=48 {
                w.display_tick(eye, 1. / 120., tick % batch == 0);
                if tick % 6 == 0 {
                    let save = archive::capture(&mut w, eye, tick as f32 / 120.).unwrap();
                    trajectory.push((
                        archive::checksum(&save),
                        archive::checksum(vertex_bytes(&w.moving.v)),
                        archive::checksum(vertex_bytes(&w.forest.debris.landed.v)),
                    ));
                }
            }
            trajectory
        };
        let full = run(1);
        assert_eq!(full, run(2));
        assert_eq!(full, run(6));
    }

    #[test]
    fn a_lodged_shaft_follows_the_lifetime_of_a_solid_fragment() {
        let mut w = Box::<World>::default();
        w.generate(7);
        w.build(None).unwrap();
        let p = w.camera(0.).p + Y * 25.;
        let mut slab = WoodChip {
            mineral: true,
            milligrams: 120000,
            atoms: (0..512).collect(),
            settled: true,
            ..Default::default()
        };
        slab.pose.origin = p;
        for v in [-X - Z, Z, X - Z] {
            slab.shape.v.push(Vertex::new(v * 0.1, Y, 0, STONE));
        }
        w.forest.debris.launch(slab);
        let mut hit = V3::ZERO;
        assert_eq!(sweep_contact(&*w, p + Y, p - Y, &mut hit), Impact::Fragment);
        assert!(distance(hit, p) < 0.00001);
        w.actions.bow.shafts.push(Shaft { point: hit, velocity: -Y, impact: Impact::Fragment, ..Default::default() });
        Archery::recheck(&mut w);
        assert_eq!(w.actions.bow.shafts[0].impact, Impact::Fragment);
        w.forest.debris.chips.pop().unwrap();
        w.forest.debris.rebuild();
        Archery::recheck(&mut w);
        assert_eq!(w.actions.bow.shafts[0].impact, Impact::Flight);
    }

    #[test]
    fn refinement_is_conservative() {
        assert_eq!(level(true, true, None, 0.), Level::Material);
        assert_eq!(level(true, false, None, 0.), Level::Sleeping);
        for gap in [None, Some(LOCAL_ERROR), Some(f32::NAN), Some(f32::INFINITY)] {
            assert_eq!(level(false, false, gap, 0.), Level::Contact);
        }
        assert_eq!(level(false, false, Some(1.), 0.0001), Level::Articulated);
        assert_eq!(level(false, false, Some(1.), 0.), Level::Aggregate);
        for bound in [None, Some(f32::NAN), Some(1.), Some(1.01)] {
            assert_eq!(section(bound, 1.), Level::Material);
        }
    }
}
