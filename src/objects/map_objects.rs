use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, LazyLock};

use imbl::OrdMap;
use imbl::ordmap::DiffItem;

use super::MapObject;
use crate::collection::{Entry, random};
use crate::parts::{MapPartId, MapParts};
use crate::references::{Live, References as _};
use crate::symbols::SymbolId;
use crate::{Changes, Error, Result};

/// An object and its part. The object can be shared while its part is not, so
/// moving it to another part does not copy it.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub(crate) struct Placed {
    pub(crate) part: MapPartId,
    pub(crate) object: Arc<MapObject>,
}

/// A handle to an object in [`MapObjects`]. It stays valid when the object
/// moves to another part.
///
/// Stops resolving once what it names is removed, and resolves in no
/// other map.
///
/// Handles are in the order the objects were added in, that of `sequence`. It goes on
/// from the last object of the map, so two processes that go on from the same map give
/// the same ones. `writer` is a random number of the process, which tells their
/// objects apart.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ObjectId {
    sequence: u32,
    writer: u32,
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
    objects: OrdMap<ObjectId, Placed>,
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
            objects: OrdMap::new(),
        }
    }

    /// The handle of the next object. No other object gets it, not even in a clone or
    /// another map.
    fn new_id(&self) -> ObjectId {
        static LAST: AtomicU32 = AtomicU32::new(0);
        static WRITER: LazyLock<u32> = LazyLock::new(random);
        if let Some((last, _)) = self.objects.get_max() {
            LAST.fetch_max(last.sequence, Ordering::Relaxed);
        }
        loop {
            let id = ObjectId {
                sequence: LAST.fetch_add(1, Ordering::Relaxed).wrapping_add(1),
                writer: *WRITER,
            };
            // Only if a map read with serde had the highest number there is.
            if !self.contains(id) {
                return id;
            }
        }
    }

    /// The object `id` names, with its part, to change.
    fn find_mut(&mut self, id: ObjectId) -> Option<&mut Placed> {
        // Looking for one to change copies a piece of the index, even if there is none.
        if !self.contains(id) {
            return None;
        }
        self.objects.get_mut(&id)
    }

    /// The handles of the objects that `matches`.
    fn ids(&self, matches: impl Fn(&Placed) -> bool) -> Vec<ObjectId> {
        let matching = self.objects.iter().filter(|(_, placed)| matches(placed));
        matching.map(|(id, _)| *id).collect()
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
        self.objects.contains_key(&id)
    }

    /// The object `id` names, or `None` if it was removed.
    pub fn get(&self, id: ObjectId) -> Option<&MapObject> {
        Some(&self.objects.get(&id)?.object)
    }

    /// The object `id` names, to change. Copied first if a clone shares it.
    pub fn get_mut(&mut self, id: ObjectId) -> Option<&mut MapObject> {
        Some(Arc::make_mut(&mut self.find_mut(id)?.object))
    }

    /// The part of `id`'s object, or `None` if it was removed.
    pub fn part_of(&self, id: ObjectId) -> Option<MapPartId> {
        Some(self.objects.get(&id)?.part)
    }

    /// Adds an object to `part`, which the caller has checked is in the map.
    /// See [`crate::Omap::add_object`].
    pub(crate) fn add(&mut self, part: MapPartId, object: impl Into<MapObject>) -> ObjectId {
        let id = self.new_id();
        let object = Arc::new(object.into());
        let _none = self.objects.insert(id, Placed { part, object });
        id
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
        // As in `find_mut`.
        if !self.contains(id) {
            return None;
        }
        let placed = self.objects.remove(&id)?;
        Some(Arc::unwrap_or_clone(placed.object))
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
        objects.map(|(id, placed)| Entry::new(*id, &*placed.object))
    }

    /// What changed here since `base`, an earlier clone of these objects. See
    /// [`Changes`]. An object moved to another part counts as changed. This skips
    /// what the two share, so it takes little time for a few changes.
    pub fn changes_since(&self, base: &Self) -> Changes<ObjectId> {
        let mut changes = Changes::default();
        for item in base.objects.diff(&self.objects) {
            match item {
                DiffItem::Add(id, _) => changes.added.push(*id),
                DiffItem::Update { new: (id, _), .. } => changes.changed.push(*id),
                DiffItem::Remove(id, _) => changes.removed.push(*id),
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
            .map(|(id, placed)| Entry::new(*id, &*placed.object))
    }

    /// Every object.
    pub fn values(&self) -> impl DoubleEndedIterator<Item = &MapObject> + ExactSizeIterator {
        self.objects.values().map(|placed| &*placed.object)
    }

    /// Every object, to change.
    pub fn values_mut(&mut self) -> impl ExactSizeIterator<Item = &mut MapObject> {
        let objects = self.objects.iter_mut();
        objects.map(|(_, placed)| Arc::make_mut(&mut placed.object))
    }

    /// Every object in `part`, to change.
    pub fn values_mut_in(&mut self, part: MapPartId) -> impl Iterator<Item = &mut MapObject> {
        self.placed_mut(move |_, placed| placed.part == part)
    }

    /// Every object that `matches`, to change. Only those are copied, but the index is
    /// too, as far as the caller goes on: to change a few objects of a map with clones,
    /// use [`Self::get_mut`] on each.
    pub fn filter_mut(
        &mut self,
        matches: impl Fn(Entry<'_, ObjectId, MapObject>) -> bool,
    ) -> impl Iterator<Item = &mut MapObject> {
        self.placed_mut(move |id, placed| matches(Entry::new(id, &placed.object)))
    }

    /// Every object that `matches`, which is asked once for each, to change. Copies
    /// nothing if there is none.
    fn placed_mut(
        &mut self,
        matches: impl Fn(ObjectId, &Placed) -> bool,
    ) -> impl Iterator<Item = &mut MapObject> {
        let mut objects = self.objects.iter();
        let first = objects.position(|(id, placed)| matches(*id, placed));
        let objects = first.is_some().then(|| self.objects.iter_mut());
        // The first one matches: it is not asked about again.
        let mut is_first = true;
        objects
            .into_iter()
            .flatten()
            .skip(first.unwrap_or_default())
            .filter(move |(id, placed)| std::mem::take(&mut is_first) || matches(**id, placed))
            .map(|(_, placed)| Arc::make_mut(&mut placed.object))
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
    /// Every object with its part and its number: what tells it apart in the map, in
    /// the order of the objects.
    #[cfg(feature = "rsmap")]
    pub(crate) fn numbered(&self) -> impl Iterator<Item = ([u32; 2], &Placed)> {
        let objects = self.objects.iter();
        objects.map(|(id, placed)| ([id.sequence, id.writer], placed))
    }

    /// Adds an object to `part` with a number of [`Self::numbered`], or returns the
    /// object if another has the number.
    #[cfg(feature = "rsmap")]
    pub(crate) fn add_numbered(
        &mut self,
        [sequence, writer]: [u32; 2],
        part: MapPartId,
        object: MapObject,
    ) -> Result<(), MapObject> {
        let id = ObjectId { sequence, writer };
        if self.contains(id) {
            return Err(object);
        }
        let object = Arc::new(object);
        let _none = self.objects.insert(id, Placed { part, object });
        Ok(())
    }

    /// Every object with its part.
    pub(crate) fn placed(&self) -> impl Iterator<Item = &Placed> {
        self.objects.values()
    }

    /// Moves every object of `from` to `into`.
    pub(crate) fn move_all(&mut self, from: MapPartId, into: MapPartId) {
        for id in self.ids(|placed| placed.part == from) {
            self.move_to(id, into);
        }
    }

    /// Removes and returns every object of `part`.
    pub(crate) fn remove_in(&mut self, part: MapPartId) -> Vec<MapObject> {
        let ids = self.ids(|placed| placed.part == part);
        ids.into_iter().filter_map(|id| self.remove(id)).collect()
    }

    /// Removes every object whose part is not in `parts`.
    pub(crate) fn remove_outside(&mut self, parts: &MapParts) {
        for id in self.ids(|placed| !parts.contains(placed.part)) {
            let _dropped = self.objects.remove(&id);
        }
    }

    /// Removes references to missing symbols.
    pub(crate) fn prune(&mut self, live: &Live) {
        for id in self.ids(|placed| placed.object.dangles(live)) {
            if let Some(object) = self.get_mut(id) {
                object.prune(live);
            }
        }
    }
}

/// As a list, as a format may not keep the order of a map.
#[cfg(feature = "serde")]
impl serde::Serialize for MapObjects {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.objects.iter())
    }
}

/// Refuses two objects with the same handle.
#[cfg(feature = "serde")]
impl<'de> serde::Deserialize<'de> for MapObjects {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let objects = Vec::<(ObjectId, Placed)>::deserialize(deserializer)?;
        let len = objects.len();
        let objects: OrdMap<_, _> = objects.into_iter().collect();
        if objects.len() != len {
            return Err(serde::de::Error::custom("two objects have the same handle"));
        }
        Ok(Self { objects })
    }
}
