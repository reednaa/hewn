pub use crate::blueprint::*;
pub mod files {
    use super::*;
    pub use crate::blueprint::work::*;
    use crate::error::Res;
    use std::path::Path;
    pub const FILE_LIMIT: usize = 8 * 1024 * 1024;
    pub fn encode(b: &Book) -> Res<Vec<u8>> { todo!() }
    pub fn decode(data: &[u8]) -> Res<Book> { todo!() }
    pub fn read(path: &Path) -> Res<Book> { todo!() }
    pub fn write(path: &Path, b: &Book) -> Res { todo!() }
    /// Visit dependencies first. A conflicting child also forks its callers so
    /// every imported plan retains its meaning. A repeated import is idempotent.
    pub fn merged(local: Book, incoming: &Book) -> Res<Book> { todo!() }
}
