//! Symbol icons. OCAD keeps one with every symbol and does not draw it anew, so
//! a symbol without one shows as a black square.
//!
//! Each is read as a custom icon of the map, and written back as it was. A symbol
//! without one gets a simple picture of what it draws, made from the symbol as it
//! is written: a piece of line, a patch of area, a letter for text.

use std::io::Cursor;

use geo_types::Coord;

use super::point::extent;
use super::raw::{AreaTail, Element, ElementHeader, LineTail, RectangleTail};
use crate::NonNegativeF64;
use crate::ocd::geometry::read_rings;
use crate::ocd::geometry::rotate;
use crate::ocd::units::{mm, radians};

/// The pixels along a side of an icon.
const SIDE: usize = 22;

/// The millimetres of paper a pixel shows, unless a point symbol needs more.
const PIXEL: f64 = 0.18;

/// Samples along a side of a pixel of a picture.
const SAMPLES: usize = 3;

/// The most sides the shapes of a picture can have. More would not be seen, and
/// take long to draw.
const MAX_SIDES: usize = 5000;

/// A length in millimetres that goes on beyond any icon.
const ENDLESS: f64 = 1e9;

/// The least half width a line is drawn with, to be seen.
const THIN: f64 = PIXEL / 2.;

/// An icon as the file has it.
pub(super) type Icon = [u8; SIDE * SIDE];

/// `icon` as a custom icon of the map: a `data:image/png;base64,` URL. `None` if
/// it is all black, as in a file whose writer left it out. If the symbol draws
/// that, writing it draws the same icon again.
pub(super) fn to_custom(icon: &Icon) -> Option<String> {
    use base64::Engine as _;
    if icon.iter().all(|&pixel| pixel == 0) {
        return None;
    }
    let pixels: Vec<u8> = icon
        .chunks(SIDE)
        .rev()
        .flatten()
        .flat_map(|&pixel| palette_color(pixel))
        .collect();
    let mut file = Vec::new();
    // At most 22.
    let mut encoder = png::Encoder::new(&mut file, SIDE as u32, SIDE as u32);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().ok()?;
    writer.write_image_data(&pixels).ok()?;
    writer.finish().ok()?;
    let encoded = base64::engine::general_purpose::STANDARD.encode(file);
    Some(format!("{URL_START}{encoded}"))
}

/// What the URL of a custom icon starts with.
const URL_START: &str = "data:image/png;base64,";

/// The most bytes a decoded custom icon can take. Mapper's are far smaller.
const MAX_ICON_BYTES: usize = 1 << 26;

/// The custom icon in `url`, a `data:image/png;base64,` URL, as large as fits and
/// on white where it is transparent. `None` if it cannot be read.
pub(super) fn custom(url: &str) -> Option<Icon> {
    use base64::Engine as _;
    let encoded = url.strip_prefix(URL_START)?;
    let encoded: String = encoded.split_ascii_whitespace().collect();
    let file = base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .ok()?;

    let limits = png::Limits {
        bytes: MAX_ICON_BYTES,
    };
    let mut decoder = png::Decoder::new_with_limits(Cursor::new(file), limits);
    // 8 bits of gray or of red, green and blue, each with opacity.
    decoder.set_transformations(
        png::Transformations::normalize_to_color8() | png::Transformations::ALPHA,
    );
    let mut reader = decoder.read_info().ok()?;
    let size = reader
        .output_buffer_size()
        .filter(|&size| size <= MAX_ICON_BYTES)?;
    let mut data = vec![0; size];
    let frame = reader.next_frame(&mut data).ok()?;
    let channels = frame.color_type.samples();
    let (width, height) = (frame.width as usize, frame.height as usize);
    let color_at = |x: usize, y: usize| -> [f64; 3] {
        let start = y * frame.line_size + x * channels;
        let Some(sample) = data.get(start..start + channels) else {
            return [1.; 3];
        };
        let (color, opacity) = match *sample {
            [gray, opacity] => ([gray; 3], opacity),
            [red, green, blue, opacity] => ([red, green, blue], opacity),
            _ => return [1.; 3],
        };
        let opacity = f64::from(opacity) / 255.;
        color.map(|part| f64::from(part) / 255. * opacity + 1. - opacity)
    };

    // The pixels of the custom icon along a side of this one.
    let side = width.max(height) as f64;
    let samples = (side / SIDE as f64).ceil().clamp(1., 16.) as usize;
    Some(render(samples, |x, y| {
        let place = |at: f64, length: usize| {
            let place = at * side - (side - length as f64) / 2.;
            (place >= 0. && place < length as f64).then_some(place as usize)
        };
        match (place(x, width), place(1. - y, height)) {
            (Some(x), Some(y)) => color_at(x, y),
            _ => [1.; 3],
        }
    }))
}

/// The icon with the color `color` gives at a place, from 0 to 1 from the left
/// and from the bottom, averaged over `samples` along each side of a pixel.
fn render(samples: usize, color: impl Fn(f64, f64) -> [f64; 3]) -> Icon {
    let mut icon = [0; SIDE * SIDE];
    for (index, pixel) in icon.iter_mut().enumerate() {
        let mut sum = [0.; 3];
        for sample in 0..samples * samples {
            let place = |pixel: usize, sample: usize| {
                (pixel as f64 + (sample as f64 + 0.5) / samples as f64) / SIDE as f64
            };
            let color = color(
                place(index % SIDE, sample % samples),
                place(index / SIDE, sample / samples),
            );
            for (sum, part) in sum.iter_mut().zip(color) {
                *sum += part;
            }
        }
        *pixel = palette_index(sum.map(|part| part / (samples * samples) as f64));
    }
    icon
}

/// Something of one color.
enum Shape {
    Disc {
        center: Coord,
        radius: f64,
        /// The radius of the hole, or 0.
        hole: f64,
    },
    Stroke {
        points: Vec<Coord>,
        half_width: f64,
    },
    /// The inside of a ring and outside of the rings in it.
    Fill(Vec<Vec<Coord>>),
    /// A straight line through all of the icon, or parallel ones.
    Band {
        /// Across the line, of length 1.
        across: Coord,
        /// How far across it is from the middle.
        offset: f64,
        half_width: f64,
        /// The distance to the next line.
        repeat: f64,
        dash: Dash,
    },
}

/// The lengths of a dash and the gap after it. One dash is in the middle.
#[derive(Clone, Copy)]
struct Dash {
    length: f64,
    gap: f64,
}

impl Dash {
    const SOLID: Self = Self {
        length: ENDLESS,
        gap: 0.,
    };

    /// Solid, if there are no gaps to be seen.
    fn new(length: f64, gap: f64) -> Self {
        if length <= 0. || gap <= 0. || length + gap < PIXEL {
            Self::SOLID
        } else {
            Self { length, gap }
        }
    }
}

impl Shape {
    fn contains(&self, at: Coord) -> bool {
        match self {
            Self::Disc {
                center,
                radius,
                hole,
            } => {
                let distance = (at.x - center.x).hypot(at.y - center.y);
                distance <= *radius && distance >= *hole
            }
            Self::Stroke { points, half_width } => points
                .windows(2)
                .any(|side| distance_to_side(at, side[0], side[1]) <= *half_width),
            Self::Fill(rings) => {
                let crossed = rings
                    .iter()
                    .flat_map(|ring| ring.windows(2))
                    .filter(|side| {
                        let (a, b) = (side[0], side[1]);
                        (a.y > at.y) != (b.y > at.y)
                            && at.x < a.x + (at.y - a.y) / (b.y - a.y) * (b.x - a.x)
                    })
                    .count();
                crossed % 2 == 1
            }
            Self::Band {
                across,
                offset,
                half_width,
                repeat,
                dash,
            } => {
                let to_nearest = |at: f64, step: f64| (at - (at / step).round() * step).abs();
                let side = at.x * across.x + at.y * across.y - offset;
                let along = at.x * across.y - at.y * across.x;
                to_nearest(side, *repeat) <= *half_width
                    && to_nearest(along, dash.length + dash.gap) <= dash.length / 2.
            }
        }
    }
}

fn distance_to_side(at: Coord, from: Coord, to: Coord) -> f64 {
    let (side, offset) = (to - from, at - from);
    let length = side.x * side.x + side.y * side.y;
    let share = if length > 0. {
        ((offset.x * side.x + offset.y * side.y) / length).clamp(0., 1.)
    } else {
        0.
    };
    (offset.x - share * side.x).hypot(offset.y - share * side.y)
}

/// Shapes with their color numbers.
type Shapes = Vec<(u16, Shape)>;

/// Shapes repeated in rows.
struct Pattern {
    shapes: Shapes,
    angle: f64,
    /// The distances between columns and rows.
    step: Coord,
    /// Whether every other row is moved by half a step.
    is_shifted: bool,
}

impl Pattern {
    /// Where `at` is as seen from each of the nearest places of the shapes.
    fn places(&self, at: Coord) -> impl Iterator<Item = Coord> {
        let at = rotate(at, -self.angle);
        let nearest_row = (at.y / self.step.y).round();
        (-1..=1).flat_map(move |row| {
            let row = nearest_row + f64::from(row);
            let is_shifted = self.is_shifted && row.rem_euclid(2.) == 1.;
            let shift = if is_shifted { 0.5 } else { 0. };
            let nearest_column = (at.x / self.step.x - shift).round();
            (-1..=1).map(move |column| {
                let place = Coord {
                    x: (nearest_column + f64::from(column) + shift) * self.step.x,
                    y: row * self.step.y,
                };
                rotate(at - place, self.angle)
            })
        })
    }
}

/// What an icon shows, with the middle of the icon at the origin.
pub(super) struct Picture {
    shapes: Shapes,
    pattern: Option<Pattern>,
    /// The millimetres a pixel shows.
    pixel: f64,
}

impl Picture {
    fn new(shapes: Shapes) -> Self {
        Self {
            shapes,
            pattern: None,
            pixel: PIXEL,
        }
    }

    /// A point symbol, in the middle.
    pub(super) fn point(elements: &[Element]) -> Self {
        Self {
            pixel: PIXEL.max(mm(extent(elements)) / (SIDE as f64 / 2. - 1.)),
            ..Self::new(shapes(elements))
        }
    }

    pub(super) fn rectangle(tail: &RectangleTail) -> Self {
        // Thin enough to leave the inside open.
        let half_width = (mm(tail.line_width) / 2.).min(0.4);
        let corners = [(-1.4, -1.), (1.4, -1.), (1.4, 1.), (-1.4, 1.), (-1.4, -1.)];
        Self::new(vec![stroke(tail.line_color, &corners, half_width)])
    }

    /// The letter A.
    pub(super) fn letter(color: u16) -> Self {
        Self::new(vec![
            stroke(color, &[(-1.1, -1.3), (0., 1.4), (1.1, -1.3)], 0.17),
            stroke(color, &[(-0.7, -0.4), (0.7, -0.4)], 0.12),
        ])
    }

    /// A line from side to side, with the first of its point symbols.
    pub(super) fn line(tail: &LineTail, symbols: &[Vec<Element>]) -> Self {
        let mut bands = Vec::new();
        let mut band = |color, offset, half_width: f64, dash| {
            let band = Shape::Band {
                across: Coord { x: 0., y: 1. },
                offset,
                half_width: half_width.max(THIN),
                repeat: ENDLESS,
                dash,
            };
            bands.push((color, band));
        };
        if tail.framing_width > 0 {
            let half = mm(tail.framing_width) / 2.;
            band(tail.framing_color, 0., half, Dash::SOLID);
        }
        if tail.line_width > 0 {
            let (length, gap) = if tail.main_gap > 0 {
                (tail.main_length, tail.main_gap)
            } else {
                let gap = tail.secondary_gap.max(0);
                (tail.main_length.saturating_sub(gap), gap)
            };
            let dash = Dash::new(mm(length), mm(gap));
            band(tail.line_color, 0., mm(tail.line_width) / 2., dash);
        }
        if tail.double_mode != LineTail::DOUBLE_OFF {
            let dash_from = |first_dashed| {
                if tail.double_mode >= first_dashed {
                    Dash::new(mm(tail.double_length), mm(tail.double_gap))
                } else {
                    Dash::SOLID
                }
            };
            let half = mm(tail.double_width) / 2.;
            if tail.double_flags & LineTail::DOUBLE_FILL_ON != 0 && half > 0. {
                let dash = dash_from(LineTail::DOUBLE_ALL_DASHED);
                band(tail.double_fill_color, 0., half, dash);
            }
            if tail.double_left_width > 0 {
                let border = mm(tail.double_left_width) / 2.;
                let dash = dash_from(LineTail::DOUBLE_LEFT_DASHED);
                band(tail.double_left_color, half + border, border, dash);
            }
            if tail.double_right_width > 0 {
                let border = mm(tail.double_right_width) / 2.;
                let dash = dash_from(LineTail::DOUBLE_BORDERS_DASHED);
                band(tail.double_right_color, -half - border, border, dash);
            }
        }
        if let Some(elements) = symbols.iter().find(|elements| !elements.is_empty()) {
            bands.extend(shapes(elements));
        }
        Self::new(bands)
    }

    pub(super) fn area(tail: &AreaTail, elements: &[Element]) -> Self {
        let band = |angle: f64, half_width, repeat| Shape::Band {
            across: rotate(Coord { x: 0., y: 1. }, angle),
            offset: 0.,
            half_width,
            repeat,
            dash: Dash::SOLID,
        };
        let mut picture = Self::new(Vec::new());
        if tail.fill_on != 0 {
            let everything = band(0., ENDLESS, ENDLESS);
            picture.shapes.push((tail.fill_color, everything));
        }
        if tail.hatch_mode != AreaTail::HATCH_NONE && tail.hatch_distance > 0 {
            let half_width = (mm(tail.hatch_line_width) / 2.).max(THIN / 2.);
            let mut hatch = |angle| {
                let lines = band(radians(angle), half_width, mm(tail.hatch_distance));
                picture.shapes.push((tail.hatch_color, lines));
            };
            hatch(tail.hatch_angle_1);
            if tail.hatch_mode == AreaTail::HATCH_CROSS {
                hatch(tail.hatch_angle_2);
            }
        }
        if tail.structure_mode != AreaTail::STRUCTURE_NONE {
            // Closer together would only be a blur.
            let step = |units: u16| mm(units).max(0.4);
            picture.pattern = Some(Pattern {
                shapes: shapes(elements),
                angle: radians(tail.structure_angle),
                step: Coord {
                    x: step(tail.structure_width),
                    y: step(tail.structure_height),
                },
                is_shifted: tail.structure_mode == AreaTail::STRUCTURE_SHIFTED,
            });
        }
        picture
    }

    /// The icon, on white. `colors` are the red, green and blue of each color
    /// number, from 0 to 1.
    pub(super) fn icon(&self, colors: &[[f64; 3]]) -> Icon {
        render(SAMPLES, |x, y| {
            let place = |share: f64| (share - 0.5) * SIDE as f64 * self.pixel;
            self.color_at(Coord {
                x: place(x),
                y: place(y),
            })
            .and_then(|color| colors.get(usize::from(color)).copied())
            .unwrap_or([1.; 3])
        })
    }

    /// The color on top at a place: the one with the lowest number.
    fn color_at(&self, at: Coord) -> Option<u16> {
        let lowest = |shapes: &Shapes, at| {
            let found = shapes.iter().filter(|(_, shape)| shape.contains(at));
            found.map(|&(color, _)| color).min()
        };
        let pattern = self.pattern.iter().flat_map(|pattern| {
            let places = pattern.places(at);
            places.filter_map(|at| lowest(&pattern.shapes, at))
        });
        pattern.chain(lowest(&self.shapes, at)).min()
    }
}

fn stroke(color: u16, points: &[(f64, f64)], half_width: f64) -> (u16, Shape) {
    let points = points.iter().map(|&point| point.into()).collect();
    let half_width = half_width.max(THIN);
    (color, Shape::Stroke { points, half_width })
}

/// The elements of a point symbol.
fn shapes(elements: &[Element]) -> Shapes {
    let mut shapes = Vec::new();
    // Curves far larger than the icon need no more sides than small ones.
    let allowed_error = NonNegativeF64::clamped_from((mm(extent(elements)) / 200.).max(0.05));
    let mut sides_left = MAX_SIDES;
    for element in elements {
        let header = &element.header;
        let center = element.position();
        let radius = mm(header.diameter) / 2.;
        let half_width = mm(header.line_width) / 2.;
        let mut paths: Vec<Vec<Coord>> = Vec::new();
        if matches!(
            header.element_type,
            ElementHeader::LINE | ElementHeader::AREA
        ) {
            for path in read_rings(&element.coords) {
                if let Ok(path) = path.to_line_string(allowed_error) {
                    paths.push(path.0);
                }
            }
        }
        let sides = paths.iter().map(Vec::len).sum::<usize>().max(1);
        let Some(left) = sides_left.checked_sub(sides) else {
            break;
        };
        sides_left = left;
        let mut add = |shape| shapes.push((header.color, shape));
        match header.element_type {
            ElementHeader::DOT => add(Shape::Disc {
                center,
                radius,
                hole: 0.,
            }),
            // As the reader takes the diameter of a circle.
            ElementHeader::CIRCLE => add(Shape::Disc {
                center,
                radius: radius + half_width,
                hole: radius - half_width,
            }),
            ElementHeader::LINE => {
                for points in paths {
                    let half_width = half_width.max(THIN);
                    add(Shape::Stroke { points, half_width });
                }
            }
            ElementHeader::AREA => {
                for ring in &mut paths {
                    ring.extend(ring.first().copied());
                }
                add(Shape::Fill(paths));
            }
            _ => (),
        }
    }
    shapes
}

/// The nearest color of OCAD's palette for icons, which has 5 levels of each of
/// red, green and blue.
fn palette_index(color: [f64; 3]) -> u8 {
    color.into_iter().fold(0, |index, part| {
        // At most 4, so at most 124 in all.
        index * 5 + (part.clamp(0., 1.) * 4.).round() as u8
    })
}

/// The red, green and blue of a color of the palette. White if there is none.
fn palette_color(index: u8) -> [u8; 3] {
    const LEVELS: [u8; 5] = [0, 64, 128, 192, 255];
    let level = |place: u8| LEVELS[usize::from(index / place % 5)];
    if index < 125 {
        [level(25), level(5), level(1)]
    } else {
        [255; 3]
    }
}

#[cfg(test)]
mod tests {
    use super::{Icon, Shape, custom, palette_index, shapes, to_custom};
    use crate::ocd::symbols::raw::{Element, ElementHeader};
    use crate::ocd::units::FileCoord;

    /// Every color, at a place of its own.
    #[test]
    fn an_icon_comes_back_from_a_custom_one_unchanged() {
        let icon: Icon = std::array::from_fn(|place| (place % 125) as u8);
        let url = to_custom(&icon).expect("is not all black");
        assert_eq!(custom(&url), Some(icon));
        assert_eq!(to_custom(&[0; 484]), None);
    }

    #[test]
    fn the_palette_goes_from_black_to_white_with_blue_fastest() {
        assert_eq!(palette_index([0., 0., 0.]), 0);
        assert_eq!(palette_index([0., 0., 1.]), 4);
        assert_eq!(palette_index([0., 0.5, 0.]), 10);
        assert_eq!(palette_index([1., 0., 0.]), 100);
        assert_eq!(palette_index([1., 1., 1.]), 124);
    }

    #[test]
    fn a_custom_icon_that_cannot_be_read_is_none() {
        for url in [
            "",
            "data:image/png;base64,",
            "data:image/png;base64,AAAA",
            "data:image/gif;base64,AAAA",
            "data:image/png;base64,!",
        ] {
            assert!(custom(url).is_none(), "{url}");
        }
    }

    #[test]
    fn a_curve_far_larger_than_an_icon_gets_few_sides() {
        let far = 8_000_000 << 8;
        let at = |x, y| FileCoord { x, y };
        let line = Element {
            header: ElementHeader {
                element_type: ElementHeader::LINE,
                ..ElementHeader::default()
            },
            coords: vec![
                at(-far, 0),
                at(-far | FileCoord::FIRST_CONTROL_POINT, far),
                at(far | FileCoord::SECOND_CONTROL_POINT, -far),
                at(far, 0),
            ],
        };
        let [(_, Shape::Stroke { points, .. })] = &shapes(&[line])[..] else {
            panic!("a line is one stroke");
        };
        assert!(points.len() < 100, "{}", points.len());
    }
}
