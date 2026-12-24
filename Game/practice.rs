pub use crate::exhibit::*;
use crate::archive;
use crate::error::Res;

/// The Finder app can stage the same starting positions as the film on
/// demand. Powered equipment is confined to a separate sandbox.
#[derive(Clone, Copy, Debug)]
pub struct PlayMode { pub title: &'static str, pub shot: Option<&'static str>, pub hint: &'static str, pub powered_trial: bool }
impl PlayMode {
    pub fn workshop(&self) -> bool { self.shot == Some("workshop") }
    pub fn human(&self) -> bool { self.shot == Some("body") }
    pub fn arm(&self) -> bool { self.shot == Some("arm") }
}
const fn mode(title: &'static str, shot: &'static str, hint: &'static str) -> PlayMode { PlayMode { title, shot: Some(shot), hint, powered_trial: false } }
pub const PLAY_MODES: [PlayMode; 13] = [
    PlayMode { title: "Survival", shot: None, hint: "E to gather   /   I for inventory   /   H for field notes", powered_trial: false },
    mode("Fell a Pine", "practice", "Swing the axe and change your angle to reach the uncut wood."),
    mode("Chip a Boulder", "knap", "Hold Control to crouch, then click to swing the axe."),
    mode("Cut Wood with a Pick", "pickwood", "Click to strike the trunk with the pick."),
    mode("Break a Shelter Post", "ruin", "Swing at the corner post and watch the frame."),
    mode("Brush a Low Pine", "bough", "Walk under the bough to bend it. Click to shear leaves."),
    mode("Cut Meadow Grass", "grasscut", "Hold Control to crouch. Click to cut, then walk through the clippings."),
    PlayMode { title: "Mower Sandbox", shot: Some("mow"), hint: "Click to power the rotor. Walk with W and set blade height with J and K.", powered_trial: true },
    mode("Inventory and Crafting", "workshop", "Drag stone onto stone. Twist fibres, then drop wood onto the head."),
    mode("The Draw Hand", "arm", "J / K   Shot height     R   Incoming arrow     Hold click   Test draw"),
    mode("The Living Body", "body", "J / K   Aim     R   Incoming arrow     M   Anatomy     Q   Change view"),
    mode("Split a Scored Boulder","split-rock","Hold Control to crouch. Keep the hammer inside the groove, wait for the white fill, then click."),
    mode("Hull Breach", "breach", "R   Fire     J / K   Hull     Z / X   Charge     B / N   Distance     G   Rocket or grenade     F   Pace     Q   View"),
];

/// Stage a real tool and score the live outcrop with ordinary point
/// contacts. All following actions use the same controls as survival.
pub fn split_start(w: &mut World) -> Res<Eye> {
    use crate::error::Error;
    use crate::handcraft;
    let stock = |item, n: u64| forage::grow(item, 0x53636f72650000 + n, 0, false, true);
    let handle = stock(Item::Stick, 1);
    let rope = workshop::twist(&[stock(Item::Fibre, 2), stock(Item::Fibre, 3)]);
    let hammer = (4..24)
        .filter_map(|i| {
            let head = handcraft::preview(&stock(Item::Stone, i), Form::Hammer)?;
            let tool = handcraft::bind(&handle, &head, &rope).ok()?;
            let mut edge = StoneEdge::default();
            edge.grasp(&tool, Motion::Swing, tool.grip, 0);
            Some((edge.profile.area, tool))
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|t| t.1)
        .ok_or_else(|| Error::new("Cannot bind practice hammer"))?;
    if !w.survival.inv.put(hammer.clone()) || !Actions::use_object(w, &hammer, Motion::Swing, hammer.grip) {
        return Err(Error::new("Cannot grip practice hammer"));
    }
    let mut eye = FieldRun::new(w).quarry();
    let mut best = None;
    let mut score = 0.;
    for i in -5..=5 {
        for j in -5..=5 {
            let e = Eye { yaw: eye.yaw + i as f32 * 0.034, pitch: eye.pitch + j as f32 * 0.034, ..eye };
            let h = ImpactEstimate::predict(w, e, false).contact;
            if h.surface != Impact::Rock || h.material != STONE {
                continue;
            }
            let t = h.face as usize;
            let [a, b, c] = [0, 1, 2].map(|k| w.props.v[t + k].pos());
            let margin = |p: V3, q: V3| length(cross(h.point - p, unit(q - p)));
            let s =
                EdgeContact::new(&w.actions.edge, &h, w.actions.held).normal * min(0.09, margin(a, b).min(margin(b, c)).min(margin(c, a)));
            if s > score {
                score = s;
                best = Some((e, h))
            }
        }
    }
    let (e, hit) = best.ok_or_else(|| Error::new("Practice hammer cannot reach outcrop"))?;
    eye = e;
    let frame = shaping::along(hit.point, hit.normal);
    for i in 0..36 {
        let p = frame.point(radial(TAU * i as f32 / 36.) * 0.052);
        let (mut point, mut face) = (V3::ZERO, -1);
        if w.rock_index.trace_face(&w.props, p + hit.normal * 0.048, p - hit.normal * 0.06, &mut point, &mut face) {
            w.strike_stone(&StoneStrike { point, face, motion: -hit.normal, energy: 31., ..Default::default() });
        }
    }
    w.step(eye, 0.);
    Ok(eye)
}
/// A living body at `eye` with a bow and arrows for the practice rest.
pub fn practice_target(w: &mut World, eye: Eye) -> Res<Eye> {
    let mut field = FieldRun::new(w);
    field.first_tools()?;
    field.equip(Item::Bow)?;
    w.body.start(eye, true);
    w.actions.notice = 0.;
    w.step(eye, 0.);
    Ok(eye)
}
pub fn practice_start(w: &mut World, mode: usize) -> Res<Eye> {
    let play = &PLAY_MODES[mode];
    if play.shot==Some("split-rock"){return split_start(w)}
    if play.shot == Some("breach") { return crate::breach::practice(w); }
    if play.arm() || play.human() {
        let mut eye = w.camera(0.);
        eye.p.y = w.floor(eye.p.xz()) + 1.58;
        if play.human() {
            eye.pitch = 0.;
            return practice_target(w, eye);
        }
        let mut field = FieldRun::new(w);
        field.first_tools()?;
        field.equip(Item::Bow)?;
        w.arm.active = true;
        w.arm.view = eye;
        w.arm.pose = Forearm::position(eye, V3::ZERO, 0., 0.);
        w.actions.notice = 0.;
        w.step(eye, 0.);
        return Ok(eye);
    }
    if play.workshop() {
        // Gather from the actual cove with the usual reach, aim and capacity checks.
        FieldRun::new(w).start()?;
        let eye = w.camera(0.);
        w.step(eye, 0.);
        return Ok(eye);
    }
    if play.powered_trial {
        let eye = w.grass_camera(0.);
        w.meadow.mower.equipped = true;
        w.step(eye, 1. / 60.);
        return Ok(eye);
    }
    let mut route = Exhibit::default();
    let shot = play.shot.unwrap();
    let eye = route.animate(w, shot, 0., 1. / 30.)?;
    Ok(if ImpactStudy::has(shot) { route.impact.player } else { eye })
}

#[derive(Clone, Default)]
pub struct PlayGroup { pub last_scene: i32, pub scenes: [archive::Bytes; 4] }
/// Keep each landscape of each play mode in its own slot. Only inactive
/// worlds keep an archive. A failed load leaves the current slot selected.
#[derive(Clone, Default)]
pub struct PlaySlots { pub groups: [PlayGroup; PLAY_MODES.len()], pub mode: usize }
impl PlaySlots {
    /// `load(world, scene, saved bytes, practice mode to stage)` replaces the live world.
    pub fn select(&mut self, target: usize, scene: i32, world: &mut Box<World>, eye: Eye, time: f32,
                  load: impl FnOnce(&mut Box<World>, i32, &archive::Bytes, usize) -> Res) -> Res {
        let from = if world.terrain.is_some() { 3 } else { world.scene };
        if target == self.mode && scene == from { return Ok(()); }
        let next = &self.groups[target].scenes[scene as usize];
        let snapshot = archive::capture(world, eye, time)?;
        load(world, scene, next, if scene == 0 && next.is_empty() { target } else { 0 })?;
        self.groups[target].scenes[scene as usize] = Vec::new();
        let old = &mut self.groups[self.mode];
        old.last_scene = from;
        old.scenes[from as usize] = snapshot;
        self.mode = target;
        Ok(())
    }
    pub fn prefix(&self) -> String { PLAY_MODES[self.mode].shot.map_or("survival".into(), |shot| format!("practice-{shot}")) }
}
