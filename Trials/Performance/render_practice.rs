//! Shared staging of the rendering trials.
use hewn::error::{Error, Res, fail};
use hewn::interface::Interface;
use hewn::practice::*;

pub fn arm(shot: &str) -> bool { matches!(shot, "arm" | "armhit") }
pub fn body(shot: &str) -> bool { matches!(shot, "body" | "bodyhit") }
pub fn valley(shot: &str) -> bool { matches!(shot, "valley" | "spin") }
pub fn staged(shot: &str) -> bool { arm(shot) || body(shot) || valley(shot) }

/// Use the same starting state as the native generated survival world.
/// Freeze only the seed. The water, walker and body keep stepping.
pub fn landscape(world: &mut World, shot: &str) -> Res {
    if !valley(shot) { return Ok(()); }
    let seed = match std::env::var("HEWN_TRIAL_SEED") { Ok(s) => s.parse().map_err(|_| Error::new("Invalid trial seed"))?, Err(_) => 560137 };
    world.generate(seed);
    Ok(())
}
pub fn begin(world: &mut World, shot: &str, ui: &mut Interface) -> Res<Eye> {
    ui.survival = !arm(shot) && !body(shot);
    if ui.survival {
        let eye = world.camera(0.);
        if valley(shot) || shot == "idle" || shot == "walk" { world.body.start(eye, false); }
        return Ok(eye);
    }
    let mode = PLAY_MODES.iter().position(|m| if body(shot) { m.human() } else { m.arm() });
    practice_start(world, mode.ok_or_else(|| Error::new("Practice mode unavailable"))?)
}
/// Exercise a live shot, the damaged section overlay and inspection poses.
pub fn simulate_practice(world: &mut World, eye: Eye, shot: &str, frame: i32) -> Res {
    if shot == "bodyhit" && frame == 0 { world.body.target = 20; }
    if matches!(shot, "bodyhit" | "armhit") && frame == 0 && !Archery::incoming(world) { fail!("Could not stage the {} trial", if body(shot) { "body" } else { "forearm" }); }
    if body(shot) {
        match frame {
            20 => world.body.inside = true,
            45 => world.body.inspect = false,
            75 => world.body.inspect = true,
            90 => world.body.target = 0,
            _ => {}
        }
    } else {
        if frame == 18 { world.arm.inspecting = true; }
        if frame == 75 { world.arm.inspecting = false; }
        if frame >= 0 && frame % 22 == 0 && shot == "arm" { world.arm.lane = (world.arm.lane + 1) % Forearm::LANE_COUNT; }
    }
    world.step(eye, 1. / 120.);
    Ok(())
}
/// The numeric argument at `i`, or its default.
pub fn argument(args: &[String], i: usize, default: i32) -> i32 { args.get(i).map_or(default, |s| s.parse().unwrap_or(-1)) }
