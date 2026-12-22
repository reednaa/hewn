//! Headless probe comparing raster and ray traced sunlight on a frozen cove.
#![allow(clippy::too_many_arguments)]
mod backdrop;
mod bed;
mod buildings;
mod headland;
mod landscape;
#[allow(dead_code)]
#[path = "../../../Engine/math.rs"]
mod math;
mod matter;
mod meadow;
mod mesh;
mod mill;
mod mower_mesh;
mod plants;
mod ray_sun;
mod renderer;
mod session;
mod tarn;
mod tessellation;
mod tool;
mod tool_mesh;
mod understory;
mod world;
use objc2_metal::*;
use session::{Options, Session};

pub type Res<T> = Result<T, Box<dyn std::error::Error>>;

fn run() -> Res<()> {
    let device = MTLCreateSystemDefaultDevice().ok_or("No Metal device. Run from a local Mac user session.")?;
    eprintln!("{} | supportsRaytracing {} | supportsRaytracingFromRender {} | Apple7 {} | Apple9 {}", device.name(),
        device.supportsRaytracing() as i32, device.supportsRaytracingFromRender() as i32,
        device.supportsFamily(MTLGPUFamily::Apple7) as i32, device.supportsFamily(MTLGPUFamily::Apple9) as i32);
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() { return Ok(()); }
    let options = Options::parse(&args)?;
    if options.window() { return Err("Specify --png path.png or --bench N".into()); }
    Session::new(device, options)?.capture()
}
fn main() -> std::process::ExitCode {
    if let Err(e) = objc2::rc::autoreleasepool(|_| run()) {
        eprintln!("{e}");
        return std::process::ExitCode::FAILURE;
    }
    std::process::ExitCode::SUCCESS
}
