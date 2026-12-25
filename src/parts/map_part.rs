use std::collections::HashSet;

use crate::objects::MapObject;
use crate::symbols::SymbolId;

/// A map part (layer) containing objects grouped by symbol.
#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct MapPart {
    /// The name of this map part.
    pub name: String,
    pub(crate) objects: Vec<MapObject>,
}

impl MapPart {
    /// Create a new empty map part with the given name.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            objects: Vec::new(),
        }
    }
}

impl MapPart {
    /// Add an object to the map.
    ///
    /// Empty line and area objects are retained for further editing, but are
    /// omitted when the map is written.
    pub fn add_object(&mut self, object: impl Into<MapObject>) {
        self.objects.push(object.into());
    }

    pub(super) fn merge(&mut self, other: Self) {
        self.objects.extend(other.objects);
    }

    /// Remove all objects with a symbol from the map
    pub fn remove(&mut self, key: SymbolId) -> Vec<MapObject> {
        self.objects
            .extract_if(.., |mo| mo.symbol() == Some(key))
            .collect()
    }

    /// Get objects associated with a symbol.
    pub fn objects_by_symbol(&self, key: SymbolId) -> impl Iterator<Item = &MapObject> {
        self.objects
            .iter()
            .filter(move |mo| mo.symbol() == Some(key))
    }

    /// Get a mutable reference to objects associated with a symbol.
    pub fn objects_by_symbol_mut(&mut self, key: SymbolId) -> impl Iterator<Item = &mut MapObject> {
        self.objects
            .iter_mut()
            .filter(move |mo| mo.symbol() == Some(key))
    }

    /// Get the number of distinct symbols with objects in this part.
    pub fn num_symbols(&self) -> usize {
        let mut seen = HashSet::new();
        let mut count = 0;
        for obj in &self.objects {
            if seen.insert(obj.symbol()) {
                count += 1;
            }
        }
        count
    }

    /// Get the total number of objects in this part, including objects with
    /// empty geometry that will be omitted when the map is written.
    pub fn len(&self) -> usize {
        self.objects.len()
    }

    /// Returns `true` if this part contains no objects.
    pub fn is_empty(&self) -> bool {
        self.objects.is_empty()
    }

    /// Iterate through all objects in this map-part in a flat iterator.
    pub fn iter_all_objects(&self) -> impl Iterator<Item = &MapObject> {
        self.objects.iter()
    }

    /// Iterate mutably through all objects in this map-part in a flat iterator.
    pub fn iter_all_objects_mut(&mut self) -> impl Iterator<Item = &mut MapObject> {
        self.objects.iter_mut()
    }

    /// Consume this map-part and get all the objects it contains
    pub fn into_objects(self) -> Vec<MapObject> {
        self.objects
    }
}
