use crate::Transformable as _;
use crate::colors::ColorSet;
use crate::geo_referencing::{GeoRef, MapTransform};
use crate::objects::{MapObject, MapObjects, ObjectId};
use crate::parts::{MapPart, MapPartId, MapParts};
use crate::references::{Live, Reference, References as _};
use crate::symbols::SymbolSet;
use crate::templates::Templates;
use crate::view::View;
use crate::{Error, PositiveF64, Result, ValidationError};
use geo_types::Coord;
use std::num::NonZeroU32;

/// All objects are in map coordinates i.e given in mm of paper
/// relative the ref point with positive y towards the magnetic north
///
/// The Undo/Redo history and printer information is ignored
///
/// Every object is in one of [`Self::parts`]. Remove and merge parts through
/// the map, so their objects are removed or moved with them.
///
/// Cloning is cheap, as clones share their contents until changed. To undo,
/// keep a clone and go back to it.
#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Omap {
    /// Free-text notes embedded in the file.
    pub notes: String,
    /// Georeferencing information (scale, CRS, reference points).
    pub geo_referencing: GeoRef,
    /// The height between two contours in metres, if it is known. Only `.rsmap` files
    /// have it. Changing it does not change the contours.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub contour_interval: Option<PositiveF64>,
    /// The ordered set of colors used by symbols.
    pub color_set: ColorSet,
    /// The set of map symbols.
    pub symbol_set: SymbolSet,
    /// The parts (layers). A map always has at least one.
    pub parts: MapParts,
    /// The objects, each in one of the parts.
    pub objects: MapObjects,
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
            contour_interval: None,
            color_set: ColorSet::new(),
            symbol_set: SymbolSet::new("Custom"),
            parts: MapParts::new(),
            objects: MapObjects::new(),
            templates: Default::default(),
            view: Default::default(),
        }
    }

    /// Adds `object` to the current part, [`MapParts::current`].
    ///
    /// ```
    /// # use geo_types::Point;
    /// # use std::num::NonZeroU32;
    /// # use omap::{Omap, objects::PointObject};
    /// let mut map = Omap::new(NonZeroU32::new(15_000).expect("nonzero"));
    /// let id = map.add_object(PointObject::new(None, Point::new(1., 2.)));
    /// assert_eq!(map.objects.part_of(id), Some(map.parts.current()));
    /// ```
    pub fn add_object(&mut self, object: impl Into<MapObject>) -> ObjectId {
        self.objects.add(self.parts.current(), object)
    }

    /// Adds `object` to `part`.
    ///
    /// ```
    /// # use geo_types::Point;
    /// # use std::num::NonZeroU32;
    /// # use omap::{Omap, objects::PointObject, parts::MapPart};
    /// let mut map = Omap::new(NonZeroU32::new(15_000).expect("nonzero"));
    /// let part = map.parts.add(MapPart::new("Second"));
    /// let id = map
    ///     .add_object_to(part, PointObject::new(None, Point::new(1., 2.)))
    ///     .expect("the part is in the map");
    /// assert_eq!(map.objects.part_of(id), Some(part));
    /// ```
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotFound`] if `part` is not in this map, such as a handle
    /// to a removed part.
    pub fn add_object_to(
        &mut self,
        part: MapPartId,
        object: impl Into<MapObject>,
    ) -> Result<ObjectId> {
        if !self.parts.contains(part) {
            return Err(Error::NotFound);
        }
        Ok(self.objects.add(part, object))
    }

    /// Moves `id`'s object to `part`. The object keeps its handle, and its place
    /// among all objects.
    ///
    /// # Errors
    ///
    /// Changes nothing and returns [`Error::NotFound`] if `part` or `id` is
    /// not in this map.
    pub fn move_object(&mut self, id: ObjectId, part: MapPartId) -> Result<()> {
        self.move_objects([id], part)
    }

    /// Moves the objects of `ids` to `part`, as [`Self::move_object`] does: all of
    /// them or, on an error, none.
    ///
    /// # Errors
    ///
    /// Changes nothing and returns [`Error::NotFound`] if `part` or any of `ids`
    /// is not in this map.
    pub fn move_objects(
        &mut self,
        ids: impl IntoIterator<Item = ObjectId>,
        part: MapPartId,
    ) -> Result<()> {
        let ids: Vec<_> = ids.into_iter().collect();
        if !self.parts.contains(part) || ids.iter().any(|&id| !self.objects.contains(id)) {
            return Err(Error::NotFound);
        }
        for id in ids {
            self.objects.move_to(id, part);
        }
        Ok(())
    }

    /// Removes the part and its objects, and returns them. If it was current,
    /// the part before it becomes current, or the next one if it was first.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotFound`] if `id` is not a part of this map, or
    /// [`Error::LastPart`] if it is the only part.
    pub fn remove_part(&mut self, id: MapPartId) -> Result<(MapPart, Vec<MapObject>)> {
        let part = self.parts.remove(id)?;
        Ok((part, self.objects.remove_in(id)))
    }

    /// Moves the objects of `from` into `into`, then removes `from`. Object
    /// handles stay valid. If `from` was current, `into` becomes current. Merging a
    /// part into itself changes nothing.
    ///
    /// # Errors
    ///
    /// Changes nothing and returns [`Error::NotFound`] if either part is
    /// not a part of this map.
    pub fn merge_parts(&mut self, into: MapPartId, from: MapPartId) -> Result<()> {
        if !self.parts.contains(into) || !self.parts.contains(from) {
            return Err(Error::NotFound);
        }
        if into == from {
            return Ok(());
        }
        let was_current = self.parts.current() == from;
        self.objects.move_all(from, into);
        let _removed: MapPart = self.parts.remove(from)?;
        if was_current {
            self.parts.set_current(into)?;
        }
        Ok(())
    }

    /// Merges every part into the first, which becomes current, renamed to
    /// `new_name` if given. Object handles stay valid.
    pub fn merge_all_parts(&mut self, new_name: Option<String>) {
        let first = self.parts.first().id();
        for other in self.parts.iter().skip(1) {
            self.objects.move_all(other.id(), first);
        }
        self.parts.remove_all_but_first();
        if let Some(name) = new_name
            && let Some(part) = self.parts.get_mut(first)
        {
            part.name = name;
        }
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
        for object in self.objects.values_mut() {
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
        let mut objects = self.objects.clone();
        for object in objects.values_mut() {
            object.try_transform(&transform)?;
        }
        let mut templates = self.templates.clone();
        templates.try_transform(transform)?;

        self.objects = objects;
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

    /// Removes references to colors, symbols and parts that are not in the
    /// map, whether removed or from another map, and to those that changed to a
    /// kind that cannot be used there, as Mapper does:
    ///
    /// - a missing color becomes [`crate::colors::SymbolColor::NoColor`];
    /// - a missing symbol becomes `None`;
    /// - a missing mixed-color component is removed;
    /// - an object in a missing part is removed.
    ///
    /// Only values that change are copied. After this, [`Self::validate`] can
    /// only report a combined symbol that contains itself.
    pub fn prune_dangling_references(&mut self) {
        let live = Live::of(&self.color_set, &self.symbol_set);
        self.color_set.prune(&live);
        self.symbol_set.prune(&live);
        self.objects.remove_outside(&self.parts);
        self.objects.prune(&live);
    }

    /// Checks that the map can be written and read back: every object is in one
    /// of the map's parts, no color, symbol or object refers into another map's
    /// colors or symbols, and no combined symbol contains itself.
    ///
    /// A reference to a removed color or symbol passes, as does one to a symbol
    /// that changed to another kind. It is written as none. Clones count as the
    /// same map, so a reference to what was added to a clone only is one to
    /// something removed.
    ///
    /// # Errors
    ///
    /// Returns the first problem with the map location of the value holding
    /// it. [`Omap::prune_dangling_references`] fixes every one but a combined
    /// symbol that contains itself.
    pub fn validate(&self) -> Result<(), ValidationError> {
        let live = Live::of(&self.color_set, &self.symbol_set);
        for (color_index, color) in self.color_set.values().enumerate() {
            if color.first_foreign(&live).is_some() {
                return Err(ValidationError::ForeignColorComponent { color_index });
            }
        }
        for (symbol_index, symbol) in self.symbol_set.values().enumerate() {
            match symbol.first_foreign(&live) {
                Some(Reference::Color(..)) => {
                    return Err(ValidationError::ForeignSymbolColor { symbol_index });
                }
                Some(Reference::Symbol(..)) => {
                    return Err(ValidationError::ForeignSymbolReference { symbol_index });
                }
                None => (),
            }
        }
        if let Some(symbol_index) = self.symbol_set.first_cycle() {
            return Err(ValidationError::CombinedSymbolCycle { symbol_index });
        }
        for (object_index, placed) in self.objects.placed().enumerate() {
            if !self.parts.contains(placed.part) {
                return Err(ValidationError::ObjectInMissingPart { object_index });
            }
            if placed.object.first_foreign(&live).is_some() {
                return Err(ValidationError::ForeignObjectSymbol { object_index });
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
    use crate::colors::{Cmyk, ColorComponent, MixedColor, SpotColor, SymbolColor};
    use crate::objects::PointObject;
    use crate::symbols::{LineSymbol, PointSymbol, Symbol, TextSymbol};
    use crate::{Code, Error, UnitF64, ValidationError};

    fn point_positions(map: &Omap) -> Vec<Coord> {
        map.objects
            .values()
            .filter_map(|object| match object {
                crate::objects::MapObject::Point(point) => Some(point.geometry.0),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn try_transform_is_transactional() {
        let mut map = Omap::new(NonZeroU32::new(10_000).expect("the scale is nonzero"));
        map.add_object(PointObject::new(None, Point::new(1.0, 2.0)));
        map.add_object(PointObject::new(None, Point::new(10.0, 20.0)));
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
    }

    fn empty() -> Omap {
        Omap::new(NonZeroU32::new(10_000).expect("the scale is nonzero"))
    }

    fn dot() -> PointSymbol {
        PointSymbol::new(Code::new(1, 0, 0), "dot")
    }

    #[test]
    fn a_removed_symbol_is_valid_and_one_of_another_map_is_not() {
        let mut map = empty();
        let point = map.symbol_set.add(dot());
        let foreign = empty().symbol_set.add(dot());
        for symbol in [None, Some(point)] {
            map.add_object(PointObject::new(symbol, Point::new(1., 2.)));
        }
        assert_eq!(map.validate(), Ok(()));
        let _removed = map.symbol_set.remove(point);
        assert_eq!(map.validate(), Ok(()), "it is written as none");

        map.add_object(PointObject::new(Some(foreign), Point::new(1., 2.)));
        assert_eq!(
            map.validate(),
            Err(ValidationError::ForeignObjectSymbol { object_index: 2 })
        );
        map.prune_dangling_references();
        assert_eq!(map.validate(), Ok(()));
        assert!(map.objects.values().all(|object| object.symbol().is_none()));
    }

    #[test]
    fn symbols_and_colors_of_another_map_are_found() {
        let mut other = empty();
        let spot = SpotColor::new("Black", "K", Cmyk::default());
        let spot = other.color_set.add(spot);
        let frame = other.symbol_set.add(dot());
        let with_symbol = |symbol: Symbol| {
            let mut map = empty();
            map.symbol_set.add(symbol);
            map
        };

        let line = LineSymbol::new(Code::default(), "line");
        let map = with_symbol(line.with_color(SymbolColor::Color(spot.into())).into());
        let error = ValidationError::ForeignSymbolColor { symbol_index: 0 };
        assert_eq!(map.validate(), Err(error));

        let mut text = TextSymbol::new(Code::default(), "text");
        text.framing_symbol = Some(frame);
        let error = ValidationError::ForeignSymbolReference { symbol_index: 0 };
        assert_eq!(with_symbol(text.into()).validate(), Err(error));

        let mut map = empty();
        let component = ColorComponent {
            factor: UnitF64::one(),
            color: spot,
        };
        map.color_set.add(MixedColor::new("Grey", vec![component]));
        let error = ValidationError::ForeignColorComponent { color_index: 0 };
        assert_eq!(map.validate(), Err(error));
    }

    /// A missing reference becomes none, never whatever takes the place of what
    /// was removed.
    #[test]
    fn references_to_removed_values_are_valid_and_pruned() {
        let mut map = empty();
        let spot = SpotColor::new("spot", "spot", Cmyk::default());
        let spot = map.color_set.add(spot);
        let component = ColorComponent {
            factor: UnitF64::one(),
            color: spot,
        };
        let mixed = map.color_set.add(MixedColor::new("mixed", vec![component]));
        let frame = map.symbol_set.add(dot());
        let mut text = TextSymbol::new(Code::default(), "text");
        text.framing_symbol = Some(frame);
        let text = map.symbol_set.add(text);

        let _removed = map.color_set.remove(spot);
        let _removed = map.symbol_set.remove(frame);
        map.symbol_set.add(dot());
        assert_eq!(map.validate(), Ok(()));
        map.prune_dangling_references();

        let mixed = map.color_set.get(mixed).expect("is kept");
        assert_eq!(mixed.components, []);
        let text = map.symbol_set.get(text).expect("is kept");
        assert_eq!(text.framing_symbol, None);
    }
}
