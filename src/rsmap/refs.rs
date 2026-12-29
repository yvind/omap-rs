//! References and paths inside the JSON of a color or symbol, written shorter than
//! serde has them. See the [module docs](super).

use std::num::NonZeroU32;

use serde::Serialize;
use serde::de::{DeserializeOwned, Error as _};
use serde_json::{Error, Value, json};

use super::path::Paths;
use crate::{colors::ColorSet, objects::BezierPath, symbols::SymbolSet};

// No field has a name with an @.
const COLOR: &str = "@color";
const SYMBOL: &str = "@symbol";
const PATH: &str = "@path";

/// The sets that references are into, by the numbers of their handles.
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

    /// `value` as JSON that [`Self::read`] reads back.
    pub(super) fn write<T: Serialize + DeserializeOwned>(self, value: &T) -> Result<Value, Error> {
        let json = serde_json::to_value(value)?;
        // JSON has no infinity and no NaN: they become null, which is no number.
        T::deserialize(&json)?;
        self.shorten(json)
    }

    pub(super) fn read<T: DeserializeOwned>(self, json: Value) -> Result<T, Error> {
        serde_json::from_value(self.expand(json)?)
    }

    fn shorten(self, mut value: Value) -> Result<Value, Error> {
        if let Some((origin, item)) = key(&value) {
            let is_color = origin == u64::from(self.colors.get());
            let name = if is_color { COLOR } else { SYMBOL };
            return Ok(json!({ name: item }));
        }
        if is_path(&value) {
            let path: BezierPath = serde_json::from_value(value)?;
            return Ok(json!({ PATH: Paths::of([&path]) }));
        }
        for inner in children(&mut value) {
            *inner = self.shorten(inner.take())?;
        }
        Ok(value)
    }

    fn expand(self, mut value: Value) -> Result<Value, Error> {
        if let Value::Object(fields) = &mut value
            && fields.len() == 1
        {
            for (name, origin) in [(COLOR, self.colors), (SYMBOL, self.symbols)] {
                if let Some(item @ Value::Number(_)) = fields.get(name) {
                    return Ok(json!({ "origin": origin, "item": item }));
                }
            }
            if let Some(path @ Value::Object(_)) = fields.get_mut(PATH) {
                let path: Paths = serde_json::from_value(path.take())?;
                return serde_json::to_value(path.into_path().map_err(Error::custom)?);
            }
        }
        for inner in children(&mut value) {
            *inner = self.expand(inner.take())?;
        }
        Ok(value)
    }
}

/// The numbers of a handle, if `value` is one.
fn key(value: &Value) -> Option<(u64, u64)> {
    let fields = value.as_object().filter(|fields| fields.len() == 2)?;
    let number = |name| fields.get(name).and_then(Value::as_u64);
    Some((number("origin")?, number("item")?))
}

fn is_path(value: &Value) -> bool {
    let names = ["geometry", "vertex_marks", "is_closed"];
    value.as_object().is_some_and(|fields| {
        fields.len() == names.len() && names.iter().all(|name| fields.contains_key(*name))
    })
}

fn children(value: &mut Value) -> Box<dyn Iterator<Item = &mut Value> + '_> {
    match value {
        Value::Array(items) => Box::new(items.iter_mut()),
        Value::Object(fields) => Box::new(fields.values_mut()),
        _ => Box::new(std::iter::empty()),
    }
}
