//! What reading or writing a map file could not carry over exactly.

use crate::Code;

/// Declares [`Issue`], where each kind is documented by its own message.
macro_rules! issues {
    ($($kind:ident: $message:literal,)*) => {
        /// What could not be carried over exactly.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, thiserror::Error)]
        #[non_exhaustive]
        pub enum Issue {
            $(
                #[doc = $message]
                #[error($message)]
                $kind,
            )*
        }
    };
}

issues! {
    RgbOfColors: "OCAD does not store RGB values, so they are calculated from CMYK",
    UnknownBlendMode: "unknown blend mode, read as normal",
    MultipliedColors: "Mapper cannot multiply colors, so they were written as normal colors",
    OutsideFile: "damaged file: an entry points outside the file and was skipped",
    CutSetting: "damaged file: a color or setting is incomplete",
    LocalOffset: "the extra local coordinate offset was ignored",
    UnknownCrs: "unknown coordinate reference system, read as local",
    UnlocatedReferencePoint: "the latitude and longitude of the reference point could not be calculated and are set to 0",
    GridInPixels: "OCAD does not support a grid in screen pixels, so its spacing was set to 500 m",
    GridShape: "OCAD only supports square grids without offset or rotation",
    ScaleFactors: "OCAD does not support scale factors in the georeferencing, so real-world coordinates are less accurate far from the paper origin",
    OriginRounded: "the real-world coordinates of the paper origin were rounded to whole metres",
    CrsWithoutGridCode: "OCAD does not support the coordinate reference system, so the map was written with paper coordinates",
    TemplateAnglesDiffer: "a background map has two different angles, so their average is used",
    TemplatesInFront: "OCAD draws all background maps behind the map, so templates in front were moved behind",
    GeoreferencedTemplate: "OCAD places a georeferenced template by the georeferencing of the map",
    TemplateShear: "template shear and pass points are not supported",
    EncryptedObject: "skipped because of encryption",
    CourseSettingData: "course setting data is not supported",
    DatabaseLinks: "database links are not supported",
    GraphicObjects: "graphic, image and layout objects are read without a symbol, so their colors and line widths are lost",
    UnknownObjectType: "unknown object type, skipped",
    ObjectWithoutGeometry: "no geometry, skipped",
    TextCoordinates: "unexpected text coordinates, only the first is used",
    MapParts: "OCAD does not support map parts, so the objects of all parts were written together",
    HiddenObjects: "hiding single objects is not supported, so hidden objects became visible",
    ObjectTags: "object tags other than `OCAD_import_layer` are not supported",
    BoxTextAlignment: "OCAD always aligns box text to the top of its box",
    PatternOrigins: "origins of area patterns are not supported",
    ObjectOfEmptySymbol: "skipped because the symbol is empty",
    CornerAndDashPoints: "a point in OCAD cannot be both a corner point and a dash point, so some were written only as corner points",
    FixedPatterns: "OCAD rotates all patterns with the area, also those that should not rotate",
    NoGeometry: "lines, areas and texts without geometry were skipped",
    LongText: "the text is too long for OCAD and was cut",
    SymbolNumberOutOfRange: "the symbol number is out of range",
    BorderNamesItself: "the area uses itself as border, so the border was skipped",
    UnlikeHatches: "a hatch that differs from the first was removed",
    MoreThanTwoHatches: "OCAD supports at most two hatches, the others were removed",
    IrregularityOver100: "points stray by more than 100 %, which was reduced to 100 %",
    HatchOffset: "hatch offsets are not supported",
    StructureOffsets: "point pattern offsets are not supported",
    MoreThanOneStructure: "OCAD supports only one point pattern per area, the others were removed",
    DoubleLineBackground: "the background color of double lines is not supported",
    UnknownLineStyle: "unknown line style, read as bevel joins and flat caps",
    DashesWithoutLength: "the dashes have no length and were ignored",
    UnknownShrinking: "unknown shrinking mode, so the symbols are drawn at full size",
    EndGap: "the end gap of the dash pattern is approximate",
    UnknownFramingLineStyle: "unknown framing line style",
    MinimumSize: "OCAD does not support a minimum length or area",
    LineCapsAndJoins: "OCAD does not support the line's caps and joins, so bevel joins and flat caps were used",
    FramingCapsAndJoins: "OCAD does not support the framing's caps and joins, so bevel joins and flat caps were used",
    DashGroupSize: "OCAD only supports groups of two dashes, so other groups were written as pairs",
    MidSymbolsOnDashGroups: "mid symbols on dash groups were moved to the gaps between them",
    OuterDashesWithMidSymbols: "the length of the first and last dashes was ignored because of the mid symbols on the dashes",
    BorderedLineCapsAndJoins: "OCAD lines with borders always have flat caps and miter joins",
    BorderShift: "the border shift was changed to half the border width",
    DashedRightBorder: "OCAD cannot dash only the right border, so the left one was dashed too",
    BorderDashesDiffer: "OCAD uses the same dashes for a line and its borders",
    DashGroupsWithBorders: "dash groups and shorter outer dashes are not supported on lines with borders",
    MidSymbolsWithBorders: "mid symbols do not follow the dashes on lines with borders",
    DashSymbolLeftOutAtEnds: "OCAD does not draw the dash symbol at the line ends",
    DashSymbolDrawnAtEnds: "OCAD also draws the dash symbol at the line ends",
    DashSymbolScaled: "OCAD always scales the dash symbol at corners",
    SwitchedOffSymbols: "point symbols that are switched off are not supported, so they were removed",
    MidSymbolCountWhenClosed: "OCAD uses the same minimum number of mid symbols for open and closed lines",
    UnknownElementType: "unknown element type, skipped",
    ElementCapsAndJoins: "OCAD does not support the caps and joins of a line element, so the nearest style was used",
    NestedElements: "the rotation and elements of a nested point symbol are not supported",
    ElementLineStyle: "dashes, borders, symbols and offsets of line elements are not supported",
    ElementAreaPatterns: "patterns of area elements are not supported",
    UnknownRectangleJoin: "unknown line style, read as round joins",
    LongUnnumberedText: "the text in unnumbered cells was cut to 3 bytes",
    UnknownTextAlignment: "unknown vertical alignment, read as baseline",
    UnknownTextFraming: "unknown text framing, ignored",
    UnknownFramingJoin: "unknown join of the framing line, read as miter",
    Underline: "underlined text is not supported",
    Kerning: "kerning is not supported",
    LongFontName: "the font name was cut to 31 bytes",
    JustifiedTextAlignment: "OCAD can only justify text aligned to the bottom, so it was aligned to the left",
    BottomAlignedText: "text aligned to the bottom was aligned to the baseline",
    ColorlessText: "text without a usable color was written in registration black",
    FramingAlongPath: "OCAD cannot frame text along a path with a rectangle or a point symbol",
    LineBelowAlongPath: "OCAD does not support a line below text along a path",
    MoreThan32Tabs: "OCAD supports at most 32 tabs, the others were removed",
    LongSymbolName: "the name was cut to 63 characters",
    SymbolNumberZero: "OCAD does not support symbol number 0, so the symbol got a new number",
    LongSymbolCode: "the code is too long for OCAD and was shortened",
    SameSymbolNumber: "another symbol has the same number, so this one got a new number",
    SymbolDescriptions: "OCAD does not support symbol descriptions",
    HelperSymbols: "OCAD does not support helper symbols, so they were written as normal symbols",
    UnreadableIcon: "the custom icon could not be read, so it was drawn from the symbol",
    CombinedSymbolBrokenDown: "the combined symbol and its objects were split into one symbol per part",
    TextObjectAlongPath: "Mapper does not support text along a path, so it was written as straight text",
    JustifiedText: "Mapper cannot justify text, so it was aligned to the left",
    CombinedLineReadAsArea: "Mapper tells combined lines and areas apart by their parts, and no part of this one is a line, so it and its objects are read back as areas",
    CombinedAreaReadAsLine: "Mapper tells combined lines and areas apart by their parts, and all parts of this one are lines, so it and its objects are read back as lines",
    LineWithoutSymbol: "Mapper tells lines and areas apart by their symbol, so lines without one are read back as areas",
    VirtualGaps: "Mapper does not support virtual gaps, so the lines are drawn without them",
    SingleVertexMarks: "Mapper does not distinguish corner points and dash points, so both were written as dash points",
    RectangleSymbol: "Mapper does not support rectangle symbols, so it was written as a line symbol",
    RectangleGrid: "Mapper does not support grids in rectangles",
    IrregularPattern: "Mapper does not support irregular patterns, so it was made regular",
    TextSymbolAlongPath: "Mapper does not support line text symbols, so it was written as a normal text symbol",
    FontWeight: "Mapper only supports normal and bold text, so the font weight was rounded",
    WordSpacing: "Mapper does not support word spacing",
    TextIndents: "Mapper does not support text indents",
    RectangleFraming: "Mapper does not support framing text with a rectangle",
    FramingJoin: "Mapper only supports miter joins for text framing",
    FramingSymbol: "Mapper does not support framing text with a point symbol",
    SecondMidSymbol: "Mapper does not support a second mid symbol",
    OuterDashes: "Mapper only supports full or half dashes at the line ends, so their length was changed",
    ShrinkingSymbols: "Mapper cannot shrink symbols along a line, so they are drawn at full size",
    UnusedTextAlignment: "the text alignment was ignored because no object uses the symbol",
    OutOfRange: "a value is outside the range OCAD supports, so the nearest possible value was used",
    LengthTooShort: "a length is shorter than the 0.01 mm precision of OCAD, so it was written as 0",
    OffsetsBesideMainLine: "OCAD only shortens and shrinks the main line, not its framing and double line",
    OpenPathClosed: "OCAD always closes paths that start and end at the same point",
    ContourInterval: "the format has no place for the contour interval, so it was left out",
    OpenArea: "the outline of the area is open, so it was closed with a gap",
    MissingSymbol: "the symbol is not in the file or is of another kind, so the object has none",
    MissingPart: "the map part is not in the file, so the object was put in the first part",
    MissingReferences: "a color or symbol uses one that is not in the file, so it was left out",
    SameObjectTwice: "the object is in the file twice, as can happen in a merge, so both were kept",
}

/// Something a file format and the map model could not exchange exactly.
///
/// Reading and writing never fail on these: they skip or approximate the
/// feature and report it here, so the caller can decide whether the result is
/// good enough.
#[derive(Debug, Clone, PartialEq, Eq, Hash, thiserror::Error)]
#[non_exhaustive]
pub enum Warning {
    /// The file refers to a color number it does not define. The reference
    /// reads as no color.
    #[error("color number {0} is not defined; using no color")]
    UnknownColor(i32),
    /// The file refers to a symbol number it does not define. The reference
    /// reads as no symbol.
    #[error("symbol number {0} is not defined; using no symbol")]
    UnknownSymbol(i32),
    /// A symbol of a type the map model has no counterpart for was skipped.
    #[error("symbol {code}: type {symbol_type} is not supported; skipped")]
    UnsupportedSymbolType {
        /// The symbol's code.
        code: Code,
        /// The file's symbol type value.
        symbol_type: u8,
    },
    /// Part of a symbol's definition was dropped or approximated.
    #[error("symbol {code}: {issue}")]
    Symbol {
        /// The symbol's code.
        code: Code,
        /// What was lost.
        issue: Issue,
    },
    /// Objects were dropped or changed, all in the same way.
    #[error("{}: {issue}", objects(*.first_index, *.count))]
    Object {
        /// The position of the first of them among the objects of the map, or
        /// among those of the file that are not deleted.
        first_index: usize,
        /// How many there are.
        count: usize,
        /// What was lost.
        issue: Issue,
    },
    /// Something about the map as a whole was dropped or approximated.
    #[error("{0}")]
    Map(Issue),
}

/// Names `count` objects by the first of them.
fn objects(first_index: usize, count: usize) -> String {
    match count {
        0 | 1 => format!("object {first_index}"),
        _ => format!("object {first_index} and {} more", count - 1),
    }
}

/// The warnings collected while reading or writing one map, each only once.
#[cfg(any(feature = "ocd", feature = "xml", feature = "rsmap"))]
#[derive(Debug, Default)]
pub(crate) struct Warnings {
    warnings: indexmap::IndexSet<Warning>,
    /// How many objects have each issue. Their warnings do not count them yet.
    #[cfg(any(feature = "ocd", feature = "rsmap"))]
    object_counts: std::collections::HashMap<Issue, usize>,
}

#[cfg(any(feature = "ocd", feature = "xml", feature = "rsmap"))]
impl Warnings {
    pub(crate) fn add(&mut self, warning: Warning) {
        self.warnings.insert(warning);
    }

    pub(crate) fn map(&mut self, issue: Issue) {
        self.add(Warning::Map(issue));
    }

    #[cfg(any(feature = "ocd", feature = "xml"))]
    pub(crate) fn symbol(&mut self, code: Code, issue: Issue) {
        self.add(Warning::Symbol { code, issue });
    }

    #[cfg(not(any(feature = "ocd", feature = "rsmap")))]
    pub(crate) fn into_vec(self) -> Vec<Warning> {
        self.warnings.into_iter().collect()
    }
}

#[cfg(any(feature = "ocd", feature = "rsmap"))]
impl Warnings {
    /// Report `issue` of the object at `index`, together with that of any other
    /// object.
    pub(crate) fn object(&mut self, index: usize, issue: Issue) {
        let count = self.object_counts.entry(issue).or_default();
        *count += 1;
        if *count == 1 {
            self.add(Warning::Object {
                first_index: index,
                count: 1,
                issue,
            });
        }
    }

    pub(crate) fn into_vec(self) -> Vec<Warning> {
        let mut warnings: Vec<_> = self.warnings.into_iter().collect();
        for warning in &mut warnings {
            if let Warning::Object { count, issue, .. } = warning {
                *count = self.object_counts[issue];
            }
        }
        warnings
    }
}
