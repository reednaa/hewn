pub use crate::field_run::*;
pub use crate::impact_study::*;
pub use crate::walker::*;
use crate::error::Res;

#[derive(Clone, Debug)]
pub struct Exhibit {
    pub impact: ImpactStudy,
    pub ready: bool, pub using_tool: bool, pub released: bool,
    pub count: i32, pub id: i32,
    pub elapsed: f32, pub release_time: f32,
    pub site: V3,
    pub operator_eye: Eye,
    pub visitor: Walker,
}
impl Default for Exhibit {
    fn default() -> Self {
        Exhibit { impact: ImpactStudy::default(), ready: false, using_tool: false, released: false, count: 0, id: -1, elapsed: 0., release_time: -1.,
            site: V3::ZERO, operator_eye: Eye::default(), visitor: Walker::default() }
    }
}
impl Exhibit {
    pub fn has(shot: &str) -> bool { todo!() }
    pub fn outcrop(f: &mut FieldRun) -> Res<i32> { todo!() }
    pub fn start(&mut self, w: &mut World, shot: &str) -> Res { todo!() }
    pub fn animate(&mut self, w: &mut World, shot: &str, t: f32, dt: f32) -> Res<Eye> { todo!() }
}
