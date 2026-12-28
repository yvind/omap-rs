//! The XML declaration and the root `<map>` element.

use quick_xml::XmlVersion;
use quick_xml::events::{BytesDecl, BytesStart};

use crate::xml::reader::{attr, required};
use crate::xml::tag::Tag;
use crate::xml::{Error, Result};

const NAMESPACE: &str = "http://openorienteering.org/apps/mapper/xml/v2";

/// The version of the format.
const VERSION: u8 = 9;

pub(in crate::xml) fn check_declaration(declaration: &BytesDecl<'_>) -> Result<()> {
    if declaration.xml_version()? != XmlVersion::Explicit1_0 {
        return Err(Error::Malformed("the XML version is not 1.0".to_owned()));
    }
    match declaration.encoding().transpose()? {
        Some(encoding) if encoding.eq_ignore_ascii_case("UTF-8") => Ok(()),
        _ => Err(Error::Malformed("the encoding is not UTF-8".to_owned())),
    }
}

pub(in crate::xml) fn check_root(element: &BytesStart<'_>) -> Result<()> {
    let namespace = attr::<String>(element, "xmlns")?;
    if element.local_name().as_ref() != "map" || namespace.as_deref() != Some(NAMESPACE) {
        return Err(Error::Malformed(format!(
            "the root element is not a <map xmlns={NAMESPACE:?}>"
        )));
    }
    match required(element, "version")? {
        VERSION => Ok(()),
        version => Err(Error::UnsupportedOmapVersion(version)),
    }
}

pub(in crate::xml) fn root() -> Tag {
    Tag::new("map")
        .attr("xmlns", NAMESPACE)
        .attr("version", VERSION)
}
