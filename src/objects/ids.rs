use super::MapObject;

/// The kind of a map object.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ObjectKind {
    /// A [`super::PointObject`].
    Point,
    /// A [`super::LineObject`].
    Line,
    /// An [`super::AreaObject`].
    Area,
    /// A [`super::TextObject`].
    Text,
    /// A [`super::RectangleObject`].
    Rectangle,
}

impl MapObject {
    /// The kind of this object.
    pub fn kind(&self) -> ObjectKind {
        match self {
            Self::Point(_) => ObjectKind::Point,
            Self::Line(_) => ObjectKind::Line,
            Self::Area(_) => ObjectKind::Area,
            Self::Text(_) => ObjectKind::Text,
            Self::Rectangle(_) => ObjectKind::Rectangle,
        }
    }
}
