use std::num::NonZeroU32;
use std::sync::Arc;

use imbl::OrdMap;
use imbl::ordmap::DiffItem;

use super::MapObject;
#[cfg(feature = "serde")]
use crate::collection::Saved;
use crate::collection::{Entry, Key, handles, new_number};
use crate::parts::{MapPartId, MapParts};
use crate::references::{Live, References as _};
use crate::symbols::SymbolId;
use crate::{Changes, Error, Result};

/// An object and its part.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub(crate) struct Placed {
    pub(crate) part: MapPartId,
    pub(crate) object: MapObject,
}

handles! {
    /// A handle to an object in [`MapObjects`]. It stays valid when the object
    /// moves to another part.
    ObjectId => [];
}

/// The map's objects, in the order they were added in. Each object is in one of
/// the map's parts.
///
/// Add objects with [`crate::Omap::add_object`] and move them with
/// [`crate::Omap::move_object`] or [`crate::Omap::move_objects`], which check that
/// the part is in the map. An object that moves to another part keeps its handle
/// and its place in the order.
///
/// Clones share their objects. A map can have very many, so changing one also
/// copies only a small piece of the index, not all of it.
///
/// An object in a part that is not in the map fails [`crate::Omap::validate`]
/// and is removed by [`crate::Omap::prune_dangling_references`]. Empty line
/// and area objects are kept, but not written.
#[derive(Clone)]
pub struct MapObjects {
    origin: NonZeroU32,
    /// By the number in their handles. A new object gets a higher one.
    objects: OrdMap<NonZeroU32, Arc<Placed>>,
}

impl std::fmt::Debug for MapObjects {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.placed()).finish()
    }
}

impl MapObjects {
    /// No objects.
    pub(crate) fn new() -> Self {
        Self {
            origin: new_number(|_| false),
            objects: OrdMap::new(),
        }
    }

    /// The handle of the object with this number.
    fn id(&self, item: NonZeroU32) -> ObjectId {
        let origin = self.origin;
        ObjectId(Key { origin, item })
    }

    /// The object `id` names, with its part.
    fn find(&self, id: ObjectId) -> Option<&Placed> {
        let is_from_here = id.0.origin == self.origin;
        let placed = is_from_here.then(|| self.objects.get(&id.0.item))?;
        placed.map(Arc::as_ref)
    }

    /// The object `id` names, with its part, to change. Copied first if a clone
    /// shares it.
    fn find_mut(&mut self, id: ObjectId) -> Option<&mut Placed> {
        self.find(id)?;
        self.objects.get_mut(&id.0.item).map(Arc::make_mut)
    }

    /// The numbers of the objects that `matches`.
    fn numbers(&self, matches: impl Fn(&Placed) -> bool) -> Vec<NonZeroU32> {
        let matching = self.objects.iter().filter(|(_, placed)| matches(placed));
        matching.map(|(item, _)| *item).collect()
    }

    /// The number of objects.
    pub fn len(&self) -> usize {
        self.objects.len()
    }

    /// Whether there are no objects.
    pub fn is_empty(&self) -> bool {
        self.objects.is_empty()
    }

    /// Whether `id` names an object here.
    pub fn contains(&self, id: ObjectId) -> bool {
        self.find(id).is_some()
    }

    /// The object `id` names, or `None` if it was removed.
    pub fn get(&self, id: ObjectId) -> Option<&MapObject> {
        Some(&self.find(id)?.object)
    }

    /// The object `id` names, to change.
    pub fn get_mut(&mut self, id: ObjectId) -> Option<&mut MapObject> {
        Some(&mut self.find_mut(id)?.object)
    }

    /// The part of `id`'s object, or `None` if it was removed.
    pub fn part_of(&self, id: ObjectId) -> Option<MapPartId> {
        Some(self.find(id)?.part)
    }

    /// Adds an object to `part`, which the caller has checked is in the map.
    /// See [`crate::Omap::add_object`].
    pub(crate) fn add(&mut self, part: MapPartId, object: impl Into<MapObject>) -> ObjectId {
        let item = new_number(|item| self.objects.contains_key(item));
        let object = object.into();
        let _none = self.objects.insert(item, Arc::new(Placed { part, object }));
        self.id(item)
    }

    /// Replaces `id`'s object and returns the old one. The kind may change.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotFound`] if `id` names no object.
    pub fn replace(&mut self, id: ObjectId, object: impl Into<MapObject>) -> Result<MapObject> {
        let old = self.get_mut(id).ok_or(Error::NotFound)?;
        Ok(std::mem::replace(old, object.into()))
    }

    /// Moves `id`'s object to `part`. The caller has checked that both are in the
    /// map. See [`crate::Omap::move_objects`].
    pub(crate) fn move_to(&mut self, id: ObjectId, part: MapPartId) {
        if self.part_of(id) != Some(part)
            && let Some(placed) = self.find_mut(id)
        {
            placed.part = part;
        }
    }

    /// Removes and returns `id`'s object.
    pub fn remove(&mut self, id: ObjectId) -> Option<MapObject> {
        self.find(id)?;
        let placed = self.objects.remove(&id.0.item)?;
        Some(Arc::unwrap_or_clone(placed).object)
    }

    /// Removes every object. Their handles never resolve again.
    pub fn clear(&mut self) {
        self.objects = OrdMap::new();
    }

    /// Removes and returns every object that `matches`.
    ///
    /// ```
    /// # use std::collections::HashSet;
    /// # use geo_types::Point;
    /// # use std::num::NonZeroU32;
    /// # use omap::{Omap, objects::{ObjectId, PointObject}};
    /// # let mut map = Omap::new(NonZeroU32::new(15_000).expect("nonzero"));
    /// # let _kept = map.add_object(PointObject::new(None, Point::new(1., 2.)));
    /// # let id = map.add_object(PointObject::new(None, Point::new(3., 4.)));
    /// let selection: HashSet<ObjectId> = HashSet::from([id]);
    /// let removed = map.objects.remove_where(|object| selection.contains(&object.id()));
    /// # assert_eq!((removed.len(), map.objects.len()), (1, 1));
    /// ```
    pub fn remove_where(
        &mut self,
        matches: impl Fn(Entry<'_, ObjectId, MapObject>) -> bool,
    ) -> Vec<MapObject> {
        let matching = self.iter().filter(|object| matches(*object));
        let ids: Vec<_> = matching.map(Entry::id).collect();
        ids.into_iter().filter_map(|id| self.remove(id)).collect()
    }

    /// Removes and returns every object drawn with `symbol`.
    pub fn remove_by_symbol(&mut self, symbol: SymbolId) -> Vec<MapObject> {
        self.remove_where(|object| object.symbol() == Some(symbol))
    }

    /// Every object with its handle.
    pub fn iter(
        &self,
    ) -> impl DoubleEndedIterator<Item = Entry<'_, ObjectId, MapObject>> + ExactSizeIterator {
        let objects = self.objects.iter();
        objects.map(|(item, placed)| Entry::new(self.id(*item), &placed.object))
    }

    /// What changed here since `base`, an earlier clone of these objects. See
    /// [`Changes`]. An object moved to another part counts as changed. This skips
    /// what the two share, so it takes little time for a few changes.
    pub fn changes_since(&self, base: &Self) -> Changes<ObjectId> {
        let mut changes = Changes::default();
        for item in base.objects.diff(&self.objects) {
            match item {
                DiffItem::Add(item, _) => changes.added.push(self.id(*item)),
                DiffItem::Update { new: (item, _), .. } => changes.changed.push(self.id(*item)),
                DiffItem::Remove(item, _) => changes.removed.push(base.id(*item)),
            }
        }
        changes
    }

    /// Every object in `part` with its handle.
    pub fn iter_in(
        &self,
        part: MapPartId,
    ) -> impl DoubleEndedIterator<Item = Entry<'_, ObjectId, MapObject>> {
        let objects = self.objects.iter();
        objects
            .filter(move |(_, placed)| placed.part == part)
            .map(|(item, placed)| Entry::new(self.id(*item), &placed.object))
    }

    /// Every object.
    pub fn values(&self) -> impl DoubleEndedIterator<Item = &MapObject> + ExactSizeIterator {
        self.objects.values().map(|placed| &placed.object)
    }

    /// Every object, to change.
    pub fn values_mut(&mut self) -> impl ExactSizeIterator<Item = &mut MapObject> {
        let objects = self.objects.iter_mut();
        objects.map(|(_, placed)| &mut Arc::make_mut(placed).object)
    }

    /// Every object in `part`, to change.
    pub fn values_mut_in(&mut self, part: MapPartId) -> impl Iterator<Item = &mut MapObject> {
        self.placed_mut(move |_, placed| placed.part == part)
    }

    /// Every object that `matches`, to change. Only those are copied, but all of
    /// the index is: to change a few objects of a map with clones, use
    /// [`Self::get_mut`] on each.
    pub fn filter_mut(
        &mut self,
        matches: impl Fn(Entry<'_, ObjectId, MapObject>) -> bool,
    ) -> impl Iterator<Item = &mut MapObject> {
        self.placed_mut(move |id, placed| matches(Entry::new(id, &placed.object)))
    }

    /// Every object that `matches`, to change. Copies nothing if there is none.
    fn placed_mut(
        &mut self,
        matches: impl Fn(ObjectId, &Placed) -> bool,
    ) -> impl Iterator<Item = &mut MapObject> {
        let origin = self.origin;
        let matches = move |item: &NonZeroU32, placed: &Placed| {
            let item = *item;
            matches(ObjectId(Key { origin, item }), placed)
        };
        let any = self
            .objects
            .iter()
            .any(|(item, placed)| matches(item, placed));
        let objects = any.then(|| self.objects.iter_mut());
        objects
            .into_iter()
            .flatten()
            .filter(move |(item, placed)| matches(item, placed))
            .map(|(_, placed)| &mut Arc::make_mut(placed).object)
    }

    /// The objects drawn with `symbol`.
    pub fn by_symbol(&self, symbol: SymbolId) -> impl Iterator<Item = &MapObject> {
        self.values()
            .filter(move |object| object.symbol() == Some(symbol))
    }

    /// The objects drawn with `symbol`, to change.
    pub fn by_symbol_mut(&mut self, symbol: SymbolId) -> impl Iterator<Item = &mut MapObject> {
        self.filter_mut(move |object| object.symbol() == Some(symbol))
    }
}

impl MapObjects {
    /// Every object with its part.
    pub(crate) fn placed(&self) -> impl Iterator<Item = &Placed> {
        self.objects.values().map(Arc::as_ref)
    }

    /// Moves every object of `from` to `into`.
    pub(crate) fn move_all(&mut self, from: MapPartId, into: MapPartId) {
        for item in self.numbers(|placed| placed.part == from) {
            self.move_to(self.id(item), into);
        }
    }

    /// Removes and returns every object of `part`.
    pub(crate) fn remove_in(&mut self, part: MapPartId) -> Vec<MapObject> {
        let numbers = self.numbers(|placed| placed.part == part);
        let ids = numbers.into_iter().map(|item| self.id(item));
        let ids: Vec<_> = ids.collect();
        ids.into_iter().filter_map(|id| self.remove(id)).collect()
    }

    /// Removes every object whose part is not in `parts`.
    pub(crate) fn remove_outside(&mut self, parts: &MapParts) {
        for item in self.numbers(|placed| !parts.contains(placed.part)) {
            let _dropped = self.objects.remove(&item);
        }
    }

    /// Removes references to missing symbols.
    pub(crate) fn prune(&mut self, live: &Live) {
        for item in self.numbers(|placed| placed.object.dangles(live)) {
            if let Some(object) = self.get_mut(self.id(item)) {
                object.prune(live);
            }
        }
    }
}

#[cfg(feature = "serde")]
impl serde::Serialize for MapObjects {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let objects = self.objects.iter().map(|(item, placed)| (*item, &**placed));
        Saved::new(self.origin, objects).serialize(serializer)
    }
}

#[cfg(feature = "serde")]
impl<'de> serde::Deserialize<'de> for MapObjects {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let saved = Saved::deserialize(deserializer)?;
        Ok(Self {
            origin: saved.origin,
            objects: saved.into_items()?,
        })
    }
}
