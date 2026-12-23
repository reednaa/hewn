//! The games that can be played. Each has its own worlds and its own terms for
//! starting over. The laws of the world, from soil to blood, are the same in
//! all of them.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Mode { #[default] Survival, War }

impl Mode {
    pub const ALL: [Mode; 2] = [Mode::Survival, Mode::War];
    pub fn name(self) -> &'static str { match self { Mode::Survival => "Survival", Mode::War => "War" } }
    pub fn about(self) -> [&'static str; 2] {
        match self {
            Mode::Survival => ["A valley of your own.", "Gather, carve, build and last."],
            Mode::War => ["Fragile people, honest ballistics.", "Everything you hit stays hit."],
        }
    }
    pub fn named(name: &str) -> Option<Mode> { Self::ALL.into_iter().find(|m| m.name().eq_ignore_ascii_case(name)) }
    /// A world that lasts is worth a file. A battlefield is put back instead.
    pub fn kept(self) -> bool { self == Mode::Survival }
}

/// Everything the first screen can start.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Start {
    /// The world behind the first screen, or the one that was left for a war.
    #[default] Peace,
    /// The valley saved last.
    Continue,
    Range,
}
impl Start {
    pub const ALL: [Start; 3] = [Start::Peace, Start::Continue, Start::Range];
    pub fn mode(self) -> Mode { if self == Start::Range { Mode::War } else { Mode::Survival } }
    pub fn name(self) -> &'static str {
        match self { Start::Peace => "Play", Start::Continue => "Last saved valley", Start::Range => "Firing range" }
    }
    /// What each game offers, from the top.
    pub fn of(mode: Mode) -> impl Iterator<Item = Start> { Self::ALL.into_iter().filter(move |s| s.mode() == mode) }
}
