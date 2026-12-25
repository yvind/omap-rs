//! A map built without any file format, for tests of the domain itself.

use std::num::NonZeroU32;

use omap::{
    Code, Omap, UnitF64,
    colors::{Cmyk, ColorComponent, MixedColor, SpotColor, SpotColorId, SymbolColor},
    geo_types::{LineString, Point},
    objects::{LineObject, PointObject},
    symbols::{
        AreaOrLineSymbol, AreaSymbol, CombinedAreaSymbol, CombinedLineSymbol, LineSymbol,
        PointSymbol, PublicOrPrivateSymbol, TextSymbol,
    },
};

/// What a test returns: any error fails it.
pub type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

/// The code of the sample map's line symbol.
pub fn erosion_gully() -> Code {
    Code::new(107, 0, 0)
}

/// A map with both kinds of color, every kind of symbol, public and private
/// components, and objects with and without a symbol. Its symbols are not in
/// code order.
pub fn sample_map() -> TestResult<Omap> {
    let mut map = Omap::new(NonZeroU32::new(15_000).ok_or("the scale is zero")?);

    let brown = map.color_set.push(SpotColor::new(
        "Brown",
        "BROWN",
        Cmyk::new(0., 0.5, 1., 0.2)?,
    ));
    let brown_spot = map
        .color_set
        .get(brown)
        .map(SpotColorId::try_from)
        .ok_or("brown is in the set")??;
    let light_brown = map.color_set.push(MixedColor::new(
        "Light brown",
        vec![ColorComponent {
            factor: UnitF64::clamped_from(0.5),
            color: brown_spot,
        }],
    ));

    let symbols = &mut map.symbol_set;
    let line = symbols.add_line_symbol(
        LineSymbol::new(erosion_gully(), "Erosion gully").with_color(SymbolColor::Color(brown)),
    );
    let point = symbols.add_point_symbol(PointSymbol::new(Code::new(109, 0, 0), "Small knoll"));
    let area = symbols.add_area_symbol(
        AreaSymbol::new(Code::new(104, 0, 0), "Earth bank")
            .with_color(SymbolColor::Color(light_brown)),
    );
    symbols.add_text_symbol(TextSymbol::new(Code::new(102, 1, 0), "Contour value"));

    let combined_line =
        symbols.add_combined_line_symbol(CombinedLineSymbol::new(Code::new(501, 0, 0), "Road"));
    symbols.add_line_component(combined_line, PublicOrPrivateSymbol::Public(line.into()))?;

    let combined_area =
        symbols.add_combined_area_symbol(CombinedAreaSymbol::new(Code::new(301, 0, 0), "Lake"));
    symbols.add_area_component(combined_area, PublicOrPrivateSymbol::Public(area.into()))?;
    symbols.add_area_component(
        combined_area,
        PublicOrPrivateSymbol::Private(AreaOrLineSymbol::Line(
            LineSymbol::new(Code::new(301, 1, 0), "Bank line")
                .with_color(SymbolColor::Color(brown)),
        )),
    )?;

    let part = map.parts.get_mut(0).ok_or("the map has a part")?;
    part.add_object(PointObject::new(Some(point), Point::new(1., 2.)));
    part.add_object(PointObject::new(None, Point::new(3., 4.)));
    part.add_object(LineObject::new(
        Some(line.into()),
        LineString::from(vec![(0., 0.), (5., 5.)]),
    ));
    Ok(map)
}
