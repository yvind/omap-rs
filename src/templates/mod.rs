mod template;
mod template_transform;

pub use template::{
    GdalTemplate, ImageTemplate, MapTemplate, OgrTemplate, Template, TemplateCommon, TrackTemplate,
    VectorGeoreferencing,
};
pub use template_transform::{Matrix3x3, PassPoint, TemplateTransform, TemplateTransformations};

use geo_types::Coord;

use crate::{NonNegativeF64, Result, Transformable, view::TemplateVisibility};

/// Default display settings for newly added templates.
#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct TemplateDefaults {
    /// Whether to use metres-per-pixel (instead of DPI).
    pub use_meters_per_pixel: bool,
    /// Metres per pixel when `use_meters_per_pixel` is true.
    pub meters_per_pixel: NonNegativeF64,
    /// Dots per inch when `use_meters_per_pixel` is false.
    pub dpi: NonNegativeF64,
    /// The map scale used for templates.
    pub scale: u32,
}

impl Default for TemplateDefaults {
    fn default() -> Self {
        Self {
            use_meters_per_pixel: true,
            meters_per_pixel: NonNegativeF64::default(),
            dpi: NonNegativeF64::default(),
            scale: 0,
        }
    }
}

/// A template entry pairing a template with its visibility settings.
#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct TemplateEntry {
    /// The template data.
    pub template: Template,
    /// The visibility settings for this template.
    pub visibility: TemplateVisibility,
}

/// All templates attached to the map, plus default display settings.
#[derive(Debug, Default, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Templates {
    /// The templates behind the map, ordered back-to-front.
    pub behind: Vec<TemplateEntry>,
    /// The templates in front of the map, ordered back-to-front.
    pub in_front: Vec<TemplateEntry>,
    /// Default rendering parameters shown in the template setup dialog.
    pub defaults: TemplateDefaults,
}

impl Templates {
    /// Every template, ordered back-to-front.
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &TemplateEntry> {
        self.behind.iter().chain(&self.in_front)
    }

    /// Every template, ordered back-to-front, to change.
    pub fn iter_mut(&mut self) -> impl DoubleEndedIterator<Item = &mut TemplateEntry> {
        self.behind.iter_mut().chain(&mut self.in_front)
    }
}

/// Georeferenced templates are left where they are.
impl Transformable for Templates {
    fn try_transform<E>(&mut self, transform: impl Fn(Coord) -> Result<Coord, E>) -> Result<(), E> {
        self.iter_mut()
            .try_for_each(|entry| entry.template.try_transform(&transform))
    }
}
