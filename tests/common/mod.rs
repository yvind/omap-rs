//! A map built without any file format, for tests of the domain itself.

use std::num::NonZeroU32;

use omap::{
    Code, NonNegativeF64, Omap, UnitF64,
    colors::{Cmyk, ColorComponent, MixedColor, SpotColor, SymbolColor},
    geo_types::{Coord, LineString, Point},
    objects::{LineObject, PointObject, RectangleObject},
    symbols::{
        AreaOrLineSymbol, AreaSymbol, CombinedAreaSymbol, CombinedLineSymbol, Component,
        LineSymbol, PointSymbol, RectangleSymbol, TextSymbol,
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

    let brown = map.color_set.add(SpotColor::new(
        "Brown",
        "BROWN",
        Cmyk::new(0., 0.5, 1., 0.2)?,
    ));
    let light_brown = map.color_set.add(MixedColor::new(
        "Light brown",
        vec![ColorComponent {
            factor: UnitF64::clamped_from(0.5),
            color: brown,
        }],
    ));

    let symbols = &mut map.symbol_set;
    let line = symbols.add(
        LineSymbol::new(erosion_gully(), "Erosion gully")
            .with_color(SymbolColor::Color(brown.into())),
    );
    let point = symbols.add(PointSymbol::new(Code::new(109, 0, 0), "Small knoll"));
    let area = symbols.add(
        AreaSymbol::new(Code::new(104, 0, 0), "Earth bank")
            .with_color(SymbolColor::Color(light_brown.into())),
    );
    symbols.add(TextSymbol::new(Code::new(102, 1, 0), "Contour value"));

    symbols.add(
        CombinedLineSymbol::new(Code::new(501, 0, 0), "Road")
            .with_component(Component::Public(Some(line.into()))),
    );
    let bank_line = LineSymbol::new(Code::new(301, 1, 0), "Bank line")
        .with_color(SymbolColor::Color(brown.into()));
    symbols.add(
        CombinedAreaSymbol::new(Code::new(301, 0, 0), "Lake")
            .with_component(Component::Public(Some(area.into())))
            .with_component(Component::Private(AreaOrLineSymbol::Line(bank_line))),
    );

    let mut frame = RectangleSymbol::new(Code::new(999, 0, 0), "Frame");
    frame.color = SymbolColor::Color(brown.into());
    let frame = symbols.add(frame);

    let part = map.parts.get_mut(0).ok_or("the map has a part")?;
    part.add_object(PointObject::new(Some(point), Point::new(1., 2.)));
    part.add_object(PointObject::new(None, Point::new(3., 4.)));
    part.add_object(LineObject::new(
        Some(line.into()),
        LineString::from(vec![(0., 0.), (5., 5.)]),
    ));
    let size = NonNegativeF64::clamped_from(10.);
    let corner = Coord { x: 1., y: 1. };
    part.add_object(RectangleObject::new(Some(frame), corner, size, size, 0.));
    Ok(map)
}
