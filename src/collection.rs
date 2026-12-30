//! An ordered collection with stable handles, copied on write.
//!
//! Each item has a handle. A handle stays valid when other items are added,
//! removed or reordered, and in clones of the map. Once its item is removed, a
//! handle never resolves again.
//!
//! A handle records which collection issued it, and a clone of the collection
//! counts as the same one. Used on another map's collection, it names nothing,
//! like a handle to a removed item.
//!
//! No two items get the same number, not even in clones. So after going back to a
//! clone to undo, a handle to an undone item does not resolve to a new one.
//!
//! Cloning is cheap: clones share every item. The first change to a shared
//! collection copies its index, and changing an item copies only that item.

use std::num::NonZeroU32;
use std::ops::Deref;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, LazyLock};

use indexmap::IndexMap;

use crate::{Error, Result};
use sealed::RawHandle as _;

/// 32 random bits.
pub(crate) fn random() -> u32 {
    use std::hash::BuildHasher as _;
    std::hash::RandomState::new().hash_one(0_u8) as u32
}

/// A number that is not `taken`, from a counter shared by the process. The counter
/// starts at a random point, so a number read back with serde, or one from another
/// process, is given again only by chance.
fn new_number(taken: impl Fn(&NonZeroU32) -> bool) -> NonZeroU32 {
    static NEXT: LazyLock<AtomicU32> = LazyLock::new(|| AtomicU32::new(random()));
    loop {
        let number = NonZeroU32::new(NEXT.fetch_add(1, Ordering::Relaxed));
        if let Some(number) = number.filter(|number| !taken(number)) {
            return number;
        }
    }
}

/// What a handle to an item of a [`Collection`] holds.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Key {
    /// The collection that issued it. Clones of a collection share it.
    origin: NonZeroU32,
    item: NonZeroU32,
}

#[cfg(feature = "rsmap")]
impl Key {
    /// A handle to an item whose collection and item numbers are known.
    pub(crate) fn from_numbers(origin: NonZeroU32, item: NonZeroU32) -> Self {
        Self { origin, item }
    }

    /// The item number if this key is from the given collection.
    pub(crate) fn number_in(self, origin: NonZeroU32) -> Option<NonZeroU32> {
        (self.origin == origin).then_some(self.item)
    }
}

/// The traits behind [`Handle`] and [`Kind`]. They are public so they can
/// appear in public signatures, but other crates cannot name them, so cannot
/// implement them or call their methods.
pub(crate) mod sealed {
    use super::Key;

    /// What makes a type a [`super::Handle`].
    pub trait RawHandle: Copy {
        /// What the set stores.
        type Item: Clone;

        /// What a lookup returns.
        type Target;

        fn from_key(key: Key) -> Self;

        fn key(self) -> Key;

        /// `None` if the item is of a kind this handle cannot name.
        fn narrow(item: &Self::Item) -> Option<&Self::Target>;

        /// As [`Self::narrow`], to change.
        fn narrow_mut(item: &mut Self::Item) -> Option<&mut Self::Target>;
    }

    /// What makes a type a [`super::Kind`].
    pub trait RawKind: Sized + Into<<Self::Id as RawHandle>::Item> + 'static {
        /// The handle to an item of this kind.
        type Id: RawHandle<Target = Self>;
    }
}

/// A handle to a color, symbol or part.
///
/// A handle has two associated types:
///
/// - `Item`: what its set stores, such as [`crate::symbols::Symbol`].
/// - `Target`: what a lookup returns. A [`crate::symbols::LineSymbolId`]
///   returns a [`crate::symbols::LineSymbol`].
///
/// Write a bound as `I: Handle<Item = Symbol>`. Only this crate implements
/// `Handle`:
///
/// ```compile_fail
/// // Does not compile
/// #[derive(Clone, Copy)]
/// struct Forged;
/// impl omap::Handle for Forged {}
/// ```
pub trait Handle: sealed::RawHandle {}

impl<T: sealed::RawHandle> Handle for T {}

/// An item type, with `Id` as its handle: [`crate::symbols::LineSymbol`] has
/// [`crate::symbols::LineSymbolId`]. Only this crate implements `Kind`.
pub trait Kind: sealed::RawKind {}

impl<T: sealed::RawKind> Kind for T {}

/// Defines handles, each with the wider handles it converts into with `From`. To
/// go the other way, use `narrow` of the set or of [`Entry`].
macro_rules! handles {
    ($($(#[$meta:meta])* $name:ident => [$($wider:ident),*];)+) => {$(
        $(#[$meta])*
        ///
        /// Stops resolving once what it names is removed, and resolves in no
        /// other map.
        #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
        #[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
        pub struct $name($crate::collection::Key);

        $(impl From<$name> for $wider {
            fn from(value: $name) -> Self {
                Self(value.0)
            }
        })*
    )+};
}
pub(crate) use handles;

/// Implements [`Handle`] for handles by the pattern of the items each can name
/// and what is `$found` in it.
macro_rules! resolves_to {
    ($($id:ident: $item:ident => $target:ident, $pattern:pat => $found:ident;)+) => {$(
        impl $crate::collection::sealed::RawHandle for $id {
            type Item = $item;
            type Target = $target;

            fn from_key(key: $crate::collection::Key) -> Self {
                Self(key)
            }

            fn key(self) -> $crate::collection::Key {
                self.0
            }

            fn narrow(item: &$item) -> Option<&$target> {
                match item {
                    $pattern => Some($found),
                    #[allow(unreachable_patterns, clippy::allow_attributes, reason = "for handles to every kind")]
                    _ => None,
                }
            }

            fn narrow_mut(item: &mut $item) -> Option<&mut $target> {
                match item {
                    $pattern => Some($found),
                    #[allow(unreachable_patterns, clippy::allow_attributes, reason = "for handles to every kind")]
                    _ => None,
                }
            }
        }
    )+};
}
pub(crate) use resolves_to;

/// Implements [`Kind`] for item types by their handles.
macro_rules! kinds {
    ($($kind:ident => $id:ident;)+) => {$(
        impl $crate::collection::sealed::RawKind for $kind {
            type Id = $id;
        }
    )+};
}
pub(crate) use kinds;

/// An item and its handle, as returned by lookups and iteration.
///
/// Dereferences to the item. Take the handle with [`Entry::id`] before you
/// change the set.
#[derive(Debug)]
pub struct Entry<'a, Id, T> {
    id: Id,
    value: &'a T,
}

impl<Id: Copy, T> Clone for Entry<'_, Id, T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<Id: Copy, T> Copy for Entry<'_, Id, T> {}

impl<'a, Id: Copy, T> Entry<'a, Id, T> {
    pub(crate) fn new(id: Id, value: &'a T) -> Self {
        Self { id, value }
    }

    /// The item's handle.
    pub fn id(self) -> Id {
        self.id
    }

    /// The item, borrowed for as long as the collection is.
    pub fn value(self) -> &'a T {
        self.value
    }
}

impl<Id: Handle> Entry<'_, Id, Id::Item> {
    /// The item's handle as type `I`, or `None` if `I` cannot name this kind.
    ///
    /// ```
    /// # use omap::{Code, symbols::{LinePathSymbolId, LineSymbol, PointSymbolId, SymbolSet}};
    /// let mut symbol_set = SymbolSet::new("Custom");
    /// let _ = symbol_set.add(LineSymbol::new(Code::new(101, 0, 0), "Contour"));
    /// let contour = symbol_set.find_by_code(Code::new(101, 0, 0)).expect("was added");
    /// assert!(contour.narrow::<LinePathSymbolId>().is_some());
    /// assert!(contour.narrow::<PointSymbolId>().is_none());
    /// ```
    pub fn narrow<I: Handle<Item = Id::Item>>(self) -> Option<I> {
        I::narrow(self.value)?;
        Some(I::from_key(self.id.key()))
    }
}

impl<Id, T> Deref for Entry<'_, Id, T> {
    type Target = T;

    fn deref(&self) -> &T {
        self.value
    }
}

/// An ordered collection with stable handles. See the [module docs](self).
pub(crate) struct Collection<Id: Handle> {
    origin: NonZeroU32,
    items: Arc<Items<Id::Item>>,
}

/// Items by the number in their handles, in order.
type Items<T> = IndexMap<NonZeroU32, Arc<T>>;

/// What changed in a set since an earlier clone of it.
///
/// An item counts as changed if its value differs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Changes<Id> {
    /// Items added since, in their order here.
    pub added: Vec<Id>,
    /// Items in both whose value was changed here.
    pub changed: Vec<Id>,
    /// Items removed since, in their order in the clone.
    pub removed: Vec<Id>,
    /// Whether the items in both are in another order here. Never for objects,
    /// which stay in the order they were added in.
    pub reordered: bool,
}

impl<Id> Default for Changes<Id> {
    fn default() -> Self {
        Self {
            added: Vec::new(),
            changed: Vec::new(),
            removed: Vec::new(),
            reordered: false,
        }
    }
}

impl<Id> Changes<Id> {
    /// Whether no item changed.
    pub fn is_empty(&self) -> bool {
        self.added.is_empty()
            && self.changed.is_empty()
            && self.removed.is_empty()
            && !self.reordered
    }
}

impl<Id: Handle> Clone for Collection<Id> {
    fn clone(&self) -> Self {
        Self {
            origin: self.origin,
            items: Arc::clone(&self.items),
        }
    }
}

impl<Id: Handle> Default for Collection<Id> {
    fn default() -> Self {
        Self {
            origin: new_number(|_| false),
            items: Arc::new(IndexMap::new()),
        }
    }
}

impl<Id: Handle> std::fmt::Debug for Collection<Id>
where
    Id::Item: std::fmt::Debug,
{
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.values()).finish()
    }
}

/// The entry of an item in the collection of this `origin`.
fn entry<'a, Id: Handle>(
    origin: NonZeroU32,
    (item, value): (&NonZeroU32, &'a Arc<Id::Item>),
) -> Entry<'a, Id, Id::Item> {
    let key = Key {
        origin,
        item: *item,
    };
    Entry::new(Id::from_key(key), value)
}

impl<Id: Handle> Collection<Id> {
    /// The number of items.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Whether there are no items.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// The item `key` names, whatever its kind.
    fn find(&self, key: Key) -> Option<&Arc<Id::Item>> {
        self.items
            .get(&key.item)
            .filter(|_| key.origin == self.origin)
    }

    /// The position of `id`'s item. `None` if it was removed or is of
    /// another kind.
    pub fn position<I: Handle<Item = Id::Item>>(&self, id: I) -> Option<usize> {
        self.get(id)?;
        self.items.get_index_of(&id.key().item)
    }

    /// What changed here since `base`, an earlier clone of this collection.
    pub fn changes_since(&self, base: &Self) -> Changes<Id>
    where
        Id::Item: PartialEq,
    {
        let mut changes = Changes::default();
        if Arc::ptr_eq(&self.items, &base.items) {
            return changes;
        }
        // The position in `base` of the last item in both.
        let mut last = 0;
        for entry in self.iter() {
            let id = entry.id();
            match base.position(id) {
                None => changes.added.push(id),
                Some(position) => {
                    changes.reordered |= position < last;
                    last = position;
                    let is_same = |old: Entry<'_, Id, Id::Item>| {
                        std::ptr::eq(old.value(), entry.value()) || old.value() == entry.value()
                    };
                    if !base.at(position).is_some_and(is_same) {
                        changes.changed.push(id);
                    }
                }
            }
        }
        changes.removed = base
            .iter()
            .map(Entry::id)
            .filter(|id| !self.contains(*id))
            .collect();
        changes
    }

    /// Whether `id` is from this collection or a clone of it. The item may since
    /// have been removed, or have been added to a clone only.
    pub fn issued<I: Handle<Item = Id::Item>>(&self, id: I) -> bool {
        id.key().origin == self.origin
    }

    /// Whether `id` names an item here of its kind.
    pub fn contains<I: Handle<Item = Id::Item>>(&self, id: I) -> bool {
        self.get(id).is_some()
    }

    /// The item `id` names. `None` if it was removed or is of another kind.
    pub fn get<I: Handle<Item = Id::Item>>(&self, id: I) -> Option<&I::Target> {
        I::narrow(self.find(id.key())?)
    }

    /// `id` as a handle of type `I`. `None` if its item was removed or is of a
    /// kind `I` cannot name.
    pub fn narrow<I: Handle<Item = Id::Item>>(
        &self,
        id: impl Handle<Item = Id::Item>,
    ) -> Option<I> {
        let candidate = I::from_key(id.key());
        self.contains(candidate).then_some(candidate)
    }

    /// The item at `position`.
    pub fn at(&self, position: usize) -> Option<Entry<'_, Id, Id::Item>> {
        Some(entry(self.origin, self.items.get_index(position)?))
    }

    /// The items to change, copied first if a clone shares them. Each item can
    /// still be shared.
    fn items_mut(&mut self) -> &mut Items<Id::Item> {
        Arc::make_mut(&mut self.items)
    }

    /// The number this collection has in its handles.
    #[cfg(feature = "rsmap")]
    pub fn origin(&self) -> NonZeroU32 {
        self.origin
    }

    /// The number `id` has in its collection.
    #[cfg(feature = "rsmap")]
    pub fn number(id: Id) -> NonZeroU32 {
        id.key().item
    }

    /// The handle to the item with this number, which need not be here.
    #[cfg(feature = "rsmap")]
    pub fn id(&self, number: NonZeroU32) -> Id {
        Id::from_key(Key::from_numbers(self.origin, number))
    }

    /// Adds `item` at the end with this number. Returns whether no other has it;
    /// if one does, nothing is added.
    #[cfg(feature = "rsmap")]
    pub fn push_numbered(&mut self, number: NonZeroU32, item: Id::Item) -> bool {
        let is_new = !self.items.contains_key(&number);
        if is_new {
            let _none = self.items_mut().insert(number, Arc::new(item));
        }
        is_new
    }

    /// Adds `value` at the end and returns its typed handle.
    pub fn push<K: Kind>(&mut self, value: K) -> K::Id
    where
        K::Id: Handle<Item = Id::Item>,
    {
        self.insert_in(self.len(), value)
    }

    /// Inserts `value` at `position`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::PositionOutOfRange`] if `position > self.len()`.
    pub fn insert<K: Kind>(&mut self, position: usize, value: K) -> Result<K::Id>
    where
        K::Id: Handle<Item = Id::Item>,
    {
        let len = self.len();
        if position > len {
            return Err(Error::PositionOutOfRange { position, len });
        }
        Ok(self.insert_in(position, value))
    }

    /// Inserts `value` at `position`, which is at most the length.
    fn insert_in<K: Kind>(&mut self, position: usize, value: K) -> K::Id
    where
        K::Id: Handle<Item = Id::Item>,
    {
        let item = new_number(|item| self.items.contains_key(item));
        let value = Arc::new(value.into());
        let _none = self.items_mut().shift_insert(position, item, value);
        K::Id::from_key(Key {
            origin: self.origin,
            item,
        })
    }

    /// Swaps the items at two positions.
    ///
    /// # Errors
    ///
    /// Returns [`Error::PositionOutOfRange`] if either position is past the
    /// end.
    pub fn swap(&mut self, first: usize, second: usize) -> Result<()> {
        let len = self.len();
        if let Some(position) = [first, second].into_iter().find(|&p| p >= len) {
            return Err(Error::PositionOutOfRange { position, len });
        }
        self.items_mut().swap_indices(first, second);
        Ok(())
    }

    /// Sorts the items by `key`. The sort is stable.
    pub fn sort_by_key<S: Ord>(&mut self, key: impl Fn(&Id::Item) -> S) {
        self.items_mut().sort_by(|_, a, _, b| key(a).cmp(&key(b)));
    }

    /// Every item with its handle.
    pub fn iter(&self) -> Iter<'_, Id> {
        Iter {
            origin: self.origin,
            items: self.items.iter(),
        }
    }

    /// Every item of kind `K` with its typed handle.
    pub fn iter_of<K: Kind>(&self) -> impl Iterator<Item = Entry<'_, K::Id, K>>
    where
        K::Id: Handle<Item = Id::Item>,
    {
        self.iter()
            .filter_map(|entry| Some(Entry::new(entry.narrow()?, K::Id::narrow(entry.value())?)))
    }

    /// Every item.
    pub fn values(&self) -> impl DoubleEndedIterator<Item = &Id::Item> + ExactSizeIterator + Clone {
        self.items.values().map(Arc::as_ref)
    }

    /// Removes and returns `id`'s item. The item is cloned if a clone of the
    /// collection shares it.
    pub fn remove<I: Handle<Item = Id::Item>>(&mut self, id: I) -> Option<Id::Item> {
        self.get(id)?;
        let item = self.items_mut().shift_remove(&id.key().item)?;
        Some(Arc::unwrap_or_clone(item))
    }

    /// Removes and returns every item that `matches`.
    pub fn remove_where(
        &mut self,
        matches: impl Fn(Entry<'_, Id, Id::Item>) -> bool,
    ) -> Vec<Id::Item> {
        // Items that a clone shares are not copied for nothing.
        let Some(first) = self.iter().position(&matches) else {
            return Vec::new();
        };
        let origin = self.origin;
        // The first one matches: it is not asked about again.
        let mut is_first = true;
        self.items_mut()
            .extract_if(first.., |item, value| {
                std::mem::take(&mut is_first) || matches(entry(origin, (item, value)))
            })
            .map(|(_, item)| Arc::unwrap_or_clone(item))
            .collect()
    }

    /// `id`'s item, to change. Copied first if a clone shares it.
    pub fn get_mut<I: Handle<Item = Id::Item>>(&mut self, id: I) -> Option<&mut I::Target> {
        self.get(id)?;
        let item = self.items_mut().get_mut(&id.key().item)?;
        I::narrow_mut(Arc::make_mut(item))
    }

    /// Removes every item but the first.
    pub fn keep_first(&mut self) {
        self.items_mut().truncate(1);
    }

    /// Replaces what `id` names and returns the old value.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotFound`] if `id` names no item.
    pub fn replace<I: Handle<Item = Id::Item>>(
        &mut self,
        id: I,
        value: I::Target,
    ) -> Result<I::Target> {
        let old = self.get_mut(id).ok_or(Error::NotFound)?;
        Ok(std::mem::replace(old, value))
    }

    /// The item at `position`, to change. Copied first if a clone shares it.
    pub fn at_mut(&mut self, position: usize) -> Option<&mut Id::Item> {
        if position >= self.len() {
            return None;
        }
        let (_, item) = self.items_mut().get_index_mut(position)?;
        Some(Arc::make_mut(item))
    }

    /// Every item, to change. Each is copied first if a clone shares it.
    pub fn values_mut(
        &mut self,
    ) -> impl DoubleEndedIterator<Item = &mut Id::Item> + ExactSizeIterator {
        self.items_mut().values_mut().map(Arc::make_mut)
    }

    /// Every item that `matches`, to change. Only matching items are copied.
    pub fn filter_mut(
        &mut self,
        matches: impl Fn(Entry<'_, Id, Id::Item>) -> bool,
    ) -> impl Iterator<Item = &mut Id::Item> {
        let origin = self.origin;
        let first = self.iter().position(&matches);
        let items = first.is_some().then(|| self.items_mut());
        // The first one matches: it is not asked about again.
        let mut is_first = true;
        items
            .into_iter()
            .flatten()
            .skip(first.unwrap_or_default())
            .filter(move |(item, value)| {
                std::mem::take(&mut is_first) || matches(entry(origin, (item, value)))
            })
            .map(|(_, item)| Arc::make_mut(item))
    }
}

/// An iterator over items and their handles.
pub struct Iter<'a, Id: Handle> {
    origin: NonZeroU32,
    items: indexmap::map::Iter<'a, NonZeroU32, Arc<Id::Item>>,
}

impl<Id: Handle> Clone for Iter<'_, Id> {
    fn clone(&self) -> Self {
        Self {
            origin: self.origin,
            items: self.items.clone(),
        }
    }
}

impl<Id: Handle> std::fmt::Debug for Iter<'_, Id> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Iter")
            .field("remaining", &self.items.len())
            .finish()
    }
}

impl<'a, Id: Handle> Iterator for Iter<'a, Id> {
    type Item = Entry<'a, Id, Id::Item>;

    fn next(&mut self) -> Option<Self::Item> {
        Some(entry(self.origin, self.items.next()?))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.items.size_hint()
    }
}

impl<Id: Handle> DoubleEndedIterator for Iter<'_, Id> {
    fn next_back(&mut self) -> Option<Self::Item> {
        Some(entry(self.origin, self.items.next_back()?))
    }
}

impl<Id: Handle> ExactSizeIterator for Iter<'_, Id> {}

impl<Id: Handle> std::iter::FusedIterator for Iter<'_, Id> {}

/// A [`Collection`] as it is serialized. It keeps the origin, so handles saved
/// with the collection still resolve. The items are a list, as a format may not
/// keep the order of a map.
#[cfg(feature = "serde")]
#[derive(serde::Serialize, serde::Deserialize)]
struct Repr<Items> {
    origin: NonZeroU32,
    items: Items,
}

#[cfg(feature = "serde")]
impl<Id: Handle> serde::Serialize for Collection<Id>
where
    Id::Item: serde::Serialize,
{
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let items: Vec<(NonZeroU32, &Id::Item)> = self
            .items
            .iter()
            .map(|(item, value)| (*item, &**value))
            .collect();
        let origin = self.origin;
        Repr { origin, items }.serialize(serializer)
    }
}

/// Refuses two items with the same number.
#[cfg(feature = "serde")]
impl<'de, Id: Handle> serde::Deserialize<'de> for Collection<Id>
where
    Id::Item: serde::Deserialize<'de>,
{
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let Repr { origin, items } =
            Repr::<Vec<(NonZeroU32, Id::Item)>>::deserialize(deserializer)?;
        let len = items.len();
        let items: Items<Id::Item> = items
            .into_iter()
            .map(|(item, value)| (item, Arc::new(value)))
            .collect();
        if items.len() != len {
            return Err(serde::de::Error::custom("two items have the same number"));
        }
        Ok(Self {
            origin,
            items: Arc::new(items),
        })
    }
}

#[expect(clippy::unwrap_used, reason = "tests assert on known-live handles")]
#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::Collection;
    use super::sealed::RawHandle as _;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    #[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
    pub struct TestId(super::Key);

    resolves_to! {
        TestId: String => String, value => value;
    }
    kinds! {
        String => TestId;
    }

    type Strings = Collection<TestId>;

    fn collection_of(values: &[&str]) -> Strings {
        let mut collection = Strings::default();
        for value in values {
            let _id = collection.push((*value).to_owned());
        }
        collection
    }

    fn order(collection: &Strings) -> Vec<&str> {
        collection.values().map(String::as_str).collect()
    }

    fn id_at(collection: &Strings, position: usize) -> TestId {
        collection.at(position).unwrap().id()
    }

    fn ids(collection: &Strings) -> Vec<TestId> {
        collection.iter().map(|entry| entry.id()).collect()
    }

    fn value(collection: &Strings, id: TestId) -> Option<&str> {
        collection.get(id).map(String::as_str)
    }

    fn assert_consistent(collection: &Strings) {
        for (position, entry) in collection.iter().enumerate() {
            let id = entry.id();
            assert_eq!(
                collection.position(id),
                Some(position),
                "position disagrees"
            );
            assert_eq!(id_at(collection, position), id, "at disagrees");
            assert_eq!(
                value(collection, id),
                Some(entry.as_str()),
                "handle resolves elsewhere"
            );
        }
        assert_eq!(collection.iter().count(), collection.len());
    }

    #[test]
    fn a_removed_handle_never_resolves_again() {
        let mut collection = collection_of(&["a", "b", "c"]);
        let b = id_at(&collection, 1);

        assert_eq!(collection.remove(b).as_deref(), Some("b"));
        assert!(collection.get(b).is_none());

        let added = collection.push("d".to_owned());
        assert_ne!(added, b);
        assert!(collection.get(b).is_none());
        assert_consistent(&collection);
    }

    #[test]
    fn inserting_shifts_positions_and_keeps_handles() {
        let mut collection = collection_of(&["a", "c"]);
        let c = id_at(&collection, 1);

        let b = collection.insert(1, "b".to_owned()).unwrap();

        assert_eq!(order(&collection), ["a", "b", "c"]);
        assert_eq!(collection.position(b), Some(1));
        assert_eq!(collection.position(c), Some(2));
        assert_consistent(&collection);

        let front = collection.insert(0, "z".to_owned()).unwrap();
        assert_eq!(order(&collection), ["z", "a", "b", "c"]);
        assert_eq!(collection.position(front), Some(0));
        assert_eq!(collection.position(c), Some(3));
        assert_consistent(&collection);
    }

    #[test]
    fn swapping_exchanges_positions() {
        let mut collection = collection_of(&["a", "b", "c"]);
        let a = id_at(&collection, 0);
        let c = id_at(&collection, 2);

        collection.swap(0, 2).unwrap();

        assert_eq!(order(&collection), ["c", "b", "a"]);
        assert_eq!(collection.position(a), Some(2));
        assert_eq!(collection.position(c), Some(0));
        assert_consistent(&collection);

        assert!(collection.swap(0, 3).is_err());
        assert!(collection.insert(4, "d".to_owned()).is_err());
        assert_eq!(order(&collection), ["c", "b", "a"]);
    }

    #[test]
    fn sorting_reorders_values_without_invalidating_handles() {
        let mut collection = collection_of(&["c", "a", "d", "b"]);
        let ids = ids(&collection);

        collection.sort_by_key(Clone::clone);

        assert_eq!(order(&collection), ["a", "b", "c", "d"]);
        assert_eq!(value(&collection, ids[0]), Some("c"));
        assert_eq!(value(&collection, ids[1]), Some("a"));
        assert_eq!(value(&collection, ids[2]), Some("d"));
        assert_eq!(value(&collection, ids[3]), Some("b"));
        assert_eq!(collection.position(ids[0]), Some(2));
        assert_eq!(collection.position(ids[1]), Some(0));
        assert_consistent(&collection);
    }

    #[test]
    fn a_clone_is_isolated_from_changes_to_the_original() {
        let mut collection = collection_of(&["a", "b", "c"]);
        let ids = ids(&collection);
        let snapshot = collection.clone();

        collection.get_mut(ids[0]).unwrap().push('!');
        let _removed = collection.remove(ids[1]);
        let _added = collection.push("d".to_owned());
        collection.swap(0, 1).unwrap();

        assert_eq!(order(&snapshot), ["a", "b", "c"]);
        assert_eq!(value(&snapshot, ids[1]), Some("b"));
        assert_eq!(order(&collection), ["c", "a!", "d"]);
        assert_consistent(&snapshot);
        assert_consistent(&collection);
    }

    #[test]
    fn a_handle_from_another_collection_names_nothing() {
        let first = collection_of(&["a", "b"]);
        let second = collection_of(&["a", "b"]);
        let from_first = ids(&first);

        for id in from_first {
            assert_eq!(value(&second, id), None);
            assert_eq!(second.position(id), None);
            assert_eq!(second.narrow::<TestId>(id), None);
        }
    }

    #[test]
    fn a_clone_resolves_the_original_s_handles() {
        let original = collection_of(&["a", "b"]);
        let mut clone = original.clone();
        let added = clone.push("c".to_owned());

        for (id, expected) in ids(&original).into_iter().zip(["a", "b"]) {
            assert_eq!(value(&clone, id), Some(expected));
        }
        assert_eq!(value(&original, added), None, "added after the clone");
    }

    #[test]
    fn a_handle_from_an_undone_change_never_resolves_again() {
        let mut collection = collection_of(&["a"]);
        let snapshot = collection.clone();
        let undone = collection.push("b".to_owned());

        collection = snapshot;
        let added = collection.push("c".to_owned());

        assert_ne!(added, undone);
        assert_eq!(value(&collection, undone), None);
        assert_eq!(value(&collection, added), Some("c"));
    }

    #[test]
    fn an_edit_copies_only_the_item_it_touches() {
        let mut collection = collection_of(&["a", "b", "c"]);
        let ids = ids(&collection);
        let snapshot = collection.clone();

        collection.get_mut(ids[1]).unwrap().push('!');

        for &id in &ids {
            let shared = Arc::ptr_eq(
                collection.find(id.key()).unwrap(),
                snapshot.find(id.key()).unwrap(),
            );
            assert_eq!(shared, id != ids[1], "only the edited item is copied");
        }
    }

    #[test]
    fn replacing_hands_back_the_item_it_displaced() {
        let mut collection = collection_of(&["a", "b"]);
        let a = id_at(&collection, 0);

        let old = collection.replace(a, "z".to_owned());

        assert_eq!(old.expect("`a` is here"), "a");
        assert_eq!(order(&collection), ["z", "b"]);
        let _removed = collection.remove(a);
        assert!(matches!(
            collection.replace(a, "y".to_owned()),
            Err(crate::Error::NotFound)
        ));
        assert_eq!(order(&collection), ["b"]);
    }

    #[test]
    fn removing_where_takes_the_matches_and_keeps_the_rest_in_order() {
        let mut collection = collection_of(&["a1", "b1", "a2", "b2", "a3"]);
        let ids = ids(&collection);

        let removed = collection.remove_where(|value| value.starts_with('b'));

        assert_eq!(removed, ["b1", "b2"]);
        assert_eq!(order(&collection), ["a1", "a2", "a3"]);
        assert_eq!(collection.position(ids[4]), Some(2));
        assert!(!collection.contains(ids[1]));
        assert!(!collection.contains(ids[3]));
        assert_consistent(&collection);
        assert!(collection.remove_where(|value| *value == "z").is_empty());
    }

    #[test]
    fn mutating_where_copies_only_the_matches_out_of_a_shared_collection() {
        let mut collection = collection_of(&["a1", "b1", "a2"]);
        let ids = ids(&collection);
        let snapshot = collection.clone();

        for value in collection.filter_mut(|value| value.starts_with('a')) {
            value.push('!');
        }

        assert_eq!(order(&collection), ["a1!", "b1", "a2!"]);
        assert_eq!(order(&snapshot), ["a1", "b1", "a2"]);
        for (i, &id) in ids.iter().enumerate() {
            let shared = Arc::ptr_eq(
                collection.find(id.key()).unwrap(),
                snapshot.find(id.key()).unwrap(),
            );
            assert_eq!(shared, i == 1);
        }
    }

    #[test]
    fn each_item_is_asked_for_once() {
        let mut collection = collection_of(&["a", "b", "c"]);
        let asked = std::cell::Cell::new(0);
        let is_second = || {
            asked.set(asked.get() + 1);
            asked.get() == 2
        };
        assert!(collection.filter_mut(|_| is_second()).next().is_some());
        assert_eq!(asked.get(), 2, "not about those after it");
        asked.set(0);
        assert_eq!(collection.remove_where(|_| is_second()), ["b"]);
    }

    #[cfg(feature = "serde")]
    #[test]
    fn a_collection_round_trips_through_serde() {
        let mut collection = collection_of(&["c", "a", "d", "b"]);
        let doomed = id_at(&collection, 2);
        let _removed = collection.remove(doomed);
        let added = collection.push("e".to_owned());
        collection.sort_by_key(Clone::clone);

        let before: Vec<(TestId, String, usize)> = collection
            .iter()
            .map(|entry| {
                let position = collection.position(entry.id()).unwrap();
                (entry.id(), entry.value().clone(), position)
            })
            .collect();

        let json = serde_json::to_string(&collection).unwrap();
        let mut restored: Strings = serde_json::from_str(&json).unwrap();

        assert_consistent(&restored);
        assert_eq!(order(&restored), order(&collection));
        for (id, expected, position) in before {
            assert_eq!(value(&restored, id), Some(expected.as_str()));
            assert_eq!(restored.position(id), Some(position));
        }
        assert!(restored.get(doomed).is_none(), "a removed value stays gone");
        assert_eq!(value(&restored, added), Some("e"));
        let after = restored.push("f".to_owned());
        assert_ne!(after, doomed);
        assert!(restored.get(doomed).is_none());

        let mut twice: serde_json::Value = serde_json::from_str(&json).unwrap();
        twice["items"][1][0] = twice["items"][0][0].clone();
        assert!(serde_json::from_value::<Strings>(twice).is_err());
    }

    #[test]
    fn changes_since_a_clone_name_each_kind_of_edit() {
        let base = collection_of(&["a", "b", "c", "d"]);
        let ids = ids(&base);
        let mut edited = base.clone();
        assert!(edited.changes_since(&base).is_empty());

        edited.get_mut(ids[0]).unwrap().push('!');
        let _same = edited.get_mut(ids[2]).unwrap();
        let _removed = edited.remove(ids[1]);
        let added = edited.push("e".to_owned());
        let changes = edited.changes_since(&base);

        assert_eq!(changes.added, [added]);
        assert_eq!(changes.changed, [ids[0]]);
        assert_eq!(changes.removed, [ids[1]]);
        assert!(!changes.reordered, "removing and adding keep the order");

        edited.swap(1, 2).unwrap();
        assert!(edited.changes_since(&base).reordered);
    }

    #[test]
    fn nothing_is_shared_with_another_collection() {
        let base = collection_of(&["a", "b"]);
        let other = collection_of(&["a", "b"]);

        let changes = other.changes_since(&base);

        assert_eq!(changes.added, ids(&other));
        assert_eq!(changes.removed, ids(&base));
        assert!(changes.changed.is_empty());
    }

    #[test]
    fn changes_between_diverged_clones_tell_their_new_items_apart() {
        let mut left = collection_of(&["a"]);
        let mut right = left.clone();
        let in_left = left.push("left".to_owned());
        let in_right = right.push("right".to_owned());

        let changes = right.changes_since(&left);

        assert_eq!(changes.added, [in_right]);
        assert_eq!(changes.removed, [in_left]);
        assert!(changes.changed.is_empty());
        assert!(!changes.reordered);
    }
}
