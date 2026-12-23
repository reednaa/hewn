//! The ground of a battle: level and clear where people fight, natural
//! around it, and the same for everyone. Then the first screen's choices.
use hewn::arena::*;
use hewn::mode::*;
use hewn::title::Title;
use hewn::world::*;

fn main() {
    let mut w = World::new();
    w.prepare_ground(20, Ground::Range).unwrap();
    let wild = { let mut g = WorldGenerator::new(20); g.generate(); g };
    let land = w.terrain.clone().unwrap();

    // Level where it was levelled, untouched far from it, and never a cliff between.
    let level = Ground::Range.levelled().unwrap();
    let (mut low, mut high) = (f32::INFINITY, f32::NEG_INFINITY);
    for z in -96..=106 { for x in -15..=15 { let h = land.height(v2(x as f32, z as f32)); low = min(low, h); high = max(high, h); } }
    assert!(high - low < 0.12, "The range must be level, and it varies by {} m", high - low);
    assert_eq!(land.region, Region::Heath, "A battle has no river through it");
    let mut heath = wild.clone();
    (heath.region, heath.flow) = (Region::Heath, 0.);
    for p in [v2(-90., 10.), v2(80., -70.), v2(150., 40.)] {
        assert!(level.outside(p) > level.fade && land.relief(p) == heath.relief(p), "Hills beyond the slope stay as nature made them");
    }
    for z in -118..118 { for x in -118..118 {
        let (p, h) = (v2(x as f32, z as f32), land.height(v2(x as f32, z as f32)));
        let steep = max((land.height(p + v2(0.5, 0.)) - h).abs(), (land.height(p + v2(0., 0.5)) - h).abs()) * 2.;
        assert!(steep < 2.6, "The land rises {steep} m in a metre at {p:?}");
    } }

    // Nothing was left lying where people run and shoot.
    let within = |p: V2| Ground::Range.cleared(p);
    assert!(w.forest.trees.iter().all(|t| !within(t.base.xz())) && w.forest.wood.iter().all(|t| !within(t.pose.origin.xz())), "No tree on the range");
    assert!(w.survival.nodes.iter().all(|n| !within(n.p.xz())), "Nothing to gather on the range");
    assert!(!w.forest.trees.is_empty() && !w.survival.nodes.is_empty(), "The hills around it are wooded");
    assert!(w.meadow.stems.iter().any(|s| within(s.base.xyz().xz())), "Grass grows back");

    // Every board can be seen and hit from its lane, over the rail and past the rows before it.
    let mut seen = 0;
    for (k, d) in DISTANCES.into_iter().enumerate() {
        for x in LANES {
            let at = v2(x + (k as f32 - 2.) * 0.55, LINE - d);
            let mark = v3(at.x, w.ground(at.x, at.y) + 1.30, at.y);
            let from = v3(at.x, w.floor(v2(at.x, LINE + 1.3)) + 1.58, LINE + 1.3);
            let (end, mut hit) = (mark + unit(mark - from) * 0.5, V3::ZERO);
            let kind = sweep_contact(&w, from, end, &mut hit);
            assert!(kind == Impact::Rock && distance(hit, mark) < 0.03, "The board {d} m out in lane {x} is hidden by {kind:?} at {hit:?}");
            seen += 1;
        }
    }
    // What misses ends in the bank, however flat it flies.
    for x in LANES { for up in [0.2, 0.8, 1.6, 2.6] {
        // Between two lanes, where no board stands in the way.
        let from = v3(x + 2., w.floor(v2(x + 2., LINE)) + 1.5, LINE - 0.2);
        let end = v3(x + 2., w.ground(x + 2., -104.) + up, -118.);
        let mut hit = V3::ZERO;
        let kind = sweep_contact(&w, from, end, &mut hit);
        assert!(kind == Impact::Soil && hit.z < -102., "A shot {up} m over the last row met {kind:?} at {hit:?} instead of the bank");
    } }

    // People can stand on the line, and walk from it to the last row.
    let mut p = w.spawn.p.xz();
    assert!(distance(w.constrain(p, p, 0.), p) < 0.01, "The line is free to stand on");
    p = v2(-12.6, LINE);
    while p.y > -98. {
        let next = p - v2(0., 0.02);
        let q = w.constrain(next, p, 0.);
        assert!(distance(q, next) < 0.005, "Something blocks the walk down the range at {p:?}");
        p = q;
    }
    let mut again = World::new();
    again.prepare_ground(20, Ground::Range).unwrap();
    assert!(vertex_bytes(&again.props.v) == vertex_bytes(&w.props.v) && again.terrain.as_ref().unwrap().elevation == land.elevation, "One seed, one range");

    // An ordinary valley knows nothing of this.
    let mut valley = World::new();
    valley.generate(20);
    assert!(valley.terrain.as_ref().unwrap().elevation == wild.elevation, "Valleys keep their shape");

    // The first screen: what is shown can be pressed, and what isn't can't be reached.
    assert!(!Title { pick: Start::Peace, saved: false }.offers(Start::Continue), "There is no last valley before one was saved");
    assert!(Start::ALL.into_iter().all(|s| Title { pick: s, saved: true }.offers(s)), "With a saved valley everything is offered");
    for saved in [false, true] {
        let title = Title { pick: Start::Peace, saved };
        for s in Start::ALL {
            let b = title.button(s);
            if title.offers(s) { assert_eq!(title.at(v2(b.cx(), b.cy())), Some(s), "{s:?} answers a click"); }
            let c = Title::card(s.mode());
            assert!(b.x > c.x && b.y > c.y && b.x + b.w < c.x + c.w && b.y + b.h < c.y + c.h, "{s:?} lies on its card");
        }
        let mut reached = vec![];
        for across in [0, 1] {
            let mut t = title;
            if across != 0 { t.step(0, 1); }
            for _ in 0..4 { reached.push(t.pick); t.step(1, 0); }
        }
        for s in Start::ALL { assert_eq!(reached.contains(&s), title.offers(s), "The arrows reach exactly what is offered"); }
    }
    // The command line agrees with the menus about what a war can do.
    let options = |line: &str| hewn::session::Options::new(line.split_whitespace().map(String::from));
    let war = options("--mode war").unwrap();
    assert!(war.mode == Mode::War && !war.first_screen && war.generated, "Straight to the range, with a new valley to come home to");
    let usual = options("").unwrap();
    assert!(usual.mode == Mode::Survival && usual.first_screen && usual.generated, "An ordinary start asks first, over a new valley");
    assert!(!options("--mode survival").unwrap().first_screen && !options("--seed 4").unwrap().first_screen, "Whoever says what to play isn't asked");
    for line in ["--save a.hewn", "--resume a.hewn", "--tools", "--study", "--tour", "--shot body", "--shot breach", "--png a.png --save a.hewn"] {
        assert!(options(&format!("--mode war {line}")).is_err(), "--mode war {line} makes no sense and must say so");
        assert!(options(line).is_ok(), "{line} still works in peace");
    }
    assert!(options("--mode peace").is_err());
    let cards: Vec<_> = Mode::ALL.into_iter().map(Title::card).collect();
    assert!(cards[0].x + cards[0].w < cards[1].x && (cards[0].x + cards[1].x + cards[1].w - 1280.).abs() < 0.5, "Cards stand side by side in the middle");
    println!("A range of {:.2} m relief, {seen} boards in sight, a bank behind them, and wooded hills around. The first screen reaches what it shows.", high - low);
}
