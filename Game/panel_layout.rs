pub use crate::display::*;
pub use crate::workbench::*;

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Rect { pub x: f32, pub y: f32, pub w: f32, pub h: f32 }
#[inline(always)] pub const fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect { Rect { x, y, w, h } }
impl Rect {
    #[inline(always)] pub fn cx(&self) -> f32 { self.x + self.w * 0.5 }
    #[inline(always)] pub fn cy(&self) -> f32 { self.y + self.h * 0.5 }
    #[inline(always)] pub fn contains(&self, p: V2) -> bool {
        p.x >= self.x && p.y >= self.y && p.x < self.x + self.w && p.y < self.y + self.h
    }
    #[inline(always)] pub fn inset(&self, n: f32) -> Rect { rect(self.x + n, self.y + n, self.w - 2. * n, self.h - 2. * n) }
}

/// All clickable surfaces use the same logical rectangles for drawing and input.
pub struct PanelLayout;
impl PanelLayout {
    pub const WIDTH: f32 = Viewport::WIDTH;
    pub const HEIGHT: f32 = Viewport::HEIGHT;
    pub const PANEL: Rect = rect(106., 58., 1068., 604.);
    pub const CRAFT_BUTTON: Rect = rect(954., 574., 182., 55.);
    pub const CLOSE_BUTTON: Rect = rect(1066., 75., 86., 38.);
    pub const KIT_TAB: Rect = rect(129., 75., 132., 38.);
    pub const BOOK_TAB: Rect = rect(266., 75., 132., 38.);
    pub const WORK_TAB: Rect = rect(403., 75., 145., 38.);
    pub const STORAGE_TAB: Rect = rect(553., 75., 126., 38.);
    pub const NEW_BUTTON: Rect = rect(801., 75., 132., 38.);
    pub const SHARE_BUTTON: Rect = rect(939., 75., 121., 38.);
    pub const KIT_ENTRY: Rect = rect(450., 601., 178., 46.);
    pub const WORK_ENTRY: Rect = rect(638., 601., 190., 46.);
    pub const TRY_BUTTON: Rect = rect(795., 138., 78., 36.);
    pub fn site_tab(cart: bool) -> Rect { rect(if cart { 822. } else { 489. }, 139., 326., 42.) }
    pub fn site_action(i: i32) -> Rect {
        match i {
            0 => rect(489., 313., 659., 43.),
            5 => rect(933., 589., 215., 43.),
            6 => rect(489., 589., 215., 43.),
            _ => rect(489. + 333. * ((i - 1) % 2) as f32, (477 + 51 * ((i - 1) / 2)) as f32, 326., 43.),
        }
    }
    pub fn work_pager(next: bool) -> Rect { rect(if next { 425. } else { 129. }, 136., 39., 31.) }
    pub fn cell(i: i32, right: bool) -> Rect {
        rect((Self::left(right) + 68 * (i % 5)) as f32, (191 + 78 * (i / 5)) as f32, 63., 73.)
    }
    const fn left(right: bool) -> i32 { if right { 817 } else { 129 } }
    pub fn pack_cell(pack: &PackingLayout, at: i32, right: bool) -> Rect {
        let x = Self::left(right) as f32;
        let pitch = 335. / pack.cols as f32;
        if at < 0 { return rect(x + ((-at - 1) * 68) as f32, 447., 63., 51.); }
        rect(x + pitch * (at % pack.cols) as f32, 187. + pitch * (at / pack.cols) as f32, pitch, pitch)
    }
    pub fn pack_option(i: i32, right: bool) -> Rect { rect((Self::left(right) + 114 * i) as f32, 507., 107., 33.) }
    pub fn pager(next: bool, right: bool) -> Rect {
        rect((Self::left(right) + if next { 291 } else { 0 }) as f32, 510., 44., 31.)
    }
    pub fn quick(i: i32) -> Rect { rect(129. + 68. * i as f32, 579., 63., 59.) }
    pub const COMBINE_TOGGLE: Rect = rect(687., 75., 106., 38.);
    pub const PREVIEW_BOX: Rect = rect(498., 192., 640., 172.);
    pub fn part_cell(i: i32) -> Rect { rect(489. + 110. * i as f32, 457., 104., 67.) }
    pub const PREVIOUS_OBJECT: Rect = rect(489., 139., 43., 40.);
    pub const NEXT_OBJECT: Rect = rect(1109., 139., 43., 40.);
    pub const TURN_BUTTON: Rect = rect(489., 534., 83., 36.);
    pub const PARENT_BUTTON: Rect = rect(578., 534., 84., 36.);
    pub const MORE_BUTTON: Rect = rect(668., 534., 129., 36.);
    pub const UNLASH_BUTTON: Rect = rect(803., 534., 146., 36.);
    pub const PAIR_BUTTON: Rect = rect(955., 534., 197., 36.);
    pub const MAKE_BUTTON: Rect = rect(489., 588., 143., 50.);
    pub const PUT_BUTTON: Rect = rect(638., 588., 123., 50.);
    pub const PLACE_BUTTON: Rect = rect(767., 588., 151., 50.);
    pub const DROP_BUTTON: Rect = rect(924., 588., 110., 50.);
    pub const THROW_BUTTON: Rect = rect(1040., 588., 112., 50.);
    pub const STORE_BUTTON: Rect = rect(507., 325., 267., 44.);
    pub const STORE_ALL_BUTTON: Rect = rect(507., 375., 267., 40.);
    pub const DISMANTLE_BUTTON: Rect = rect(507., 594., 267., 43.);
    pub const SEARCH_BUTTON: Rect = rect(489., 140., 272., 38.);
    pub const PREVIOUS_LIST: Rect = rect(489., 602., 49., 36.);
    pub const NEXT_LIST: Rect = rect(712., 602., 49., 36.);
    pub fn recipe_cell(i: i32) -> Rect { rect(489., 187. + 51. * i as f32, 272., 46.) }
    pub const FOLLOW_BUTTON: Rect = rect(789., 591., 179., 47.);
    pub const EDIT_BUTTON: Rect = rect(975., 591., 177., 47.);
    pub const INCLUDE_BUTTON: Rect = rect(789., 543., 363., 38.);
    pub const PREVIEW_WORK: Rect = rect(work::Bench::X, work::Bench::Y, work::Bench::WIDTH, work::Bench::HEIGHT);
    pub fn role_cell(i: i32) -> Rect { rect(489. + 195. * i as f32, 185., 189., 63.) }
    pub fn supply_cell(i: i32) -> Rect { rect(489. + 55. * (i % 7) as f32, 185. + 62. * (i / 7) as f32, 50., 57.) }
    pub fn operation_cell(i: i32) -> Rect { rect(896. + 87. * (i % 3) as f32, 171. + 37. * (i / 3) as f32, 82., 32.) }
    pub const EFFORT_BAR: Rect = rect(896., 373., 256., 29.);
    pub const ADJUST_BUTTON: Rect = rect(896., 588., 256., 50.);
    pub const LEAVE_BUTTON: Rect = rect(896., 530., 256., 42.);
    pub const WORK_MORE: Rect = rect(129., 511., 335., 38.);
    pub const NEXT_RECIPE: Rect = rect(129., 555., 335., 38.);
    pub const GRIP_BUTTON: Rect = rect(896., 173., 125., 39.);
    pub const FLIP_BUTTON: Rect = rect(1027., 173., 125., 39.);
    pub fn minus(i: i32) -> Rect { rect(896., 222. + 39. * i as f32, 43., 31.) }
    pub fn plus(i: i32) -> Rect { rect(1109., 222. + 39. * i as f32, 43., 31.) }
    pub const SIZE_BUTTON: Rect = rect(896., 440., 125., 40.);
    pub const TOOL_SIZE_BUTTON: Rect = rect(1027., 440., 125., 40.);
    pub const LINK_BUTTON: Rect = rect(896., 489., 125., 40.);
    pub const LINK_TOOL_BUTTON: Rect = rect(1027., 489., 125., 40.);
    pub const MODEL_BUTTON: Rect = rect(129., 510., 164., 31.);
    pub const REAL_BUTTON: Rect = rect(299., 510., 165., 31.);
    pub const ADD_BUTTON: Rect = rect(129., 557., 164., 35.);
    pub const UNDO_BUTTON: Rect = rect(299., 557., 165., 35.);
    pub const LEARN_BUTTON: Rect = rect(129., 599., 164., 39.);
    pub const SAVE_BUTTON: Rect = rect(299., 599., 165., 39.);
    pub const AIM_BUTTON: Rect = rect(489., 491., 78., 31.);
    pub const ORBIT_BUTTON: Rect = rect(572., 491., 76., 31.);
    pub const RESET_BUTTON: Rect = rect(653., 491., 95., 31.);
    pub const ZOOM_OUT: Rect = rect(753., 491., 57., 31.);
    pub const ZOOM_IN: Rect = rect(815., 491., 58., 31.);
    pub const APPLY_BUTTON: Rect = rect(489., 590., 384., 48.);
    pub const SINGLE_BUTTON: Rect = rect(489., 590., 164., 48.);
    pub const REPEAT_BUTTON: Rect = rect(659., 590., 214., 48.);
    pub const MOTION_BUTTON: Rect = rect(489., 590., 164., 48.);
    pub const EQUIP_BUTTON: Rect = rect(659., 590., 214., 48.);
    pub const USE_BUTTON: Rect = rect(896., 511., 256., 37.);
    pub const RETURN_BUTTON: Rect = rect(896., 556., 256., 37.);
    pub const ANOTHER_BUTTON: Rect = rect(896., 600., 256., 38.);
    pub fn motion_choice(i: i32) -> Rect { rect(896., 175. + i as f32 * 58., 256., 50.) }
}
