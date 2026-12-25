//! The XML declaration and the root `<map>` element.

use quick_xml::XmlVersion;
use quick_xml::events::{BytesDecl, BytesStart};

use crate::xml::reader::attr;
use crate::xml::tag::Tag;
use crate::xml::{Error, Result};

const NAMESPACE: &str = "http://openorienteering.org/apps/mapper/xml/v2";

/// The version of the format.
const VERSION: u8 = 9;

pub(in crate::xml) fn check_declaration(declaration: &BytesDecl<'_>) -> Result<()> {
    if declaration.xml_version()? != XmlVersion::Explicit1_0 {
        return Err(Error::UnsupportedXmlVersion);
    }
    let encoding = declaration.encoding().ok_or(Error::MissingXmlEncoding)??;
    if !encoding.eq_ignore_ascii_case("UTF-8") {
        return Err(Error::UnsupportedXmlEncoding);
    }
    Ok(())
}

pub(in crate::xml) fn check_root(element: &BytesStart<'_>) -> Result<()> {
    if attr::<String>(element, "xmlns")?.as_deref() != Some(NAMESPACE) {
        return Err(Error::UnsupportedOmapNamespace);
    }
    match attr(element, "version")?.ok_or(Error::MissingOmapVersion)? {
        VERSION => Ok(()),
        version => Err(Error::UnsupportedOmapVersion(version)),
    }
}

pub(in crate::xml) fn root() -> Tag {
    Tag::new("map")
        .attr("xmlns", NAMESPACE)
        .attr("version", VERSION)
}
