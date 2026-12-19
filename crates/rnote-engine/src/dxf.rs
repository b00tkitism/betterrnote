//! Writing drawings as DXF, the exchange format of CAD programs.
//!
//! The file is in the old R12 flavour of the format (ASCII), which every CAD program reads. It holds the outlines
//! of strokes as polylines: no widths, no fills, no text and no images.

use rnote_compose::Color;
use std::fmt::Write;

/// An outline in a DXF file.
#[derive(Debug, Clone, PartialEq)]
pub struct DxfPolyline {
    /// The points, in millimetres, with y pointing down as on the canvas.
    pub points: Vec<[f64; 2]>,
    /// Whether the last point is joined to the first.
    pub closed: bool,
    /// The name of the layer it is on.
    pub layer: String,
    /// Its colour.
    pub color: Option<Color>,
}

/// The colours every CAD program knows by number, as (number, red, green, blue).
const INDEXED_COLORS: [(u8, f64, f64, f64); 9] = [
    (1, 1.0, 0.0, 0.0),
    (2, 1.0, 1.0, 0.0),
    (3, 0.0, 1.0, 0.0),
    (4, 0.0, 1.0, 1.0),
    (5, 0.0, 0.0, 1.0),
    (6, 1.0, 0.0, 1.0),
    // Shown black on a light and white on a dark background.
    (7, 0.0, 0.0, 0.0),
    (8, 0.5, 0.5, 0.5),
    (9, 0.75, 0.75, 0.75),
];

/// The number of the indexed colour that is nearest to the colour.
pub fn indexed_color(color: Color) -> u8 {
    // White is black's other face (number 7).
    if color.r > 0.95 && color.g > 0.95 && color.b > 0.95 {
        return 7;
    }
    INDEXED_COLORS
        .iter()
        .min_by(|a, b| {
            let dist = |c: &(u8, f64, f64, f64)| {
                (c.1 - color.r).powi(2) + (c.2 - color.g).powi(2) + (c.3 - color.b).powi(2)
            };
            dist(a).total_cmp(&dist(b))
        })
        .map(|c| c.0)
        .unwrap_or(7)
}

/// A layer name as the format allows it: capital letters, digits, `_`, `-` and `$`, at most 31 characters.
pub fn layer_name(name: &str) -> String {
    let mut out: String = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '$' {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .take(31)
        .collect();
    if out.is_empty() {
        out.push('0');
    }
    out
}

/// Writes the outlines as a DXF file.
///
/// Outlines with fewer than two points, or with points that are not numbers, are left out.
pub fn write_dxf(polylines: &[DxfPolyline]) -> String {
    let usable: Vec<(&DxfPolyline, String)> = polylines
        .iter()
        .filter(|polyline| {
            polyline.points.len() >= 2
                && polyline
                    .points
                    .iter()
                    .all(|p| p[0].is_finite() && p[1].is_finite())
        })
        .map(|polyline| (polyline, layer_name(&polyline.layer)))
        .collect();
    let mut layers: Vec<&str> = Vec::new();
    for (_, layer) in &usable {
        if !layers.contains(&layer.as_str()) {
            layers.push(layer);
        }
    }

    let mut out = String::new();
    // A group is a code on one line and its value on the next.
    let mut group = |code: u16, value: &str| {
        let _ = writeln!(out, "{code:>3}\n{value}");
    };

    group(0, "SECTION");
    group(2, "HEADER");
    group(9, "$ACADVER");
    group(1, "AC1009");
    group(0, "ENDSEC");

    group(0, "SECTION");
    group(2, "TABLES");
    group(0, "TABLE");
    group(2, "LTYPE");
    group(70, "1");
    group(0, "LTYPE");
    group(2, "CONTINUOUS");
    group(70, "0");
    group(3, "Solid line");
    group(72, "65");
    group(73, "0");
    group(40, "0.0");
    group(0, "ENDTAB");
    group(0, "TABLE");
    group(2, "LAYER");
    group(70, &layers.len().to_string());
    for layer in &layers {
        group(0, "LAYER");
        group(2, layer);
        group(70, "0");
        group(62, "7");
        group(6, "CONTINUOUS");
    }
    group(0, "ENDTAB");
    group(0, "ENDSEC");

    group(0, "SECTION");
    group(2, "ENTITIES");
    for (polyline, layer) in &usable {
        group(0, "POLYLINE");
        group(8, layer);
        if let Some(color) = polyline.color {
            group(62, &indexed_color(color).to_string());
        }
        // Vertices follow.
        group(66, "1");
        group(70, if polyline.closed { "1" } else { "0" });
        for point in &polyline.points {
            group(0, "VERTEX");
            group(8, layer);
            group(10, &format!("{:.4}", point[0]));
            // Up is positive in a CAD drawing. Zero stays zero, not minus zero.
            let y = if point[1] == 0.0 { 0.0 } else { -point[1] };
            group(20, &format!("{y:.4}"));
            group(30, "0.0");
        }
        group(0, "SEQEND");
        group(8, layer);
    }
    group(0, "ENDSEC");
    group(0, "EOF");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The groups of a file as (code, value).
    fn groups(dxf: &str) -> Vec<(u16, String)> {
        let lines: Vec<&str> = dxf.lines().collect();
        assert_eq!(lines.len() % 2, 0, "a code without a value");
        lines
            .chunks(2)
            .map(|pair| (pair[0].trim().parse().unwrap(), pair[1].to_string()))
            .collect()
    }

    fn polyline(points: &[[f64; 2]], closed: bool, layer: &str) -> DxfPolyline {
        DxfPolyline {
            points: points.to_vec(),
            closed,
            layer: layer.to_string(),
            color: Some(Color::new(0.9, 0.1, 0.1, 1.0)),
        }
    }

    #[test]
    fn a_file_has_all_sections_and_ends_properly() {
        let dxf = write_dxf(&[polyline(&[[0.0, 0.0], [10.0, 5.0]], false, "Layer 1")]);
        let groups = groups(&dxf);
        let sections: Vec<&str> = groups
            .windows(2)
            .filter(|pair| pair[0] == (0, "SECTION".to_string()))
            .map(|pair| pair[1].1.as_str())
            .collect();
        assert_eq!(sections, ["HEADER", "TABLES", "ENTITIES"]);
        assert_eq!(
            groups
                .iter()
                .filter(|g| **g == (0, "ENDSEC".to_string()))
                .count(),
            3
        );
        assert_eq!(groups.last(), Some(&(0, "EOF".to_string())));
        assert!(groups.contains(&(1, "AC1009".to_string())));
    }

    #[test]
    fn outlines_become_polylines_with_y_pointing_up() {
        let dxf = write_dxf(&[
            polyline(&[[1.0, 2.0], [3.5, -4.25], [6.0, 7.0]], true, "Ink"),
            polyline(&[[0.0, 0.0], [1.0, 1.0]], false, "Ink"),
        ]);
        let groups = groups(&dxf);
        let count = |code: u16, value: &str| {
            groups
                .iter()
                .filter(|g| g.0 == code && g.1 == value)
                .count()
        };
        assert_eq!(count(0, "POLYLINE"), 2);
        assert_eq!(count(0, "VERTEX"), 5);
        assert_eq!(count(0, "SEQEND"), 2);
        // One closed, one open: the flag follows the "vertices follow" group.
        let closed: Vec<&str> = groups
            .windows(2)
            .filter(|pair| pair[0] == (66, "1".to_string()))
            .map(|pair| pair[1].1.as_str())
            .collect();
        assert_eq!(closed, ["1", "0"]);
        let xs: Vec<&str> = groups
            .iter()
            .filter(|g| g.0 == 10)
            .map(|g| g.1.as_str())
            .collect();
        let ys: Vec<&str> = groups
            .iter()
            .filter(|g| g.0 == 20)
            .map(|g| g.1.as_str())
            .collect();
        assert_eq!(xs, ["1.0000", "3.5000", "6.0000", "0.0000", "1.0000"]);
        assert_eq!(ys, ["-2.0000", "4.2500", "-7.0000", "0.0000", "-1.0000"]);
        // The layer is in the table once, and red is colour 1.
        assert_eq!(count(2, "INK"), 1);
        assert_eq!(count(62, "1"), 2);
    }

    #[test]
    fn layer_names_and_colours_are_made_valid() {
        assert_eq!(layer_name("  Layer 1 "), "LAYER_1");
        assert_eq!(layer_name("Skizze äöü/§"), "SKIZZE______");
        assert_eq!(layer_name(""), "0");
        assert_eq!(layer_name(&"x".repeat(80)).len(), 31);

        assert_eq!(indexed_color(Color::new(0.0, 0.0, 0.0, 1.0)), 7);
        assert_eq!(indexed_color(Color::new(1.0, 1.0, 1.0, 1.0)), 7);
        assert_eq!(indexed_color(Color::new(0.1, 0.1, 0.9, 1.0)), 5);
        assert_eq!(indexed_color(Color::new(0.1, 0.8, 0.2, 1.0)), 3);
        assert_eq!(indexed_color(Color::new(0.55, 0.5, 0.5, 1.0)), 8);
    }

    #[test]
    fn outlines_that_can_not_be_drawn_are_left_out() {
        let dxf = write_dxf(&[
            polyline(&[[1.0, 1.0]], false, "A"),
            polyline(&[[0.0, f64::NAN], [1.0, 1.0]], false, "B"),
            polyline(&[], true, "C"),
        ]);
        let groups = groups(&dxf);
        assert!(!groups.contains(&(0, "POLYLINE".to_string())));
        assert!(!groups.iter().any(|g| g.1.contains("NaN")));
        // Their layers are not listed either.
        assert!(groups.contains(&(70, "0".to_string())));
        assert_eq!(groups.last(), Some(&(0, "EOF".to_string())));
        // Nothing at all is still a file.
        assert!(write_dxf(&[]).ends_with("EOF\n"));
    }
}
