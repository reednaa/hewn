//! Independent processes exercise the same authoritative state with different
//! work distributions and with all optional shortcuts disabled.
use hewn::{archive, mesh::vertex_bytes, walker::*, work_ranges::work_ranges};
use std::{
    process::Command,
    sync::atomic::{AtomicU32, Ordering::Relaxed},
};

fn check_work() {
    let hits = [const { AtomicU32::new(0) }; 257 * 7];
    work_ranges(257, |i| {
        work_ranges(7, |j| {
            if (i + j) % 11 == 0 {
                std::thread::yield_now();
            }
            hits[7 * i + j].fetch_add(1, Relaxed);
        })
    });
    assert!(hits.iter().all(|n| n.load(Relaxed) == 1));
}
fn valley() -> Box<World> {
    let mut w = Box::<World>::default();
    w.generate(7);
    w.build(None).unwrap();
    w
}
fn trajectory() {
    check_work();
    let mut w = valley();
    let mut eye = w.camera(0.);
    w.body.start(eye, false);
    let mut time = 0.;
    for i in 0..64 {
        w.step(eye, 1. / 120.);
        time += 1. / 120.;
        if i % 8 == 7 {
            assert!(w.water.conserved());
            let bytes = archive::capture(&mut w, eye, time).unwrap();
            println!(
                "{i} {} {} {}",
                archive::checksum(&bytes),
                archive::checksum(vertex_bytes(&w.moving.v)),
                archive::checksum(vertex_bytes(&w.forest.debris.landed.v))
            );
            if i == 31 {
                let mut fresh = valley();
                archive::resume(&mut fresh, &mut eye, &mut time, &bytes).unwrap();
                let recaptured = archive::capture(&mut fresh, eye, time).unwrap();
                assert!(
                    bytes == recaptured,
                    "save round trip diverged at {:?}",
                    bytes.iter().zip(&recaptured).position(|(x, y)| x != y)
                );
                if std::env::var_os("HEWN_CONTINUOUS").is_none() {
                    w = fresh;
                }
            }
        }
    }
}
fn main() {
    if std::env::args().nth(1).as_deref() == Some("child") {
        trajectory();
        return;
    }
    let run = |mode: &str, n: &str, reference: bool, continuous: bool| {
        let mut cmd = Command::new(std::env::current_exe().unwrap());
        cmd.arg("child").env("HEWN_BACKEND", mode).env("HEWN_WORKERS", n).env_remove("HEWN_REFERENCE");
        if continuous {
            cmd.env("HEWN_CONTINUOUS", "1");
        } else {
            cmd.env_remove("HEWN_CONTINUOUS");
        }
        if reference {
            cmd.env("HEWN_REFERENCE", "1");
        }
        let o = cmd.output().unwrap();
        assert!(o.status.success(), "{mode} {n}: {}", String::from_utf8_lossy(&o.stderr));
        String::from_utf8(o.stdout).unwrap()
    };
    let reference = run("serial", "1", true, true);
    for (mode, n) in [("serial", "1"), ("pool", "2"), ("pool", "6"), ("dispatch", "8"), ("metal", "4")] {
        assert_eq!(reference, run(mode, n, false, false), "{mode} {n}");
    }
    println!(
        "Nested work completed once. Serial, parallel and optional Metal simulations agree before and after reload."
    );
}
