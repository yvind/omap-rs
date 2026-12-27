use crate::{
    NonNegativeF64, Transformable,
    objects::{BezierPath, BezierSegment, ObjectMetadata},
    symbols::TextSymbolId,
    utils::LocalTransform,
};
use geo_types::Coord;

/// The geometry of a text object, which is either a single anchor or a wrap box.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum TextGeometry {
    /// A single anchor point.
    SingleAnchor(Coord),
    /// A rectangular bounding box for wrapped text.
    WrapBox(WrapBox),
    /// A path the text runs along, from its start to its end. Boxed to keep the
    /// others small.
    Path(Box<BezierPath>),
}

impl TextGeometry {
    /// Get a shared reference to the anchor coordinate. Text along a path has
    /// none.
    pub fn anchor_coord(&self) -> Option<&Coord> {
        match self {
            Self::SingleAnchor(coord) => Some(coord),
            Self::WrapBox(wrap_box) => Some(&wrap_box.anchor),
            Self::Path(_) => None,
        }
    }

    /// Get a mutable reference to the anchor coordinate. Text along a path has
    /// none.
    pub fn anchor_coord_mut(&mut self) -> Option<&mut Coord> {
        match self {
            Self::SingleAnchor(coord) => Some(coord),
            Self::WrapBox(wrap_box) => Some(&mut wrap_box.anchor),
            Self::Path(_) => None,
        }
    }

    /// Whether this is a path without any segments.
    pub fn is_empty(&self) -> bool {
        matches!(self, Self::Path(path) if path.is_empty())
    }
}

/// A rectangular bounding box for wrapped text.
#[derive(Debug, Clone, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct WrapBox {
    /// The anchor (origin) coordinate of the box.
    pub anchor: Coord,
    /// Width of the text box in mm
    pub width: NonNegativeF64,
    /// Height of the text box in mm
    pub height: NonNegativeF64,
}

/// Horizontal text alignment.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum HorizontalAlign {
    /// Align to the left.
    Left = 0,
    /// Centre horizontally.
    #[default]
    HCenter = 1,
    /// Align to the right.
    Right = 2,
    /// Stretch the spaces so that every line but the last of a paragraph fills
    /// the width of the box. Text along a path fills all of it.
    Justified = 3,
}

impl HorizontalAlign {
    /// The alignment on the other side of the anchor.
    fn mirrored(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::HCenter => Self::HCenter,
            Self::Right => Self::Left,
            Self::Justified => Self::Justified,
        }
    }
}

/// Vertical text alignment.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum VerticalAlign {
    /// Align to the text baseline.
    Baseline = 0,
    /// Align to the top.
    Top = 1,
    /// Centre vertically.
    #[default]
    VCenter = 2,
    /// Align to the bottom.
    Bottom = 3,
}

impl VerticalAlign {
    /// The alignment on the other side of the anchor. Nothing hangs from the
    /// baseline, so text above it comes to hang from its top.
    fn mirrored(self) -> Self {
        match self {
            Self::Baseline | Self::Bottom => Self::Top,
            Self::Top => Self::Bottom,
            Self::VCenter => Self::VCenter,
        }
    }
}

/// A text object placed on the map.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct TextObject {
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "ObjectMetadata::is_empty")
    )]
    /// The tags of the object, and what else few objects have.
    pub metadata: ObjectMetadata,
    /// Weak reference to the text symbol used to render this object.
    pub symbol: Option<TextSymbolId>,
    /// Where the object is, in mm of paper.
    pub geometry: TextGeometry,
    /// The text content.
    pub text: String,
    /// Horizontal alignment.
    pub h_align: HorizontalAlign,
    /// Vertical alignment.
    pub v_align: VerticalAlign,
    /// Rotation of the text in radians. Has no effect on text along a path.
    pub rotation: f64,
}

impl TextObject {
    /// A text object.
    pub fn new(
        symbol: Option<TextSymbolId>,
        geometry: TextGeometry,
        text: impl Into<String>,
    ) -> Self {
        Self {
            metadata: ObjectMetadata::default(),
            symbol,
            geometry,
            text: text.into(),
            h_align: HorizontalAlign::default(),
            v_align: VerticalAlign::default(),
            rotation: 0.0,
        }
    }

    /// Turns the text with a transform around its anchor. If mirrored, it runs
    /// along the mirrored line, but not upside down if it was not before, and its
    /// alignment changes to keep it on the mirrored side.
    fn turn(&mut self, local: &LocalTransform) {
        let before = self.rotation;
        self.rotation = local.rotate(before);
        if !local.is_mirrored() {
            return;
        }
        // Which way is up: by the sine if the text is vertical, so that its
        // cosine is only a rounding error.
        let is_turned = if before.cos().abs() > 1e-9 {
            self.rotation.cos() * before.cos() < 0.
        } else {
            self.rotation.sin() * before.sin() < 0.
        };
        if is_turned {
            self.rotation += std::f64::consts::PI;
            self.v_align = self.v_align.mirrored();
        } else {
            self.h_align = self.h_align.mirrored();
        }
    }
}

impl Transformable for TextObject {
    fn try_transform<E>(&mut self, transform: impl Fn(Coord) -> Result<Coord, E>) -> Result<(), E> {
        match &mut self.geometry {
            TextGeometry::SingleAnchor(anchor) | TextGeometry::WrapBox(WrapBox { anchor, .. }) => {
                let local = LocalTransform::try_at(*anchor, transform)?;
                *anchor = local.position;
                self.turn(&local);
            }
            TextGeometry::Path(path) => {
                let Some(start) = path.geometry().segments().next().map(BezierSegment::start)
                else {
                    return Ok(());
                };
                let local = LocalTransform::try_at(start, &transform)?;
                path.try_transform(transform)?;
                // The text still runs from start to end, with its other side to
                // the path.
                if local.is_mirrored() {
                    self.v_align = self.v_align.mirrored();
                }
            }
        }
        Ok(())
    }
}
