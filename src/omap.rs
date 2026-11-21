use std::num::NonZeroU32;

#[cfg(all(feature = "geo_ref", feature = "xml"))]
use crate::geo_referencing::CrsType;
use crate::symbols::{PublicOrPrivateSymbol, Symbol, SymbolId};

use geo_types::Coord;

use crate::{
    colors::ColorSet,
    geo_referencing::{GeoRef, MapTransform},
    objects::MapObject,
    parts::MapPart,
    parts::MapParts,
    symbols::SymbolSet,
    templates::Templates,
    view::View,
    {Result, ValidationError},
};

/// A standard map bundled with the crate: its colors and symbols at its scale,
/// with one empty part.
#[cfg(feature = "xml")]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Standard {
    /// ISOM 2017-2 at `1:15_000`.
    Isom15000,
    /// ISOM 2017-2 at `1:10_000`.
    Isom10000,
    /// `ISSprOM` 2019-2 at `1:4_000`.
    Issprom4000,
}

#[cfg(feature = "xml")]
impl Standard {
    /// Every bundled standard.
    #[cfg(test)]
    const ALL: [Self; 3] = [Self::Isom15000, Self::Isom10000, Self::Issprom4000];

    /// The scale denominator the standard is drawn at.
    pub fn scale_denominator(self) -> NonZeroU32 {
        // Unwrapping a const is checked at compile time.
        const SCALE_15_000: NonZeroU32 = NonZeroU32::new(15_000).unwrap();
        const SCALE_10_000: NonZeroU32 = NonZeroU32::new(10_000).unwrap();
        const SCALE_4_000: NonZeroU32 = NonZeroU32::new(4_000).unwrap();
        match self {
            Self::Isom15000 => SCALE_15_000,
            Self::Isom10000 => SCALE_10_000,
            Self::Issprom4000 => SCALE_4_000,
        }
    }

    /// The bundled `.omap` file.
    fn bytes(self) -> &'static [u8] {
        match self {
            Self::Isom15000 => include_bytes!("default_maps/isom_15000.omap"),
            Self::Isom10000 => include_bytes!("default_maps/isom_10000.omap"),
            Self::Issprom4000 => include_bytes!("default_maps/issprom_4000.omap"),
        }
    }
}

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

    /// A map with the colors and symbols of `standard`, with local
    /// georeferencing.
    #[cfg(feature = "xml")]
    #[expect(
        clippy::expect_used,
        reason = "every bundled map is parsed by a test, so a failure is a crate bug"
    )]
    pub fn from_standard(standard: Standard) -> Self {
        crate::xml::read(standard.bytes()).expect("a bundled standard map parses")
    }

    /// A map with the colors and symbols of `standard`, georeferenced at
    /// `projected_ref_point` in `crs`, as in [`GeoRef::initialize`].
    ///
    /// # Errors
    ///
    /// Returns an error if the georeferencing cannot be initialized.
    #[cfg(all(feature = "geo_ref", feature = "xml"))]
    pub fn from_standard_georeferenced(
        standard: Standard,
        projected_ref_point: Coord,
        crs: CrsType,
        meters_above_sea: f64,
    ) -> Result<Self> {
        let geo_referencing = GeoRef::initialize(
            projected_ref_point,
            crs,
            meters_above_sea,
            standard.scale_denominator(),
        )?;
        Ok(Self {
            geo_referencing,
            ..Self::from_standard(standard)
        })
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
    /// A dangling symbol reference becomes `None`, which writes as the format's
    /// `-1`; a dangling color reference becomes
    /// [`crate::colors::SymbolColor::NoColor`]; and a dangling combined-symbol
    /// component or mixed-color component is dropped.
    ///
    /// Handles you already hold stay valid across this call — only the map's own
    /// references to removed values change. [`Omap::validate`] reports the
    /// references this removes.
    pub fn prune_dangling_references(&mut self) {
        let live = crate::prune::Live {
            symbols: self.symbol_set.ids().map(|id| id.0).collect(),
            colors: self.color_set.ids().map(|id| id.0).collect(),
        };

        use crate::prune::Prune as _;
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

    /// Validate references between objects, symbols, and colors.
    ///
    /// # Errors
    ///
    /// Returns the first invalid reference with its map location, or an error
    /// if a symbol cannot be borrowed during validation.
    pub fn validate(&self) -> Result<(), ValidationError> {
        for (symbol_index, symbol) in self.symbol_set.values().enumerate() {
            for color in symbol.colors(&self.symbol_set) {
                if !self.color_set.contains(color) {
                    return Err(ValidationError::DanglingSymbolColor { symbol_index });
                }
            }

            let components: Vec<Option<SymbolId>> = match symbol {
                Symbol::CombinedArea(combined) => combined
                    .components()
                    .map(|part| match part {
                        PublicOrPrivateSymbol::Public(id) => Some(SymbolId::from(*id)),
                        PublicOrPrivateSymbol::Private(_) => None,
                    })
                    .collect(),
                Symbol::CombinedLine(combined) => combined
                    .components()
                    .map(|part| match part {
                        PublicOrPrivateSymbol::Public(id) => Some(SymbolId::from(*id)),
                        PublicOrPrivateSymbol::Private(_) => None,
                    })
                    .collect(),
                _ => continue,
            };
            for (component_index, component) in components.into_iter().enumerate() {
                if let Some(component) = component
                    && !self.symbol_set.contains(component)
                {
                    return Err(ValidationError::DanglingCombinedComponent {
                        symbol_index,
                        component_index,
                    });
                }
            }
        }

        for (object_index, object) in self.iter_all_objects().enumerate() {
            if let Some(symbol) = object.symbol()
                && !self.symbol_set.contains(symbol)
            {
                return Err(ValidationError::DanglingObjectSymbol { object_index });
            }
        }
        Ok(())
    }
}

/// Reading and writing files. Not on wasm32-unknown-unknown, which has no
/// file system: there, read and write through a [`crate::format::Format`], such as
/// [`crate::xml::read`] and [`crate::xml::write`].
#[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
impl Omap {
    /// Reads the map at `path`, in the format its extension names; see
    /// [`crate::format`].
    ///
    /// # Errors
    ///
    /// Returns an error if no format claims the file's extension, the file
    /// cannot be opened, or it is not a valid file of its format.
    pub fn open(
        path: impl AsRef<std::path::Path>,
    ) -> std::result::Result<Self, crate::format::Error> {
        let path = path.as_ref();
        let format = format_for(path)?;
        let file = std::fs::File::open(path)?;
        format.read(&mut std::io::BufReader::new(file))
    }

    /// Write the map to a file at the given path, in the format its
    /// extension names; see [`crate::format`].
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
    ) -> std::result::Result<(), crate::format::Error> {
        let path = path.as_ref();
        let format = format_for(path)?;

        let parent = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| std::path::Path::new("."));
        let file_name = path.file_name().ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "OMAP output path must name a file",
            )
        })?;

        static SAVES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let save = SAVES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let mut temporary_name = file_name.to_os_string();
        temporary_name.push(format!(".omap-rs-{}-{save}.tmp", std::process::id()));
        let temporary_path = parent.join(temporary_name);

        let saved = self
            .write_to_disk(format, &temporary_path)
            .and_then(|()| Ok(std::fs::rename(&temporary_path, path)?));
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
    ) -> std::result::Result<(), crate::format::Error> {
        let mut writer = std::io::BufWriter::new(std::fs::File::create(path)?);
        format.write(self, &mut writer)?;
        let file = writer.into_inner().map_err(|error| error.into_error())?;
        file.sync_all()?;
        Ok(())
    }
}

/// The format that claims `path`'s extension.
#[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
fn format_for(
    path: &std::path::Path,
) -> std::result::Result<&'static dyn crate::format::Format, crate::format::Error> {
    crate::format::for_path(path).ok_or_else(|| {
        crate::format::Error::UnsupportedExtension(
            path.extension()
                .map(|extension| extension.to_string_lossy().into_owned())
                .unwrap_or_default(),
        )
    })
}

#[cfg(all(test, feature = "xml"))]
mod tests {
    use std::num::NonZeroU32;

    use geo_types::{Coord, Point};
    /// What a test returns: any error fails it.
    type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

    /// [`Omap::from_standard`] is infallible because this holds.
    #[test]
    fn every_standard_parses_at_its_scale() -> TestResult {
        for standard in Standard::ALL {
            let map = crate::xml::read(standard.bytes())?;
            assert_eq!(
                map.geo_referencing.scale_denominator,
                standard.scale_denominator(),
                "{standard:?} is drawn at its scale"
            );
            map.validate()
                .unwrap_or_else(|error| panic!("{standard:?} dangles: {error}"));
        }
        Ok(())
    }

    use super::{Omap, Standard};
    use crate::{Error, ValidationError, objects::PointObject};

    fn point_positions(map: &Omap) -> Vec<Coord> {
        map.iter_all_objects()
            .filter_map(|object| match object {
                crate::objects::MapObject::Point(point) => Some(point.geometry.0),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn try_transform_is_transactional() -> TestResult {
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
    fn validate_reports_the_dangling_object_location() -> TestResult {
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
    fn an_object_without_a_symbol_validates() -> TestResult {
        let mut map = Omap::new(NonZeroU32::new(10_000).ok_or(Error::ObjectError)?);
        let part = map.parts.get_mut(0).ok_or(Error::ObjectError)?;
        part.add_object(PointObject::new(None, Point::new(1.0, 2.0)));

        assert!(map.validate().is_ok());
        Ok(())
    }

    /// A dangling reference must prune to `None`, never to whatever value later
    /// takes the removed symbol's place.
    #[test]
    fn pruning_drops_references_to_removed_symbols() {
        let mut map = Omap::from_standard(Standard::Isom15000);
        let point = map
            .symbol_set
            .iter_point_symbols()
            .next()
            .map(|(id, _)| id)
            .expect("the default map contains a point symbol");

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

#[cfg(all(
    test,
    feature = "xml",
    not(all(target_family = "wasm", target_os = "unknown"))
))]
mod file_tests {
    use std::{fs, num::NonZeroU32, path::Path};

    use geo_types::Point;

    use super::{Omap, Standard};
    use crate::{Error, objects::PointObject};
    /// What a test returns: any error fails it.
    type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

    #[test]
    fn save_preserves_existing_file_when_serialization_fails() -> TestResult {
        let path = std::env::temp_dir().join(format!(
            "omap-rs-atomic-write-test-{}.omap",
            std::process::id(),
        ));
        fs::write(&path, b"previous map")?;

        let mut map = Omap::new(NonZeroU32::new(10_000).ok_or(Error::ObjectError)?);
        let part = map.parts.get_mut(0).ok_or(Error::ObjectError)?;
        part.add_object(PointObject::new(None, Point::new(3_000_000.0, 0.0)));

        let result = map.save(&path);
        assert!(
            matches!(
                result,
                Err(crate::format::Error::Xml(
                    crate::xml::Error::MapCoordOutOfBounds
                ))
            ),
            "the write error, not a cleanup error: {result:?}"
        );
        assert_eq!(fs::read(&path)?, b"previous map");
        assert!(!temporary_beside(&path)?, "the temporary is removed");
        fs::remove_file(path)?;
        Ok(())
    }

    /// Whether a temporary file [`Omap::save`] writes is left beside `path`,
    /// which is in the temporary directory.
    fn temporary_beside(path: &Path) -> TestResult<bool> {
        let prefix = format!("{}.omap-rs-", path.to_string_lossy());
        for entry in fs::read_dir(std::env::temp_dir())? {
            if entry?.path().to_string_lossy().starts_with(&prefix) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    #[test]
    fn save_replaces_the_file_and_leaves_no_temporary() -> TestResult {
        let path =
            std::env::temp_dir().join(format!("omap-rs-save-test-{}.omap", std::process::id()));
        fs::write(&path, b"previous map")?;
        let map = Omap::from_standard(Standard::Isom15000);

        map.save(&path)?;

        let read = Omap::open(&path)?;
        assert_eq!(read.symbol_set.len(), map.symbol_set.len());
        assert!(!temporary_beside(&path)?);
        fs::remove_file(path)?;
        Ok(())
    }
}
