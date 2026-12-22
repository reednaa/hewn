//! Luma error and change in luma error vs a higher resolution render of
//! exactly the same route. Lower is better. The first 12 frames warm history.
use std::fs::File;
use std::io::{BufReader, Read};
use std::process::ExitCode;

fn luma(p: &[u8]) -> f32 { p[0] as f32 * 0.0722 + p[1] as f32 * 0.7152 + p[2] as f32 * 0.2126 }

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 6 { return ExitCode::from(1); }
    let size = |i: usize| args[i].parse::<usize>().unwrap_or(0);
    let (w, count) = (size(1), size(1) * size(2));
    if count == 0 { return ExitCode::from(1); }
    println!("path,frames,luma_mae,change_mae,rms_error,edge_mae");
    let (mut a, mut b) = (vec![0u8; count * 4], vec![0u8; count * 4]);
    let mut last = vec![0f32; count];
    for path in &args[4..] {
        let (Ok(reference), Ok(frame)) = (File::open(&args[3]), File::open(path)) else { return ExitCode::from(2) };
        let (mut reference, mut frame) = (BufReader::new(reference), BufReader::new(frame));
        let (mut sum, mut delta, mut square, mut edge) = (0f64, 0f64, 0f64, 0f64);
        let (mut total, mut edges, mut n) = (0u64, 0u64, 0);
        while reference.read_exact(&mut a).is_ok() {
            if frame.read_exact(&mut b).is_err() { return ExitCode::from(3); }
            for i in w..count {
                let truth = luma(&a[4 * i..]);
                let e = luma(&b[4 * i..]) - truth;
                if n >= 12 {
                    sum += e.abs() as f64;
                    delta += (e - last[i]).abs() as f64;
                    square += (e * e) as f64;
                    if (truth - luma(&a[4 * (i - w)..])).abs() > 32. { edge += e.abs() as f64; edges += 1; }
                    total += 1;
                }
                last[i] = e;
            }
            n += 1;
        }
        if n <= 12 { return ExitCode::from(4); }
        let mean = |x: f64| x / total as f64;
        println!("{path},{},{:.3},{:.3},{:.3},{:.3}", n - 12, mean(sum), mean(delta), mean(square).sqrt(), edge / edges as f64);
    }
    ExitCode::SUCCESS
}
