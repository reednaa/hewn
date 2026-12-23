use hewn::{
    aid::{self, Aid},
    archive,
    control::Command,
    exhibit::*,
    multiplayer::*,
};
use serde_json::json;
use std::{collections::HashSet, time::Duration};

fn world() -> Box<World> {
    let mut w = Box::new(World::new());
    w.style = BedStyle::Joined;
    w.build(None).unwrap();
    w
}
fn simulation() {
    let mut w = world();
    let mut eye = w.camera(0.);
    w.body.start(eye, false);
    w.party.start = Some(eye);
    w.party.hosting = true;
    w.party.aspect = 16. / 9.;
    w.survival.inv.put(hewn::logbook::initial());
    for i in 1..=7 {
        assert_eq!(w.join_player(eye, i, "player", i % 2 == 1).unwrap(), i as usize - 1);
    }
    assert!(w.join_player(eye, 8, "overflow", true).is_err());
    assert!(w.join_player(eye, 1, "clone", true).is_err());
    let mut books = HashSet::new();
    books.insert(w.survival.inv.stock()[0].id);
    for p in &w.party.players {
        assert!(books.insert(p.inv.stock()[0].id));
    }
    let home = w.party.players[0].eye;
    w.as_player(0, |w, _| {
        assert_eq!(w.party.active, 1);
        assert!(w.person(0).is_some());
        for i in 0..6 {
            assert!(w.survival.inv.put(forage::grow(Item::Fibre, 9000 + i, i as i32, false, true)));
        }
        assert!(w.survival.inv.craft(Item::Cord, false));
        let mg = stock_milligrams(w.survival.inv.stock());
        let bandage = aid::craft(w, Form::Bandage).unwrap();
        assert_eq!(stock_milligrams(w.survival.inv.stock()), mg);
        assert!(w.survival.inv.find_id(bandage).is_some());
    });
    assert_eq!(w.survival.inv.stock().len(), 1);
    let target = w.party.players[0].body.pose[anatomy::L_FORE];
    let p = target.origin;
    let path = w.party.players[0].body.sweep(p - target.x * 0.12, p + target.x * 0.12, 1., 0.002, |_| 4.);
    assert!(path.initial > 0.);
    w.as_player(0, |w, e| {
        w.body.openings();
        let part = w.body.fluid.holes.first().unwrap().part as usize;
        aid::start(w, *e, Aid::Bandage, 1, part).unwrap();
        for _ in 0..250 {
            aid::advance(w, *e, 1. / 120.)
        }
        assert_eq!(w.body.care.worn.len(), 1);
    });
    w.party.players[1].control.ticks = 2;
    w.party.players[1].control.axes = v2(1., 0.);
    for _ in 0..4 {
        w.step(eye, 1. / 120.);
    }
    assert_eq!(w.party.players[1].control.ticks, 0);
    w.disconnect(0, true);
    assert!(w.party.players[0].present());
    assert_eq!(w.join_player(eye, 1, "again", true).unwrap(), 0);
    assert!(distance(w.party.players[0].eye.p, home.p) < 0.1);
    w.disconnect(0, true);
    w.party.players[0].grace = 1;
    w.step(eye, 1. / 120.);
    assert!(!w.party.players[0].present());
    let bytes = archive::capture(&mut w, eye, 1.).unwrap();
    drop(w);
    let mut w = world();
    archive::resume(&mut w, &mut eye, &mut 0., &bytes).unwrap();
    assert!(w.party.players.iter().all(|p| !p.present()));
    assert_eq!(w.party.players.len(), 7);
    assert_eq!(w.party.players[0].body.care.worn.len(), 1);
    assert_eq!(w.join_player(eye, 1, "again", true).unwrap(), 0);
    assert_eq!(w.party.players[0].inv.stock().iter().filter(|a| books.contains(&a.id)).count(), 1);
    let b = &w.party.players[0].body;
    let d = &b.care.worn[0];
    let (part, dressing) = (d.part, d.item.id);
    eye.look_at(b.pose[part].point(d.at));
    let mut far = eye;
    far.p += Y * 4.;
    assert!(aid::start(&mut w, far, Aid::Remove, 1, part).is_err());
    aid::start(&mut w, eye, Aid::Remove, 1, part).unwrap();
    aid::advance(&mut w, far, 1.);
    assert_eq!(w.party.players[0].body.care.worn.len(), 1);
    aid::start(&mut w, eye, Aid::Remove, 1, part).unwrap();
    aid::advance(&mut w, eye, 1.);
    assert!(w.survival.inv.find_id(dressing).is_some());
    assert!(w.party.players[0].body.care.worn.is_empty());
    aid::start(&mut w, eye, Aid::Pressure, 1, part).unwrap();
    aid::advance(&mut w, eye, 0.01);
    assert!(!w.party.players[0].body.care.pressure.is_empty());
    aid::start(&mut w, eye, Aid::Bandage, 1, part).unwrap();
    aid::advance(&mut w, eye, 2.1);
    assert!(w.survival.inv.find_id(dressing).is_none());
    for i in 0..4 {
        assert!(w.survival.inv.put(forage::grow(Item::Fibre, 20000 + i, i as i32, false, true)));
    }
    for _ in 0..2 {
        assert!(w.survival.inv.craft(Item::Cord, false));
    }
    let mut sticks = (0..64).map(|i| forage::grow(Item::Stick, 30000 + i, i as i32, false, true)).filter(|a| hewn::handcraft::handle(a));
    for _ in 0..2 {
        assert!(w.survival.inv.put(sticks.next().unwrap()));
    }
    let splint = aid::craft(&mut w, Form::Splint).unwrap();
    aid::start(&mut w, eye, Aid::Splint, 1, anatomy::L_FORE).unwrap();
    aid::advance(&mut w, eye, 3.1);
    assert!(w.party.players[0].body.care.splinted(anatomy::L_FORE));
    assert!(w.survival.inv.find_id(splint).is_none());
    let target = w.party.players[0].body.pose[anatomy::CHEST];
    let p = target.origin;
    let mut arrow = Artifact { item: Item::Arrow, diameter: 0.008, length: 0.6, ..Default::default() };
    arrow.set_mass(30000);
    let mut shaft = Shaft::new(p - target.z * 0.3, target.z * 5., ArtifactRef::new(arrow));
    Archery::trace(&mut w, &mut shaft, p + target.z * 0.3, &Default::default(), true);
    assert_eq!(shaft.impact, Impact::Person);
    assert_eq!(shaft.patient, 1);
    let guest_book = w.party.players[0].inv.stock().iter().find(|a| a.form == Form::Book).unwrap().id;
    w.as_player(0, |w, e| {
        let mut walker = Default::default();
        assert!(aid::respawn(w, e, &mut walker).is_err());
        w.body.physics.falling = true;
        aid::respawn(w, e, &mut walker).unwrap();
        assert!(w.survival.inv.stock().is_empty());
        assert!(w.body.wounds.is_empty() && w.body.care.worn.is_empty());
        for id in [guest_book, dressing, splint] {
            assert_eq!(w.housing.release.loose.iter().filter(|a| a.id == id).count(), 1);
        }
    });
    archive::capture(&mut w, eye, 2.).unwrap();
    println!("8 players, distinct logbooks, shared ticks, treatment, reconnect and archive passed");
}
fn recovery() {
    use hewn::world::anatomy::*;
    let mut b = Human::default();
    b.start(Eye::at(Y * 1.58), false);
    let f = b.pose[L_FORE];
    b.sweep(f.origin - f.x * 0.12, f.origin + f.x * 0.12, 1., 0.002, |_| 0.001);
    b.openings();
    let wound = *b.wounds.keys().next().unwrap();
    let before = b.wounds[&wound];
    b.convalesce(1.);
    assert_eq!(b.wounds[&wound], before);
    for h in &b.fluid.holes {
        b.care.pressure.push((h.part as usize, h.p, 1000.));
    }
    let mut moving = b.clone();
    moving.effort = 1.;
    for patient in [&mut b, &mut moving] {
        for _ in 0..16 {
            patient.convalesce(0.5);
        }
    }
    assert!(b.wounds.get(&wound).copied().unwrap_or(0.) <= moving.wounds.get(&wound).copied().unwrap_or(0.));
    assert!(b.wounds.get(&wound).copied().unwrap_or(0.) < before);
    let mut b = Human::default();
    b.start(Eye::at(Y * 1.58), false);
    let id = b.circuit.channels.iter_mut().find_map(|c| c.packets.pop()).unwrap() as usize;
    b.fluid.state[id] = Blood::RELEASED;
    b.fluid.remaining -= 1;
    b.blood = b.fluid.remaining as f32 / b.fluid.state.len() as f32;
    for _ in 0..2400 {
        b.convalesce(0.25);
    }
    assert_eq!(b.blood, 1.);
    assert_eq!(b.fluid.regenerated, 1);
    println!("Controlled wound recovery and blood replacement passed");
}
fn loopback() {
    let lobby = Lobby::default();
    let host = Server::host(lobby.tx.clone(), ([127, 0, 0, 1], 0).into()).unwrap();
    let client = Client::with_key(&host.invite, "Guest", "test player identity for loopback".into()).unwrap();
    let rx = || lobby.rx.recv_timeout(Duration::from_secs(5)).unwrap();
    let join = rx();
    assert!(!join.agent && join.msg.method == "join" && join.msg.name == "Guest");
    client.inputs.send(Command::Point).unwrap();
    join.reply.send((json!({"ok":true}), vec![])).unwrap();
    let next = rx();
    assert!(matches!(next.msg.commands.as_slice(), [Command::Point]));
    assert_eq!(join.id, next.id);
    next.reply.send((json!({"locked":true}), vec![1, 2, 3])).unwrap();
    let receive = || client.frames.recv_timeout(Duration::from_secs(5)).unwrap().unwrap();
    assert_eq!(receive().0["ok"], true);
    assert_eq!(receive().1, [1, 2, 3]);
    println!("QUIC guest connected and received a frame");
}
fn valley() {
    let fresh = || {
        let mut w = Box::new(World::new());
        w.generate(7);
        w.build(None).unwrap();
        w
    };
    let mut w = fresh();
    let mut eye = w.camera(0.);
    w.body.start(eye, false);
    w.body.practice = true;
    assert!(w.join_player(eye, 1, "Agent", true).is_err());
    w.body.practice = false;
    for i in 1..=7 {
        w.join_player(eye, i, "Guest", i % 2 == 0).unwrap();
    }
    w.step(eye, 1. / 120.);
    let site = w.party.players[0].eye.p;
    let bytes = archive::capture(&mut w, eye, 1.).unwrap();
    drop(w);
    let mut w = fresh();
    archive::resume(&mut w, &mut eye, &mut 0., &bytes).unwrap();
    assert_eq!(w.party.players.len(), 7);
    let i = w.join_player(eye, 1, "Returning", false).unwrap();
    assert_eq!(w.party.players[i].eye.p, site);
    println!("Generated valley saved and restored seven guests");
}
fn main() {
    assert!(serde_json::from_str::<Command>(r#"{"op":"move","forward":1,"right":0,"ticks":1,"player":0}"#).is_err());
    if let Ok(root) = std::env::var("HEWN_IMPORT_TEST") {
        for scene in 0..3 {
            let mut w = Box::new(World::new());
            w.style = BedStyle::Joined;
            w.scene = scene;
            w.build(None).unwrap();
            let mut eye = w.camera(0.);
            let bytes = std::fs::read(format!("{root}/landscape-{scene}.hewn")).unwrap();
            archive::import_survival(&mut w, &mut eye, &mut 0., &bytes).unwrap();
            assert!(w.body.active && w.survival.inv.stock().len() == 1);
            w.join_player(eye, 1, "Codex", true).unwrap();
            archive::capture(&mut w, eye, 1.).unwrap();
            println!("Imported classic scene {scene} and joined");
        }
    }
    recovery();
    simulation();
    valley();
    if std::env::var_os("HEWN_LOOPBACK").is_some() {
        loopback();
    }
}
