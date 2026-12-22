pub use crate::work_session::*;
pub mod work {
    use super::*;
    pub use crate::work_session::work::*;
    use std::{cell::RefCell, rc::Rc};
    #[derive(Clone, Copy, Debug)]
    pub struct Ingredient { pub kind: Item, pub id: u64 }
    #[derive(Clone)]
    pub struct Bench {
        pub open: bool, pub following: bool, pub show_result: bool,
        /// Shared with the recipe files and the session.
        pub book: Option<Rc<RefCell<Book>>>,
        pub key: String, pub filter: String, pub status: String, pub guide_title: String,
        pub visible: Vec<String>,
        pub draft: Design,
        /// Add step records the current operation immediately. Save should only
        /// append another step if the player changed it after the last addition.
        pub recorded: bool,
        pub previous: Step,
        pub cursor: Step,
        pub a: u64, pub b: u64,
        pub orbit: V3, pub zoom: f32,
        pub preview: Option<ArtifactRef>,
        pub view: shaping::Frame,
        pub frame: shaping::Extents,
        pub scale: f32,
        pub detail: String,
        pub motion: i32,
        pub inputs: Vec<Ingredient>,
    }
    impl Default for Bench { fn default() -> Self { todo!() } }
    impl Bench {
        pub const MODES: [&'static str; 6] = ["", "Swing", "Thrust", "Scrape", "Scoop", "Draw"];
        pub const X: f32 = 489.; pub const Y: f32 = 257.; pub const WIDTH: f32 = 384.; pub const HEIGHT: f32 = 225.;
        pub const ROWS: i32 = 8;
        pub fn already_added(&self) -> bool { todo!() }
        pub fn proposal(&self) -> Design { todo!() }
        pub fn grouped(&self) -> bool { todo!() }
        pub fn multi_pass(&self) -> bool { todo!() }
        pub fn gather(&mut self, inv: &Inventory) { todo!() }
        pub fn chosen(&self, inv: &Inventory) -> Vec<Option<ArtifactRef>> { todo!() }
        pub fn seat_head(&mut self, inv: &Inventory) { todo!() }
        /// `stand_in` is used when `object` is None. Pass `Item::Count` for none.
        pub fn assign(&mut self, w: &mut World, index: i32, object: Option<ArtifactRef>, stand_in: Item) -> bool { todo!() }
        pub fn operation(&mut self, w: &mut World, op: Op) { todo!() }
        pub fn fresh(&mut self, w: &mut World, object: Option<ArtifactRef>) { todo!() }
        pub fn list(&mut self) { todo!() }
        pub fn current(&self) -> i32 { todo!() }
        pub fn first(&self) -> i32 { todo!() }
        pub fn browse(&mut self, delta: i32) { todo!() }
        pub fn stage(&mut self, w: &mut World) { todo!() }
        pub fn show(&mut self, w: &mut World, selected: Option<ArtifactRef>) { todo!() }
        pub fn select(&mut self, w: &mut World, second: bool, delta: i32) { todo!() }
        pub fn placeholder(&mut self, second: bool, delta: i32) { todo!() }
        pub fn mock(r: &Role) -> ArtifactRef { todo!() }
        pub fn refresh(&mut self, w: &World) { todo!() }
        pub fn point(&mut self, w: &World, pos: V2, grip: bool) { todo!() }
        pub fn edit(&mut self, w: &mut World, resume: bool) { todo!() }
        pub fn guide(&mut self, w: &mut World, id: &str) { todo!() }
        pub fn append(&mut self, include: bool) { todo!() }
        pub fn learn(&mut self, w: &mut World, eye: Eye) { todo!() }
        pub fn apply(&mut self, w: &mut World, eye: Eye, repeat: bool) { todo!() }
    }
}
