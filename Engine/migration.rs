//! Import preferences and portable recipes from earlier installations.
use crate::{blueprint::work::Design, session::Options};
use std::path::{Path, PathBuf};

pub const PREFERENCES: &str = "game.subw.prototype";
pub const RECIPES: &str = "subwrecipes";

pub fn previous_root(options: &mut Options, base: &Path) {
    if options.save_root.parent() == Some(&base.join("Hewn")) {
        options.previous_recipe_root = base.join("Subw").join(options.save_root.file_name().unwrap_or_default());
    }
}

pub fn recipe_path(options: &Options, current: &Path) -> PathBuf {
    if current.exists() { return current.into(); }
    let previous = current.with_extension(RECIPES);
    if !options.previous_recipe_root.as_os_str().is_empty() && !previous.exists()
        && let Ok(tail) = previous.strip_prefix(&options.save_root) { return options.previous_recipe_root.join(tail); }
    previous
}

pub fn recipe_author(format: &str, d: &mut Design) {
    // The author participates in conflict detection. Keep old field
    // guides identical to their built-in counterparts during import.
    if format == RECIPES && d.author == "Subw" && (d.id.starts_with("field.") || d.id == "examples.latch") { d.author = "Hewn".into(); }
}
