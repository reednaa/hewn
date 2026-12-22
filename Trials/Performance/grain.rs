use hewn::wood_grid::*;
use std::{hint::black_box, sync::Arc, time::Instant};

/// Time whole transverse sections. The barrier keeps every output byte
/// observable without charging a scalar checksum to the timed kernel.
fn main() {
    const WIDTH: i32 = 49;
    const ROWS: i32 = 342;
    const ROUNDS: i32 = 16;
    let profile = Arc::new(WoodProfile::new(1.368, 0.093, 0.038, 10, WIDTH, ROWS, WIDTH, WOOD_PITCH));
    for (links, name) in [(false, "state"), (true, "bonds")] {
        let mut field = WoodField::new(profile.clone(), links);
        let mut out = [0u8; (WIDTH * WIDTH) as usize];
        for j in (9..90).step_by(2) { field.set(j * field.stride + 1234, 0); }
        field.mask(2, 329);
        for j in 0..ROWS {
            field.layer(j, &mut out);
            assert!((0..field.stride).all(|k| out[k as usize] == field.at_row(j, k)));
        }
        let mut check = 0u32;
        let mut times = [0f64; 9].map(|_| {
            let start = Instant::now();
            for r in 0..ROUNDS {
                for j in 0..ROWS {
                    field.layer(j, black_box(&mut out));
                    check += out[((r * 997 + j * 83) % field.stride) as usize] as u32;
                }
            }
            start.elapsed().as_secs_f64() * 1e9 / (ROUNDS * ROWS) as f64
        });
        times.sort_by(f64::total_cmp);
        println!("{name} {:.2} ns per section, check {check}", times[4]);
    }
}
