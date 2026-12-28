use crate::Transformable as _;
use crate::colors::ColorSet;
use crate::geo_referencing::{GeoRef, MapTransform};
use crate::objects::MapObject;
use crate::parts::{MapPart, MapParts};
use crate::references::{Live, Reference, References as _};
use crate::symbols::SymbolSet;
use crate::templates::Templates;
use crate::view::View;
use crate::{Result, ValidationError};
use geo_types::Coord;
use std::num::NonZeroU32;

/// All objects are in map coordinates i.e given in mm of paper
/// relative the ref point with positive y towards the magnetic north
///
/// The Undo/Redo history and printer information is ignored
#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Omap {
    /// Free-text notes embedded in the file.
    pub notes: String,
    /// Georeferencing information (scale, CRS, reference points).
    pub geo_referencing: GeoRef,
    /// The ordered set of colors used by symbols.
    pub color_set: ColorSet,
    /// The set of map symbols.
    pub symbol_set: SymbolSet,
    /// The map parts (layers) containing objects.
    pub parts: MapParts,
    /// Background templates attached to the map.
    pub templates: Templates,
    /// View settings (zoom, grid, visibility).
    pub view: View,
}

impl Omap {
    /// Create a new empty map
    pub fn new(scale_denominator: NonZeroU32) -> Self {
        Self {
            notes: Default::default(),
            geo_referencing: GeoRef::new(scale_denominator),
            color_set: ColorSet::new(),
            symbol_set: SymbolSet::new("Custom"),
            parts: MapParts::new_with_default_part(),
            templates: Default::default(),
            view: Default::default(),
        }
    }

    /// Iterate through all objects of every map part in a flat iterator.
    ///
    /// The whole-map counterpart of [`MapPart::iter_all_objects`]; parts are
    /// visited in order, objects within a part in no particular order.
    pub fn iter_all_objects(&self) -> impl Iterator<Item = &MapObject> {
        self.parts.iter().flat_map(MapPart::iter_all_objects)
    }

    /// Iterate mutably through all objects of every map part in a flat iterator.
    ///
    /// The whole-map counterpart of [`MapPart::iter_all_objects_mut`]; parts are
    /// visited in order, objects within a part in no particular order.
    pub fn iter_all_objects_mut(&mut self) -> impl Iterator<Item = &mut MapObject> {
        self.parts
            .iter_mut()
            .flat_map(MapPart::iter_all_objects_mut)
    }

    /// Transforms every object and non-georeferenced template.
    ///
    /// Symbols cannot be mirrored. If `transform` mirrors, the direction a point
    /// symbol faces and that of a fill pattern's rotation are, and text stays
    /// readable.
    pub fn transform<F>(&mut self, transform: F)
    where
        F: Fn(Coord) -> Coord,
    {
        for object in self.iter_all_objects_mut() {
            object.transform(&transform);
        }
        self.templates.transform(transform);
    }

    /// Transforms every object and non-georeferenced template, or nothing if
    /// any transform fails.
    ///
    /// # Errors
    ///
    /// Returns any error produced while transforming an object or template.
    pub fn try_transform<E, F>(&mut self, transform: F) -> Result<(), E>
    where
        F: Fn(Coord) -> Result<Coord, E>,
    {
        let mut parts = self.parts.clone();
        for part in &mut parts {
            for object in part.iter_all_objects_mut() {
                object.try_transform(&transform)?;
            }
        }
        let mut templates = self.templates.clone();
        templates.try_transform(transform)?;

        self.parts = parts;
        self.templates = templates;
        Ok(())
    }

    /// Changes the georeferencing to `new` and moves everything so it stays at
    /// the same place on the ground.
    ///
    /// Assigning to [`Self::geo_referencing`] directly keeps everything at the
    /// same place on paper instead. Without the `geo_ref` feature, both must
    /// use the same CRS.
    ///
    /// # Errors
    ///
    /// Returns an error if no transform exists between the two, or a
    /// coordinate cannot be transformed. The map is then unchanged.
    pub fn reproject(&mut self, new: GeoRef) -> Result<()> {
        let transform = MapTransform::transform_between(
            &self.geo_referencing.create_transform(),
            &new.create_transform(),
        )?;
        self.try_transform(transform)?;
        self.geo_referencing = new;
        Ok(())
    }

    /// Drop every reference to a symbol or color that is no longer in its set.
    ///
    /// A symbol reference becomes `None`. In a combined symbol, the component
    /// keeps its place. A color reference becomes
    /// [`crate::colors::SymbolColor::NoColor`], and a component of a mixed color
    /// is removed.
    ///
    /// Handles you already hold stay valid across this call — only the map's own
    /// references to removed values change. [`Omap::validate`] reports the
    /// references this removes, and a combined symbol that contains itself, which
    /// this leaves.
    pub fn prune_dangling_references(&mut self) {
        let live = Live::of(&self.color_set, &self.symbol_set);
        for color in self.color_set.values_mut() {
            color.prune(&live);
        }
        for symbol in self.symbol_set.values_mut() {
            symbol.prune(&live);
        }
        for object in self.iter_all_objects_mut() {
            object.prune(&live);
        }
    }

    /// Validate references between objects, symbols, and colors, and that no
    /// combined symbol contains itself.
    ///
    /// # Errors
    ///
    /// Returns where the first reference is that
    /// [`Self::prune_dangling_references`] would drop, or the first combined
    /// symbol that contains itself.
    pub fn validate(&self) -> Result<(), ValidationError> {
        let live = Live::of(&self.color_set, &self.symbol_set);
        for (color_index, color) in self.color_set.values().enumerate() {
            if color.dangling(&live).is_some() {
                return Err(ValidationError::DanglingColorComponent { color_index });
            }
        }
        for (symbol_index, symbol) in self.symbol_set.values().enumerate() {
            match symbol.dangling(&live) {
                Some(Reference::Color(_)) => {
                    return Err(ValidationError::DanglingSymbolColor { symbol_index });
                }
                Some(Reference::Symbol(_)) => {
                    return Err(ValidationError::DanglingSymbolReference { symbol_index });
                }
                None => (),
            }
        }
        if let Some(symbol_index) = self.symbol_set.first_cycle() {
            return Err(ValidationError::CombinedSymbolCycle { symbol_index });
        }
        for (object_index, object) in self.iter_all_objects().enumerate() {
            if object.dangling(&live).is_some() {
                return Err(ValidationError::DanglingObjectSymbol { object_index });
            }
        }
        Ok(())
    }
}

/// Reading and writing files. Not on wasm32-unknown-unknown, which has no
/// file system: there, read and write through a [`crate::format::Format`], such as
/// `omap::xml::Xml` with the `xml` feature.
#[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
impl Omap {
    /// Reads the map at `path`, in the format its extension names; see
    /// [`crate::format`]. What the map could not hold of the file is dropped
    /// silently; [`Self::open_with_warnings`] reports it.
    ///
    /// # Errors
    ///
    /// Returns an error if no format claims the file's extension, the file
    /// cannot be opened, or it is not a valid file of its format.
    pub fn open(path: impl AsRef<std::path::Path>) -> Result<Self, crate::format::Error> {
        Ok(Self::open_with_warnings(path)?.map)
    }

    /// Reads the map at `path` as [`Self::open`] does, with a warning for what
    /// it could not hold of the file.
    ///
    /// # Errors
    ///
    /// Returns the same errors as [`Self::open`].
    pub fn open_with_warnings(
        path: impl AsRef<std::path::Path>,
    ) -> Result<crate::format::Reading, crate::format::Error> {
        let path = path.as_ref();
        let format = format_for(path)?;
        let file = std::fs::File::open(path)?;
        format.read(&mut std::io::BufReader::new(file))
    }

    /// Write the map to a file at the given path, in the format its
    /// extension names; see [`crate::format`]. Returns a warning for what the
    /// file could not hold of the map.
    ///
    /// The map goes to a temporary file next to `path`, which is synced and
    /// then renamed over `path`. So `path` holds either the old map or the
    /// whole new one.
    ///
    /// # Errors
    ///
    /// Returns an error if no format claims the file's extension, or if
    /// writing or renaming fails. The temporary file is then removed.
    pub fn save(
        &self,
        path: impl AsRef<std::path::Path>,
    ) -> Result<Vec<crate::format::Warning>, crate::format::Error> {
        let path = path.as_ref();
        let format = format_for(path)?;

        static SAVES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let save = SAVES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        // A path with an extension has a file name.
        let mut temporary_name = path.file_name().unwrap_or_default().to_os_string();
        temporary_name.push(format!(".omap-rs-{}-{save}.tmp", std::process::id()));
        let temporary_path = path.with_file_name(temporary_name);

        let saved = self
            .write_to_disk(format, &temporary_path)
            .and_then(|warnings| {
                std::fs::rename(&temporary_path, path)?;
                Ok(warnings)
            });
        if saved.is_err() {
            let _cleanup = std::fs::remove_file(&temporary_path);
        }
        saved
    }

    /// Writes the map to a new file at `path` and syncs it to disk.
    fn write_to_disk(
        &self,
        format: &dyn crate::format::Format,
        path: &std::path::Path,
    ) -> Result<Vec<crate::format::Warning>, crate::format::Error> {
        let mut writer = std::io::BufWriter::new(std::fs::File::create(path)?);
        let warnings = format.write(self, &mut writer)?;
        let file = writer.into_inner().map_err(|error| error.into_error())?;
        file.sync_all()?;
        Ok(warnings)
    }
}

/// The format that claims `path`'s extension.
#[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
fn format_for(
    path: &std::path::Path,
) -> Result<&'static dyn crate::format::Format, crate::format::Error> {
    crate::format::for_path(path).ok_or_else(|| {
        crate::format::Error::UnsupportedExtension(
            path.extension()
                .map(|extension| extension.to_string_lossy().into_owned())
                .unwrap_or_default(),
        )
    })
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU32;

    use geo_types::{Coord, Point};

    use super::Omap;
    use crate::{Error, Result, ValidationError, objects::PointObject};

    fn point_positions(map: &Omap) -> Vec<Coord> {
        map.iter_all_objects()
            .filter_map(|object| match object {
                crate::objects::MapObject::Point(point) => Some(point.geometry.0),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn try_transform_is_transactional() -> Result<()> {
        let mut map = Omap::new(NonZeroU32::new(10_000).expect("the scale is nonzero"));
        let part = map.parts.get_mut(0).ok_or(Error::ObjectError)?;
        part.add_object(PointObject::new(None, Point::new(1.0, 2.0)));
        part.add_object(PointObject::new(None, Point::new(10.0, 20.0)));
        let before = point_positions(&map);

        let result = map.try_transform(|coord| {
            if coord.x > 5.0 {
                Err(Error::ObjectError)
            } else {
                Ok(Coord {
                    x: coord.x + 100.0,
                    y: coord.y,
                })
            }
        });

        assert!(matches!(result, Err(Error::ObjectError)));
        assert_eq!(point_positions(&map), before);
        Ok(())
    }

    #[test]
    fn validate_reports_the_dangling_object_location() -> Result<()> {
        let mut map = Omap::new(NonZeroU32::new(10_000).ok_or(Error::ObjectError)?);
        let point = map
            .symbol_set
            .add_point_symbol(crate::symbols::PointSymbol::new(
                crate::Code::new(1, 0, 0),
                "dot",
            ));

        let part = map.parts.get_mut(0).ok_or(Error::ObjectError)?;
        part.add_object(PointObject::new(Some(point), Point::new(1.0, 2.0)));
        assert!(map.validate().is_ok(), "a live handle must validate");

        let _removed = map.symbol_set.remove(point.into());
        assert!(
            matches!(
                map.validate(),
                Err(ValidationError::DanglingObjectSymbol { object_index: 0 })
            ),
            "a handle to a removed symbol must not validate"
        );
        Ok(())
    }

    #[test]
    fn an_object_without_a_symbol_validates() -> Result<()> {
        let mut map = Omap::new(NonZeroU32::new(10_000).ok_or(Error::ObjectError)?);
        let part = map.parts.get_mut(0).ok_or(Error::ObjectError)?;
        part.add_object(PointObject::new(None, Point::new(1.0, 2.0)));

        assert!(map.validate().is_ok());
        Ok(())
    }

    #[test]
    fn a_removed_framing_symbol_is_found_and_pruned() {
        let mut map = Omap::new(NonZeroU32::new(10_000).expect("the scale is nonzero"));
        let code = crate::Code::new(1, 0, 0);
        let frame = map
            .symbol_set
            .add_point_symbol(crate::symbols::PointSymbol::new(code, "frame"));
        let mut text = crate::symbols::TextSymbol::new(code, "text");
        text.framing_symbol = Some(frame);
        let text = map.symbol_set.add_text_symbol(text);
        assert!(map.validate().is_ok());

        let _removed = map.symbol_set.remove(frame.into());
        assert!(matches!(
            map.validate(),
            Err(ValidationError::DanglingSymbolReference { symbol_index: 0 })
        ));
        map.prune_dangling_references();
        assert!(map.validate().is_ok());
        let text = map.symbol_set.text_symbol(text).expect("is kept");
        assert_eq!(text.framing_symbol, None);
    }

    #[test]
    fn a_mixed_color_with_a_removed_component_is_found() -> Result<()> {
        use crate::colors::{Cmyk, ColorComponent, MixedColor, SpotColor, SpotColorId};
        let mut map = Omap::new(NonZeroU32::new(10_000).expect("the scale is nonzero"));
        let cmyk = Cmyk::new(0., 0., 0., 1.)?;
        let spot = map.color_set.push(SpotColor::new("spot", "spot", cmyk));
        let component = ColorComponent {
            factor: crate::UnitF64::one(),
            color: SpotColorId::try_from(map.color_set.get(spot).expect("was added"))?,
        };
        map.color_set
            .push(MixedColor::new("mixed", vec![component]));
        assert!(map.validate().is_ok());

        let _removed = map.color_set.remove(spot);
        assert!(matches!(
            map.validate(),
            Err(ValidationError::DanglingColorComponent { color_index: 0 })
        ));
        map.prune_dangling_references();
        assert!(map.validate().is_ok());
        Ok(())
    }

    /// A dangling reference must prune to `None`, never to whatever value later
    /// takes the removed symbol's place.
    #[test]
    fn pruning_drops_references_to_removed_symbols() {
        let mut map = Omap::new(NonZeroU32::new(10_000).expect("the scale is nonzero"));
        let point = map
            .symbol_set
            .add_point_symbol(crate::symbols::PointSymbol::new(
                crate::Code::new(1, 0, 0),
                "dot",
            ));

        let part = map
            .parts
            .get_mut(0)
            .expect("the default map has a first part");
        part.add_object(PointObject::new(Some(point), Point::new(1.0, 2.0)));

        let _removed = map.symbol_set.remove(point.into());
        assert!(map.validate().is_err(), "the object now dangles");

        map.prune_dangling_references();

        let object = map
            .iter_all_objects()
            .last()
            .expect("the added point object remains after pruning");
        assert_eq!(
            object.symbol(),
            None,
            "a dangling reference must prune to None"
        );
        assert!(map.validate().is_ok());
    }
}
