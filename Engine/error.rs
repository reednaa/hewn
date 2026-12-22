use std::collections::{HashMap, HashSet};
use std::fmt;
use std::hash::{BuildHasherDefault, Hasher};

/// A message that can be shown to the player.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error(pub String);
pub type Res<T = ()> = Result<T, Error>;
impl Error { pub fn new(text: impl Into<String>) -> Error { Error(text.into()) } }
impl fmt::Display for Error { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str(&self.0) } }
impl std::error::Error for Error {}
impl From<std::io::Error> for Error { fn from(e: std::io::Error) -> Error { Error(e.to_string()) } }

/// Return early with a formatted `Error`.
#[macro_export]
macro_rules! fail { ($($t:tt)*) => { return Err($crate::error::Error(format!($($t)*))) }; }
pub use crate::fail;

/// Multiplicative hashing for small integer keys. Material addresses and
/// identities are not attacker controlled.
#[derive(Clone, Copy, Default)]
pub struct FastHasher(u64);
impl Hasher for FastHasher {
    #[inline] fn finish(&self) -> u64 { self.0 ^ (self.0 >> 32) }
    #[inline] fn write(&mut self, bytes: &[u8]) { for &b in bytes { self.write_u64(b as u64); } }
    #[inline] fn write_u8(&mut self, v: u8) { self.write_u64(v as u64) }
    #[inline] fn write_u32(&mut self, v: u32) { self.write_u64(v as u64) }
    #[inline] fn write_i32(&mut self, v: i32) { self.write_u64(v as u32 as u64) }
    #[inline] fn write_usize(&mut self, v: usize) { self.write_u64(v as u64) }
    #[inline] fn write_u64(&mut self, v: u64) { self.0 = (self.0.rotate_left(5) ^ v).wrapping_mul(0x517cc1b727220a95); }
}
pub type FastMap<K, V> = HashMap<K, V, BuildHasherDefault<FastHasher>>;
pub type FastSet<K> = HashSet<K, BuildHasherDefault<FastHasher>>;
