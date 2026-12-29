use super::{Cmyk, Color, ColorId, Rgb};

use crate::references::{Live, References as _};
use crate::{Changes, Collection, Entry, Handle, Iter, Kind, Result};

/// The map's colors, in priority order.
///
/// A color's position is its priority: a color is drawn on top of every
/// color after it.
#[derive(Debug, Clone, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(transparent))]
pub struct ColorSet {
    pub(crate) colors: Collection<ColorId>,
}

impl ColorSet {
    /// An empty color set.
    pub fn new() -> Self {
        Self::default()
    }

    /// The number of colors.
    pub fn len(&self) -> usize {
        self.colors.len()
    }

    /// Whether there are no colors.
    pub fn is_empty(&self) -> bool {
        self.colors.is_empty()
    }

    /// Whether this set issued `id`, even if the color was since removed.
    pub(crate) fn issued(&self, id: ColorId) -> bool {
        self.colors.issued(id)
    }

    /// Whether `id` names a color here of its kind.
    pub fn contains<I: Handle<Item = Color>>(&self, id: I) -> bool {
        self.colors.contains(id)
    }

    /// The priority of the color `id` names, or `None` if it was removed.
    pub fn position(&self, id: impl Handle<Item = Color>) -> Option<usize> {
        self.colors.position(id)
    }

    /// The color at priority `position`.
    pub fn at(&self, position: usize) -> Option<Entry<'_, ColorId, Color>> {
        self.colors.at(position)
    }

    /// The color at `position`, to change.
    pub fn at_mut(&mut self, position: usize) -> Option<&mut Color> {
        self.colors.at_mut(position)
    }

    /// Adds a color with the lowest priority and returns its typed handle.
    pub fn add<C: Kind>(&mut self, color: C) -> C::Id
    where
        C::Id: Handle<Item = Color>,
    {
        self.colors.push(color)
    }

    /// Inserts a color at priority `position`.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::PositionOutOfRange`] if `position > self.len()`.
    pub fn insert<C: Kind>(&mut self, position: usize, color: C) -> Result<C::Id>
    where
        C::Id: Handle<Item = Color>,
    {
        self.colors.insert(position, color)
    }

    /// The color `id` names, or `None` if it was removed.
    pub fn get<I: Handle<Item = Color>>(&self, id: I) -> Option<&I::Target> {
        self.colors.get(id)
    }

    /// `id` as a handle of type `I`, or `None` if its color was removed or is
    /// of the other kind.
    pub fn narrow<I: Handle<Item = Color>>(&self, id: impl Handle<Item = Color>) -> Option<I> {
        self.colors.narrow(id)
    }

    /// The color `id` names, to change.
    pub fn get_mut<I: Handle<Item = Color>>(&mut self, id: I) -> Option<&mut I::Target> {
        self.colors.get_mut(id)
    }

    /// Replaces `id`'s color and returns the old one. With a typed handle the new
    /// one is of the same kind. With a [`ColorId`] the kind may change, as with
    /// [`Self::get_mut`].
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::NotFound`] if `id` names no
    /// color.
    pub fn replace<C: Kind>(&mut self, id: C::Id, color: C) -> Result<C>
    where
        C::Id: Handle<Item = Color>,
    {
        self.colors.replace(id, color)
    }

    /// Swaps the priorities of two colors.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::PositionOutOfRange`] if either position is past the
    /// end.
    pub fn swap(&mut self, first: usize, second: usize) -> Result<()> {
        self.colors.swap(first, second)
    }

    /// Removes and returns `id`'s color. Symbols that use it keep a handle
    /// that no longer resolves.
    pub fn remove(&mut self, id: impl Handle<Item = Color>) -> Option<Color> {
        self.colors.remove(id)
    }

    /// Every color with its handle.
    pub fn iter(&self) -> Iter<'_, ColorId> {
        self.colors.iter()
    }

    /// What changed here since `base`, an earlier clone of these colors. See
    /// [`Changes`].
    pub fn changes_since(&self, base: &Self) -> Changes<ColorId> {
        self.colors.changes_since(&base.colors)
    }

    /// Every color.
    pub fn values(&self) -> impl DoubleEndedIterator<Item = &Color> + ExactSizeIterator + Clone {
        self.colors.values()
    }

    /// Every color, to change.
    pub fn values_mut(
        &mut self,
    ) -> impl DoubleEndedIterator<Item = &mut Color> + ExactSizeIterator {
        self.colors.values_mut()
    }

    /// Every color that `matches`, to change.
    pub fn filter_mut(
        &mut self,
        matches: impl Fn(Entry<'_, ColorId, Color>) -> bool,
    ) -> impl Iterator<Item = &mut Color> {
        self.colors.filter_mut(matches)
    }

    /// Removes and returns every color that `matches`.
    pub fn remove_where(
        &mut self,
        matches: impl Fn(Entry<'_, ColorId, Color>) -> bool,
    ) -> Vec<Color> {
        self.colors.remove_where(matches)
    }

    /// Every color of type `C` with its typed handle.
    pub fn iter_of<C: Kind>(&self) -> impl Iterator<Item = Entry<'_, C::Id, C>>
    where
        C::Id: Handle<Item = Color>,
    {
        self.colors.iter_of()
    }

    /// The first color with this name.
    pub fn find_by_name(&self, name: &str) -> Option<Entry<'_, ColorId, Color>> {
        self.iter().find(|color| color.name() == name)
    }

    /// The CMYK value of the color `id` names, or `None` if it was removed.
    pub fn cmyk(&self, id: impl Into<ColorId>) -> Option<Cmyk> {
        Some(self.colors.get(id.into())?.cmyk(self))
    }

    /// The RGB value of the color `id` names, or `None` if it was removed.
    pub fn rgb(&self, id: impl Into<ColorId>) -> Option<Rgb> {
        Some(self.colors.get(id.into())?.rgb(self))
    }
}

impl ColorSet {
    /// Removes references to missing colors.
    pub(crate) fn prune(&mut self, live: &Live) {
        for color in self.colors.filter_mut(|color| color.dangles(live)) {
            color.prune(live);
        }
    }
}

impl<'a> IntoIterator for &'a ColorSet {
    type Item = Entry<'a, ColorId, Color>;
    type IntoIter = Iter<'a, ColorId>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::ColorSet;
    use crate::colors::{Cmyk, Color, ColorId, MixedColor, MixedColorId, SpotColor, SpotColorId};

    fn black() -> SpotColor {
        SpotColor::new(
            "black",
            "black",
            Cmyk::new(0., 0., 0., 1.).expect("in range"),
        )
    }

    #[test]
    fn a_handle_resolves_to_the_type_of_its_kind() {
        let mut colors = ColorSet::new();
        let spot = colors.add(black());
        let mixed = colors.add(MixedColor::new("grey", Vec::new()));

        let black: &SpotColor = colors.get(spot).expect("was added");
        assert_eq!(black.name, "black");
        assert_eq!(colors.get(mixed).expect("was added").name, "grey");
        assert!(matches!(
            colors.get(ColorId::from(spot)),
            Some(Color::Spot(_))
        ));
        assert_eq!(colors.position(mixed), Some(1));
    }

    #[test]
    fn a_color_id_changes_the_color() {
        let mut colors = ColorSet::new();
        let spot = colors.add(black());
        let Some(Color::Spot(color)) = colors.get_mut(ColorId::from(spot)) else {
            panic!("a spot color stays a spot color");
        };
        color.name = "key".to_owned();
        assert_eq!(colors.get(spot).expect("was added").name, "key");
    }

    #[test]
    fn insert_narrow_and_iter_of_respect_kind_and_priority() {
        let mut colors = ColorSet::new();
        let spot = colors.add(black());
        let mixed = colors
            .insert(0, MixedColor::new("grey", Vec::new()))
            .expect("in range");
        assert_eq!(colors.position(spot), Some(1));
        assert_eq!(
            colors.at(0).map(|color| color.id()),
            Some(ColorId::from(mixed))
        );

        let any = ColorId::from(spot);
        assert_eq!(colors.narrow::<SpotColorId>(any), Some(spot));
        assert_eq!(colors.narrow::<MixedColorId>(any), None);

        let spots: Vec<SpotColorId> = colors
            .iter_of::<SpotColor>()
            .map(|color| color.id())
            .collect();
        assert_eq!(spots, [spot]);
    }
}
