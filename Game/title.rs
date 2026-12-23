//! The first screen: a choice between the games, over the world that waits
//! behind it. A new game needs no more than an entry in `Mode`.
use crate::hud::*;
use crate::interface::*;
use crate::mode::*;
use crate::panel_art::*;
use palette::{CREAM, GOLD, MINT, MUTED, NIGHT, SLATE};
use Face::{Body, Book, Mono};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Title {
    pub pick: Start,
    /// Whether there is a saved valley to go back to.
    pub saved: bool,
}
impl Title {
    pub fn offers(&self, s: Start) -> bool { s != Start::Continue || self.saved }
    pub fn card(mode: Mode) -> Rect {
        let n = Mode::ALL.len() as f32;
        const GAP: f32 = 24.;
        let w = min(420., (1068. - GAP * (n - 1.)) / n);
        rect(640. - 0.5 * (n * (w + GAP) - GAP) + mode as i32 as f32 * (w + GAP), 238., w, 292.)
    }
    pub fn button(&self, s: Start) -> Rect {
        let c = Self::card(s.mode());
        let row = Start::of(s.mode()).filter(|&o| self.offers(o)).position(|o| o == s).unwrap_or(0);
        rect(c.x + 24., c.y + 148. + 58. * row as f32, c.w - 48., 46.)
    }
    pub fn at(&self, p: V2) -> Option<Start> { Start::ALL.into_iter().find(|&s| self.offers(s) && self.button(s).contains(p)) }
    /// Step through the offers of a game, or across to another game.
    pub fn step(&mut self, down: i32, across: i32) {
        let n = Mode::ALL.len() as i32;
        let mode = Mode::ALL[(self.pick.mode() as i32 + across).rem_euclid(n) as usize];
        let rows: Vec<Start> = Start::of(mode).filter(|&s| self.offers(s)).collect();
        let row = if across != 0 { 0 } else { rows.iter().position(|&s| s == self.pick).unwrap_or(0) as i32 };
        self.pick = rows[(row + down).rem_euclid(rows.len() as i32) as usize];
    }
}

impl HUD {
    pub(crate) fn first_screen(&mut self, ui: &Interface, title: &Title) {
        self.fill(rect(-5000., -5000., 10000., 10000.), 0x06171d, 0.52);
        self.label_in(640., 178., "Hewn", 74., CREAM, Book, 0.5);
        for mode in Mode::ALL {
            let (c, chosen) = (Title::card(mode), title.pick.mode() == mode);
            self.bevel_at(rect(c.x - 4., c.y + 6., c.w + 8., c.h + 3.), 10., NIGHT, 0.53);
            self.bevel(c, 8., if chosen { 0xa38453 } else { SLATE });
            self.bevel(c.inset(2.), 7., 0x122024);
            self.label_in(c.x + 26., c.y + 58., mode.name(), 38., CREAM, Book, 0.);
            for (i, line) in mode.about().into_iter().enumerate() {
                self.label_fit(c.x + 26., c.y + 92. + 25. * i as f32, line, 17., MUTED, Body, 0., c.w - 52.);
            }
            for s in Start::of(mode).filter(|&s| title.offers(s)) {
                self.button(ui, (title.button(s), s.name(), true, title.pick == s));
            }
        }
        // Why a choice could not be started, in place of how to choose.
        if !self.panel_message.is_empty() {
            let message = self.panel_message.clone();
            self.label_fit(640., 582., &message, 18., GOLD, Body, 0.5, 860.);
        } else { self.label_in(640., 580., "Arrows choose    ·    Return starts    ·    Esc goes back", 15., GOLD, Mono, 0.5); }
    }
    pub(crate) fn war_notes(&mut self, ui: &Interface) {
        self.title(ui, "Field notes", "The range is put back whenever you ask, from the first screen or the Game menu.");
        self.columns(&[
            ("W A S D", "Move. Hold Shift to run."),
            ("Space", "Jump."),
            ("Ctrl", "Crouch."),
            ("1  2  3  4  5", "Hands and four pinned items."),
            ("Click / E", "Use what you hold, or pick up."),
        ], &[
            ("I", "Open pack."),
            ("G", "Throw what you hold."),
            ("U", "Hide the interface."),
            ("H", "Close these notes."),
            ("Esc", "Release the mouse."),
        ]);
        self.label(143., 609., "Wounds are dressed from the First Aid menu.", 18., MINT);
        self.button(ui, (PanelLayout::CRAFT_BUTTON, "H   Close", true, true));
    }
}
