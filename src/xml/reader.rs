//! Reading elements, their attributes and their text.

use std::fmt::Display;
use std::io::BufRead;
use std::str::FromStr;

use geo_types::Coord;
use quick_xml::{
    Reader, XmlVersion,
    events::{BytesStart, Event},
};

use crate::NonNegativeF64;
use crate::colors::SymbolColor;
use crate::xml::colors::FileColors;
use crate::xml::format_info::check_declaration;
use crate::xml::nesting::MAX_NESTED_SYMBOLS;
use crate::xml::units::from_file_coords;
use crate::xml::{Error, Result};

/// Reads a file element by element.
pub(in crate::xml) struct XmlReader<R> {
    inner: Reader<R>,
    /// How many symbols the reader is in. Nothing else can be in itself.
    open_symbols: usize,
}

impl<R: BufRead> XmlReader<R> {
    /// Opens a document, and returns its root element.
    pub(in crate::xml) fn open(source: R) -> Result<(Self, BytesStart<'static>)> {
        let mut inner = Reader::from_reader(source);
        inner.config_mut().expand_empty_elements = true;
        let mut buf = Vec::new();
        loop {
            buf.clear();
            match inner.read_event_into(&mut buf)? {
                Event::Decl(declaration) => check_declaration(&declaration)?,
                Event::Start(root) => {
                    let root = root.into_owned();
                    return Ok((
                        Self {
                            inner,
                            open_symbols: 0,
                        },
                        root,
                    ));
                }
                Event::Eof => return Err(Error::MissingElement("map")),
                _ => (),
            }
        }
    }

    /// Calls `child` with the name of each element up to the end of `parent`,
    /// and the element. `child` reads as much of it as it wants to: what is in
    /// an element it leaves is treated as if it were directly in `parent`. Mapper
    /// wraps whole sections in `<barrier>` elements, so they cannot be skipped.
    pub(in crate::xml) fn children(
        &mut self,
        parent: &'static str,
        mut child: impl FnMut(&mut Self, &str, &BytesStart<'_>) -> Result<()>,
    ) -> Result<()> {
        let is_symbol = parent == "symbol";
        if is_symbol {
            if self.open_symbols == MAX_NESTED_SYMBOLS {
                return Err(Error::TooDeep);
            }
            self.open_symbols += 1;
        }
        let mut buf = Vec::new();
        loop {
            buf.clear();
            match self.inner.read_event_into(&mut buf)? {
                Event::Start(element) => child(self, element.local_name().as_ref(), &element)?,
                Event::End(end) if end.local_name().as_ref() == parent => break,
                Event::Eof => return Err(Error::UnexpectedEof(parent)),
                _ => (),
            }
        }
        if is_symbol {
            self.open_symbols -= 1;
        }
        Ok(())
    }

    /// Reads the text up to the end of the element it is in.
    pub(in crate::xml) fn text(&mut self) -> Result<String> {
        let mut text = String::new();
        let mut buf = Vec::new();
        loop {
            buf.clear();
            match self.inner.read_event_into(&mut buf)? {
                Event::Text(part) => text.push_str(&part.xml_content(XmlVersion::Explicit1_0)),
                Event::GeneralRef(entity) => {
                    text.push_str(&quick_xml::escape::unescape(&format!(
                        "&{};",
                        entity.xml_content(XmlVersion::Explicit1_0)
                    ))?);
                }
                Event::CData(part) => text.push_str(&part.xml_content(XmlVersion::Explicit1_0)),
                Event::Comment(_) | Event::PI(_) => (),
                Event::Start(_) | Event::Empty(_) => return Err(Error::ElementInText),
                // The caller finds that the file ends too early.
                _ => return Ok(text),
            }
        }
    }
}

/// The value of an attribute, if `element` has it.
pub(in crate::xml) fn attr<T: FromStr>(element: &BytesStart<'_>, name: &str) -> Result<Option<T>> {
    let Some(attribute) = element.try_get_attribute(name)? else {
        return Ok(None);
    };
    let value = attribute.normalized_value(XmlVersion::Explicit1_0)?;
    let parsed = value.parse().or_else(|error| match value.as_ref() {
        // XML also has these for a `bool`, the only type that needs it.
        "1" => "true".parse(),
        "0" => "false".parse(),
        _ => Err(error),
    });
    match parsed {
        Ok(value) => Ok(Some(value)),
        Err(_) => Err(bad_attribute(element, name, value)),
    }
}

/// The value of an attribute that `element` must have.
pub(in crate::xml) fn required<T: FromStr>(
    element: &BytesStart<'_>,
    name: &'static str,
) -> Result<T> {
    attr(element, name)?.ok_or_else(|| Error::MissingAttribute {
        element: element.local_name().as_ref().to_owned(),
        attribute: name,
    })
}

/// The value that `text`, which is in an `element`, stands for.
pub(in crate::xml) fn parse_text<T: FromStr>(text: &str, element: &str) -> Result<T> {
    text.trim()
        .parse()
        .map_err(|_unparsed| Error::Malformed(format!("cannot read {text:?} in <{element}>")))
}

/// The error for an attribute with a value that it cannot have.
pub(in crate::xml) fn bad_attribute(
    element: &BytesStart<'_>,
    name: &str,
    value: impl Display,
) -> Error {
    Error::BadAttribute {
        element: element.local_name().as_ref().to_owned(),
        attribute: name.to_owned(),
        value: value.to_string(),
    }
}

/// The value of an attribute, or `default` if it is missing or cannot be read.
pub(in crate::xml) fn attr_or<T: FromStr>(element: &BytesStart<'_>, name: &str, default: T) -> T {
    attr(element, name).ok().flatten().unwrap_or(default)
}

/// A length, which is `default` micrometres if the attribute is missing.
pub(in crate::xml) fn length(
    element: &BytesStart<'_>,
    name: &str,
    default: u32,
) -> Result<NonNegativeF64> {
    let value = attr(element, name)?.unwrap_or(default);
    Ok(NonNegativeF64::from_file_value(value))
}

/// A position or an offset, from the attributes for its x and y.
pub(in crate::xml) fn coord(element: &BytesStart<'_>, x: &str, y: &str) -> Result<Coord> {
    Ok(from_file_coords(Coord {
        x: attr(element, x)?.unwrap_or(0),
        y: attr(element, y)?.unwrap_or(0),
    }))
}

/// Like [`coord`], but zero for each of the two that cannot be read.
pub(in crate::xml) fn coord_or_zero(element: &BytesStart<'_>, x: &str, y: &str) -> Coord {
    from_file_coords(Coord {
        x: attr_or(element, x, 0),
        y: attr_or(element, y, 0),
    })
}

/// The color an attribute refers to.
pub(in crate::xml) fn color(
    element: &BytesStart<'_>,
    name: &str,
    colors: &FileColors,
) -> Result<SymbolColor> {
    let index = attr(element, name)?.unwrap_or(-1);
    Ok(SymbolColor::from_index(index, colors))
}
