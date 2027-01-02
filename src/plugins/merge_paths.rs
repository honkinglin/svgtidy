use crate::path::{parse_path_data, sampled_outline};
use crate::plugins::paint::{Paint, Value};
use crate::plugins::util::{animated_ids, is_animated, may_have_url};
use crate::plugins::Plugin;
use crate::tree::{Document, Element, Node};
use std::collections::HashSet;

/// Joins neighbouring paths with the same attributes into one.
///
/// Only where that can't be seen: separate paths are painted on top of each other, while the
/// subpaths of one path are filled together. So the paths must not overlap, unless all they have
/// is an opaque stroke.
pub struct MergePaths;

impl Plugin for MergePaths {
    fn apply(&self, doc: &mut Document) {
        let paint = Paint::root(&doc.root);
        // Rules may select a path by its position, or set anything that matters here.
        if paint.is_unpredictable() {
            return;
        }
        let animated = animated_ids(&doc.root);
        merge_in_nodes(&mut doc.root, &paint, &animated, false);
    }
}

fn merge_in_nodes(
    nodes: &mut Vec<Node>,
    parent: &Paint,
    animated: &HashSet<String>,
    is_clip: bool,
) {
    let mut merged: Vec<Node> = Vec::with_capacity(nodes.len());
    // The outlines in the last merged path, if another path can be added to it.
    let mut last: Option<Shapes> = None;

    for mut node in nodes.drain(..) {
        let Node::Element(elem) = &mut node else {
            last = None;
            merged.push(node);
            continue;
        };
        let paint = parent.enter(elem);
        if !elem.children.is_empty() {
            // A <switch> shows only one of its children.
            if elem.name != "switch" {
                let is_clip = elem.name == "clipPath";
                merge_in_nodes(&mut elem.children, &paint, animated, is_clip);
            }
        }

        let shapes = if can_be_merged(elem) && !is_animated(elem, animated) {
            Shapes::new(elem, &paint, is_clip)
        } else {
            None
        };
        if let (Some(last), Some(shapes), Some(Node::Element(previous))) =
            (&mut last, &shapes, merged.last_mut())
        {
            if has_same_attributes(previous, elem) && last.accepts(shapes) {
                let added = elem.attributes.get("d").cloned().unwrap_or_default();
                if let Some(d) = previous.attributes.get_mut("d") {
                    append_path_data(d, &added);
                }
                last.outlines.extend(shapes.outlines.iter().cloned());
                continue;
            }
        }
        last = shapes;
        merged.push(node);
    }
    *nodes = merged;
}

fn can_be_merged(elem: &Element) -> bool {
    elem.name == "path"
        && elem.children.is_empty()
        && elem.attributes.iter().all(|(name, value)| {
            // Gradients, masks etc. are placed relative to the path's bounding box, and are
            // applied to each path separately.
            !may_have_url(value)
                && !name.starts_with("marker")
                && !matches!(
                    name.as_str(),
                    "id" | "pathLength" | "mask" | "clip-path" | "filter" | "transform-origin"
                )
        })
}

fn has_same_attributes(a: &Element, b: &Element) -> bool {
    a.attributes.len() == b.attributes.len()
        && a.attributes
            .iter()
            .all(|(name, value)| name == "d" || b.attributes.get(name) == Some(value))
}

fn append_path_data(d: &mut String, added: &str) {
    let added = added.trim_start();
    // The first command is absolute even if it is written as `m`; further on it would not be.
    if added.starts_with('m') {
        d.push_str("M0 0");
    }
    d.push_str(added);
}

/// The areas a path covers, as convex outlines around each of its subpaths.
struct Shapes {
    outlines: Vec<Vec<(f64, f64)>>,
    /// Only an opaque stroke is painted, so it does not matter what overlaps.
    may_overlap: bool,
    /// How far paint may reach beyond the outlines, on both sides together.
    margin: f64,
}

impl Shapes {
    fn new(elem: &Element, paint: &Paint, is_clip: bool) -> Option<Self> {
        let commands = parse_path_data(elem.attributes.get("d")?)?;
        if commands.is_empty() {
            return None;
        }
        let outlines = sampled_outline(&commands);
        let outlines = outlines.into_iter().map(convex_hull).collect();
        // Clipping takes the area of the paths, however they would be painted.
        if is_clip {
            return Some(Self {
                outlines,
                may_overlap: false,
                margin: 0.0,
            });
        }

        if paint.may_have_markers() || !paint.is_plain("fill") || !paint.is_plain("stroke") {
            return None;
        }

        let has_stroke = paint.may_have_stroke();
        let mut margin = 0.0;
        if has_stroke {
            // Dashes may be counted along the whole path.
            if !paint.has_no_dashes() {
                return None;
            }
            // Half of the width on both sides, and further out at corners and square caps.
            let corners = match paint.get("stroke-linejoin") {
                Value::Set("round" | "bevel") => 1.0,
                _ => paint.number("stroke-miterlimit", 4.0)?.max(1.0),
            };
            let caps: f64 = match paint.get("stroke-linecap") {
                Value::Initial | Value::Set("round" | "butt") => 1.0,
                _ => 1.5,
            };
            margin = paint.number("stroke-width", 1.0)? * caps.max(corners);
        }

        let has_effect = ["opacity", "style", "vector-effect", "mix-blend-mode"]
            .iter()
            .any(|name| elem.attributes.contains_key(*name));
        if has_stroke && has_effect {
            return None;
        }
        let may_overlap = has_stroke
            && !paint.may_have_fill()
            && matches!(paint.get("stroke"), Value::Set(color) if is_opaque_color(color, paint))
            && matches!(
                paint.get("stroke-opacity"),
                Value::Initial | Value::Set("1")
            );
        Some(Self {
            outlines,
            may_overlap,
            margin,
        })
    }

    fn accepts(&self, other: &Shapes) -> bool {
        self.may_overlap
            || self.outlines.iter().all(|a| {
                let mut others = other.outlines.iter();
                others.all(|b| are_apart(a, b, self.margin))
            })
    }
}

/// True for the notations that have no alpha channel.
fn is_opaque_color(color: &str, paint: &Paint) -> bool {
    if color.eq_ignore_ascii_case("currentColor") {
        // Without a color in the document it comes from the page.
        return matches!(paint.get("color"), Value::Set(color)
            if !color.eq_ignore_ascii_case("currentColor") && is_opaque_color(color, paint));
    }
    match color.strip_prefix('#') {
        Some(digits) => matches!(digits.len(), 3 | 6),
        None => {
            color.chars().all(|c| c.is_ascii_alphabetic())
                && !color.eq_ignore_ascii_case("transparent")
        }
    }
}

/// The convex hull, by Andrew's monotone chain algorithm.
fn convex_hull(mut points: Vec<(f64, f64)>) -> Vec<(f64, f64)> {
    points.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    points.dedup();
    if points.len() < 3 {
        return points;
    }
    let half = |points: &mut dyn Iterator<Item = (f64, f64)>| {
        let mut hull: Vec<(f64, f64)> = Vec::new();
        for point in points {
            while let [.., a, b] = hull[..] {
                let cross = (b.0 - a.0) * (point.1 - a.1) - (b.1 - a.1) * (point.0 - a.0);
                if cross > 0.0 {
                    break;
                }
                hull.pop();
            }
            hull.push(point);
        }
        hull.pop();
        hull
    };
    let mut hull = half(&mut points.iter().copied());
    hull.extend(half(&mut points.iter().rev().copied()));
    hull
}

/// True if a line fits between two convex outlines, with more than `margin` between them. It
/// is enough to try the directions of all of their edges, and of the axes.
fn are_apart(a: &[(f64, f64)], b: &[(f64, f64)], margin: f64) -> bool {
    let edges = [a, b].into_iter().flat_map(|outline| {
        (0..outline.len()).map(move |i| {
            let (from, to) = (outline[i], outline[(i + 1) % outline.len()]);
            (from.1 - to.1, to.0 - from.0)
        })
    });
    [(1.0, 0.0), (0.0, 1.0)]
        .into_iter()
        .chain(edges)
        .any(|(nx, ny)| {
            let length = f64::hypot(nx, ny);
            if length == 0.0 {
                return false;
            }
            let range = |outline: &[(f64, f64)]| {
                outline
                    .iter()
                    .map(|(x, y)| (x * nx + y * ny) / length)
                    .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), value| {
                        (low.min(value), high.max(value))
                    })
            };
            let ((a_low, a_high), (b_low, b_high)) = (range(a), range(b));
            a_low - b_high > margin || b_low - a_high > margin
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser;
    use crate::printer;

    fn merge(content: &str) -> String {
        let mut doc = parser::parse(&format!("<svg>{content}</svg>")).unwrap();
        MergePaths.apply(&mut doc);
        let out = printer::print(&doc);
        out["<svg>".len()..out.len() - "</svg>".len()].to_string()
    }

    #[track_caller]
    fn assert_not_merged(content: &str) {
        assert_eq!(merge(content), content);
    }

    #[test]
    fn test_merges_paths_that_are_apart() {
        assert_eq!(
            merge(r#"<path d="M0 0h9v9z"/><path d="M10 0h9v9z"/><path d="M20 0h9v9z"/>"#),
            r#"<path d="M0 0h9v9zM10 0h9v9zM20 0h9v9z"/>"#
        );
        assert_eq!(
            merge(r#"<path d="M0 0h9v9z" fill="red"/><path d="m10 0 9 0v9z" fill="red"/>"#),
            r#"<path d="M0 0h9v9zM0 0m10 0 9 0v9z" fill="red"/>"#
        );
        // The boxes around these triangles overlap, the triangles don't.
        assert_eq!(
            merge(r#"<path d="M0 0h9L0 9z"/><path d="M10 1v9H1z"/>"#),
            r#"<path d="M0 0h9L0 9zM10 1v9H1z"/>"#
        );
    }

    #[test]
    fn test_keeps_paths_that_overlap() {
        assert_not_merged(r#"<path d="M0 0h9v9z"/><path d="M5 0h9v9z"/>"#);
        // With the first path, not with the second one.
        assert_not_merged(r#"<path d="M0 0h9v9zM10 0h9v9z"/><path d="M5 0h2v2z"/>"#);
        // The strokes overlap: the second fill covers part of the first stroke.
        assert_not_merged(
            r#"<path d="M0 0h9v9z" stroke="red"/><path d="M10 0h9v9z" stroke="red"/>"#,
        );
        // Arcs reach beyond their end points.
        assert_not_merged(r#"<path d="M0 0a5 5 0 1 1 0 1z"/><path d="M8 0h1v1z"/>"#);
        assert_not_merged(r#"<path d="M0 0a5 5 0 0 1 10 0z"/><path d="M4-4h1v1z"/>"#);
    }

    #[test]
    fn test_opaque_strokes_may_overlap() {
        assert_eq!(
            merge(r#"<g fill="none" stroke="red"><path d="M0 0l9 9"/><path d="M9 0L0 9"/></g>"#),
            r#"<g fill="none" stroke="red"><path d="M0 0l9 9M9 0L0 9"/></g>"#
        );
        for attributes in [
            r#"stroke="red" stroke-opacity=".5""#,
            r##"stroke="#f008""##,
            r#"stroke="rgba(255, 0, 0, .5)""#,
        ] {
            assert_not_merged(&format!(
                r#"<g fill="none" {attributes}><path d="M0 0l9 9"/><path d="M9 0L0 9"/></g>"#
            ));
        }
        assert_not_merged(
            r#"<g fill="none" stroke="red"><path d="M0 0l9 9" opacity=".5"/><path d="M9 0L0 9" opacity=".5"/></g>"#,
        );
    }

    #[test]
    fn test_keeps_paths_with_something_of_their_own() {
        let paths = |attributes: &str| {
            format!(r#"<path d="M0 0h9v9z" {attributes}/><path d="M10 0h9v9z" {attributes}/>"#)
        };
        for attributes in [
            r#"marker-start="url(#m)""#,
            r#"fill="url(#a)""#,
            r#"clip-path="url(#a)""#,
            r#"pathLength="1""#,
        ] {
            assert_not_merged(&paths(attributes));
        }
        assert_not_merged(&format!(
            r#"<g fill="url(#a)">{}</g>"#,
            paths(r#"stroke="none""#)
        ));
        assert_not_merged(&format!(
            "<style>path+path{{fill:red}}</style>{}",
            paths(r#"x="1""#)
        ));
        assert_not_merged(r#"<path d="M0 0h9v9z" id="a"/><path d="M10 0h9v9z"/>"#);
        assert_not_merged(r#"<path d="M0 0h9v9z" fill="red"/><path d="M10 0h9v9z"/>"#);
        assert_not_merged(r#"<path d="M0 0h9v9z"/><path d="M10 0h9foo"/>"#);
        assert_not_merged(
            r#"<path d="M0 0h9v9z"/><path d="M10 0h9v9z"><animate attributeName="d"/></path>"#,
        );
    }

    #[test]
    fn test_unknown_paint_is_not_merged() {
        let paths = r#"<path d="M0 0l9 9"/><path d="M9 0L0 9"/>"#;
        for (before, after) in [
            // The color of the page may be translucent.
            (r#"<g fill="none" stroke="currentColor">"#, "</g>"),
            (r#"<g fill="none" stroke="rgb(9,9,9,.5)">"#, "</g>"),
            // What is clipped to does not depend on fill and stroke.
            (r#"<clipPath fill="none" stroke="red">"#, "</clipPath>"),
            // The <use> may have a gradient.
            ("<symbol>", "</symbol>"),
            (r#"<switch fill="none" stroke="red">"#, "</switch>"),
        ] {
            assert_not_merged(&format!("{before}{paths}{after}"));
        }
        assert_not_merged(&format!(
            r#"<g fill="none" stroke="red">{paths}<animate attributeName="stroke-opacity"/></g>"#
        ));
    }
}
