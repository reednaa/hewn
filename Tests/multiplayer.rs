use hewn::{archive,aid::{self,Aid},control::Command,exhibit::*,multiplayer::*};
use std::{collections::HashSet,time::Duration};
use serde_json::json;

fn world()->Box<World>{
    let mut w=Box::new(World::new());
    w.style=BedStyle::Joined;
    w.build(None).unwrap();
    w
}
fn simulation(){
    let mut w=world();
    let mut eye=w.camera(0.);
    w.body.start(eye,false);
    w.party.start=Some(eye);
    w.party.hosting=true;
    w.party.aspect=16./9.;
    w.survival.inv.put(hewn::logbook::initial());
    for i in 1..=7{assert_eq!(w.join_player(eye,i,"player",i%2==1).unwrap(),i as usize-1);}
    assert!(w.join_player(eye,8,"overflow",true).is_err());
    assert!(w.join_player(eye,1,"clone",true).is_err());
    let mut books=HashSet::new();
    books.insert(w.survival.inv.stock()[0].id);
    for p in &w.party.players{assert!(books.insert(p.inv.stock()[0].id));}
    let home=w.party.players[0].eye;
    w.as_player(0,|w,_|{
        assert_eq!(w.party.active,1);
        assert!(w.person(0).is_some());
        for i in 0..6{assert!(w.survival.inv.put(forage::grow(Item::Fibre,9000+i,i as i32,false,true)));}
        assert!(w.survival.inv.craft(Item::Cord,false));
        let mg=stock_milligrams(w.survival.inv.stock());
        let bandage=aid::craft(w,Form::Bandage).unwrap();
        assert_eq!(stock_milligrams(w.survival.inv.stock()),mg);
        assert!(w.survival.inv.find_id(bandage).is_some());
    });
    assert_eq!(w.survival.inv.stock().len(),1);
    let target=w.party.players[0].body.pose[anatomy::L_FORE];
    let p=target.origin;
    let path=w.party.players[0].body.sweep(p-target.x*0.12,p+target.x*0.12,1.,0.002,|_|4.);
    assert!(path.initial>0.);
    w.as_player(0,|w,e|{
        w.body.openings();
        let part=w.body.fluid.holes.first().unwrap().part as usize;
        aid::start(w,*e,Aid::Bandage,1,part).unwrap();
        for _ in 0..250{aid::advance(w,*e,1./120.)}
        assert_eq!(w.body.care.worn.len(),1);
    });
    w.party.players[1].control.ticks=2;
    w.party.players[1].control.axes=v2(1.,0.);
    for _ in 0..4{w.step(eye,1./120.);}
    assert_eq!(w.party.players[1].control.ticks,0);
    w.disconnect(0,true);
    assert!(w.party.players[0].present());
    assert_eq!(w.join_player(eye,1,"again",true).unwrap(),0);
    assert!(distance(w.party.players[0].eye.p,home.p)<0.1);
    w.disconnect(0,true);
    w.party.players[0].grace=1;
    w.step(eye,1./120.);
    assert!(!w.party.players[0].present());
    let bytes=archive::capture(&mut w,eye,1.).unwrap();
    drop(w);
    let mut w=world();
    archive::resume(&mut w,&mut eye,&mut 0.,&bytes).unwrap();
    assert!(w.party.players.iter().all(|p|!p.present()));
    assert_eq!(w.party.players.len(),7);
    assert_eq!(w.party.players[0].body.care.worn.len(),1);
    assert_eq!(w.join_player(eye,1,"again",true).unwrap(),0);
    assert_eq!(w.party.players[0].inv.stock().iter().filter(|a|books.contains(&a.id)).count(),1);
    println!("8 players, distinct logbooks, shared ticks, treatment, reconnect and archive passed");
}
fn loopback(){
    let lobby=Lobby::default();
    let host=Server::host(lobby.tx.clone(),([127,0,0,1],0).into()).unwrap();
    let client=Client::with_key(&host.invite,"Guest","test player identity for loopback".into()).unwrap();
    let rx=||lobby.rx.recv_timeout(Duration::from_secs(5)).unwrap();
    let join=rx();
    assert!(!join.agent && join.msg.method=="join" && join.msg.name=="Guest");
    client.inputs.send(Command::Point).unwrap();
    join.reply.send((json!({"ok":true}),vec![])).unwrap();
    let next=rx();
    assert!(matches!(next.msg.commands.as_slice(),[Command::Point]));
    assert_eq!(join.id,next.id);
    next.reply.send((json!({"locked":true}),vec![1,2,3])).unwrap();
    let receive=||client.frames.recv_timeout(Duration::from_secs(5)).unwrap().unwrap();
    assert_eq!(receive().0["ok"],true);
    assert_eq!(receive().1,[1,2,3]);
    println!("QUIC guest connected and received a frame");
}
fn main(){
    assert!(serde_json::from_str::<Command>(r#"{"op":"move","forward":1,"right":0,"ticks":1,"player":0}"#).is_err());
    simulation();
    if std::env::var_os("HEWN_LOOPBACK").is_some(){loopback();}
}
