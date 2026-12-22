use hewn::archive;
use hewn::practice::*;
use hewn::world::*;
use std::sync::Arc;

fn ticks(w: &mut World, eye: Eye, n: i32) { for _ in 0..n { w.step(eye, 1. / 120.); } }

/// Shoot at a fresh arm with a single backing plate behind it. Record the
/// residual velocity without fracturing the test fixture.
fn shoot(w: &mut World, z: f32, plate: f32) -> (Impact, f32) {
    w.arm = Forearm { active: true, ..Default::default() };
    w.arm.pose.origin = v3(0., 12., 10.);
    let center = w.arm.pose.origin + X * plate;
    w.props.v.clear();
    w.props.cuboid(center, X * 0.001, Y * 0.2, Z * 0.2, 0x888888, STONE);
    let w = &mut *w;
    w.rock_index.build(&w.props, 0, false);
    let mut s = Shaft::new(w.arm.pose.point(v3(-0.12, 0., z)), X * 28., w.survival.inv.find(Item::Arrow).unwrap());
    let (end, pose, mut received) = (s.point + X * 0.24, w.arm.pose, 0.);
    Archery::trace_with(w, &mut s, end, &pose, false, |_, s, _, _| received = length(s.velocity));
    (s.impact, received)
}
fn backing_plate(w: &mut World) {
    assert!(shoot(w, 0.009, -0.08).0 == Impact::Rock && w.arm.cuts.is_empty());
    assert!(shoot(w, 0.009, 0.08) == (Impact::Arm, 0.));
    assert!(w.arm.lost[Forearm::RADIUS] > 0. && w.arm.lost[Forearm::ULNA] == 0.);
    let (impact, received) = shoot(w, -0.048, 0.08);
    assert!(impact == Impact::Rock && received > 0. && received < 28.);
    assert!(shoot(w, 0.07, 0.08).0 == Impact::Rock && w.arm.cuts.is_empty());
}
fn reset(w: &mut World, intact: &Forearm) {
    let bow = std::mem::take(&mut w.actions.bow);
    for s in bow.shafts { assert!(w.survival.inv.put(s.object)); }
    w.arm = intact.clone();
    assert!(w.survival.inv.count(Item::Arrow) == 3);
}
fn main() {
    let mut world = Box::new(World::new());
    let w = &mut *world;
    w.build(None).unwrap();
    let mode = PLAY_MODES.iter().position(|m| m.arm()).unwrap();
    let e = practice_start(w, mode).unwrap();
    assert!(w.survival.inv.count(Item::Arrow) == 3);
    let intact = w.arm.clone();
    assert!(Actions::use_(w, e));
    ticks(w, e, 100);
    assert!(w.actions.bow.draw == 1.);
    Actions::release_use(w, e);
    assert!(w.arm.cuts.is_empty() && w.actions.bow.shafts.len() == 1);
    let speed = length(w.actions.bow.shafts[0].velocity);
    assert!(speed > 0.);
    for i in 0..Forearm::LANE_COUNT {
        reset(w, &intact);
        w.arm.lane = i;
        let expected = w.survival.inv.find(Item::Arrow).unwrap();
        assert!(Archery::incoming(w));
        ticks(w, e, 15);
        let (a, s) = (&w.arm, &w.actions.bow.shafts[0]);
        assert!(Arc::ptr_eq(&expected, &s.object) && w.survival.inv.find_id(expected.id).is_none());
        println!("  {}   {} sites   {:.1}% draw   {:.4} loss/s", Forearm::LANES[i as usize].title, a.cuts.len(), a.limit() * 100., a.leak());
        assert!(a.blood < 1. && a.blood > 0.);
        assert!(!a.fluid.holes.is_empty() && a.fluid.outside() > 0);
        assert!(a.fluid.outside() + a.fluid.remaining == Forearm::grid().cells.len() as i32);
        match i {
            0 => assert!(a.limit() == 1. && s.impact == Impact::Flight),
            1 => {
                assert!(a.limit() > 0. && a.limit() < 1. && a.lost[Forearm::FLEXOR] > 0.);
                assert!(Actions::use_(w, e));
                ticks(w, e, 110);
                assert!(w.actions.bow.draw == w.arm.limit());
                Actions::release_use(w, e);
                let shafts = &w.actions.bow.shafts;
                assert!(shafts.len() == 2 && length(shafts[1].velocity) < speed);
            }
            2 | 5 => {
                assert!(a.limit() == 0. && !Actions::use_(w, e));
                Actions::release_use(w, e);
                assert!(w.survival.inv.count(Item::Arrow) == 2);
            }
            3 => {
                assert!(a.lost[Forearm::VESSEL] > 0. && a.limit() > 0.9);
                let before = a.limit();
                for _ in 0..1200 { w.arm.advance(1. / 120.); }
                assert!(w.arm.limit() < before - 0.1);
            }
            _ => {
                assert!(s.impact == Impact::Arm && a.lost[Forearm::RADIUS] > 0.);
                let original = s.point;
                let mut turn = e;
                turn.yaw += 1.;
                w.actions.bow.bed = -1;
                w.arm.inspecting = true;
                ticks(w, turn, 12);
                let s = &w.actions.bow.shafts[0];
                assert!(s.impact == Impact::Arm && distance(s.point, original) > 0.1);
                assert!(distance(s.point, w.arm.pose.point(s.anchor)) < 1.0e-5);
                assert!(w.arm.turn > 0. && w.arm.turn < 1. && !Archery::incoming(w));
                let save = archive::capture(w, turn, 1.).unwrap();
                let mut other = Box::new(World::new());
                other.build(None).unwrap();
                let (mut restored, mut time) = (Eye::default(), 0.);
                archive::resume(&mut other, &mut restored, &mut time, &save).unwrap();
                assert!(archive::capture(&mut other, restored, time).unwrap() == save);
                assert!(other.actions.bow.shafts[0].object.id == expected.id);
                assert!(other.arm.limit() == w.arm.limit() && other.arm.cuts == w.arm.cuts);
                ticks(w, e, 40);
                ticks(&mut other, e, 40);
                assert!(w.arm.turn == 1. && other.arm.turn == 1.);
                assert!(other.arm.blood == w.arm.blood && other.arm.limit() == w.arm.limit());
                assert!(archive::capture(&mut other, e, 2.).unwrap() == archive::capture(w, e, 2.).unwrap());
                assert!(Actions::interact(w, e) && w.survival.inv.find_id(expected.id).is_some_and(|a| Arc::ptr_eq(&a, &expected)));
                assert!(!w.actions.bow.recover(0, &mut w.survival.inv) && w.arm.limit() < 1.);
            }
        }
    }
    reset(w, &intact);
    backing_plate(w);
    println!("  Cover, penetration, grip, blood, moving attachments and archive replay passed.");
}
