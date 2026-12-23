//! Gas that can be seen: flame, smoke, steam and dust. A cloud is a volume in
//! the world which scatters light and gives light off. The simulation says
//! what the gas is. `Shaders/Gas.metal` draws it.
use crate::math::*;

/// Outline of a cloud within its half axes.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[repr(u32)]
pub enum Form { #[default] Ball, Drum, Box }

/// Colours are linear. Light and extinction are per metre of gas.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C)]
pub struct Cloud {
    /// Centre. `w` is the `Form`. A drum stands along `y`.
    pub origin: V4,
    /// Half axes, at right angles. `w`: how far the edge fades in, 0 to 1.
    pub x: V4,
    /// `w`: how uneven the gas is, 0 to 1.
    pub y: V4,
    /// `w`: whirls per metre.
    pub z: V4,
    /// Colour that the gas scatters, and its extinction.
    pub body: V4,
    /// Light that the gas gives off.
    pub glow: V4,
    /// Centre and radius of a ball of flame inside the cloud. No ball at 0.
    pub flame: V4,
    /// Light and extinction of the gas behind the flame front.
    pub burnt: V4,
    /// Light of the front itself, and its thickness in metres.
    pub front: V4,
    /// Gas with dot(n, p) > w isn't drawn. A zero normal draws all of it.
    pub cut: V4,
    /// How far the whirls have drifted through the cloud, in metres, and a
    /// seed. They move with the centre by themselves. Gas churns as it drifts.
    pub drift: V4,
}
const _: () = assert!(size_of::<Cloud>() == 176);
impl Cloud {
    pub fn new(form: Form, at: V3, x: V3, y: V3, z: V3) -> Cloud {
        let v = |p: V3, w: f32| v4(p.x, p.y, p.z, w);
        Cloud { origin: v(at, f32::from_bits(form as u32)), x: v(x, 0.), y: v(y, 0.), z: v(z, 8.), ..Cloud::default() }
    }
    pub fn ball(at: V3, r: f32) -> Cloud { Cloud::new(Form::Ball, at, X * r, Y * r, Z * r) }
}

/// Gases that look right in daylight, at the scale of an engine or a workshop.
/// Colour and extinction for `body`. Extinction falls as the gas spreads.
pub const SMOKE: V4 = v4(0.60, 0.61, 0.64, 18.);
pub const STEAM: V4 = v4(0.96, 0.97, 0.99, 26.);
/// Petrol drops in air, before they burn.
pub const MIST: V4 = v4(0.86, 0.90, 0.94, 2.2);
/// For `burnt`: gas that has burnt with enough air, and with too little.
pub const BURNT: V4 = v4(1.7, 1.1, 1.6, 0.4);
pub const RICH: V4 = v4(8., 5.4, 0.7, 6.);
/// For `front`: a thin blue flame. Light times thickness is what one sees.
pub const FRONT: V4 = v4(26., 60., 190., 0.0016);

/// Light from a hot thing nearby. It fades with the square of the distance.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Glow {
    pub at: V3,
    /// Size of the source, so that light stays finite beside it.
    pub radius: f32,
    /// Linear intensity.
    pub color: V3,
    /// Shines only into the half space that this points to. Zero shines all round.
    pub toward: V3,
}
