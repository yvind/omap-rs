//! Translation of the reference and path fields in version 1 color and symbol records.
//! Other fields keep the map model's serde representation.

use std::num::NonZeroU32;

use serde::de::{DeserializeOwned, Error as _};
use serde::{Deserialize, Serialize};
use serde_json::{Error, Value};

use super::path::Paths;
use crate::{
    collection::Key,
    colors::{Color, ColorSet},
    objects::BezierPath,
    symbols::{Symbol, SymbolSet},
};

/// Writes a shared payload and checks that its numbers survived conversion to JSON.
/// JSON represents a non-finite floating-point number as null.
pub(super) fn checked_value<T: Serialize + DeserializeOwned>(value: &T) -> Result<Value, Error> {
    let json = serde_json::to_value(value)?;
    T::deserialize(&json)?;
    Ok(json)
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ColorRef {
    #[serde(rename = "@color")]
    id: NonZeroU32,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SymbolRef {
    #[serde(rename = "@symbol")]
    id: NonZeroU32,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PathRef {
    #[serde(rename = "@path")]
    paths: Paths,
}

#[derive(Clone, Copy)]
pub(super) struct Refs {
    colors: NonZeroU32,
    symbols: NonZeroU32,
}

impl Refs {
    pub(super) fn of(colors: &ColorSet, symbols: &SymbolSet) -> Self {
        Self {
            colors: colors.colors.origin(),
            symbols: symbols.symbols.origin(),
        }
    }

    pub(super) fn write_color(self, color: &Color) -> Result<Value, Error> {
        let mut value = checked_value(color)?;
        Fields::Write(self).color(&mut value)?;
        Ok(value)
    }

    pub(super) fn read_color(self, mut value: Value) -> Result<Color, Error> {
        Fields::Read(self).color(&mut value)?;
        serde_json::from_value(value)
    }

    pub(super) fn write_symbol(self, symbol: &Symbol) -> Result<Value, Error> {
        let mut value = checked_value(symbol)?;
        Fields::Write(self).symbol(&mut value)?;
        Ok(value)
    }

    pub(super) fn read_symbol(self, mut value: Value) -> Result<Symbol, Error> {
        Fields::Read(self).symbol(&mut value)?;
        serde_json::from_value(value)
    }
}

/// Visits only the fields that have a version 1 reference or path encoding.
/// Shared payloads such as tags never enter this walk.
#[derive(Clone, Copy)]
enum Fields {
    Read(Refs),
    Write(Refs),
}

impl Fields {
    fn color(self, value: &mut Value) -> Result<(), Error> {
        field(value, "Mixed", |mixed| {
            for component in items_at(mixed, "components") {
                field(component, "color", |value| self.color_id(value))?;
            }
            Ok(())
        })
    }

    fn symbol(self, value: &mut Value) -> Result<(), Error> {
        for (kind, value) in value.as_object_mut().into_iter().flatten() {
            self.symbol_kind(kind, value)?;
        }
        Ok(())
    }

    fn symbol_kind(self, kind: &str, value: &mut Value) -> Result<(), Error> {
        match kind {
            "Point" => self.point(value),
            "Line" => self.line(value),
            "Area" => self.area(value),
            "Text" => self.text(value),
            "Rectangle" => self.symbol_color(value, "color"),
            "CombinedLine" => self.combined(value, Self::line),
            "CombinedArea" => self.combined(value, Self::symbol),
            _ => Ok(()),
        }
    }

    fn point(self, value: &mut Value) -> Result<(), Error> {
        self.symbol_color(value, "inner_color")?;
        self.symbol_color(value, "outer_color")?;
        for element in items_at(value, "elements") {
            for (kind, element) in element.as_object_mut().into_iter().flatten() {
                field(element, "symbol", |value| self.symbol_kind(kind, value))?;
                field(element, "object", |object| {
                    field(object, "symbol", |value| self.symbol_id(value))?;
                    match kind.as_str() {
                        "Line" => field(object, "geometry", |value| self.path(value)),
                        "Area" => field(object, "geometry", |geometry| {
                            field(geometry, "exterior", |value| self.path(value))?;
                            for path in items_at(geometry, "interiors") {
                                self.path(path)?;
                            }
                            Ok(())
                        }),
                        _ => Ok(()),
                    }
                })?;
            }
        }
        Ok(())
    }

    fn line(self, value: &mut Value) -> Result<(), Error> {
        self.symbol_color(value, "color")?;
        field(value, "border", |border| {
            field(border, "SymmetricBorder", |value| {
                field(value, "both", |value| self.symbol_color(value, "color"))
            })?;
            field(border, "AsymmetricBorder", |value| {
                field(value, "left", |value| self.symbol_color(value, "color"))?;
                field(value, "right", |value| self.symbol_color(value, "color"))
            })
        })?;
        field(value, "start_symbol", |value| self.point(value))?;
        field(value, "end_symbol", |value| self.point(value))?;
        field(value, "mid_symbol", |value| {
            field(value, "symbol", |value| self.point(value))?;
            field(value, "second", |value| self.point(value))
        })?;
        field(value, "dash_symbol", |value| {
            field(value, "symbol", |value| self.point(value))
        })
    }

    fn area(self, value: &mut Value) -> Result<(), Error> {
        self.symbol_color(value, "color")?;
        for pattern in items_at(value, "patterns") {
            field(pattern, "kind", |kind| {
                field(kind, "Lines", |value| self.symbol_color(value, "color"))?;
                field(kind, "Points", |value| {
                    field(value, "point", |value| self.point(value))
                })
            })?;
        }
        Ok(())
    }

    fn text(self, value: &mut Value) -> Result<(), Error> {
        self.symbol_color(value, "color")?;
        field(value, "line_below", |value| {
            self.symbol_color(value, "color")
        })?;
        field(value, "framing", |value| self.symbol_color(value, "color"))?;
        field(value, "framing_symbol", |value| self.symbol_id(value))
    }

    fn combined(
        self,
        value: &mut Value,
        private: fn(Self, &mut Value) -> Result<(), Error>,
    ) -> Result<(), Error> {
        for component in items_at(value, "components") {
            field(component, "Public", |value| self.symbol_id(value))?;
            field(component, "Private", |value| private(self, value))?;
        }
        Ok(())
    }

    fn symbol_color(self, value: &mut Value, name: &str) -> Result<(), Error> {
        field(value, name, |color| {
            field(color, "Color", |value| self.color_id(value))
        })
    }

    fn color_id(self, value: &mut Value) -> Result<(), Error> {
        *value = match self {
            Self::Read(refs) => {
                let ColorRef { id } = serde_json::from_value(value.take())?;
                serde_json::to_value(Key::from_numbers(refs.colors, id))?
            }
            Self::Write(refs) => {
                let id = number(value.take(), refs.colors)?;
                serde_json::to_value(ColorRef { id })?
            }
        };
        Ok(())
    }

    fn symbol_id(self, value: &mut Value) -> Result<(), Error> {
        if !value.is_null() {
            *value = match self {
                Self::Read(refs) => {
                    let SymbolRef { id } = serde_json::from_value(value.take())?;
                    serde_json::to_value(Key::from_numbers(refs.symbols, id))?
                }
                Self::Write(refs) => {
                    let id = number(value.take(), refs.symbols)?;
                    serde_json::to_value(SymbolRef { id })?
                }
            };
        }
        Ok(())
    }

    fn path(self, value: &mut Value) -> Result<(), Error> {
        *value = match self {
            Self::Read(_) => {
                let PathRef { paths } = serde_json::from_value(value.take())?;
                serde_json::to_value(paths.into_path().map_err(Error::custom)?)?
            }
            Self::Write(_) => {
                let path: BezierPath = serde_json::from_value(value.take())?;
                serde_json::to_value(PathRef {
                    paths: Paths::of([&path]),
                })?
            }
        };
        Ok(())
    }
}

fn number(value: Value, origin: NonZeroU32) -> Result<NonZeroU32, Error> {
    let key: Key = serde_json::from_value(value)?;
    key.number_in(origin)
        .ok_or_else(|| Error::custom("reference belongs to another collection"))
}

fn field(
    value: &mut Value,
    name: &str,
    visit: impl FnOnce(&mut Value) -> Result<(), Error>,
) -> Result<(), Error> {
    value.get_mut(name).map_or(Ok(()), visit)
}

fn items_at<'a>(value: &'a mut Value, name: &str) -> impl Iterator<Item = &'a mut Value> {
    value
        .get_mut(name)
        .and_then(Value::as_array_mut)
        .into_iter()
        .flatten()
}
