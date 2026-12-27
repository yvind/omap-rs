//! Reading and writing an OCAD file keeps everything the file says.
//!
//! The files are compared record by record, so that something lost when reading
//! shows as well. Left out are where records lie, their sizes, what is computed
//! from the rest, what only OCAD itself uses, and settings of features that are off.
//!
//! Set `OMAP_TEST_MAPS` to a folder to also check every `.ocd` file in it.

#![cfg(feature = "ocd")]

#[path = "common/local_maps.rs"]
mod local_maps;

use std::fmt::Write as _;

use omap::ocd;

fn u16_at(bytes: &[u8], at: usize) -> usize {
    u16::from_le_bytes([bytes[at], bytes[at + 1]]).into()
}

fn u32_at(bytes: &[u8], at: usize) -> usize {
    u16_at(bytes, at) + (u16_at(bytes, at + 2) << 16)
}

/// The entries of `size` bytes in the index whose position is at `header`, each
/// with what follows the position it has at `position`.
fn index(file: &[u8], header: usize, size: usize, position: usize) -> Vec<(&[u8], &[u8])> {
    let mut entries = Vec::new();
    let mut block = u32_at(file, header);
    while block != 0 {
        let used = file[block + 4..].chunks_exact(size).take(256);
        let used = used.filter(|entry| u32_at(entry, position) != 0);
        entries.extend(used.map(|entry| (entry, &file[u32_at(entry, position)..])));
        block = u32_at(file, block);
    }
    entries
}

/// A color, a separation, a template, the view, the scale or the notes. The crate
/// reads no other settings.
fn string(entry: &[u8], bytes: &[u8]) -> Option<String> {
    let kind = u32_at(entry, 8);
    let is_color = kind == 9;
    let is_separation = kind == 10;
    if !is_color && !is_separation && ![8, 1030, 1039, 1061].contains(&kind) {
        return None;
    }
    let text = bytes[..u32_at(entry, 4)].split(|byte| *byte == 0).next()?;
    let text = String::from_utf8_lossy(text);
    let mut fields = text.split('\t');
    // Programs add different things to this name.
    let name = fields.next()?.split(" (all print").next()?.to_owned();
    let mut fields: Vec<_> = fields
        .filter_map(|field| {
            let (code, value) = field.split_at_checked(1)?;
            let value = match (code, value.parse::<f64>()) {
                (_, Ok(0.)) => return None,
                ("b", _) if is_color && value == "Normal" => return None,
                // The frequency of a screen that is not set, and the default.
                ("f", Ok(-10. | 1500.)) if is_separation => return None,
                // OCAD has whole percents, computed from those of the separations.
                ("c" | "m" | "y" | "k", Ok(ink)) if is_color => ink.round().to_string(),
                (_, Ok(number)) => format!("{number:.4}"),
                _ => value.to_owned(),
            };
            Some((code, value))
        })
        .collect();
    fields.sort_by_key(|(code, _)| *code);
    Some(format!("string {kind} {name} {fields:?}"))
}

/// Coordinates with their flags. The rings of an area may repeat their start.
fn coords(bytes: &[u8], is_area: bool) -> Vec<(usize, usize)> {
    let coords = bytes.as_chunks::<8>().0.iter();
    let coords: Vec<_> = coords.map(|c| (u32_at(c, 0), u32_at(c, 4))).collect();
    let starts_hole = |coord: &(usize, usize)| coord.1 & 2 != 0;
    let mut rings: Vec<_> = coords.chunk_by(|_, next| !starts_hole(next)).collect();
    if is_area {
        for ring in &mut rings {
            if let [(x, y), .., (end_x, end_y)] = ring
                && (x >> 8, y >> 8) == (end_x >> 8, end_y >> 8)
            {
                *ring = &ring[..ring.len() - 1];
            }
        }
    }
    rings.concat()
}

fn symbol(bytes: &[u8]) -> String {
    let (base, rest) = bytes[..u32_at(bytes, 0)].split_at(796);
    let name = base[56..184].as_chunks::<2>().0.iter();
    let name: Vec<_> = name.take_while(|unit| **unit != [0, 0]).collect();
    let mut fields = rest.to_vec();
    let mut clear = |at: std::ops::Range<usize>| fields[at].fill(0);
    let size = match base[8] {
        1 => {
            clear(0..4);
            4
        }
        2 => {
            if u16_at(rest, 2) == 0 {
                // The color and style of no main line.
                clear(0..2);
                clear(4..6);
            }
            if u16_at(rest, 64) == 0 && u16_at(rest, 66) == 0 {
                // The number and distance of no symbols along the line.
                clear(20..26);
            }
            clear(64..74);
            76
        }
        3 => {
            clear(34..36);
            36
        }
        4 | 6 => {
            let framing = if base[8] == 4 { 194 } else { 46 };
            if rest[framing] == 0 && rest[framing + 2] == 0 {
                clear(framing..rest.len());
            }
            rest.len()
        }
        _ => rest.len(),
    };
    let mut elements = Vec::new();
    let mut left = &rest[size..];
    while !left.is_empty() {
        let (header, after) = left.split_at(16);
        let (points, after) = after.split_at(u16_at(header, 10) * 8);
        // Lines and areas have no diameter.
        let used = if u16_at(header, 0) <= 2 { 8 } else { 10 };
        elements.push((&header[..used], coords(points, u16_at(header, 0) == 2)));
        left = after;
    }
    let number = u32_at(base, 4);
    let status = (base[8], base[9] & 1, base[11] & 3);
    let (icon, fields) = (&base[184..668], &fields[..size]);
    format!("symbol {number} {status:?} {name:?} {fields:?} {elements:?} {icon:?}")
}

fn object(entry: &[u8], bytes: &[u8]) -> Option<String> {
    let (status, view) = (entry[30], entry[31]);
    if u32_at(entry, 24) == 0 || [0, 3].contains(&status) || (2..=4).contains(&view) {
        return None;
    }
    let (header, rest) = bytes.split_at(56);
    let (points, rest) = rest.split_at(u32_at(header, 44) * 8);
    let text = rest[..u16_at(header, 48) * 8].as_chunks::<2>().0;
    let text: Vec<_> = text.iter().take_while(|unit| **unit != [0, 0]).collect();
    let (number, kind) = (u32_at(header, 0), header[4]);
    // Text at a point has a box around it, which depends on the font.
    let is_point_text = (4..=5).contains(&kind) && points.len() == 40;
    let points = if is_point_text { &points[..8] } else { points };
    let coords = coords(points, kind == 3);
    let angle = i16::from_le_bytes([header[6], header[7]]).rem_euclid(3600);
    let layer = u16_at(entry, 36);
    Some(format!(
        "object of {number}, {kind} {status} {layer} {angle} {text:?} {coords:?}"
    ))
}

/// Every record of `file` that says something of the map, in order. That of
/// settings only matters among those of one kind.
fn records(file: &[u8]) -> Vec<String> {
    let mut strings = index(file, 32, 16, 0);
    strings.sort_by_key(|(entry, _)| u32_at(entry, 8));
    let strings = strings
        .into_iter()
        .filter_map(|(e, bytes)| string(e, bytes));
    let symbols = index(file, 8, 4, 0)
        .into_iter()
        .map(|(_, bytes)| symbol(bytes));
    let objects = index(file, 12, 40, 16).into_iter();
    let objects = objects.filter_map(|(e, bytes)| object(e, bytes));
    strings.chain(symbols).chain(objects).collect()
}

/// What reading and writing `file` changes, unless a warning tells of it.
fn changes(file: &[u8]) -> String {
    let reading = ocd::read(file).expect("reads");
    let mut written = Vec::new();
    let warnings = ocd::write(&reading.map, &mut written).expect("writes");
    let mut report = String::new();
    if !reading.warnings.is_empty() || !warnings.is_empty() {
        return report;
    }
    let (before, after) = (records(file), records(&written));
    assert_eq!(before.len(), after.len(), "the number of records");
    for (before, after) in before.iter().zip(&after).filter(|(a, b)| a != b) {
        writeln!(report, "{before:.400}\n-> {after:.400}").expect("a string takes text");
    }
    report
}

#[test]
fn the_example_is_written_as_it_was_read() {
    let changes = changes(include_bytes!("../example_data/from_path.ocd"));
    assert!(changes.is_empty(), "written differently:\n{changes}");
}

/// Real maps, which cannot be checked in.
#[test]
fn local_maps_are_written_as_they_were_read() {
    for path in local_maps::local_maps("ocd") {
        let changes = changes(&std::fs::read(&path).expect("is readable"));
        assert!(changes.is_empty(), "{}:\n{changes}", path.display());
    }
}
