#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
#[repr(u8)]
pub enum Cue { Pickup, Drop, Twist, Knock, Chop, Stone, Build, Door, Twang, Impact, Footstep, Gravel, Swish, Fall }
