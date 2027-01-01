//! Reading and writing a map keeps everything the file says.
//!
//! The files are compared as trees. Only these may differ:
//!
//! - how a number is written, such as `0.35` and `0.350`;
//! - an attribute that is missing where its value is Mapper's default, see
//!   [`Node::attribute`];
//! - values computed from others in the file, by a rounding error, see
//!   [`Node::computed`];
//! - a combined symbol in another, which is replaced by its parts;
//! - what says nothing or is written in several ways, see [`Node::normalize`];
//! - `<undo>`, `<redo>` and `<print>`, which the crate ignores.
//!
//! Set `OMAP_TEST_MAPS` to a folder to also check every `.omap` file in it.

#![cfg(feature = "xml")]

#[path = "common/local_maps.rs"]
mod local_maps;

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
};

use omap::{
    format::{Issue, Warning},
    xml::Error,
};
use quick_xml::{
    Reader, XmlVersion,
    events::{BytesStart, Event},
};

#[derive(Debug, Default, Clone)]
struct Node {
    name: String,
    attributes: BTreeMap<String, String>,
    /// The attributes computed from others, which may be rounded.
    computed: Vec<&'static str>,
    text: String,
    children: Vec<Self>,
}

const IGNORED: [&str; 3] = ["undo", "redo", "print"];

/// Elements that have only elements in them, or nothing but a line break.
const INDENTED: [&str; 3] = ["objects", "templates", "colors"];

/// Attributes that are text even if they look like a number.
const TEXT: [&str; 4] = ["code", "name", "k", "version"];

/// What a missing attribute means, as `(element, attribute, value)`. Others
/// mean `false`.
const DEFAULTS: [(&str, &str, &str); 4] = [
    ("line_symbol", "scale_dash_symbol", "true"),
    ("georeferencing", "auxiliary_scale_factor", "1"),
    ("namedcolor", "screen_angle", "0"),
    ("namedcolor", "screen_frequency", "0"),
];

/// How far apart two computed values can be. Coordinates have 3 decimals, as
/// do the parts of a color.
const ROUNDING: f64 = 0.002;

impl Node {
    fn open(tag: &BytesStart<'_>) -> Self {
        let attributes = tag
            .attributes()
            .map(|attribute| {
                let attribute = attribute.expect("an attribute");
                let value = attribute
                    .normalized_value(XmlVersion::Explicit1_0)
                    .expect("escaped as XML");
                (
                    attribute.key.local_name().as_ref().to_owned(),
                    value.into_owned(),
                )
            })
            .collect();
        Self {
            name: tag.local_name().as_ref().to_owned(),
            attributes,
            ..Self::default()
        }
    }

    /// The document, without [`IGNORED`].
    fn parse(xml: &[u8]) -> Self {
        let mut reader = Reader::from_reader(xml);
        reader.config_mut().expand_empty_elements = true;
        let mut open = vec![Self::default()];
        let mut buf = Vec::new();
        loop {
            let current = open.last_mut().expect("the document stays open");
            match reader.read_event_into(&mut buf).expect("is XML") {
                Event::Start(tag) => open.push(Self::open(&tag)),
                Event::Text(text) => current
                    .text
                    .push_str(&text.xml_content(XmlVersion::Explicit1_0)),
                Event::GeneralRef(entity) => {
                    let entity = format!("&{};", entity.xml_content(XmlVersion::Explicit1_0));
                    current
                        .text
                        .push_str(&quick_xml::escape::unescape(&entity).expect("is known"));
                }
                Event::End(_) => {
                    let mut node = open.pop().expect("was opened");
                    node.normalize();
                    let parent = open.last_mut().expect("the document stays open");
                    // Mapper writes a `<barrier>` of its own around the undo steps.
                    let is_empty = node.name == "barrier" && node.children.is_empty();
                    if !is_empty && !IGNORED.contains(&node.name.as_str()) {
                        parent.children.push(node);
                    }
                }
                Event::Eof => {
                    let mut document = open.pop().expect("the document");
                    document.normalize();
                    return document;
                }
                _ => (),
            }
            buf.clear();
        }
    }

    /// Replaces a combined symbol in another by its parts, as reading does.
    fn flatten_combined_symbols(&mut self) {
        let combined: BTreeMap<String, Vec<Self>> = self
            .children
            .iter()
            .filter(|symbol| symbol.attribute("type") == "16")
            .map(|symbol| {
                let parts = symbol.children.iter();
                let parts = parts.filter(|child| child.name == "combined_symbol");
                let parts = parts.flat_map(|child| child.children.clone());
                // One that is gone is left out.
                let parts = parts.filter(|part| part.attribute("symbol") != "-1");
                (symbol.attribute("id").to_owned(), parts.collect())
            })
            .collect();
        let symbols = self.children.iter_mut();
        for symbol in symbols.flat_map(|symbol| &mut symbol.children) {
            if symbol.name != "combined_symbol" {
                continue;
            }
            let parts = std::mem::take(&mut symbol.children).into_iter();
            symbol.children = parts
                .flat_map(|part| match combined.get(part.attribute("symbol")) {
                    Some(parts) => parts.clone(),
                    None => vec![part],
                })
                .collect();
            let count = symbol.children.len().to_string();
            let _old = symbol.attributes.insert("parts".to_owned(), count);
        }
    }

    /// Removes what makes no difference.
    fn normalize(&mut self) {
        if !self.children.is_empty() || INDENTED.contains(&self.name.as_str()) {
            self.text.clear();
        }
        match self.name.as_str() {
            // Refers to templates by number, in any order. One left out is not
            // visible, and opaque.
            "map_view" => {
                for templates in &mut self.children {
                    if templates.name != "templates" {
                        continue;
                    }
                    templates.children.retain(|template| {
                        template.attribute("visible") == "true"
                            || template.attribute("opacity").parse() != Ok(1.)
                    });
                    templates
                        .children
                        .sort_by_key(|template| template.attribute("template").parse::<u32>().ok());
                    let _count = templates.attributes.remove("count");
                }
            }
            // A UTM zone is in the north unless it says otherwise.
            "projected_crs" if self.attribute("id") == "UTM" => {
                for child in &mut self.children {
                    if child.name == "parameter" && !child.text.contains(['N', 'S']) {
                        child.text.push_str(" N");
                    }
                }
            }
            "color" => {
                let is_given =
                    |child: &Self| child.name == "cmyk" && child.attribute("method") == "custom";
                if !self.children.iter().any(is_given) {
                    self.computed.extend(["c", "m", "y", "k"]);
                }
            }
            "rgb" if self.attribute("method") != "custom" => self.computed.extend(["r", "g", "b"]),
            "passpoint" => self.computed.push("error"),
            // A path ends at the last point, whether its flags say so or not. A
            // curve cannot start there.
            "coords" => {
                let (before, last) = self.text.rsplit_once(';').map_or(("", ""), |(coords, _)| {
                    coords.rsplit_once(';').unwrap_or(("", coords))
                });
                let last: Vec<_> = last.split_whitespace().collect();
                if let [x, y, flags] = last[..] {
                    let flags = flags.parse::<u8>().expect("is a number") & !(16 | 1);
                    self.text = format!("{before};{x} {y} {flags};");
                } else if let [x, y] = last[..] {
                    self.text = format!("{before};{x} {y} 0;");
                }
            }
            "symbols" => self.flatten_combined_symbols(),
            // An area in a point symbol has no outline, so one that ends where it
            // starts is closed, whether its flags say so or not.
            "element" => {
                let is_area =
                    |child: &Self| child.name == "symbol" && child.attribute("type") == "4";
                if self.children.iter().any(is_area) {
                    let objects = self.children.iter_mut();
                    for coords in objects.flat_map(|object| &mut object.children) {
                        let text = coords.text.trim_end_matches(" 0;");
                        let start: Vec<_> = text.split([' ', ';']).take(2).collect();
                        if coords.name == "coords"
                            && text.ends_with(&format!(";{}", start.join(" ")))
                        {
                            coords.text = format!("{text} 2;");
                        }
                    }
                }
            }
            // The line has a width, and the shadow an offset.
            "framing" => {
                let is_line = self.attribute("mode") == "1";
                self.attributes.retain(|name, _| match name.as_str() {
                    "line_half_width" => is_line,
                    "shadow_x_offset" | "shadow_y_offset" => !is_line,
                    _ => true,
                });
            }
            // How to place a mid or dash symbol, without one.
            "line_symbol" => {
                let has = |name| self.children.iter().any(|child| child.name == name);
                let (has_mid, has_dash) = (has("mid_symbol"), has("dash_symbol"));
                self.attributes.retain(|name, _| {
                    let is_of_mid =
                        name.contains("mid_symbol") || name == "show_at_least_one_symbol";
                    (has_mid || !is_of_mid) && (has_dash || !name.contains("dash_symbol"))
                });
            }
            // Mapper writes a pattern for lines too. One that is neither turned nor
            // moved says nothing.
            "object" if self.attribute("type") == "1" => self.children.retain(|child| {
                child.name != "pattern"
                    || child.attribute("rotation").parse() != Ok(0.)
                    || child
                        .children
                        .iter()
                        .any(|origin| ["x", "y"].map(|name| origin.attribute(name)) != ["0", "0"])
            }),
            // A code is compared by its numbers.
            "symbol" => {
                if let Some(code) = self.attributes.get_mut("code") {
                    *code = code.trim_end_matches(".0").to_owned();
                    if code.is_empty() {
                        *code = "0".to_owned();
                    }
                }
            }
            _ => (),
        }
    }

    fn attribute(&self, name: &str) -> &str {
        let default = DEFAULTS
            .iter()
            .find(|(element, attribute, _)| *element == self.name && *attribute == name)
            .map_or("false", |(_, _, value)| *value);
        self.attributes.get(name).map_or(default, String::as_str)
    }

    fn has_same(&self, name: &str, other: &Self) -> bool {
        let (a, b) = (self.attribute(name), other.attribute(name));
        if a == b {
            return true;
        }
        let (Ok(a), Ok(b)) = (a.parse::<f64>(), b.parse::<f64>()) else {
            return false;
        };
        let allowed = if self.computed.contains(&name) {
            ROUNDING
        } else {
            0.
        };
        !TEXT.contains(&name) && (a - b).abs() <= allowed
    }
}

/// The differences by kind, with how often each is found and an example.
type Differences = BTreeMap<String, (usize, String)>;

fn report(found: &mut Differences, kind: String, before: &str, after: &str) {
    let short = |text: &str| text.chars().take(160).collect::<String>();
    let example = format!("{} -> {}", short(before), short(after));
    found.entry(kind).or_insert((0, example)).0 += 1;
}

fn compare(path: &str, before: &Node, after: &Node, found: &mut Differences) {
    let names: BTreeSet<_> = before
        .attributes
        .keys()
        .chain(after.attributes.keys())
        .collect();
    for name in names {
        if !before.has_same(name, after) {
            report(
                found,
                format!("{path} {name}"),
                before.attribute(name),
                after.attribute(name),
            );
        }
    }
    if before.text != after.text {
        report(found, format!("{path} text"), &before.text, &after.text);
    }

    // Children are compared in order, but by name, so that a missing one does
    // not shift the rest.
    let names: BTreeSet<_> = before
        .children
        .iter()
        .chain(&after.children)
        .map(|child| child.name.as_str())
        .collect();
    for name in names {
        let named = |node: &'_ Node| {
            node.children
                .iter()
                .enumerate()
                .filter(|(_, child)| child.name == name)
                .map(|(index, _)| index)
                .collect::<Vec<_>>()
        };
        let (a, b) = (named(before), named(after));
        let path = format!("{path}/{name}");
        if a.len() != b.len() {
            report(
                found,
                format!("{path} number of elements"),
                &a.len().to_string(),
                &b.len().to_string(),
            );
        }
        for (&a, &b) in a.iter().zip(&b) {
            compare(&path, &before.children[a], &after.children[b], found);
        }
    }
}

/// What reading and writing `file` changes, or an empty string.
fn changes(file: &[u8]) -> String {
    let map = omap::xml::read(file).expect("reads").map;
    let mut written = Vec::new();
    let warnings = omap::xml::write(&map, &mut written).expect("writes");
    assert_eq!(warnings, [], "of writing what was read");

    let mut found = Differences::new();
    compare("", &Node::parse(file), &Node::parse(&written), &mut found);
    let mut report = String::new();
    for (kind, (times, example)) in found {
        writeln!(report, "{times:6} x {kind}: {example}").expect("a string takes text");
    }
    report
}

fn assert_lossless(file: &[u8]) {
    let changes = changes(file);
    assert!(changes.is_empty(), "written differently:\n{changes}");
}

const ISOM_15000: &[u8] = include_bytes!("../src/default_maps/isom_15000.omap");
const ISOM_10000: &[u8] = include_bytes!("../src/default_maps/isom_10000.omap");
const ISSPROM_4000: &[u8] = include_bytes!("../src/default_maps/issprom_4000.omap");
const FROM_PATH: &[u8] = include_bytes!("../example_data/from_path.omap");
const UNUSUAL_VALUES: &[u8] = include_bytes!("unusual_values.omap");

#[test]
fn isom_15000() {
    assert_lossless(ISOM_15000);
}

#[test]
fn isom_10000() {
    assert_lossless(ISOM_10000);
}

#[test]
fn issprom_4000() {
    assert_lossless(ISSPROM_4000);
}

#[test]
fn from_path() {
    assert_lossless(FROM_PATH);
}

/// What Mapper can write, but none of the maps above has.
#[test]
fn unusual_values() {
    assert_lossless(UNUSUAL_VALUES);
}

#[test]
fn writing_what_was_written_gives_the_same_bytes() {
    let write = |file: &[u8]| {
        let mut written = Vec::new();
        let map = omap::xml::read(file).expect("reads").map;
        omap::xml::write(&map, &mut written).expect("writes");
        written
    };
    for file in [
        ISOM_15000,
        ISOM_10000,
        ISSPROM_4000,
        FROM_PATH,
        UNUSUAL_VALUES,
    ] {
        let first = write(file);
        assert!(write(&first) == first);
    }
}

#[test]
fn values_that_cannot_be_read_do_not_take_others_with_them() {
    let file = std::str::from_utf8(UNUSUAL_VALUES).expect("is UTF-8");
    let before = omap::xml::read(file.as_bytes()).expect("reads").map;
    let damaged = file.replacen(" position_x=\"", " position_x=\"x", 1);
    let damaged = damaged.replacen(" c=\"", " c=\"x", 1);
    assert_ne!(damaged, file);
    let read = omap::xml::read(damaged.as_bytes()).expect("reads").map;
    let (x, y) = read.view.view_centre.x_y();
    assert_eq!((x, y), (0., before.view.view_centre.y));
    assert_eq!(read.color_set.len(), before.color_set.len());
}

#[test]
fn what_is_left_out_of_a_file_is_warned_about() {
    let file = std::str::from_utf8(UNUSUAL_VALUES).expect("is UTF-8");
    let warnings = |file: &str| {
        let read = omap::xml::read(file.as_bytes()).expect("reads");
        read.warnings
    };
    assert!(matches!(
        warnings(file)[..],
        [Warning::Symbol {
            issue: Issue::CombinedInCombined,
            ..
        }]
    ));

    let unknown = file.replacen("<line_symbol color=\"", "<line_symbol color=\"99", 1);
    let (before, objects) = unknown.split_once("<objects ").expect("has objects");
    let point = r#"><object type="1"><coords count="1">0 0;</coords></object>"#;
    let damaged = format!("{before}<objects {}", objects.replacen('>', point, 1));
    let [
        _,
        Warning::Object {
            issue, count: 1, ..
        },
        Warning::UnknownColor(99..),
    ] = warnings(&damaged)[..]
    else {
        panic!("{:?}", warnings(&damaged));
    };
    assert_eq!(issue, Issue::ObjectWithoutGeometry);
}

/// Reading them as defaults would lose them when the map is written.
#[test]
fn notes_templates_and_view_that_cannot_be_read_are_an_error() {
    let file = std::str::from_utf8(UNUSUAL_VALUES).expect("is UTF-8");
    let read = |file: &str| omap::xml::read(file.as_bytes());

    let unknown = file.replace("OgrTemplate", "NewTemplate");
    assert!(matches!(
        read(&unknown),
        Err(Error::UnknownTemplateType(name)) if name == "NewTemplate"
    ));
    let short_matrix = file.replacen("<element ", "<x ", 1);
    assert!(matches!(read(&short_matrix), Err(Error::Malformed(_))));
    for (cut_at, section) in [
        ("<templates count=\"5\"", "map"),
        ("<defaults", "templates"),
        ("<grid", "view"),
        ("<map opacity", "map_view"),
        ("<ref template", "templates"),
    ] {
        let (cut, _) = file.split_once(cut_at).expect("is in the file");
        assert!(
            matches!(read(cut), Err(Error::UnexpectedEof(found)) if found == section),
            "cut at {cut_at}"
        );
    }

    let with_notes = |notes: &str| {
        let (before, rest) = file.split_once("<notes>").expect("has notes");
        let (_, after) = rest.split_once("</notes>").expect("has notes");
        read(&format!("{before}<notes>{notes}</notes>{after}")).map(|read| read.map.notes)
    };
    assert_eq!(
        with_notes("a<!-- not this -->b<![CDATA[<c>]]>&amp;").expect("reads"),
        "ab<c>&"
    );
    assert!(matches!(with_notes("&nope;"), Err(Error::EscapeError(_))));
    assert!(matches!(with_notes("a<b>c</b>"), Err(Error::ElementInText)));

    let without = file.replace("<notes>", "<x>").replace("</notes>", "</x>");
    assert!(read(&without).is_ok(), "notes can be left out");
}

#[test]
fn an_indented_file_reads_as_one_that_is_not() {
    let file = std::str::from_utf8(UNUSUAL_VALUES).expect("is UTF-8");
    // Not between a start tag and its end tag, where it would be text.
    let indented = file.replace("><", ">\n\t<").replace(">\n\t</", "></");
    let indented = indented.replace(";</coords>", ";\n\t</coords>");
    let written = |file: &str| {
        let mut written = Vec::new();
        let map = omap::xml::read(file.as_bytes()).expect("reads").map;
        omap::xml::write(&map, &mut written).expect("writes");
        written
    };
    assert!(written(&indented) == written(file));
}

#[test]
fn symbols_nested_without_end_are_an_error() {
    let file = std::str::from_utf8(UNUSUAL_VALUES).expect("is UTF-8");
    let (before, _) = file.split_once("<symbol ").expect("has symbols");
    for level in [
        r#"<symbol type="1"><element>"#,
        r#"<symbol type="1"><element><symbol type="2"><mid_symbol>"#,
        r#"<symbol type="1"><element><symbol type="4"><pattern type="2">"#,
        r#"<symbol type="16"><part private="true">"#,
    ] {
        let first = level.replacen("<symbol", r#"<symbol id="0""#, 1);
        let nested = format!("{before}{first}{}", level.repeat(50_000));
        assert!(matches!(
            omap::xml::read(nested.as_bytes()),
            Err(Error::TooDeep)
        ));
    }
}

/// Every map that can be written can be read again.
#[test]
fn writing_and_reading_allow_the_same_nesting() {
    use omap::Code;
    use omap::objects::PointObject;
    use omap::symbols::{Element, PointSymbol};
    let write = |symbols: usize| {
        let mut point = PointSymbol::new(Code::default(), "");
        for _ in 1..symbols {
            point = PointSymbol::new(Code::default(), "").with_element(Element::Point {
                symbol: Box::new(point),
                object: Box::new(PointObject::new(None, geo_types::Point::new(0., 0.))),
            });
        }
        let mut map = omap::Omap::new(omap::Standard::Isom15000.scale_denominator());
        map.symbol_set.add(point);
        let mut written = Vec::new();
        omap::xml::write(&map, &mut written).map(|_warnings| written)
    };
    let deepest = write(25).expect("is at the limit");
    assert!(omap::xml::read(deepest.as_slice()).is_ok());
    assert!(matches!(write(26), Err(Error::TooDeep)));
}

/// A count is a hint, so a wrong one neither fails nor takes any memory.
#[test]
fn counts_in_the_file_are_not_trusted() {
    let file = std::str::from_utf8(UNUSUAL_VALUES).expect("is UTF-8");
    for (counted, count) in [("colors", 4), ("symbols", 7), ("coords", 7)] {
        let count = format!("<{counted} count=\"{count}\"");
        let huge = format!("<{counted} count=\"{}\"", usize::MAX);
        assert!(file.contains(&count), "{count}");
        assert!(omap::xml::read(file.replace(&count, &huge).as_bytes()).is_ok());
    }
}

/// Real maps, which cannot be checked in.
#[test]
fn local_maps() {
    let mut report = String::new();
    for path in local_maps::local_maps("omap") {
        let changes = changes(&std::fs::read(&path).expect("is readable"));
        if !changes.is_empty() {
            writeln!(report, "{}\n{changes}", path.display()).expect("a string takes text");
        }
    }
    assert!(report.is_empty(), "written differently:\n{report}");
}

/// The view centre and a text shadow's offset are y up in the map, as the
/// objects are, and y down in the file.
#[test]
fn the_view_centre_and_text_shadows_are_y_up_like_the_objects() {
    use omap::Code;
    use omap::symbols::{Framing, FramingMode, TextSymbol};
    let mut map = omap::Omap::new(std::num::NonZeroU32::new(15_000).expect("nonzero"));
    map.view.view_centre = geo_types::Coord { x: 1., y: 2. };
    let mut label = TextSymbol::new(Code::new(900, 0, 0), "Label");
    label.framing = Some(Framing {
        mode: FramingMode::Shadow {
            offset: geo_types::Coord { x: 0.5, y: 0.25 },
        },
        color: omap::colors::SymbolColor::RegistrationBlack,
    });
    let label = map.symbol_set.add(label);

    let mut out = Vec::new();
    omap::xml::write(&map, &mut out).expect("writes");
    let xml = String::from_utf8(out.clone()).expect("is UTF-8");
    assert!(xml.contains(r#"position_y="-2000""#), "{xml}");
    assert!(xml.contains(r#"shadow_y_offset="-250""#), "{xml}");

    let again = omap::xml::read(out.as_slice()).expect("reads").map;
    assert_eq!(again.view.view_centre, map.view.view_centre);
    let Some(omap::symbols::Symbol::Text(text)) = again.symbol_set.values().next() else {
        panic!("no text symbol");
    };
    let label = map.symbol_set.get(label).expect("was added");
    assert_eq!(text.framing, label.framing);
}
