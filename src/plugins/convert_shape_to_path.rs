use crate::plugins::util::{
    animated_ids, is_animated, selectors_depend_on_names, style_may_set, stylesheet_may_set,
    stylesheet_selectors, GEOMETRY,
};
use crate::plugins::Plugin;
use crate::tree::{Document, Element, Node};
use regex::Regex;
use std::collections::HashSet;
use std::sync::OnceLock;

pub struct ConvertShapeToPath;

impl Plugin for ConvertShapeToPath {
    fn apply(&self, doc: &mut Document) {
        // `rect { ... }` would no longer match, and `path { ... }` suddenly would.
        let names = ["rect", "line", "polygon", "polyline", "path"];
        if selectors_depend_on_names(&stylesheet_selectors(&doc.root), &names)
            || stylesheet_may_set(&doc.root, &GEOMETRY)
        {
            return;
        }
        let animated = animated_ids(&doc.root);
        convert_shapes_in_nodes(&mut doc.root, &animated);
    }
}

fn convert_shapes_in_nodes(nodes: &mut Vec<Node>, animated: &HashSet<String>) {
    for node in nodes {
        if let Node::Element(elem) = node {
            convert_element(elem, animated);
            convert_shapes_in_nodes(&mut elem.children, animated);
        }
    }
}

fn convert_element(elem: &mut Element, animated: &HashSet<String>) {
    // Animations target the shape's own attributes (width, x1, points, ...), which a path
    // does not have. The same goes for CSS.
    if is_animated(elem, animated) || style_may_set(elem, &GEOMETRY) {
        return;
    }

    let d = match elem.name.as_str() {
        "rect" => convert_rect(elem),
        "line" => convert_line(elem),
        "polygon" => convert_poly(elem, true),
        "polyline" => convert_poly(elem, false),
        _ => None,
    };

    if let Some(path_data) = d {
        // Change tag to path
        elem.name = "path".to_string();
        // Remove shape attributes
        remove_shape_attrs(elem);
        // Add d attribute
        elem.attributes.insert("d".to_string(), path_data);
    }
}

/// Reads a plain numeric attribute (an optional `px` suffix is allowed).
///
/// `Err(())` means the attribute is present but not a plain number (`50%`, `1em`, `auto`, ...):
/// its value depends on the viewport or font, so the shape must be left alone.
fn num_attr(elem: &Element, attr: &str) -> Result<Option<f64>, ()> {
    match elem.attributes.get(attr) {
        None => Ok(None),
        Some(value) => {
            let value = value.trim();
            let value = value.strip_suffix("px").unwrap_or(value);
            match value.parse::<f64>() {
                Ok(n) if n.is_finite() => Ok(Some(n)),
                _ => Err(()),
            }
        }
    }
}

fn num_or(elem: &Element, attr: &str, default: f64) -> Option<f64> {
    // `+ 0.0` normalizes `-0` so it prints as `0`.
    num_attr(elem, attr)
        .ok()
        .map(|n| n.unwrap_or(default) + 0.0)
}

fn convert_rect(elem: &Element) -> Option<String> {
    let w = num_or(elem, "width", 0.0)?;
    let h = num_or(elem, "height", 0.0)?;
    let x = num_or(elem, "x", 0.0)?;
    let y = num_or(elem, "y", 0.0)?;
    let rx_raw = num_attr(elem, "rx").ok()?;
    let ry_raw = num_attr(elem, "ry").ok()?;

    // Zero or negative sizes are not rendered; a path would be.
    if w <= 0.0 || h <= 0.0 {
        return None;
    }

    if rx_raw.is_none() && ry_raw.is_none() {
        // M x y H x+w V y+h H x z
        // Or simpler: M x y h w v h h -w z
        // Let's use absolute for simplicity initially
        return Some(format!("M{} {}h{}v{}h-{}z", x, y, w, h, w));
    }

    let (rx, ry) = resolve_rect_radius(rx_raw, ry_raw, w, h)?;

    if rx == 0.0 || ry == 0.0 {
        return Some(format!("M{} {}h{}v{}h-{}z", x, y, w, h, w));
    }

    let horizontal = w - 2.0 * rx;
    let vertical = h - 2.0 * ry;

    let path_data = format!(
        "M{} {}h{}a{} {} 0 0 1 {} {}v{}a{} {} 0 0 1 -{} {}h-{}a{} {} 0 0 1 -{} -{}v-{}a{} {} 0 0 1 {} -{}z",
        x + rx,
        y,
        horizontal,
        rx,
        ry,
        rx,
        ry,
        vertical,
        rx,
        ry,
        rx,
        ry,
        horizontal,
        rx,
        ry,
        rx,
        ry,
        vertical,
        rx,
        ry,
        rx,
        ry
    );

    if serialized_attr_len("d", &path_data)
        >= serialized_present_shape_attrs_len(elem, &["x", "y", "width", "height", "rx", "ry"])
    {
        return None;
    }

    Some(path_data)
}

fn resolve_rect_radius(
    rx_raw: Option<f64>,
    ry_raw: Option<f64>,
    w: f64,
    h: f64,
) -> Option<(f64, f64)> {
    let mut rx = match (rx_raw, ry_raw) {
        (Some(rx), _) => rx,
        (None, Some(ry)) => ry,
        (None, None) => 0.0,
    };
    let mut ry = match (ry_raw, rx_raw) {
        (Some(ry), _) => ry,
        (None, Some(rx)) => rx,
        (None, None) => 0.0,
    };

    if rx < 0.0 || ry < 0.0 {
        return None;
    }

    rx = rx.min(w / 2.0);
    ry = ry.min(h / 2.0);

    Some((rx, ry))
}

fn serialized_present_shape_attrs_len(elem: &Element, attrs: &[&str]) -> usize {
    attrs
        .iter()
        .filter_map(|attr| {
            elem.attributes
                .get(*attr)
                .map(|value| serialized_attr_len(attr, value))
        })
        .sum()
}

fn serialized_attr_len(name: &str, value: &str) -> usize {
    name.len() + value.len() + 4
}

fn convert_line(elem: &Element) -> Option<String> {
    let x1 = num_or(elem, "x1", 0.0)?;
    let y1 = num_or(elem, "y1", 0.0)?;
    let x2 = num_or(elem, "x2", 0.0)?;
    let y2 = num_or(elem, "y2", 0.0)?;

    Some(format!("M{} {}L{} {}", x1, y1, x2, y2))
}

fn convert_poly(elem: &Element, close: bool) -> Option<String> {
    let coords = parse_points(elem.attributes.get("points")?)?;

    // A single point draws nothing either way; an odd count is an error in the source.
    if coords.len() < 4 || coords.len() % 2 != 0 {
        return None;
    }

    let mut d = format!("M{} {}", coords[0], coords[1]);
    for pair in coords[2..].chunks(2) {
        d.push('L');
        d.push_str(pair[0]);
        d.push(' ');
        d.push_str(pair[1]);
    }
    if close {
        d.push('z');
    }
    Some(d)
}

/// Splits a `points` list into its numbers. Handles separators that are only implied, such as
/// `10-5` or `1.5.5`. Returns `None` if the list contains anything that is not a number.
fn parse_points(points: &str) -> Option<Vec<&str>> {
    static NUMBER: OnceLock<Regex> = OnceLock::new();
    let number =
        NUMBER.get_or_init(|| Regex::new(r"[+-]?(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?").unwrap());

    let mut coords = Vec::new();
    let mut last_end = 0;
    for m in number.find_iter(points) {
        let gap = &points[last_end..m.start()];
        if !gap.chars().all(|c| c.is_whitespace() || c == ',') {
            return None;
        }
        coords.push(m.as_str());
        last_end = m.end();
    }
    if !points[last_end..]
        .chars()
        .all(|c| c.is_whitespace() || c == ',')
    {
        return None;
    }
    Some(coords)
}

fn remove_shape_attrs(elem: &mut Element) {
    let attrs = [
        "x", "y", "width", "height", "rx", "ry", "r", "cx", "cy", "x1", "y1", "x2", "y2", "points",
    ];
    for attr in attrs {
        elem.attributes.shift_remove(attr);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser;
    use crate::printer;

    #[test]
    fn test_keep_shapes_with_geometry_in_css() {
        for input in [
            "<svg><style>.a{rx:5px}</style><rect class=\"a\" width=\"9\" height=\"9\"/></svg>",
            "<svg><rect width=\"9\" height=\"9\" style=\"width:5px\"/></svg>",
            "<svg><style>svg|rect{fill:red}</style><rect width=\"9\" height=\"9\"/></svg>",
        ] {
            let mut doc = parser::parse(input).unwrap();
            ConvertShapeToPath.apply(&mut doc);
            assert_eq!(printer::print(&doc), input);
        }
    }

    #[test]
    fn test_rect_to_path() {
        let input = "<svg><rect x=\"10\" y=\"20\" width=\"100\" height=\"50\"/></svg>";
        let expected = "<svg><path d=\"M10 20h100v50h-100z\"/></svg>";

        let mut doc = parser::parse(input).unwrap();
        ConvertShapeToPath.apply(&mut doc);
        assert_eq!(printer::print(&doc), expected);
    }

    #[test]
    fn test_keep_circle() {
        let input = "<svg><circle cx=\"50\" cy=\"50\" r=\"50\"/></svg>";

        let mut doc = parser::parse(input).unwrap();
        ConvertShapeToPath.apply(&mut doc);
        assert_eq!(printer::print(&doc), input);
    }

    #[test]
    fn test_keep_ellipse() {
        let input = "<svg><ellipse cx=\"50\" cy=\"50\" rx=\"20\" ry=\"10\"/></svg>";

        let mut doc = parser::parse(input).unwrap();
        ConvertShapeToPath.apply(&mut doc);
        assert_eq!(printer::print(&doc), input);
    }

    #[test]
    fn test_line_to_path() {
        let input = "<svg><line x1=\"10\" y1=\"10\" x2=\"50\" y2=\"50\"/></svg>";
        let expected = "<svg><path d=\"M10 10L50 50\"/></svg>";

        let mut doc = parser::parse(input).unwrap();
        ConvertShapeToPath.apply(&mut doc);
        assert_eq!(printer::print(&doc), expected);
    }

    #[test]
    fn test_polygon_to_path() {
        let input = "<svg><polygon points=\"0,0 100,0 100,100\"/></svg>";
        // M0 0L100 0L100 100z
        // Note: spaces handling
        let mut doc = parser::parse(input).unwrap();
        ConvertShapeToPath.apply(&mut doc);
        let out = printer::print(&doc);
        assert!(out.contains("path"));
        assert!(out.contains("d=\"M0 0L100 0L100 100z"));
    }

    #[test]
    fn test_keep_rounded_rect_when_path_would_grow() {
        let input =
            "<svg><rect x=\"10\" y=\"20\" width=\"100\" height=\"50\" rx=\"8\" ry=\"6\"/></svg>";

        let mut doc = parser::parse(input).unwrap();
        ConvertShapeToPath.apply(&mut doc);
        assert_eq!(printer::print(&doc), input);
    }

    fn convert(input: &str) -> String {
        let mut doc = parser::parse(input).unwrap();
        ConvertShapeToPath.apply(&mut doc);
        printer::print(&doc)
    }

    #[test]
    fn test_keep_shapes_with_non_numeric_attributes() {
        for input in [
            "<svg><rect x=\"1em\" width=\"10\" height=\"10\"/></svg>",
            "<svg><rect width=\"50%\" height=\"10\"/></svg>",
            "<svg><rect width=\"10\" height=\"10\" rx=\"10%\"/></svg>",
            "<svg><line x2=\"50%\" y2=\"10\"/></svg>",
        ] {
            assert_eq!(convert(input), input);
        }
    }

    #[test]
    fn test_keep_rect_with_negative_size() {
        let input = "<svg><rect width=\"-10\" height=\"10\"/></svg>";
        assert_eq!(convert(input), input);
    }

    #[test]
    fn test_negative_zero_prints_as_zero() {
        assert_eq!(
            convert("<svg><rect y=\"-0\" width=\"10\" height=\"10\"/></svg>"),
            "<svg><path d=\"M0 0h10v10h-10z\"/></svg>"
        );
    }

    #[test]
    fn test_px_suffix_is_accepted() {
        assert_eq!(
            convert("<svg><rect width=\"10px\" height=\"10\"/></svg>"),
            "<svg><path d=\"M0 0h10v10h-10z\"/></svg>"
        );
    }

    #[test]
    fn test_poly_with_implied_separators() {
        assert_eq!(
            convert("<svg><polyline points=\"0,0 10-5 1.5.5\"/></svg>"),
            "<svg><path d=\"M0 0L10 -5L1.5 .5\"/></svg>"
        );
    }

    #[test]
    fn test_keep_invalid_or_odd_points() {
        for input in [
            "<svg><polygon points=\"0,0 10,10 5\"/></svg>",
            "<svg><polygon points=\"0,0 a,b\"/></svg>",
            "<svg><polyline points=\"5,5\"/></svg>",
        ] {
            assert_eq!(convert(input), input);
        }
    }

    #[test]
    fn test_keep_animated_shapes() {
        for input in [
            "<svg><rect width=\"1\" height=\"1\"><set attributeName=\"height\" to=\"5\"/></rect></svg>",
            "<svg><rect id=\"r\" width=\"1\" height=\"1\"/><animate href=\"#r\" attributeName=\"width\" to=\"5\"/></svg>",
            "<svg><line id=\"l\" x2=\"1\"/><animate xlink:href=\"#l\" attributeName=\"x2\" to=\"5\"/></svg>",
        ] {
            assert_eq!(convert(input), input);
        }
    }

    #[test]
    fn test_resolve_rect_radius_inherits_missing_axis() {
        assert_eq!(
            resolve_rect_radius(Some(8.0), None, 20.0, 10.0),
            Some((8.0, 5.0))
        );
    }
}
