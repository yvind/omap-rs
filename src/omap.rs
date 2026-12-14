use std::io::{BufReader, Read, Write};
use std::num::NonZeroU32;

#[cfg(feature = "geo_ref")]
use crate::geo_referencing::CrsType;
use crate::symbols::{PublicOrPrivateSymbol, Symbol, SymbolId};

use geo_types::Coord;

use quick_xml::{
    Reader, Writer,
    events::{BytesEnd, Event},
};

use crate::{
    colors::ColorSet,
    format_info::{OmapVersion, XmlDeclaration},
    geo_referencing::{GeoRef, MapTransform},
    notes,
    objects::MapObject,
    parts::MapPart,
    parts::MapParts,
    symbols::SymbolSet,
    templates::Templates,
    view::View,
    {Error, Result, ValidationError},
};

const DEFAULT_ISOM_15000: &[u8] = include_bytes!("default_maps/isom_15000.omap");
const DEFAULT_ISOM_10000: &[u8] = include_bytes!("default_maps/isom_10000.omap");
const DEFAULT_ISSPROM_4000: &[u8] = include_bytes!("default_maps/issprom_4000.omap");

/// The scale denominators the bundled default maps are drawn at.
/// Unwrap on consts is compile time
#[cfg(feature = "geo_ref")]
const SCALE_15_000: NonZeroU32 = NonZeroU32::new(15_000).unwrap();
#[cfg(feature = "geo_ref")]
const SCALE_10_000: NonZeroU32 = NonZeroU32::new(10_000).unwrap();
#[cfg(feature = "geo_ref")]
const SCALE_4_000: NonZeroU32 = NonZeroU32::new(4_000).unwrap();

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
    /// Create a new georeferenced `1:15_000` map with a complete ISOM symbolset and color order
    ///
    /// # Errors
    ///
    /// Returns an error if georeferencing cannot be initialized or the
    /// embedded default map cannot be parsed.
    #[cfg(feature = "geo_ref")]
    pub fn default_15_000_geo_referenced(
        projected_ref_point: Coord,
        crs: CrsType,
        meters_above_sea: f64,
    ) -> Result<Self> {
        let geo_ref = GeoRef::initialize(projected_ref_point, crs, meters_above_sea, SCALE_15_000)?;
        let mut omap = Self::read(DEFAULT_ISOM_15000)?;
        omap.geo_referencing = geo_ref;
        Ok(omap)
    }

    /// Create a new georeferenced `1:10_000` map with a complete ISOM symbolset and color order
    ///
    /// # Errors
    ///
    /// Returns an error if georeferencing cannot be initialized or the
    /// embedded default map cannot be parsed.
    #[cfg(feature = "geo_ref")]
    pub fn default_10_000_geo_referenced(
        projected_ref_point: Coord,
        crs: CrsType,
        meters_above_sea: f64,
    ) -> Result<Self> {
        let geo_ref = GeoRef::initialize(projected_ref_point, crs, meters_above_sea, SCALE_10_000)?;
        let mut omap = Self::read(DEFAULT_ISOM_10000)?;
        omap.geo_referencing = geo_ref;
        Ok(omap)
    }

    /// Create a new georeferenced `1:4_000` map with a complete `ISSprOM` symbolset and color order
    ///
    /// # Errors
    ///
    /// Returns an error if georeferencing cannot be initialized or the
    /// embedded default map cannot be parsed.
    #[cfg(feature = "geo_ref")]
    pub fn default_4_000_geo_referenced(
        projected_ref_point: Coord,
        crs: CrsType,
        meters_above_sea: f64,
    ) -> Result<Self> {
        let geo_ref = GeoRef::initialize(projected_ref_point, crs, meters_above_sea, SCALE_4_000)?;
        let mut omap = Self::read(DEFAULT_ISSPROM_4000)?;
        omap.geo_referencing = geo_ref;
        Ok(omap)
    }

    /// Create a new `1:15_000` map with a complete ISOM symbolset and color order
    ///
    /// # Errors
    ///
    /// Returns an error if the embedded default map cannot be parsed.
    pub fn default_15_000() -> Result<Self> {
        Self::read(DEFAULT_ISOM_15000)
    }

    /// Create a new `1:10_000` map with a complete ISOM symbolset and color order
    ///
    /// # Errors
    ///
    /// Returns an error if the embedded default map cannot be parsed.
    pub fn default_10_000() -> Result<Self> {
        Self::read(DEFAULT_ISOM_10000)
    }

    /// Create a new `1:4_000` map with a complete `ISSprOM` symbolset and color order
    ///
    /// # Errors
    ///
    /// Returns an error if the embedded default map cannot be parsed.
    pub fn default_4_000() -> Result<Self> {
        Self::read(DEFAULT_ISSPROM_4000)
    }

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

    /// Construct an [`Omap`] from anything that implements [`Read`]
    ///
    /// Parsing is intentionally permissive for some sections.
    /// This function falls back to sensible defaults
    /// for `notes`, `templates`, or `view`
    /// if those sections cannot be parsed
    ///
    /// `barrier`s, `undo` and `redo` sections of the file are ignored
    ///
    /// The core sections `georeferencing`, `colors`, `symbols`, and `parts`
    /// must still parse successfully or else loading fails.
    ///
    /// # Errors
    ///
    /// Returns an error if `georeferencing`, `colors`, `symbols` or `parts`
    /// cannot be parsed.
    pub fn read(reader: impl Read) -> Result<Self> {
        let mut reader = Reader::from_reader(BufReader::new(reader));
        reader.config_mut().expand_empty_elements = true;

        let mut georef = None;
        let mut colors = None;
        let mut symbols = None;
        let mut parts = None;

        let mut notes = String::new();
        let mut templates = Templates::default();
        let mut view = View::default();

        let mut xml_buf = Vec::new();
        loop {
            match reader.read_event_into(&mut xml_buf)? {
                Event::Decl(dec) => XmlDeclaration::parse(dec)?,
                Event::Start(bytes_start) => match bytes_start.local_name().as_ref() {
                    "map" => OmapVersion::parse(&bytes_start)?,
                    "notes" => notes = notes::parse(&mut reader).unwrap_or_default(),
                    "georeferencing" => georef = Some(GeoRef::parse(&mut reader, &bytes_start)?),
                    "colors" => colors = Some(ColorSet::parse(&mut reader, &bytes_start)?),
                    "symbols" => {
                        if let Some(colors) = &colors {
                            symbols = Some(SymbolSet::parse(&mut reader, &bytes_start, colors)?);
                        } else {
                            return Err(Error::SectionOutOfOrder {
                                section: crate::OmapSection::Symbols,
                                required_before: crate::OmapSection::Colors,
                            });
                        }
                    }
                    "parts" => {
                        if let Some(symbols) = &symbols {
                            parts = Some(MapParts::parse(&mut reader, symbols)?);
                        } else {
                            return Err(Error::SectionOutOfOrder {
                                section: crate::OmapSection::Parts,
                                required_before: crate::OmapSection::Symbols,
                            });
                        }
                    }
                    "templates" => {
                        templates = Templates::parse(&mut reader, &bytes_start).unwrap_or_default();
                    }
                    "view" => {
                        view = View::parse(&mut reader, &bytes_start, &mut templates)
                            .unwrap_or_default();
                    }
                    _ => (),
                },
                Event::End(bytes_end) => {
                    if bytes_end.local_name().as_ref() == "map" {
                        break;
                    }
                }
                Event::Eof => break,
                _ => (),
            }
        }

        Ok(Self {
            notes,
            geo_referencing: georef.ok_or(Error::MissingRequiredSection(
                crate::OmapSection::Georeferencing,
            ))?,
            color_set: colors.ok_or(Error::MissingRequiredSection(crate::OmapSection::Colors))?,
            symbol_set: symbols
                .ok_or(Error::MissingRequiredSection(crate::OmapSection::Symbols))?,
            parts: parts.ok_or(Error::MissingRequiredSection(crate::OmapSection::Parts))?,
            templates,
            view,
        })
    }

    /// Write the map to anything that implements [`Write`]
    ///
    /// Symbols are written in the order the symbol set holds them. Call
    /// [`crate::symbols::SymbolSet::sort`] first to write them by
    /// [`crate::Code`].
    ///
    /// # Errors
    ///
    /// Returns an error if any of the map data cannot be serialized.
    pub fn write(&self, writer: impl Write) -> Result<()> {
        let mut writer = Writer::new(writer);

        XmlDeclaration::write(&mut writer)?;
        writer.get_mut().write_all(b"\n".as_slice())?;
        OmapVersion::write(&mut writer)?;
        writer.get_mut().write_all(b"\n".as_slice())?;

        notes::write(self.notes.as_str(), &mut writer)?;
        writer.get_mut().write_all(b"\n".as_slice())?;

        self.geo_referencing.write(&mut writer)?;
        writer.get_mut().write_all(b"\n".as_slice())?;

        // write colors
        self.color_set.write(&mut writer)?;
        writer.get_mut().write_all(b"\n".as_slice())?;
        // write symbols
        self.symbol_set.write(&mut writer, &self.color_set)?;
        writer.get_mut().write_all(b"\n".as_slice())?;
        // write objects
        self.parts.write(&mut writer, &self.symbol_set)?;
        writer.get_mut().write_all(b"\n".as_slice())?;
        // write templates
        let vis = self.templates.write(&mut writer)?;
        writer.get_mut().write_all(b"\n".as_slice())?;
        // write view
        self.view.write(&mut writer, vis)?;
        writer.get_mut().write_all(b"\n".as_slice())?;
        // write eof
        writer.write_event(Event::End(BytesEnd::new("map")))?;
        writer.get_mut().flush()?;
        Ok(())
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

    /// Transform every object and non-georeferenced template in the map.
    ///
    /// Use this after changing the georeferencing
    /// to keep objects and non-georeferenced templates at the same real-world
    /// positions. Obtain the transform with
    /// [`MapTransform::transform_between`].
    pub fn transform<F>(&mut self, transform: F)
    where
        F: Fn(Coord) -> Coord,
    {
        for object in self.iter_all_objects_mut() {
            object.transform(&transform);
        }
        self.templates.transform(transform);
    }

    /// Try to transform every object and non-georeferenced template in the map.
    ///
    /// Use this after changing the georeferencing to keep objects and
    /// non-georeferenced templates at the same real-world positions. The map is
    /// unchanged on failure.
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

    /// Compute the transform between two [`MapTransform`]s and apply it
    /// to every object and non-georeferenced template. This is a convenience
    /// wrapper around [`MapTransform::transform_between`] + [`Omap::try_transform`].
    ///
    /// # Errors
    ///
    /// Returns an error if the transforms cannot be related or a coordinate
    /// cannot be transformed. The map is unchanged on failure.
    pub fn try_transform_between(&mut self, old: &MapTransform, new: &MapTransform) -> Result<()> {
        let transform = MapTransform::transform_between(old, new)?;
        self.try_transform(transform)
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
/// file system: there, use [`Omap::read`] and [`Omap::write`].
#[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
impl Omap {
    /// Reads the map at `path`, as [`Self::read`] does.
    ///
    /// # Errors
    ///
    /// Returns an error if the file cannot be opened or read.
    pub fn open(path: impl AsRef<std::path::Path>) -> Result<Self> {
        Self::read(std::fs::File::open(path)?)
    }

    /// Write the map to an `.omap` file at the given path.
    ///
    /// The map goes to a temporary file next to `path`, which is synced and
    /// then renamed over `path`. So `path` holds either the old map or the
    /// whole new one.
    ///
    /// # Errors
    ///
    /// Returns an error if writing or renaming fails. The temporary file is
    /// then removed.
    pub fn save(&self, path: impl AsRef<std::path::Path>) -> Result<()> {
        let path = path.as_ref();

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
            .write_to_disk(&temporary_path)
            .and_then(|()| Ok(std::fs::rename(&temporary_path, path)?));
        if saved.is_err() {
            let _cleanup = std::fs::remove_file(&temporary_path);
        }
        saved
    }

    /// Writes the map to a new file at `path` and syncs it to disk.
    fn write_to_disk(&self, path: &std::path::Path) -> Result<()> {
        let mut writer = std::io::BufWriter::new(std::fs::File::create(path)?);
        self.write(&mut writer)?;
        let file = writer.into_inner().map_err(|error| error.into_error())?;
        file.sync_all()?;
        Ok(())
    }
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

    /// A dangling reference must prune to `None`, never to whatever value later
    /// takes the removed symbol's place.
    #[test]
    fn pruning_drops_references_to_removed_symbols() -> Result<()> {
        let mut map = Omap::read(super::DEFAULT_ISOM_15000)?;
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
        Ok(())
    }
}

#[cfg(all(test, not(all(target_family = "wasm", target_os = "unknown"))))]
mod file_tests {
    use std::{fs, num::NonZeroU32, path::Path};

    use geo_types::Point;

    use super::Omap;
    use crate::{Error, Result, objects::PointObject};

    #[test]
    fn save_preserves_existing_file_when_serialization_fails() -> Result<()> {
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
            matches!(result, Err(Error::MapCoordOutOfBounds)),
            "the write error, not a cleanup error: {result:?}"
        );
        assert_eq!(fs::read(&path)?, b"previous map");
        assert!(!temporary_beside(&path)?, "the temporary is removed");
        fs::remove_file(path)?;
        Ok(())
    }

    /// Whether a temporary file [`Omap::save`] writes is left beside `path`,
    /// which is in the temporary directory.
    fn temporary_beside(path: &Path) -> Result<bool> {
        let prefix = format!("{}.omap-rs-", path.to_string_lossy());
        for entry in fs::read_dir(std::env::temp_dir())? {
            if entry?.path().to_string_lossy().starts_with(&prefix) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    #[test]
    fn save_replaces_the_file_and_leaves_no_temporary() -> Result<()> {
        let path =
            std::env::temp_dir().join(format!("omap-rs-save-test-{}.omap", std::process::id()));
        fs::write(&path, b"previous map")?;
        let map = Omap::read(super::DEFAULT_ISOM_15000)?;

        map.save(&path)?;

        let read = Omap::open(&path)?;
        assert_eq!(read.symbol_set.len(), map.symbol_set.len());
        assert!(!temporary_beside(&path)?);
        fs::remove_file(path)?;
        Ok(())
    }
}
