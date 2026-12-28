//! Writing elements.

use std::fmt::Display;
use std::io::Write;

use quick_xml::{
    Writer,
    events::{BytesEnd, BytesStart, BytesText, Event},
};

use crate::NonNegativeF64;
use crate::xml::Result;

/// An element to write. Its attributes are written in the order they are added.
///
/// Unlike the `create_element` of `quick_xml`, it can leave attributes out, and what
/// is written in it can fail with an [`Error`](crate::xml::Error) of ours.
pub(in crate::xml) struct Tag(BytesStart<'static>);

impl Tag {
    pub(in crate::xml) fn new(name: &'static str) -> Self {
        Self(BytesStart::new(name))
    }

    pub(in crate::xml) fn attr(mut self, name: &str, value: impl Display) -> Self {
        self.0.push_attribute((name, value.to_string().as_str()));
        self
    }

    /// Adds an attribute if it has a value.
    pub(in crate::xml) fn optional(self, name: &str, value: Option<impl Display>) -> Self {
        match value {
            Some(value) => self.attr(name, value),
            None => self,
        }
    }

    /// Adds a number unless it is 0, as it is when the attribute is missing.
    pub(in crate::xml) fn nonzero(self, name: &str, value: f64) -> Self {
        self.optional(name, (value != 0.).then_some(value))
    }

    /// Adds an attribute only if it is true.
    pub(in crate::xml) fn flag(self, name: &str, is_on: bool) -> Self {
        self.optional(name, is_on.then_some(true))
    }

    pub(in crate::xml) fn length(self, name: &str, value: NonNegativeF64) -> Result<Self> {
        Ok(self.attr(name, value.to_file_value()?))
    }

    /// Writes the element with nothing in it.
    pub(in crate::xml) fn empty<W: Write>(self, writer: &mut Writer<W>) -> Result<()> {
        Ok(writer.write_event(Event::Empty(self.0))?)
    }

    /// Writes the element with a text in it.
    pub(in crate::xml) fn text<W: Write>(self, writer: &mut Writer<W>, text: &str) -> Result<()> {
        self.content(writer, |writer| {
            Ok(writer.write_event(Event::Text(BytesText::new(text)))?)
        })
    }

    /// Writes the element with what `content` writes in it.
    pub(in crate::xml) fn content<W: Write>(
        self,
        writer: &mut Writer<W>,
        content: impl FnOnce(&mut Writer<W>) -> Result<()>,
    ) -> Result<()> {
        let end = BytesEnd::from(self.0.name()).into_owned();
        writer.write_event(Event::Start(self.0))?;
        content(writer)?;
        Ok(writer.write_event(Event::End(end))?)
    }
}

pub(in crate::xml) fn new_line<W: Write>(writer: &mut Writer<W>) -> Result<()> {
    Ok(writer.get_mut().write_all(b"\n")?)
}
