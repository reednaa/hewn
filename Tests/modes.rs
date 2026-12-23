//! Going to war and back on this computer's graphics device, without a
//! window. The peaceful world must come back to the last bit.
use hewn::archive;
use hewn::error::Res;
use hewn::mode::*;
use hewn::session::*;

fn kept(s: &mut Session) -> Vec<u8> { archive::capture(&mut s.world, s.player, s.time).unwrap() }
fn held(s: &Session) -> Option<(usize, f32)> { s.world.party.treatment.as_ref().map(|t| (t.part, t.elapsed)) }
fn check() -> Res {
    let root = std::env::temp_dir().join(format!("hewn-modes-{}", std::process::id()));
    let mut o = Options { save_root: root.clone(), scene: 0, ..Options::default() };
    let mut s = Session::new(o.clone())?;
    assert!(s.mode == Mode::Survival && s.ui.survival);
    FieldRun::new(&mut s.world).first_tools()?;
    s.time = 4.5;
    let cove = kept(&mut s);

    // To the range and back, twice, the second time over a range in use.
    for round in 0..2 {
        s.begin(Start::Range)?;
        assert!(s.mode == Mode::War && !s.ui.survival && s.world.terrain.is_some(), "The range is a war");
        assert!(s.world.survival.inv.grams() == 0, "Nobody brings a valley's pack to war");
        if round == 1 { s.begin(Start::Range)?; }
        s.begin(Start::Peace)?;
        assert!(s.mode == Mode::Survival && kept(&mut s) == cove, "The cove came back changed");
    }
    // Half way through a jump, with a hand on a wound: neither is in a save.
    let eye = s.player;
    s.world.body.start(eye, false);
    s.world.party.treatment = Some(hewn::aid::Treatment { kind: hewn::aid::Aid::Pressure, patient: 0, part: 4, at: V3::ZERO, item: 0, elapsed: 0.3 });
    s.walker.jump(&s.world);
    s.walker.velocity = v2(0.7, -1.2);
    for _ in 0..9 { let Session { walker, world, player, .. } = &mut s; walker.advance(world, player, V2::ZERO, false, false, 1. / 120.); }
    let (jump, treated) = (format!("{:?}", s.walker), held(&s));
    assert!(s.walker.airborne && s.walker.height > 0.1, "The jump has begun");
    s.begin(Start::Range)?;
    assert!(!s.walker.airborne && s.world.party.treatment.is_none() && s.waiting(), "A war starts with both feet on the ground");
    s.begin(Start::Peace)?;
    assert!(format!("{:?}", s.walker) == jump && held(&s) == treated && !s.waiting(), "The jump and the hand on the wound went on");
    let mut s = { drop(s); Session::new(o.clone())? };
    FieldRun::new(&mut s.world).first_tools()?;
    s.time = 4.5;
    let cove = kept(&mut s);
    // Nobody can pull the world from under a guest.
    s.world.party.hosting = true;
    assert!(s.begin(Start::Range).is_err() && s.valley(5, None).is_err() && s.load(1, None, 0, 0).is_err() && s.mode == Mode::Survival);
    s.change_world(0, 1);
    assert!(s.scene() == 0 && s.slots.mode == 0, "A shared world stays");
    s.world.party.hosting = false;
    // A practice, then a war, then straight to another landscape by the menu.
    s.change_world(1, 0);
    assert_eq!(s.slots.mode, 1);
    let practice = kept(&mut s);
    s.begin(Start::Range)?;
    s.change_world(0, 0);
    assert!(s.mode == Mode::Survival && s.slots.mode == 0 && kept(&mut s) == cove, "The menu leaves a war for the cove");
    s.change_world(1, 0);
    assert!(kept(&mut s) == practice, "A practice outlasts a war");
    // The sandbox may keep its motor. The war beside it gets none.
    let mower = PLAY_MODES.iter().position(|m| m.powered_trial).unwrap();
    s.change_world(mower, 0);
    assert!(s.powered());
    s.begin(Start::Range)?;
    assert!(!s.powered(), "No powered equipment at war");
    s.begin(Start::Peace)?;
    assert!(s.powered() && s.slots.mode == mower);

    // From a valley to war and into a new valley: the first one is saved on the way.
    s.valley(7, None)?;
    let (first, valley) = (s.file(), kept(&mut s));
    s.save();
    let on_disk = std::fs::read(&first)?;
    s.begin(Start::Range)?;
    s.save();
    s.restore();
    assert!(s.mode == Mode::War && std::fs::read(&first)? == on_disk && std::fs::read_dir(s.worlds())?.count() == 1, "A battlefield is neither saved nor loaded");
    s.valley(8, None)?;
    assert!(s.mode == Mode::Survival && s.options.world_seed == 8 && archive::load(&first)? == valley, "The valley left for a war was saved");
    s.begin(Start::Range)?;
    s.begin(Start::Continue)?;
    assert!(s.options.world_seed == 7 && kept(&mut s) == valley, "The last saved valley opens");

    // A bad file leaves the war in play, and what was packed stays packed.
    s.begin(Start::Range)?;
    s.time = 31.;
    let battle = kept(&mut s);
    let torn = root.join("torn.hewn");
    archive::store(&torn, &valley[..valley.len() * 2 / 3].to_vec())?;
    assert!(archive::load(&torn).is_ok(), "The torn file still opens, so only its world is bad");
    for bad in ["missing.hewn", "torn.hewn"] {
        assert!(s.valley(0, Some(root.join(bad))).is_err() && s.mode == Mode::War && s.waiting(), "{bad} is refused");
        assert!(kept(&mut s) == battle && s.time == 31., "The war goes on after {bad}");
    }
    // Choosing the very world that waits brings it back as it is.
    s.change_world(0, 3);
    assert!(s.mode == Mode::Survival && kept(&mut s) == valley && !s.waiting(), "The waiting valley was not packed and unpacked");
    s.begin(Start::Range)?;
    s.change_world(mower, 0);
    assert!(s.mode == Mode::Survival && s.slots.mode == mower && s.powered(), "From a war straight into a practice");
    s.change_world(0, 3);
    assert!(kept(&mut s) == valley, "The valley was packed on the way to the practice");
    s.begin(Start::Range)?;
    s.begin(Start::Peace)?;
    assert!(kept(&mut s) == valley, "The valley waited through the failure");

    // Straight to war from the command line, then home to a valley that never was.
    drop(s);
    o.mode = Mode::War;
    let mut s = Session::new(o)?;
    assert!(s.mode == Mode::War);
    s.first_screen();
    assert!(s.ui.title.is_some_and(|t| t.pick == Start::Range && t.saved) && s.ui.notes);
    s.begin(Start::Peace)?;
    assert!(s.mode == Mode::Survival && s.ui.title.is_none() && s.world.terrain.is_some());
    std::fs::remove_dir_all(&root)?;
    println!("War and peace: every world returned to the last bit, no battlefield in the saves.");
    Ok(())
}
fn main() { if let Err(e) = check() { eprintln!("{e}"); std::process::exit(1); } }
