use hewn::exhibit::*;
use hewn::recipe_files::files;
use hewn::workbench::work::*;
use std::path::Path;

/// Produce a shareable field example, load it without built-in guides and
/// reconstruct the hinge in each landscape using only local specimens.
fn main() {
    let mut local = starters();
    let stick = |length| Role { kind: Item::Stick, length, ..Default::default() };
    let include = Step { op: Op::Include, include: "field.Cord@1".into(), ..Default::default() };
    let post = Step { op: Op::Place, target: stick(0.6), at: Y * 0.295, ..Default::default() };
    let arm = Step { op: Op::Hinge, target: stick(0.68), at: post.at + X * 0.22, angles: Z * (PI * 0.5), ..Default::default() };
    let gate = Design { id: "examples.latch".into(), name: "Pivoting crossbar".into(), description: "A low swinging bar on a single post".into(),
        author: "Hewn".into(), collection: "Camp".into(), steps: vec![include, post, arm], ..Default::default() };
    let key = gate.key();
    local.entries.insert(key.clone(), gate);
    let file = Path::new("Output/Field/Camp.hewnrecipes");
    files::write(file, &local.subset(&[key.clone()].into()).unwrap()).unwrap();
    let fresh = files::read(file).unwrap();
    assert!(fresh.entries.len() == 2);
    for scene in 0..3 {
        let mut w = Box::new(World::new());
        w.scene = scene;
        w.style = BedStyle::Voronoi;
        w.build(None).unwrap();
        let mut f = FieldRun::new(&mut w);
        f.start().unwrap();
        let mut eye = f.building_view();
        let plan = fresh.plan(&key).unwrap();
        w.notebook.job.start(plan.clone());
        for step in &plan {
            let result = perform(&mut w, eye, step, 0, 0, true, &[]);
            assert!(result.complete, "scene {scene} {}: {}", verb(step.op), result.message);
        }
        assert!(!w.notebook.job.active() && w.housing.structure.nodes.len() == 2);
        let [post, joint] = &w.housing.structure.nodes[..] else { unreachable!() };
        assert!(joint.hinge && joint.parent == post.article().id && joint.cord.is_some());
        eye.look_at(joint.pose.origin);
        println!("Scene {scene} / {} mg of timber / {:.1} N load on the hinge", joint.article().milligrams(), joint.load);
        assert!(w.housing.door_near(eye) && w.housing.toggle_door(eye) && w.housing.structure.nodes[1].open);
    }
}
