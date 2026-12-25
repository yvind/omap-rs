//! Element text content.

use quick_xml::{
    Writer,
    events::{BytesEnd, BytesStart, BytesText, Event},
};

use crate::xml::Result;

/// A `<notes>` element holding `notes`.
pub(in crate::xml) fn write_notes<W: std::io::Write>(
    notes: &str,
    writer: &mut Writer<W>,
) -> Result<()> {
    writer.write_event(Event::Start(BytesStart::new("notes")))?;
    writer.write_event(Event::Text(BytesText::new(notes)))?;
    writer.write_event(Event::End(BytesEnd::new("notes")))?;
    Ok(())
}
