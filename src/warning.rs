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
    RgbOfColors: "OCAD has no RGB for colors; it is converted from their CMYK",
    UnknownBlendMode: "a color blends with those below it in an unknown way; it covers them",
    MultipliedColors: "Mapper cannot multiply a color with those below it; such colors were written as covering them",
    OutsideFile: "the file is damaged: it lists something outside the file, which was skipped",
    CutSetting: "the file is damaged: a color or setting ends too early",
    LocalOffset: "an additional local coordinate offset was ignored",
    UnknownCrs: "the coordinate reference system is not known; read as local",
    UnlocatedReferencePoint: "the reference point's latitude and longitude could not be computed; left at 0, 0",
    GridInPixels: "OCAD has no grid in pixels of the screen; its spacing was set to 500 m",
    GridShape: "OCAD's grid is square, without an offset or a rotation of its own",
    ScaleFactors: "the georeferencing's scale factors are not supported; real-world positions shift the more, the farther they are from the paper origin",
    OriginRounded: "the paper origin's real-world coordinates were rounded to whole metres",
    CrsWithoutGridCode: "the coordinate reference system has no OCAD grid code; written as paper coordinates",
    TemplateAnglesDiffer: "a background map's two angles differ; their average is used",
    TemplatesInFront: "OCAD draws every background map behind the map; templates in front were moved behind",
    GeoreferencedTemplate: "a georeferenced template is placed by the map's georeferencing in OCAD",
    TemplateShear: "a template's shear and pass points are not supported",
    EncryptedObject: "the object is encrypted and was skipped",
    CourseSettingData: "the course setting data attached to objects is not supported",
    DatabaseLinks: "the database links of objects are not supported",
    BorderGaps: "a double line cannot lack a border along a part of it; the borders left out are drawn",
    LineGaps: "gaps made in single lines and borders of areas are not supported; they are drawn closed",
    GraphicObjects: "graphic, image and layout objects are read without a symbol; their own colors and line widths are lost",
    UnknownObjectType: "the object is of an unknown type and was skipped",
    ObjectWithoutGeometry: "the object has no geometry and was skipped",
    TextCoordinates: "the text's coordinates are not a known layout; using the first",
    MapParts: "OCAD has no map parts; the objects of every part were written together",
    ObjectTags: "object tags are not supported",
    BoxTextAlignment: "OCAD aligns box text to the top of its box; other box text moved there",
    PatternOrigins: "the origins of area patterns are not supported",
    ObjectOfEmptySymbol: "the object's symbol draws nothing in OCAD; skipped",
    CornerAndDashPoints: "a point is either a corner point or a dash point in OCAD; those that are both on a dashed line with a dash symbol were written as corner points",
    FixedPatterns: "every pattern of an area turns with it in OCAD, also those that should not",
    NoGeometry: "lines, areas and texts without any geometry were left out",
    LongText: "the text is longer than OCAD holds and was cut",
    SymbolNumberOutOfRange: "the symbol number is out of range",
    BorderNamesItself: "the border names the area itself and was skipped",
    UnlikeHatches: "a hatch unlike the first was dropped",
    MoreThanTwoHatches: "hatches beyond two were dropped",
    HatchOffset: "a hatch's offset was dropped",
    StructureOffsets: "a structure's offsets were dropped",
    MoreThanOneStructure: "structures beyond the first were dropped",
    DoubleLineBackground: "the double line's background color is not supported",
    UnknownLineStyle: "an unknown line style was read as bevel joins and flat caps",
    DashesWithoutLength: "the dash pattern has no dash length and was not read",
    UnknownShrinking: "symbols decrease along the line in an unknown way; they are drawn at full size",
    EndGap: "the dash pattern's end gap was approximated",
    UnknownFramingLineStyle: "the framing line style is not supported",
    MinimumSize: "OCAD has no least length or area of the objects of a symbol; it was left out",
    LineCapsAndJoins: "the line's caps and joins have no OCAD style; written as bevel joins and flat caps",
    FramingCapsAndJoins: "the framing's caps and joins have no OCAD style; written as bevel joins and flat caps",
    DashGroupSize: "dash groups other than pairs were written as pairs",
    MidSymbolsOnDashGroups: "mid symbols on groups of dashes were moved to the gaps between them",
    OuterDashesWithMidSymbols: "the length of the first and last dashes was dropped, as mid symbols are centered in the dashes",
    BorderedLineCapsAndJoins: "a line with borders was written with flat caps and miter joins",
    BorderShift: "a border's shift was written as half its width",
    DashedRightBorder: "a dashed right border alone was written with the left one dashed too",
    BorderDashesDiffer: "the dashes of a line and its borders differ; all were written alike",
    DashGroupsWithBorders: "groups of dashes and shorter outer dashes were dropped from a line with borders",
    MidSymbolsWithBorders: "mid symbols on a dashed line with borders do not follow its dashes",
    DashSymbolLeftOutAtEnds: "the dash symbol is left out at the line ends in OCAD",
    DashSymbolDrawnAtEnds: "the dash symbol is drawn at the line ends too in OCAD",
    DashSymbolScaled: "OCAD always scales the dash symbol at corners",
    ReplacedSwitchedOffSymbol: "a point symbol that is switched off was left out, as another is on in its place",
    MidSymbolCountWhenClosed: "the least number of mid symbols is the same for closed and open lines in OCAD",
    UnknownElementType: "an element of an unknown type was skipped",
    ElementCapsAndJoins: "an element line's caps and joins have no OCAD style; the nearest was used",
    NestedElements: "an embedded point symbol's own rotation and elements were dropped",
    ElementLineStyle: "an element line's dashes, borders, symbols and offsets were dropped",
    ElementAreaPatterns: "an element area's patterns were dropped",
    UnknownRectangleJoin: "an unknown line style was read as round joins",
    LongUnnumberedText: "the text in unnumbered cells is longer than the 3 bytes OCAD holds; it was cut",
    UnknownTextAlignment: "an unknown vertical alignment is read as baseline",
    UnknownTextFraming: "an unknown framing of text was skipped",
    UnknownFramingJoin: "an unknown join of the framing line was read as mitered",
    Underline: "underlined text is not supported",
    Kerning: "kerning is not supported",
    LongFontName: "the font name is longer than the 31 bytes OCAD holds; it was cut",
    JustifiedTextAlignment: "justified text that is not aligned to its bottom was aligned to the left",
    BottomAlignedText: "text aligned to its bottom was aligned to its baseline",
    ColorlessText: "text in no color, or in one the file cannot hold, was written in registration black",
    FramingAlongPath: "text along a path cannot be framed by a rectangle or a point symbol in OCAD",
    LineBelowAlongPath: "text along a path has no line below it in OCAD",
    MoreThan32Tabs: "tabs beyond 32 were dropped",
    LongSymbolName: "the name is longer than the 63 characters OCAD holds; it was cut",
    SymbolNumberZero: "OCAD has no symbol number 0; it was renumbered",
    LongSymbolCode: "the code has more than two parts of up to three digits; it was shortened",
    SameSymbolNumber: "another symbol has the same number; it was renumbered",
    SymbolDescriptions: "OCAD has no descriptions of symbols; they were left out",
    HelperSymbols: "OCAD has no helper symbols; they were written as ordinary ones",
    UnreadableIcon: "the custom icon cannot be read; it was replaced by one drawn from the symbol",
    CombinedSymbolBrokenDown: "the combined symbol was written as one symbol per part, and its objects once per part",
    Layers: "the layers that objects were imported from were left out",
    HiddenObjects: "Mapper cannot hide a single object; those hidden were written visible",
    TextObjectAlongPath: "Mapper cannot draw text along a path; it was written straight",
    JustifiedText: "Mapper cannot justify text; it was aligned to the left",
    SingleVertexMarks: "Mapper does not tell corner points from dash points; each kind was written as a dash point, which is both",
    RectangleSymbol: "a rectangle symbol became a line symbol",
    RectangleGrid: "the grid of the rectangles was left out",
    IrregularPattern: "an irregular pattern was made regular",
    TextSymbolAlongPath: "text along a path has no symbols of its own; it became one for ordinary text",
    FontWeight: "the font can only be normal or bold; its weight was rounded",
    WordSpacing: "the word spacing was left out",
    TextIndents: "the indents were left out",
    RectangleFraming: "the rectangle that frames the text was left out",
    FramingJoin: "the corners of the framing line can only be mitered",
    FramingSymbol: "the point symbol that frames the text was left out",
    SecondMidSymbol: "the second mid symbol was left out",
    OuterDashes: "the first and last dashes can only be full or half ones; their length changed",
    ShrinkingSymbols: "symbols that get smaller along the line were made as large everywhere",
    SwitchedOffSymbols: "point symbols that are switched off were left out",
    UnusedTextAlignment: "the alignment of the text was left out, as no object has the symbol",
    OutOfRange: "a length or number is beyond what OCAD holds; the nearest it holds was written",
    LengthTooShort: "a length is too short for OCAD, which counts in hundredths of a millimetre; it was written as 0",
    OffsetsBesideMainLine: "OCAD shortens and shrinks only the main line; its framing and double line were written at full length and size",
    OpenPathClosed: "OCAD closes areas and paths that end where they start; open ones become closed",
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
#[cfg(any(feature = "ocd", feature = "xml"))]
#[derive(Debug, Default)]
pub(crate) struct Warnings {
    warnings: indexmap::IndexSet<Warning>,
    /// How many objects have each issue. Their warnings do not count them yet.
    #[cfg(feature = "ocd")]
    object_counts: std::collections::HashMap<Issue, usize>,
}

#[cfg(any(feature = "ocd", feature = "xml"))]
impl Warnings {
    pub(crate) fn add(&mut self, warning: Warning) {
        self.warnings.insert(warning);
    }

    pub(crate) fn map(&mut self, issue: Issue) {
        self.add(Warning::Map(issue));
    }

    pub(crate) fn symbol(&mut self, code: Code, issue: Issue) {
        self.add(Warning::Symbol { code, issue });
    }

    #[cfg(not(feature = "ocd"))]
    pub(crate) fn into_vec(self) -> Vec<Warning> {
        self.warnings.into_iter().collect()
    }
}

#[cfg(feature = "ocd")]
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
