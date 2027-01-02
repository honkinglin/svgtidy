use crate::math::hypot;
use crate::path::{arc_shape, parse_path_data, transformed, unit, Command};
use crate::path_simplify::{write_shortest, Painting};
use crate::plugins::convert_transform::transform_matrix;
use crate::plugins::paint::Paint;
use crate::plugins::util::{
    animated_ids, extra_decimals, format_number, is_animated, may_have_url, round_to, Scales,
};
use crate::plugins::Plugin;
use crate::tree::{Document, Element, Node};
use indexmap::IndexMap;
use std::collections::HashSet;

pub struct ConvertPathData {
    pub float_precision: usize,
    pub leading_zero: bool,
}

impl Default for ConvertPathData {
    fn default() -> Self {
        Self {
            float_precision: 3,
            leading_zero: true,
        }
    }
}

impl Plugin for ConvertPathData {
    fn apply(&self, doc: &mut Document) {
        let context = Context {
            scales: Scales::collect(&doc.root),
            animated: animated_ids(&doc.root),
            precision: self.float_precision,
        };
        let paint = Paint::root(&doc.root);
        process_paths(&mut doc.root, &context, 1.0, &paint);
    }
}

struct Context {
    scales: Scales,
    animated: HashSet<String>,
    precision: usize,
}

fn process_paths(nodes: &mut Vec<Node>, context: &Context, parent: f64, paint: &Paint) {
    for node in nodes {
        if let Node::Element(elem) = node {
            let scale = context.scales.of(elem, parent);
            let paint = paint.enter(elem);
            // An animation of `d` needs the same commands in all of its values.
            if elem.name == "path" && !is_animated(elem, &context.animated) {
                let painting = Painting {
                    stroke: paint.may_have_stroke(),
                    markers: paint.may_have_markers(),
                };
                let precision = context.precision + extra_decimals(scale);
                if let Some(d) = elem.attributes.get_mut("d") {
                    *d = optimize_path_data(d, precision, painting);
                }
                if let Some(attributes) = apply_transform(elem, context, parent, &paint, painting) {
                    elem.attributes = attributes;
                }
            }
            process_paths(&mut elem.children, context, scale, &paint);
        }
    }
}

/// The attributes of a path with its transform applied to the coordinates, if that is shorter
/// and looks the same.
fn apply_transform(
    elem: &Element,
    context: &Context,
    parent: f64,
    paint: &Paint,
    painting: Painting,
) -> Option<IndexMap<String, String>> {
    let transform = elem.attributes.get("transform")?;
    // Text and animations along the path, and what is placed in its coordinate system.
    let is_dependent = elem.attributes.iter().any(|(name, value)| {
        matches!(
            name.as_str(),
            "id" | "pathLength" | "vector-effect" | "transform-origin"
        ) || may_have_url(value)
            || (name == "style" && (value.contains("transform") || value.contains("stroke")))
    });
    if is_dependent || painting.markers || !paint.is_plain("fill") || !paint.is_plain("stroke") {
        return None;
    }
    let m = transform_matrix(transform)?;
    let (x_scale, y_scale) = (hypot(m.a, m.b), hypot(m.c, m.d));
    let scale = (m.a * m.d - m.b * m.c).abs().sqrt();
    if !scale.is_finite() || scale == 0.0 {
        return None;
    }

    let precision = context.precision + extra_decimals(parent);
    let mut attributes = elem.attributes.clone();
    attributes.shift_remove("transform");
    if painting.stroke {
        // The stroke is transformed too, so it has to keep its shape.
        let keeps_shape = (x_scale - y_scale).abs() <= 1e-3 * scale
            && (m.a * m.c + m.b * m.d).abs() <= 1e-3 * scale * scale;
        if !keeps_shape {
            return None;
        }
        if (scale - 1.0).abs() > 1e-3 {
            let width = paint.number("stroke-width", 1.0)?;
            let new_width = format_number(width * scale, precision, true);
            let error = (new_width.parse::<f64>().ok()? - width * scale).abs();
            if !paint.has_no_dashes() || error > 1e-3 * width * scale {
                return None;
            }
            attributes.insert("stroke-width".to_string(), new_width);
        }
    }

    let commands = transformed(&parse_path_data(elem.attributes.get("d")?)?, &m);
    // Scaled down, the same number of decimals keeps less of the shape.
    if x_scale.min(y_scale) < 0.5 && extent(&commands) < 1000.0 * unit(precision) {
        return None;
    }
    let (commands, p) = round_commands(&commands, precision);
    let d = write_shortest(commands, p, precision, painting);
    attributes.insert("d".to_string(), optimize_path_data(&d, precision, painting));

    let length = |attributes: &IndexMap<String, String>| -> usize {
        let lengths = attributes
            .iter()
            .map(|(name, value)| name.len() + value.len() + 4);
        lengths.sum()
    };
    (length(&attributes) < length(&elem.attributes)).then_some(attributes)
}

/// The smaller one of width and height.
fn extent(commands: &[Command]) -> f64 {
    let range = |values: &mut dyn Iterator<Item = f64>| {
        let (low, high) = values.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), value| {
            (low.min(value), high.max(value))
        });
        high - low
    };
    let points = || commands.iter().filter_map(Command::end);
    range(&mut points().map(|(x, _)| x)).min(range(&mut points().map(|(_, y)| y)))
}

/// How often a path is optimized again at most, see `optimize_path_data`.
const MAX_PASSES: usize = 1;

/// Rewrites path data in its shortest form. Data with a syntax error is returned unchanged:
/// browsers draw such a path up to the error, which is not worth imitating.
///
/// One replacement can make room for another one, so this repeats until nothing changes.
pub(crate) fn optimize_path_data(d: &str, precision: usize, painting: Painting) -> String {
    let mut best = d.to_string();
    for _ in 0..MAX_PASSES {
        let Some(commands) = parse_path_data(&best) else {
            break;
        };
        let (commands, p) = round_commands(&commands, precision);
        let optimized = write_shortest(commands, p, precision, painting);
        if optimized.len() > best.len() || optimized == best {
            break;
        }
        best = optimized;
    }
    best
}

/// How many more decimals than asked for the ends of a delicate arc may get.
const MAX_EXTRA_PRECISION: usize = 5;

/// Rounds all coordinates to `target` decimals. Relative coordinates are computed from the rounded
/// ones later, so rounding errors do not add up along the path.
///
/// Arcs that this would visibly move, by more than about ten units in the last decimal, get
/// more decimals (see `rounded_arc`). Returns the largest number of decimals used, too.
fn round_commands(commands: &[Command], target: usize) -> (Vec<Command>, usize) {
    let tolerance = 10.0 * unit(target);
    let mut precisions = vec![target; commands.len()];
    let mut p = target;
    loop {
        let mut rounded = Vec::with_capacity(commands.len());
        let mut failed = Vec::new();
        // The current point and the start of the subpath, exact and rounded.
        let (mut from, mut rounded_from) = ((0.0, 0.0), (0.0, 0.0));
        let (mut start, mut rounded_start) = (from, rounded_from);
        for (i, command) in commands.iter().enumerate() {
            let new = match command {
                Command::Arc(..) => {
                    let arc = rounded_arc(command, from, rounded_from, precisions[i], tolerance);
                    arc.unwrap_or_else(|| {
                        failed.push(i);
                        command.rounded(precisions[i])
                    })
                }
                _ => command.rounded(precisions[i]),
            };
            from = command.end().unwrap_or(start);
            rounded_from = new.end().unwrap_or(rounded_start);
            if let Command::Move(..) = command {
                (start, rounded_start) = (from, rounded_from);
            }
            rounded.push(new);
        }

        if failed.is_empty() || p > target + MAX_EXTRA_PRECISION {
            return (rounded, p);
        }
        p += 1;
        if p > target + MAX_EXTRA_PRECISION {
            p = p.max(15); // as good as not rounding
        }
        for i in failed {
            // An arc needs exact points at both ends.
            precisions[i] = p;
            precisions[i - 1] = p;
        }
    }
}

/// Rounds an arc, or returns `None` if `p` decimals are not enough for it.
///
/// The center of an arc is not stored but follows from its end points and radii. In a half circle
/// or an almost closed circle, a tiny change of those moves the center a lot. Rounding a radius
/// down instead of to the nearest number often avoids that, because a radius that is too short
/// for a half circle is scaled up to fit.
fn rounded_arc(
    arc: &Command,
    from: (f64, f64),
    rounded_from: (f64, f64),
    p: usize,
    tolerance: f64,
) -> Option<Command> {
    let Command::Arc(rx, ry, rotation, large_arc, sweep, ..) = *arc else {
        return None;
    };
    let nearest = arc.rounded(p);
    let Some(exact) = arc_shape(arc, from) else {
        return Some(nearest); // drawn as a line
    };
    let error = |candidate: &Command| match arc_shape(candidate, rounded_from) {
        Some(shape) => (0..shape.len())
            .map(|i| (shape[i] - exact[i]).abs())
            .fold(0.0, f64::max),
        None => f64::INFINITY,
    };
    if error(&nearest) <= tolerance {
        return Some(nearest);
    }

    let (x, y) = nearest.end()?;
    let unit = unit(p);
    let down = |r: f64| {
        let rounded = round_to(r, p);
        if rounded > r {
            round_to(rounded - unit, p)
        } else {
            rounded
        }
    };
    let rotation = round_to(rotation, p);
    let shorter = Command::Arc(down(rx), down(ry), rotation, large_arc, sweep, x, y);
    (error(&shorter) <= tolerance).then_some(shorter)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_optimize_line_rel() {
        // M 10 10 L 11 11
        // L 11 11 (7 chars)
        // l 1 1 (5 chars) -> Wins
        let input = "M 10 10 L 11 11";
        let out = optimize(input);
        assert_eq!(out, "M10 10l1 1");
    }

    #[test]
    fn test_optimize_line_hz() {
        // M 10 10 L 20 10
        // L 20 10 (7)
        // l 10 0 (6)
        // H 20 / h 10 are both 3 chars, prefer relative on ties.
        let input = "M 10 10 L 20 10";
        let out = optimize(input);
        assert_eq!(out, "M10 10h10");
    }

    #[test]
    fn test_optimize_line_run_after_move() {
        let input = "M2 2L10 10L18 2";
        let out = optimize(input);
        assert_eq!(out, "M2 2l8 8 8-8");
    }

    #[test]
    fn test_optimize_arc() {
        // Circle path from convert_shape_to_path
        let input = "M0 50A50 50 0 1 0 100 50A50 50 0 1 0 0 50z";
        let out = optimize(input);
        println!("Optimized Arc: '{}'", out);
        // Should not lose the arcs!
        assert!(
            out.contains("A") || out.contains("a"),
            "Output was: {}",
            out
        );
    }

    fn optimize(d: &str) -> String {
        let painting = Painting {
            stroke: false,
            markers: false,
        };
        optimize_path_data(d, 3, painting)
    }

    #[test]
    fn test_implicit_lineto_after_moveto() {
        // Extra pairs after M/m are line segments, not moves.
        assert_eq!(optimize("M10 10 20 20 30 10"), "M10 10l10 10 10-10");
        assert_eq!(optimize("m10 10 5 5 5 -5"), "M10 10l5 5 5-5");
    }

    #[test]
    fn test_close_returns_to_subpath_start() {
        // After z the pen is back at (10, 10), so m5 5 lands on (15, 15).
        assert_eq!(optimize("M10 10 l5 0 z m5 5 l1 1"), "M10 10h5zm5 5 1 1");
        assert_eq!(optimize("M10 10 l5 0 z M15 15 l1 1"), "M10 10h5zm5 5 1 1");
    }

    #[test]
    fn test_repeated_commands_drop_the_letter() {
        assert_eq!(
            optimize("M0 0c1 2 2 5 3 3c1 1 2 2 9 7"),
            "M0 0c1 2 2 5 3 3 1 1 2 2 9 7"
        );
        assert_eq!(optimize("M0 0h1v1h-.25h.5"), "M0 0h1v1H.75h.5");
        assert_eq!(optimize("M0 0zzm1 1h1"), "M0 0zzM1 1h1");
    }

    #[test]
    fn test_smooth_curves() {
        assert_eq!(
            optimize("M0 0c1 2 2 2 9 0c7-2 8-2 9 5"),
            "M0 0c1 2 2 2 9 0s8-2 9 5"
        );
        assert_eq!(optimize("M0 0q1 2 9 0q8-2 9 5"), "M0 0q1 2 9 0t9 5");
        // The mirrored point is what gets mirrored next.
        assert_eq!(
            optimize("M0 0q1 2 9 0t9 5t9 5t9 0"),
            "M0 0q1 2 9 0t9 5 9 5 9 0"
        );
    }

    #[test]
    fn test_curves_become_shorter_commands() {
        // Straight, but not when a control point lies beyond the end.
        assert_eq!(optimize("M0 0c1 1 2 2 3 3"), "M0 0l3 3");
        assert_eq!(optimize("M0 0c3 3 5 5 4 4"), "M0 0c3 3 5 5 4 4");
        // A quadratic curve written as a cubic one.
        assert_eq!(optimize("M0 0c2 4 5 6 9 6"), "M0 0q3 6 9 6");
        // The usual approximation of a circle.
        assert_eq!(
            optimize("M20 10c0 5.523-4.477 10-10 10S0 15.523 0 10 4.477 0 10 0s10 4.477 10 10z"),
            "M20 10a10 10 0 1 1-20 0 10 10 0 1 1 20 0"
        );
    }

    #[test]
    fn test_radii_lose_decimals() {
        assert_eq!(
            optimize("M0 0a6.4647 6.4647 0 0 0 1 1"),
            "M0 0a6.5 6.5 0 0 0 1 1"
        );
        assert_eq!(
            optimize("M0 0a6.4647 6.4647 0 0 0 9 5"),
            "M0 0a6.465 6.465 0 0 0 9 5"
        );
    }

    #[test]
    fn test_closing() {
        assert_eq!(optimize("M0 0h9v9H0V0z"), "M0 0h9v9H0z");
        assert_eq!(optimize("M0 0h9q0 9-9 0z"), "M0 0h9q0 9-9 0");
        assert_eq!(optimize("M0 0h9q0 9-9 0zl3-3"), "M0 0h9q0 9-9 0zl3-3");
        let stroke = |d| {
            let painting = Painting {
                stroke: true,
                markers: false,
            };
            optimize_path_data(d, 3, painting)
        };
        // Closing joins the ends of the stroke; without length there may be a dot.
        assert_eq!(stroke("M0 0h9q0 9-9 0z"), "M0 0h9q0 9-9 0z");
        assert_eq!(stroke("M5 5h0"), "M5 5h0");
        assert_eq!(stroke("M5 5h3h0h2"), "M5 5h5");
    }

    #[test]
    fn test_markers_keep_every_vertex() {
        let painting = Painting {
            stroke: true,
            markers: true,
        };
        let d = "M0 0h1h1v5H0V0z";
        assert_eq!(optimize_path_data(d, 3, painting), "M0 0h1 1v5H0V0z");
    }

    #[test]
    fn test_only_delicate_arcs_get_more_decimals() {
        let output = optimize(
            "M1.23456 2.34567h5L35.7778 43.6811a4.1686 4.1686 0 1 0 .0004 0zM1.23456 0h5v5z",
        );
        assert!(output.starts_with("M1.235 2.346"), "{output}");
        assert!(output.contains(".0004 0z"), "{output}");
    }

    #[test]
    fn test_syntax_errors_keep_the_path() {
        // The first of these used to hang.
        for d in [
            "M0 0h1z5 5",
            "M0 0L1 1#",
            "M0 0L1",
            "M0 0L1 foo",
            "L1 1",
            "5 5",
            "none",
            "M0 0\u{a0}L1 1",
            "M0 0L1e999 1",
        ] {
            assert_eq!(optimize(d), d);
        }
    }

    #[test]
    fn test_rounding_errors_do_not_add_up() {
        // 1000 steps of 0.0014 end at 1.4; rounding each step alone would end at 1.
        let d = format!("M0 0{}", "l.0014 1".repeat(1000));
        let Some(commands) = parse_path_data(&optimize(&d)) else {
            panic!("invalid output");
        };
        let (x, _) = commands.last().unwrap().end().unwrap();
        assert!((x - 1.4).abs() < 0.001, "ends at {x}");
    }

    #[test]
    fn test_output_is_idempotent() {
        for d in [
            "M10 10 20 20 30 10",
            "M10 10 l5 0 z m5 5 l1 1",
            "M0 0L10 0L10 10Z L 5 5",
            "M1e-5 2E2L-.5-.5 1.5e2 3e-2Z",
            "M0 0C1 1 2 2 3 3S5 5 6 6Q7 7 8 8T9 9A1 1 0 0 1 10 10",
        ] {
            let once = optimize(d);
            assert_eq!(optimize(&once), once, "not idempotent for {d}");
        }
    }

    fn apply(content: &str) -> String {
        let mut doc = crate::parser::parse(&format!("<svg>{content}</svg>")).unwrap();
        ConvertPathData::default().apply(&mut doc);
        let out = crate::printer::print(&doc);
        out["<svg>".len()..out.len() - "</svg>".len()].to_string()
    }

    #[test]
    fn test_applies_transforms() {
        for (transform, d) in [
            ("translate(10 5)", "M11 7h5v5z"),
            ("scale(2)", "M2 4h10v10z"),
            ("matrix(0 1 1 0 0 0)", "M2 1v5h5z"),
            ("skewX(45)", "M3 2h5l5 5z"),
        ] {
            assert_eq!(
                apply(&format!(r#"<path d="M1 2h5v5z" transform="{transform}"/>"#)),
                format!(r#"<path d="{d}"/>"#)
            );
        }
        // Mirrored and stretched arcs.
        assert_eq!(
            apply(r#"<path d="M0 0a5 5 0 0 1 9 0z" transform="scale(1 -2)"/>"#),
            r#"<path d="M0 0a5 10 0 0 0 9 0z"/>"#
        );
        assert_eq!(
            apply(r#"<path d="M0 0a5 9 0 0 1 9 0z" transform="rotate(90)"/>"#),
            r#"<path d="M0 0a9 5 0 0 1 0 9z"/>"#
        );
    }

    #[test]
    fn test_applies_transforms_to_strokes() {
        assert_eq!(
            apply(r#"<path d="M1 2h5" stroke="red" transform="scale(2)"/>"#),
            r#"<path d="M2 4h10" stroke="red" stroke-width="2"/>"#
        );
        for attributes in [
            r#"stroke="red" transform="scale(2 3)""#,
            r#"stroke="red" stroke-dasharray="1" transform="scale(2)""#,
            r#"fill="url(#a)" transform="scale(2)""#,
            r#"id="a" transform="scale(2)""#,
            r#"transform="scale(.01)""#,
        ] {
            let path = format!(r#"<path d="M1 2h5v5" {attributes}/>"#);
            assert_eq!(apply(&path), path);
        }
        // The <use> may bring a gradient.
        let symbol = r#"<symbol><path d="M1 2h5v5" transform="scale(2)"/></symbol>"#;
        assert_eq!(apply(symbol), symbol);
    }
}
