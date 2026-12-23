//! Reusable foundation: maths, cells, matter that breaks, contact,
//! scheduling and Metal. Nothing here knows about a particular game.
pub mod adaptive;
pub mod ballistics;
pub mod blast;
pub mod cohesion;
pub mod contact;
pub mod debris_culling;
pub mod error;
pub mod fracture_patch;
pub mod frames;
pub mod geometry;
pub mod label_cache;
pub mod lattice;
pub mod math;
pub mod medium;
pub mod mesh;
pub mod metal;
pub mod profile;
pub mod scheduler;
pub mod shell;
pub mod stone_contact;
pub mod tessellation;
pub mod vertex_runs;
pub mod visibility;
pub mod voronoi;
pub mod wood_grid;
pub mod work_ranges;
