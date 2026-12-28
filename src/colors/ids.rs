use super::{Color, MixedColor, SpotColor};
use crate::collection::{handles, kinds, resolves_to};

/// The kind of a color.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ColorKind {
    /// A [`crate::colors::SpotColor`].
    Spot,
    /// A [`crate::colors::MixedColor`].
    Mixed,
}

handles! {
    /// A handle to a color of any kind.
    ColorId => [];

    /// A handle to a [`crate::colors::SpotColor`].
    SpotColorId => [ColorId];

    /// A handle to a [`crate::colors::MixedColor`].
    MixedColorId => [ColorId];
}

resolves_to! {
    ColorId: Color => Color, color => color;
    SpotColorId: Color => SpotColor, Color::Spot(color) => color;
    MixedColorId: Color => MixedColor, Color::Mixed(color) => color;
}

kinds! {
    Color => ColorId;
    SpotColor => SpotColorId;
    MixedColor => MixedColorId;
}
