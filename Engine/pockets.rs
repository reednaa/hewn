pub use crate::packing::*;
use crate::error::FastSet;

/// Slot positions are references, never additional owners. In particular,
/// choosing a specimen for a recipe must not shuffle the player's pack.
#[derive(Clone, Debug, Default)]
pub struct Pockets { pub packing: PackingLayout, pub slots: Vec<u64> }
impl Pockets {
    pub const COLUMNS: i32 = 5;
    pub const PAGE_SIZE: i32 = Self::COLUMNS * 4;
    pub fn pages(&self) -> i32 { max(1, (self.slots.len() as i32 + Self::PAGE_SIZE - 1) / Self::PAGE_SIZE) }
    pub fn at(&self, index: i32) -> u64 { self.slots.get(index as isize as usize).copied().unwrap_or(0) }
    pub fn locate(&self, id: u64) -> i32 {
        if id == 0 { return -1; }
        self.slots.iter().position(|&s| s == id).map_or(-1, |i| i as i32)
    }
    pub fn trim(&mut self) { while self.slots.last() == Some(&0) { self.slots.pop(); } }
    pub fn sync(&mut self, stock: &[ArtifactRef], hauled: Option<&ArtifactRef>) {
        let mut remaining: FastSet<u64> = stock.iter().chain(hauled).map(|a| a.id).collect();
        for id in &mut self.slots { if !remaining.remove(id) { *id = 0; } }
        let mut next = 0;
        for obj in stock.iter().chain(hauled) {
            if !remaining.remove(&obj.id) { continue; }
            while next < self.slots.len() && self.slots[next] != 0 { next += 1; }
            if next == self.slots.len() { self.slots.push(0); }
            self.slots[next] = obj.id;
            next += 1;
        }
        self.trim();
    }
    pub fn shift(&mut self, id: u64, destination: i32) -> bool {
        let from = self.locate(id);
        if from < 0 || destination < 0 || destination >= self.pages() * Self::PAGE_SIZE { return false; }
        if destination as usize >= self.slots.len() { self.slots.resize(destination as usize + 1, 0); }
        self.slots.swap(from as usize, destination as usize);
        self.trim();
        true
    }
}
