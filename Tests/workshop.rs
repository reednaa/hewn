use hewn::archive;
use hewn::exhibit::*;
use hewn::workbench::work::*;
use std::{cell::RefCell, rc::Rc};

fn world(scene: i32) -> Box<World> {
    let mut p = Box::new(World::new());
    p.scene = scene;
    p.style = BedStyle::Joined;
    p.build(None).unwrap();
    p
}
fn bench() -> Bench {
    let mut bench = Bench::default();
    bench.book = Some(Rc::new(RefCell::new(starters())));
    bench
}
fn role(kind: Item) -> Role { Role { kind, ..Default::default() } }
/// Work on chosen pieces, outside of a plan.
fn act(w: &mut World, eye: Eye, step: &Step, a: u64, b: u64) -> Attempt { perform(w, eye, step, a, b, false, &[]) }
fn reload(w: &mut World, eye: &mut Eye) -> Box<World> {
    let bytes = archive::capture(w, *eye, 1.).unwrap();
    let mut loaded = world(0);
    let mut time = 0.;
    archive::resume(&mut loaded, eye, &mut time, &bytes).unwrap();
    assert!(archive::capture(&mut loaded, *eye, time).unwrap() == bytes);
    loaded
}
/// Follow a full design with the same staged inputs as the AppKit view.
fn guided() {
    let mut play = world(0);
    let w = &mut *play;
    let mut field = FieldRun::new(w);
    field.start().unwrap();
    let eye = field.eye;
    let weight = stock_milligrams(w.survival.inv.stock());
    let mut bench = bench();
    bench.guide(w, "Stone");
    let rock = w.survival.inv.find_id(bench.a).unwrap();
    let hammer = w.survival.inv.find_id(bench.b);
    let weak = separate(Some(&rock), hammer.as_ref(), X, 0., 0.001, false);
    assert!(weak.ok() && weak.pieces.len() == 1 && weak.pieces[0].damage_work > 0. && rock.damage_work == 0.);
    bench.apply(w, eye, false);
    let held = |w: &World, id: u64| w.survival.inv.find_id(id).unwrap();
    assert!(!w.notebook.job.active() && measure(&held(w, bench.a)).sharp());
    bench.guide(w, "stake");
    let blank = held(w, bench.a);
    bench.apply(w, eye, true);
    assert!(!w.notebook.job.active() && w.notebook.job.done.len() == 12, "Stopped at {}: {}", w.notebook.job.done.len(), bench.status);
    assert!(measure(&held(w, bench.a)).tip < measure(&blank).tip);
    bench.learn(w, Eye::default());
    assert!(bench.draft.steps.len() == 12);
    bench.guide(w, "screen");
    bench.cursor.at.x = 4.;
    bench.apply(w, eye, false);
    assert!(w.notebook.job.active() && w.survival.inv.count(Item::Fibre) == 8);
    bench.cursor.at.x = 0.32;
    bench.apply(w, eye, false);
    let screen = held(w, bench.a);
    assert!(!w.notebook.job.active() && screen.parts.len() == 8);
    assert!(w.survival.inv.count(Item::Fibre) == 2 && stock_milligrams(w.survival.inv.stock()) == weight);
    assert!(Actions::unlash(w, &screen));
    assert!(w.survival.inv.count(Item::Fibre) == 8 && stock_milligrams(w.survival.inv.stock()) == weight);
}
/// Exercise the public guides from a fresh kit, then actually swing
/// the result at a trunk through the same contact path as the player.
fn shelter(scene: i32) {
    let mut valley = world(scene);
    let mut builder = FieldRun::new(&mut valley);
    builder.start().unwrap();
    let mut bench = bench();
    for guide in ["Stone", "Cord", "hatchet"] {
        bench.guide(builder.w, guide);
        bench.apply(builder.w, builder.eye, false);
        assert!(!builder.w.notebook.job.active());
    }
    let hatchet = builder.w.survival.inv.find_id(bench.a).unwrap();
    assert!(hatchet.item == Item::Assembly);
    assert!(Actions::use_object(builder.w, &hatchet, Motion::Swing, hatchet.grip));
    let id = (0..builder.w.forest.trees.len() as i32).find(|&id| builder.aim_blow(id, 0)).unwrap();
    let impact = builder.forecast(builder.eye);
    assert!(impact.tree == id && impact.energy > 0.);
    builder.chop().unwrap();
    assert!(builder.w.survival.inv.find_id(hatchet.id).unwrap().wear > hatchet.wear);
    let at = builder.building_view();
    let plan = starters().plan("field.frame@1").unwrap();
    builder.w.notebook.job.start(plan.clone());
    for step in &plan {
        builder.collect(Item::Log, 1, Item::Count).unwrap();
        assert!(perform(builder.w, at, step, 0, 0, true, &[]).complete);
    }
    let site = &builder.w.notebook.job;
    let done = site.done.len();
    assert!(!site.active() && builder.w.housing.sheltered(site.site.xz()));
    let mut capture = Bench::default();
    capture.cursor.op = Op::Place;
    capture.learn(builder.w, at);
    assert!(capture.draft.steps.len() + 1 == done);
    println!("Scene {scene} / {done} local rafters provide cover");
}
fn main() {
    let mut p = world(0);
    let w = &mut *p;
    let mut run = FieldRun::new(w);
    run.start().unwrap();
    let mut eye = run.building_view();
    let held = |w: &World, id: u64| w.survival.inv.find_id(id).unwrap();
    let mass = |w: &World| stock_milligrams(w.survival.inv.stock());
    let original = mass(w);
    let stones = w.survival.inv.of(Item::Stone);
    let id = stones[0].id;
    let mut strike = Step { op: Op::Strike, at: X * 0.19, effort: 24., ..Default::default() };
    assert!(!act(w, eye, &strike, id, id).changed);
    strike.at.x = 2.;
    assert!(!act(w, eye, &strike, id, stones[1].id).changed);
    strike.at.x = 0.19;
    let hit = act(w, eye, &strike, id, stones[1].id);
    assert!(hit.complete && w.survival.inv.find_id(id).is_none());
    let edge = held(w, hit.id);
    assert!(edge.item == Item::Stone && contains_id(&edge, id) && !w.survival.inv.put(stones[0].clone()));
    println!("Worked stone {} mg, wedge {:.2} rad", edge.milligrams(), measure(&edge).wedge);
    assert!(measure(&edge).sharp());
    let before = w.survival.inv.find(Item::Stick).unwrap();
    let mut stick = before.clone();
    let radius = measure(&stick).tip;
    for i in 0..12 {
        let shave = Step { op: Op::Scrape, target: role(Item::Stick), tool: role(Item::Stone), effort: 18., angles: v3(0., i as f32 * -PI * 0.5, 0.23), ..Default::default() };
        let change = act(w, eye, &shave, stick.id, edge.id);
        assert!(change.changed, "{}", change.message);
        stick = held(w, change.id);
        assert!(mass(w) == original);
    }
    println!("Point {:.3} -> {:.3} mm, {} retained pieces", radius * 1000., measure(&stick).tip * 1000., w.survival.inv.stock().len());
    assert!(measure(&stick).tip < radius && contains_id(&stick, before.id));
    let learned = w.notebook.learn(stick.id);
    assert!(learned.len() == 13 && learned[12].tool.from == 0);
    w.notebook.job.start(learned.clone());
    assert!(w.notebook.history.len() == 26);
    guided();
    let mut other = world(1);
    let mut route = FieldRun::new(&mut other);
    route.start().unwrap();
    route.w.notebook.job.start(learned.clone());
    for step in &learned[..2] { assert!(perform(route.w, route.eye, step, 0, 0, true, &[]).changed); }
    let twist = Step { op: Op::Twist, target: role(Item::Fibre), tool: role(Item::Fibre), ..Default::default() };
    assert!(act(w, eye, &twist, 0, 0).complete);
    let handle = w.survival.inv.of(Item::Stick).into_iter().find(|a| a.shape.tree_id != 0).unwrap();
    let bind = Step { op: Op::Bind, target: role(Item::Stick), tool: role(Item::Stone), at: Y * (handle.length * 0.37) + X * 0.032,
        angles: Z * (-PI * 0.5), grip: -Y * (handle.length * 0.37), ..Default::default() };
    let made = act(w, eye, &bind, handle.id, edge.id);
    assert!(made.complete, "bind: {}", made.message);
    let joint = held(w, made.id);
    assert!(joint.parts.len() == 3 && joint.joint_limit > 0. && mass(w) == original);
    let tied = w.notebook.learn(joint.id);
    assert!(tied.len() == 3 && tied[1].op == Op::Twist && tied[2].op == Op::Bind);
    assert!(Actions::use_object(w, &joint, Motion::Swing, joint.grip));
    assert!(!w.actions.edge.samples.is_empty());
    let flake = *w.actions.edge.flakes.iter().find(|&&v| v >= 0).unwrap();
    let contact = WoodImpact { energy: 40., motion: X * 4., normal: -X, flake, ..Default::default() };
    let load = EdgeContact::new(&w.actions.edge, &contact, Item::Assembly);
    let loss = load.abrade(&mut w.survival.inv, &mut w.forest.debris, &contact, Item::Assembly, 6.0e7, 40.);
    let joint = held(w, joint.id);
    assert!(loss > 0 && joint.parts[1].edge_loss() == loss);
    assert!(mass(w) + loss as i64 == original);
    Actions::mount(w);
    let loaded = reload(w, &mut eye);
    assert!(loaded.notebook.job.steps.len() == learned.len());
    assert!(Actions::unlash(w, &joint) && held(w, edge.id).wear > 0.);
    assert!(act(w, eye, &twist, 0, 0).complete);

    let place = Step { op: Op::Place, target: role(Item::Stick), at: Y * (handle.length * 0.5), ..Default::default() };
    let placed = act(w, eye, &place, handle.id, 0);
    assert!(placed.complete, "place: {}", placed.message);
    let base = w.housing.structure.nodes[0].pose.origin;
    let gate = Step { op: Op::Hinge, target: role(Item::Stick), angles: Z * (PI * 0.5), at: base - w.notebook.job.site + X * 0.23, ..Default::default() };
    let attach = act(w, eye, &gate, stick.id, 0);
    assert!(attach.complete, "hinge: {}", attach.message);
    assert!(reload(w, &mut eye).housing.structure.nodes.len() == 2);
    w.housing.structure.nodes[0].damage = 1.0e7;
    Housing::settle_frame(w);
    assert!(w.housing.structure.nodes.is_empty());
    for scene in 0..3 { shelter(scene); }
    println!("Working surfaces, binding, saved progress, placement, hinge and failure passed.");
}
